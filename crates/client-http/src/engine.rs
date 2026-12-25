use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use bytes::Bytes;
use client_core::request::Proxy;
use http::{HeaderMap, Method, StatusCode, Version};
use url::Url;

use crate::{HopProbe, HttpError};

/// Bağlantının nasıl kurulacağı.
#[derive(Clone, PartialEq, Eq)]
pub struct NetworkOptions {
    pub proxy: Proxy,
    pub extra_ca: Option<PathBuf>,
    pub verify_tls: bool,
    pub http1_only: bool,
}

/// Yönlendirme zincirinin tek adımı.
#[derive(Clone)]
pub struct Hop {
    pub method: Method,
    pub url: Url,
    pub headers: HeaderMap,
    pub body: HopBody,
}

/// 307 ve 308'de yeniden gönderilebilmesi için kopyalanabilir gövde.
#[derive(Clone)]
pub enum HopBody {
    Empty,
    Bytes(Bytes),
    Multipart(Vec<HopPart>),
}

#[derive(Clone)]
pub enum HopPart {
    Text { name: String, value: String },
    File { name: String, path: PathBuf },
}

/// Tek adım gönderir. Yönlendirme izlemez, kimlik bilgisi eklemez, tekrar denemez.
pub trait HttpEngine: Send + Sync {
    type Response: HopResponse;

    /// Giden header'ları ve bağlantı aşamalarını `probe`'a işler.
    fn execute(
        &self,
        hop: Hop,
        probe: Arc<HopProbe>,
    ) -> impl Future<Output = Result<Self::Response, HttpError>> + Send;
}

pub trait HopResponse: Send {
    fn status(&self) -> StatusCode;
    fn version(&self) -> Version;
    fn headers(&self) -> &HeaderMap;
    /// Gövdenin sonraki parçası; bittiğinde `None`.
    fn chunk(&mut self) -> impl Future<Output = Result<Option<Bytes>, HttpError>> + Send;
}
