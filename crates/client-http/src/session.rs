use client_core::language::text;
use client_core::tr;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use client_auth::{NegotiateProvider, SystemNegotiate};
use client_core::console::ConsoleEntry;
use client_core::request::{Auth, RequestSpec};
use client_core::response::{BodyChunk, BodyKind, ResponseSummary};
use client_core::secrets::Redactor;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::body::StoredBody;
use crate::prepare::prepare;
use crate::recorder::Recorder;
use crate::runner::run;
use crate::{HttpError, NetworkOptions, ReqwestEngine};

/// Sekmelerde aynı anda açık kalabilecek yanıt gövdesi sayısı.
const MAX_RESPONSES: usize = 50;
/// İçe aktarılacak belgenin üst sınırı.
const MAX_DOCUMENT: u64 = 32 * 1024 * 1024;
const MAX_CONSOLE_ENTRIES: usize = 200;

/// Açık istekleri, sekmelerdeki yanıt gövdelerini ve konsolu tutar.
///
/// Hiçbir şeyi kalıcı olarak saklamaz.
pub struct HttpSession {
    negotiate: Arc<dyn NegotiateProvider>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    in_flight: HashMap<String, CancellationToken>,
    /// Eskiden yeniye.
    responses: VecDeque<(String, Arc<StoredBody>)>,
    console: VecDeque<ConsoleEntry>,
    engine: Option<(NetworkOptions, ReqwestEngine)>,
}

impl Default for HttpSession {
    fn default() -> Self {
        Self::new(Arc::new(SystemNegotiate))
    }
}

impl HttpSession {
    pub fn new(negotiate: Arc<dyn NegotiateProvider>) -> Self {
        Self {
            negotiate,
            state: Mutex::default(),
        }
    }

    /// İsteği gönderir. `id`, iptal etmek ve gövdeyi okumak için kullanılır.
    pub async fn send(&self, id: &str, spec: RequestSpec) -> Result<ResponseSummary, HttpError> {
        self.send_redacted(id, spec, &Redactor::default()).await
    }

