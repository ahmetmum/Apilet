use client_core::language::text;
use client_core::tr;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use bytes::Bytes;
use client_core::request::Proxy;
use http::header::{ACCEPT, ACCEPT_ENCODING, CONTENT_LENGTH, HOST, USER_AGENT};
use http::{HeaderMap, HeaderValue, StatusCode, Version};
use reqwest::multipart::{Form, Part};
use reqwest::{Certificate, Client, redirect};

use crate::probe::{ConnectTimingLayer, TimedResolver, in_probe};
use crate::{Hop, HopBody, HopPart, HopProbe, HopResponse, HttpEngine, HttpError, NetworkOptions};

#[derive(Clone)]
pub struct ReqwestEngine {
    client: Client,
}

impl ReqwestEngine {
    pub fn new(options: &NetworkOptions) -> Result<Self, HttpError> {
        let mut builder = Client::builder()
            .redirect(redirect::Policy::none())
            .referer(false)
            .dns_resolver(Arc::new(TimedResolver))
            .connector_layer(ConnectTimingLayer);
        builder = match &options.proxy {
            Proxy::System => builder,
            Proxy::None => builder.no_proxy(),
            Proxy::Custom { url } => {
                let proxy = reqwest::Proxy::all(url.trim()).map_err(|_| {
                    HttpError::InvalidRequest(
                        text("Vekil sunucu adresi geçersiz", "Invalid proxy address").into(),
                    )
                })?;
                builder.no_proxy().proxy(proxy)
            }
        };
        if let Some(path) = &options.extra_ca {
            builder = builder.tls_certs_merge(load_certificates(path)?);
        }
        if !options.verify_tls {
            builder = builder.tls_danger_accept_invalid_certs(true);
        }
        if options.http1_only {
            builder = builder.http1_only();
        }
        let client = builder.build().map_err(convert_error)?;
        Ok(Self { client })
    }
}

fn load_certificates(path: &Path) -> Result<Vec<Certificate>, HttpError> {
    let invalid = |reason: String| {
        HttpError::InvalidRequest(tr!(
            "CA dosyası okunamadı ({}): {reason}",
            "The CA file could not be read ({}): {reason}",
            path.display()
        ))
    };
    let data = std::fs::read(path).map_err(|error| invalid(error.to_string()))?;
    let certificates = if data.windows(10).any(|window| window == b"-----BEGIN") {
        Certificate::from_pem_bundle(&data)
    } else {
        Certificate::from_der(&data).map(|certificate| vec![certificate])
    }
    .map_err(|_| {
        invalid(
            text(
                "geçerli bir PEM veya DER sertifikası değil",
                "not a valid PEM or DER certificate",
            )
            .into(),
        )
    })?;
    if certificates.is_empty() {
        return Err(invalid(
            text("dosyada sertifika yok", "the file contains no certificate").into(),
        ));
    }
    Ok(certificates)
}

impl HttpEngine for ReqwestEngine {
    type Response = reqwest::Response;

    async fn execute(
        &self,
        hop: Hop,
        probe: Arc<HopProbe>,
    ) -> Result<reqwest::Response, HttpError> {
        let mut headers = hop.headers;
        add_default_headers(&mut headers);
        let request = self.client.request(hop.method, hop.url).headers(headers);
        let request = match hop.body {
            HopBody::Empty => request,
            HopBody::Bytes(bytes) => request.body(bytes),
            HopBody::Multipart(parts) => request.multipart(build_form(parts).await?),
        };
        let request = request.build().map_err(convert_error)?;
        probe.sent(wire_headers(&request));
        in_probe(probe, self.client.execute(request))
            .await
            .map_err(convert_error)
    }
}

/// Reqwest'in kendiliğinden ekleyeceği header'lar; konsolda görünsün diye burada eklenir.
fn add_default_headers(headers: &mut HeaderMap) {
    const DEFAULTS: [(http::HeaderName, &str); 3] = [
        (USER_AGENT, concat!("Apilet/", env!("CARGO_PKG_VERSION"))),
        (ACCEPT, "*/*"),
        (ACCEPT_ENCODING, "gzip, br, deflate"),
    ];
    for (name, value) in DEFAULTS {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
}

/// İsteğin header'larına, bağlantı katmanının eklediği `Host` ve `Content-Length`'i katar.
fn wire_headers(request: &reqwest::Request) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let url = request.url();
    if !request.headers().contains_key(HOST)
        && let Some(host) = url.host_str()
    {
        let host = match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_owned(),
        };
        if let Ok(value) = HeaderValue::try_from(host) {
            headers.insert(HOST, value);
        }
    }
    headers.extend(request.headers().clone());
    if let Some(body) = request.body().and_then(reqwest::Body::as_bytes) {
        headers
            .entry(CONTENT_LENGTH)
            .or_insert(HeaderValue::from(body.len()));
    }
    headers
}

async fn build_form(parts: Vec<HopPart>) -> Result<Form, HttpError> {
    let mut form = Form::new();
    for part in parts {
        form = match part {
            HopPart::Text { name, value } => form.text(name, value),
            HopPart::File { name, path } => {
                let file = Part::file(&path).await.map_err(|error| {
                    HttpError::InvalidRequest(tr!(
                        "Dosya okunamadı ({}): {error}",
                        "The file could not be read ({}): {error}",
                        path.display()
                    ))
                })?;
                form.part(name, file)
            }
        };
    }
    Ok(form)
}

impl HopResponse for reqwest::Response {
    fn status(&self) -> StatusCode {
        self.status()
    }

    fn version(&self) -> Version {
        self.version()
    }

    fn headers(&self) -> &HeaderMap {
        self.headers()
    }

    async fn chunk(&mut self) -> Result<Option<Bytes>, HttpError> {
        self.chunk().await.map_err(convert_error)
    }
}

/// Reqwest hatasını, URL'yi dışarıda bırakıp asıl nedeniyle birlikte çevirir.
fn convert_error(error: reqwest::Error) -> HttpError {
    let error = error.without_url();
    let mut is_tls = false;
    let mut reason = error.to_string();
    let mut source = error.source();
    while let Some(current) = source {
        is_tls |= current.is::<native_tls::Error>();
        reason = current.to_string();
        source = current.source();
    }
    if is_tls {
        HttpError::Tls(reason)
    } else {
        HttpError::Network(reason)
    }
}
