use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Yanıtın gövde dışındaki kısmı. Gövde [`BodyChunk`] ile parça parça okunur.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ResponseSummary {
    pub status: u16,
    pub status_text: String,
    pub http_version: String,
    pub final_url: String,
    pub headers: Vec<ResponseHeader>,
    pub redirects: Vec<RedirectHop>,
    pub duration_ms: u32,
    /// Varsa sıkıştırması açılmış gövdenin boyutu.
    #[ts(type = "number")]
    pub size_bytes: u64,
    pub kind: BodyKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResponseHeader {
    pub name: String,
    pub value: String,
}

/// Yönlendirme döndüren bir adım.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RedirectHop {
    pub status: u16,
    pub method: String,
    pub url: String,
    pub location: String,
    /// Hedef farklı origin olduğu için kimlik bilgisi bu adımda bırakıldı.
    pub credentials_dropped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BodyKind {
    Empty,
    /// Biçimlendirilebilecek kadar küçük JSON.
    Json,
    Text,
    Binary,
    /// Geçmişten açılan yanıtın gövdesi kaydedilmemiş.
    NotStored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BodyChunk {
    pub text: String,
    /// Sonraki parçanın bayt konumu; gövde bittiyse `null`.
    #[ts(type = "number | null")]
    pub next_offset: Option<u64>,
}
