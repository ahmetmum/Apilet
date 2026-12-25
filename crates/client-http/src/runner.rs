use client_core::tr;
use std::sync::Arc;
use std::time::Instant;

use client_auth::{NegotiateContext, NegotiateProvider, NegotiateTarget, authorization_value};
use client_core::response::{RedirectHop, ResponseHeader, ResponseSummary};
use client_core::secrets::is_sensitive_name;
use http::header::{
    AUTHORIZATION, CONTENT_ENCODING, CONTENT_LANGUAGE, CONTENT_LOCATION, CONTENT_TYPE, HOST,
    LOCATION, WWW_AUTHENTICATE,
};
use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use url::Url;

use crate::body::{BodyWriter, StoredBody};
use crate::prepare::{Prepared, PreparedCredential, strip_userinfo};
use crate::recorder::Recorder;
use crate::{Hop, HopBody, HopResponse, HttpEngine, HttpError};

/// Kerberos tek turda biter; fazlası bozuk bir sunucuya karşı sınırdır.
const MAX_NEGOTIATE_ROUNDS: usize = 4;

/// İsteği gönderir, yönlendirmeleri izler ve gövdeyi saklar.
pub(crate) async fn run<E: HttpEngine>(
    engine: &E,
    request: Prepared,
    negotiate: Arc<dyn NegotiateProvider>,
    recorder: &Recorder,
) -> Result<(ResponseSummary, StoredBody), HttpError> {
    let started = Instant::now();
    let mut hop = Hop {
        method: request.method,
        url: request.url,
        headers: request.headers,
        body: request.body,
    };
    recorder.set_secret_query(request.secret_query);
    let mut credential = request.credential;
    let mut redirects = Vec::new();

    let response = loop {
        let response = match &credential {
            PreparedCredential::None => exchange(engine, hop.clone(), recorder).await?,
            PreparedCredential::Header(name, value) => {
                let mut hop = hop.clone();
                hop.headers.insert(name.clone(), value.clone());
                exchange(engine, hop, recorder).await?
            }
            PreparedCredential::Kerberos { spn, delegate } => {
                let target = NegotiateTarget {
                    spn: match spn {
                        Some(spn) => spn.clone(),
                        None => format!("HTTP/{}", hop.url.host_str().unwrap_or_default()),
                    },
                    delegate: *delegate,
                    channel_binding: None,
                };
                execute_negotiate(engine, &hop, target, negotiate.clone(), recorder).await?
            }
        };

        let Some(location) = redirect_location(&response).filter(|_| request.follow_redirects)
        else {
            break response;
        };
        if redirects.len() >= request.max_redirects as usize {
            return Err(HttpError::Redirect(tr!(
                "Yönlendirme sınırı aşıldı ({})",
                "Redirect limit exceeded ({})",
                request.max_redirects
            )));
        }
        let target = resolve(&hop.url, &location)?;
        let status = response.status();
        let from = hop.url.clone();
        let method = hop.method.clone();

        rewrite_method(status, &mut hop);
        let crosses_origin = from.origin() != target.origin();
        if crosses_origin {
            // Bir kez bırakılan kimlik bilgisi, zincir ilk origin'e dönse de geri eklenmez.
            drop_credentials(&mut hop.headers);
            credential = PreparedCredential::None;
        }
        redirects.push(RedirectHop {
            status: status.as_u16(),
            method: method.to_string(),
            url: from.into(),
            location: target.to_string(),
            credentials_dropped: crosses_origin,
        });
        hop.url = target;
    };

    finish(response, hop.url, redirects, started, recorder).await
}

/// Tek adımı gönderir ve konsola işler.
async fn exchange<E: HttpEngine>(
    engine: &E,
    hop: Hop,
    recorder: &Recorder,
) -> Result<E::Response, HttpError> {
    let probe = recorder.begin(&hop);
    let response = engine.execute(hop, probe.clone()).await?;
    probe.responded(response.status(), response.version(), response.headers());
    Ok(response)
}

async fn finish(
    mut response: impl HopResponse,
    url: Url,
    redirects: Vec<RedirectHop>,
    started: Instant,
    recorder: &Recorder,
) -> Result<(ResponseSummary, StoredBody), HttpError> {
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
    let mut writer = BodyWriter::default();
    while let Some(chunk) = response.chunk().await? {
        writer.write(&chunk)?;
    }
    let duration = started.elapsed();
    recorder.downloaded();
    let body = writer.finish(content_type.as_deref())?;
    let status = response.status();
    let summary = ResponseSummary {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or_default().into(),
        http_version: format!("{:?}", response.version()),
        final_url: url.into(),
        headers: response
            .headers()
            .iter()
            .map(|(name, value)| ResponseHeader {
                name: name.to_string(),
                value: String::from_utf8_lossy(value.as_bytes()).into_owned(),
            })
            .collect(),
        redirects,
        duration_ms: u32::try_from(duration.as_millis()).unwrap_or(u32::MAX),
        size_bytes: body.len(),
        kind: body.kind(),
    };
    Ok((summary, body))
}

