use serde::Serialize;
use ts_rs::TS;

/// Arayüzün hataları ayırt etmek için kullandığı sabit kodlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    Storage,
    InvalidRequest,
    /// İçe aktarılan belge veya komut okunamadı.
    Import,
    /// Tanımsız değişken veya döngü; istek gönderilmedi.
    Variables,
    Cancelled,
    Timeout,
    Network,
    Tls,
    Redirect,
    Auth,
    NtlmRejected,
    /// Model sunucusu yanıt vermedi veya yanıtı kullanılamadı.
    Ai,
    Internal,
}

/// IPC sınırından geçen tek hata biçimi. `message` kullanıcıya gösterilir; sır içermemelidir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, thiserror::Error)]
#[error("{message}")]
#[ts(export)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
