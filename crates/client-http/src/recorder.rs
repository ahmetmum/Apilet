use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use client_core::console::{ConsoleHop, HopTimings};
use client_core::response::ResponseHeader;
use client_core::secrets::{MASK, Redactor, is_sensitive_name, mask_header, mask_url};
use http::HeaderMap;
use url::Url;

use crate::{Hop, HopProbe};

/// Bir isteğin adımlarını toplar. İstek iptal edilse bile o ana kadarkiler kalır.
pub(crate) struct Recorder {
    state: Mutex<State>,
    redactor: Redactor,
}

#[derive(Default)]
struct State {
    secret_query: Option<String>,
    hops: Vec<(String, Url, Arc<HopProbe>)>,
}

impl Recorder {
    pub fn new(redactor: Redactor) -> Self {
        Self {
            state: Mutex::default(),
            redactor,
        }
    }

    /// Adı sır gibi görünmese de maskelenecek URL parametresi.
    pub fn set_secret_query(&self, name: Option<String>) {
        self.state().secret_query = name;
    }

    pub fn begin(&self, hop: &Hop) -> Arc<HopProbe> {
        let probe = Arc::new(HopProbe::default());
        self.state()
            .hops
            .push((hop.method.to_string(), hop.url.clone(), probe.clone()));
        probe
    }

    /// Son adımın gövdesi bitti.
    pub fn downloaded(&self) {
        if let Some((_, _, probe)) = self.state().hops.last() {
            probe.downloaded();
        }
    }

    /// Adımları maskeleyerek konsol biçimine çevirir.
    pub fn into_hops(self) -> Vec<ConsoleHop> {
        let redactor = self.redactor;
        let state = self
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let secret_query = state.secret_query.as_deref();
        state
            .hops
            .into_iter()
            .map(|(method, url, probe)| {
                let response = probe.response();
                let timings = probe.timings();
                ConsoleHop {
                    method,
                    url: redactor.redact(&mask_url(&url, secret_query)),
                    request_headers: masked(&probe.sent_headers(), &redactor),
                    status: response.as_ref().map(|(status, _, _)| status.as_u16()),
                    http_version: response
                        .as_ref()
                        .map(|(_, version, _)| format!("{version:?}")),
                    response_headers: response
                        .map(|(_, _, headers)| masked(&headers, &redactor))
                        .unwrap_or_default(),
                    timings: HopTimings {
                        // TLS'siz adreste kalan süre yalnızca ölçüm payıdır.
                        tls_ms: timings.tls_ms.filter(|_| url.scheme() == "https"),
                        ..timings
                    },
                }
            })
            .collect()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn masked(headers: &HeaderMap, redactor: &Redactor) -> Vec<ResponseHeader> {
    headers
        .iter()
        .map(|(name, value)| {
            let text = String::from_utf8_lossy(value.as_bytes());
            ResponseHeader {
                name: redactor.redact(name.as_str()),
                value: redactor.redact(&if name == "location" {
                    mask_location(&text)
                } else if value.is_sensitive() && !is_sensitive_name(name.as_str()) {
                    MASK.to_owned()
                } else {
                    mask_header(name.as_str(), &text)
                }),
            }
        })
        .collect()
}

/// `Location` göreli olabilir; geçici bir tabana göre çözülüp maskelenir.
fn mask_location(text: &str) -> String {
    const BASE: &str = "http://goreli.invalid";
    match Url::parse(BASE).and_then(|base| base.join(text)) {
        Ok(url) => mask_url(&url, None).replacen(BASE, "", 1),
        Err(_) => MASK.to_owned(),
    }
}