async fn execute_negotiate<E: HttpEngine>(
    engine: &E,
    hop: &Hop,
    target: NegotiateTarget,
    provider: Arc<dyn NegotiateProvider>,
    recorder: &Recorder,
) -> Result<E::Response, HttpError> {
    let spn = target.spn.clone();
    let (mut context, mut token) = blocking(move || {
        let mut context = provider.start(&target)?;
        let token = context.step(None)?;
        Ok((context, token))
    })
    .await?;

    for round in 1.. {
        let mut value = HeaderValue::try_from(authorization_value(&token, &spn)?)
            .map_err(|error| HttpError::Internal(error.to_string()))?;
        value.set_sensitive(true);
        let mut hop = hop.clone();
        hop.headers.insert(AUTHORIZATION, value);
        let mut response = exchange(engine, hop, recorder).await?;

        let challenge = (response.status() == StatusCode::UNAUTHORIZED)
            .then(|| server_challenge(response.headers()))
            .flatten();
        let Some(challenge) = challenge.filter(|_| round < MAX_NEGOTIATE_ROUNDS) else {
            return Ok(response);
        };
        // Görüşme aynı bağlantıda sürmeli; bağlantı ancak gövde okununca geri kullanılır.
        while response.chunk().await?.is_some() {}
        (context, token) = blocking(move || {
            let token = context.step(Some(&challenge))?;
            Ok((context, token))
        })
        .await?;
    }
    unreachable!("döngü yalnızca yanıtla veya hatayla biter")
}

type NegotiateStep = (Box<dyn NegotiateContext>, Vec<u8>);

/// SSPI, bilet almak için ağa çıkıp bloklayabilir.
async fn blocking(
    work: impl FnOnce() -> Result<NegotiateStep, client_auth::AuthError> + Send + 'static,
) -> Result<NegotiateStep, HttpError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| HttpError::Internal(error.to_string()))?
        .map_err(HttpError::from)
}

fn server_challenge(headers: &HeaderMap) -> Option<Vec<u8>> {
    headers
        .get_all(WWW_AUTHENTICATE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(client_auth::server_token)
}

fn redirect_location(response: &impl HopResponse) -> Option<String> {
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    let location = response.headers().get(LOCATION)?;
    Some(String::from_utf8_lossy(location.as_bytes()).into_owned())
}

fn resolve(base: &Url, location: &str) -> Result<Url, HttpError> {
    let mut url = base.join(location).map_err(|error| {
        HttpError::Redirect(tr!(
            "Sunucu geçersiz bir yönlendirme döndürdü: {error}",
            "The server returned an invalid redirect: {error}"
        ))
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(HttpError::Redirect(tr!(
            "Sunucu desteklenmeyen bir şemaya yönlendirdi: {}",
            "The server redirected to an unsupported scheme: {}",
            url.scheme()
        )));
    }
    strip_userinfo(&mut url);
    Ok(url)
}

/// Fetch standardındaki kural: 303 ve POST sonrası 301/302 gövdesiz GET'e döner.
fn rewrite_method(status: StatusCode, hop: &mut Hop) {
    let becomes_get = match status.as_u16() {
        303 => hop.method != Method::GET && hop.method != Method::HEAD,
        301 | 302 => hop.method == Method::POST,
        _ => false,
    };
    if becomes_get {
        hop.method = Method::GET;
        hop.body = HopBody::Empty;
        for name in [
            CONTENT_TYPE,
            CONTENT_ENCODING,
            CONTENT_LANGUAGE,
            CONTENT_LOCATION,
        ] {
            hop.headers.remove(name);
        }
    }
}

/// Elle yazılmış kimlik header'larını da temizler; adından sır olduğu anlaşılanlar dahil.
fn drop_credentials(headers: &mut HeaderMap) {
    let dropped: Vec<HeaderName> = headers
        .keys()
        .filter(|name| **name == HOST || is_sensitive_name(name.as_str()))
        .cloned()
        .collect();
    for name in dropped {
        headers.remove(name);
    }
}