    /// Konsol kaydında `redactor`'ın bildiği sırları da maskeler.
    pub async fn send_redacted(
        &self,
        id: &str,
        spec: RequestSpec,
        redactor: &Redactor,
    ) -> Result<ResponseSummary, HttpError> {
        let started_at = SystemTime::now();
        let recorder = Recorder::new(redactor.clone());
        let result = self.send_recorded(id, spec, &recorder).await;
        let entry = ConsoleEntry {
            id: id.to_owned(),
            started_at: started_at
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as i64),
            hops: recorder.into_hops(),
            error: result
                .as_ref()
                .err()
                .map(|error| redactor.redact(&error.to_string())),
        };
        let mut state = self.state();
        if state.console.len() == MAX_CONSOLE_ENTRIES {
            state.console.pop_front();
        }
        state.console.push_back(entry);
        drop(state);
        result
    }

    async fn send_recorded(
        &self,
        id: &str,
        spec: RequestSpec,
        recorder: &Recorder,
    ) -> Result<ResponseSummary, HttpError> {
        let cancel = CancellationToken::new();
        self.state().in_flight.insert(id.to_owned(), cancel.clone());
        let _registration = Registration { session: self, id };

        let timeout_ms = spec.options.timeout_ms;
        let work = async {
            let engine = self.engine(&spec)?;
            run(&engine, prepare(spec)?, self.negotiate.clone(), recorder).await
        };
        let limited = async {
            if timeout_ms == 0 {
                return work.await;
            }
            tokio::time::timeout(Duration::from_millis(timeout_ms.into()), work)
                .await
                .unwrap_or(Err(HttpError::Timeout(timeout_ms)))
        };
        let (summary, body) = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(HttpError::Cancelled),
            result = limited => result?,
        };
        self.keep(id, body);
        Ok(summary)
    }

    fn keep(&self, id: &str, body: StoredBody) {
        let mut state = self.state();
        if state.responses.len() == MAX_RESPONSES {
            state.responses.pop_front();
        }
        state.responses.push_back((id.to_owned(), Arc::new(body)));
    }

    /// Geçmişten okunan gövdeyi yeni gelmiş yanıt gibi açar.
    pub fn open_stored(
        &self,
        id: &str,
        bytes: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<BodyKind, HttpError> {
        let body = StoredBody::from_bytes(bytes, content_type)?;
        let kind = body.kind();
        self.keep(id, body);
        Ok(kind)
    }

    /// Artık gösterilmeyen yanıtın gövdesini bırakır.
    pub fn close_response(&self, id: &str) {
        self.state().responses.retain(|(stored, _)| stored != id);
    }

    /// Geçmişe yazılabilecek kadar küçük gövdenin kopyası.
    pub fn small_body(&self, id: &str) -> Option<Vec<u8>> {
        Some(self.body(id).ok()?.in_memory()?.to_vec())
    }

    /// Eskiden yeniye konsol kayıtları.
    pub fn console(&self) -> Vec<ConsoleEntry> {
        self.state().console.iter().cloned().collect()
    }

    pub fn clear_console(&self) {
        self.state().console.clear();
    }

    /// Süren isteği iptal eder; bitmiş istek için etkisizdir.
    pub fn cancel(&self, id: &str) {
        if let Some(token) = self.state().in_flight.get(id) {
            token.cancel();
        }
    }

    /// Gövdenin bir parçasını okur. Dosyadan okuyabileceği için bloklar.
    pub fn read_body(&self, id: &str, offset: u64) -> Result<BodyChunk, HttpError> {
        Ok(self.body(id)?.chunk(offset)?)
    }

    /// `BodyKind::Json` olan yanıtın girintilenmiş hali.
    pub fn formatted_json(&self, id: &str) -> Result<String, HttpError> {
        self.body(id)?.formatted_json()?.ok_or_else(|| {
            HttpError::InvalidRequest(
                text(
                    "Yanıt biçimlendirilebilir JSON değil",
                    "The response is not JSON that can be formatted",
                )
                .into(),
            )
        })
    }

    /// İçe aktarılacak belgeyi metin ve son adresiyle okur; yanıtı açık bırakmaz.
    pub async fn fetch_text(
        &self,
        id: &str,
        spec: RequestSpec,
    ) -> Result<(String, Url), HttpError> {
        let summary = self.send(id, spec).await?;
        let text = self.document_text(id, &summary);
        self.close_response(id);
        let url = Url::parse(&summary.final_url).map_err(|e| HttpError::Internal(e.to_string()))?;
        Ok((text?, url))
    }

    /// İsteğin durum kodunu ve bütün yanıt metnini okur; hata durumlarında da metni verir.
    pub async fn status_and_text(
        &self,
        id: &str,
        spec: RequestSpec,
    ) -> Result<(u16, String), HttpError> {
        let summary = self.send(id, spec).await?;
        let text = self.whole_text(id, &summary);
        self.close_response(id);
        Ok((summary.status, text?))
    }

    /// Açık yanıtın baş tarafı; ikili veya boş gövdede `None`.
    pub fn text_sample(&self, id: &str) -> Result<Option<String>, HttpError> {
        let body = self.body(id)?;
        Ok(match body.kind() {
            BodyKind::Json => body.formatted_json()?,
            BodyKind::Text => Some(body.chunk(0)?.text),
            BodyKind::Empty | BodyKind::Binary | BodyKind::NotStored => None,
        })
    }

    fn document_text(&self, id: &str, summary: &ResponseSummary) -> Result<String, HttpError> {
        if !(200..300).contains(&summary.status) {
            return Err(HttpError::Document(tr!(
                "sunucu {} {} döndürdü",
                "the server returned {} {}",
                summary.status,
                summary.status_text
            )));
        }
        self.whole_text(id, summary)
    }

    fn whole_text(&self, id: &str, summary: &ResponseSummary) -> Result<String, HttpError> {
        if summary.size_bytes > MAX_DOCUMENT {
            return Err(HttpError::Document(
                text("belge 32 MB'tan büyük", "the document is larger than 32 MB").into(),
            ));
        }
        let mut text = String::new();
        let mut next = Some(0);
        while let Some(offset) = next {
            let chunk = self.read_body(id, offset)?;
            text.push_str(&chunk.text);
            next = chunk.next_offset;
        }
        Ok(text)
    }

    fn body(&self, id: &str) -> Result<Arc<StoredBody>, HttpError> {
        self.state()
            .responses
            .iter()
            .find(|(stored, _)| stored == id)
            .map(|(_, body)| body.clone())
            .ok_or(HttpError::ResponseGone)
    }

    /// Bağlantı havuzunu korumak için aynı ayarlarda önceki motoru kullanır.
    ///
    /// Doğrulamasız açılan bağlantı, doğrulama isteyen isteğe böylece verilmez.
    fn engine(&self, spec: &RequestSpec) -> Result<ReqwestEngine, HttpError> {
        let options = NetworkOptions {
            proxy: spec.options.proxy.clone(),
            extra_ca: spec
                .options
                .extra_ca_path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
            verify_tls: spec.options.verify_tls,
            http1_only: matches!(spec.auth, Auth::Kerberos { .. }),
        };
        // Kerberos bağlantının kendisini kimliklendirebilir; o bağlantı başka isteğe
        // verilmez. CA dosyası da değişmiş olabileceği için her seferinde okunur.
        if options.http1_only || options.extra_ca.is_some() {
            return ReqwestEngine::new(&options);
        }
        if let Some((cached, engine)) = &self.state().engine
            && *cached == options
        {
            return Ok(engine.clone());
        }
        let engine = ReqwestEngine::new(&options)?;
        self.state().engine = Some((options, engine.clone()));
        Ok(engine)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// İstek nasıl biterse bitsin kaydını siler.
struct Registration<'a> {
    session: &'a HttpSession,
    id: &'a str,
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.session.state().in_flight.remove(self.id);
    }
}
