//! Konsol kayıtları. Üretildikleri anda maskelenirler; sır içermezler.

use serde::Serialize;
use ts_rs::TS;

use crate::response::ResponseHeader;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ConsoleEntry {
    pub id: String,
    /// Unix zamanı, milisaniye.
    #[ts(type = "number")]
    pub started_at: i64,
    pub hops: Vec<ConsoleHop>,
    pub error: Option<String>,
}

/// Sunucuya giden tek istek: yönlendirme adımı veya Kerberos turu.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct ConsoleHop {
    pub method: String,
    pub url: String,
    pub request_headers: Vec<ResponseHeader>,
    /// Yanıt alınamadıysa boş.
    pub status: Option<u16>,
    pub http_version: Option<String>,
    pub response_headers: Vec<ResponseHeader>,
    pub timings: HopTimings,
}

/// Süreler milisaniyedir; yaşanmayan veya ölçülemeyen aşama boştur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct HopTimings {
    /// Havuzdaki açık bağlantı kullanıldı.
    pub reused: bool,
    pub dns_ms: Option<f64>,
    pub connect_ms: Option<f64>,
    pub tls_ms: Option<f64>,
    /// İsteğin gönderilmesinden yanıt başlıklarının gelmesine kadar.
    pub wait_ms: Option<f64>,
    pub download_ms: Option<f64>,
}
