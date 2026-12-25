//! Kullanıcının tarif ettiği istek.
//!
//! Bu tipler sır taşıyabildiği için bilerek `Debug` uygulamaz.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RequestSpec {
    pub method: String,
    pub url: String,
    /// URL'deki sorguya eklenen parametreler.
    pub params: Vec<Field>,
    pub headers: Vec<Field>,
    pub body: Body,
    pub auth: Auth,
    pub options: RequestOptions,
}

impl RequestSpec {
    /// Varsayılan ayarlarla, gövdesiz ve kimliksiz istek.
    pub fn new(method: &str, url: String) -> Self {
        Self {
            method: method.to_owned(),
            url,
            params: Vec::new(),
            headers: Vec::new(),
            body: Body::None,
            auth: Auth::None,
            options: RequestOptions::default(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Field {
    pub enabled: bool,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum Body {
    None,
    Json { text: String },
    Text { text: String },
    Form { fields: Vec<Field> },
    Multipart { parts: Vec<MultipartPart> },
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MultipartPart {
    pub enabled: bool,
    pub key: String,
    pub value: PartValue,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum PartValue {
    Text { text: String },
    File { path: String },
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum Auth {
    None,
    Basic {
        username: String,
        password: String,
    },
    Bearer {
        token: String,
    },
    ApiKey {
        name: String,
        value: String,
        placement: ApiKeyPlacement,
    },
    Kerberos {
        /// Boşsa `HTTP/<host>`.
        spn: Option<String>,
        delegate: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ApiKeyPlacement {
    Header,
    Query,
}

#[derive(Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RequestOptions {
    /// Yönlendirmeler ve gövde dahil toplam süre; 0 ise sınırsız.
    pub timeout_ms: u32,
    pub follow_redirects: bool,
    pub max_redirects: u32,
    pub proxy: Proxy,
    /// Windows deposuna ek olarak güvenilecek PEM veya DER sertifikası.
    pub extra_ca_path: Option<String>,
    /// Kapalıysa sunucunun sertifikası ve adı hiç denetlenmez.
    #[serde(default = "enabled")]
    pub verify_tls: bool,
}

impl Default for RequestOptions {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            follow_redirects: true,
            max_redirects: 10,
            proxy: Proxy::System,
            extra_ca_path: None,
            verify_tls: true,
        }
    }
}

/// Alanı taşımayan kayıtlarda doğrulama açık kalır.
fn enabled() -> bool {
    true
}

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum Proxy {
    System,
    None,
    Custom { url: String },
}
