use client_auth::AuthError;
use client_core::language::text;
use client_core::tr;
use client_core::{AppError, ErrorCode};

/// Mesajlar kullanıcıya gösterilir. URL ve header değerleri sır taşıyabileceği için eklenmez.
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("{0}")]
    InvalidRequest(String),
    #[error("{}", text("İstek iptal edildi", "The request was cancelled"))]
    Cancelled,
    #[error("{}", tr!("Zaman aşımı: istek {} ms içinde tamamlanmadı", "Timeout: the request did not finish within {} ms", .0))]
    Timeout(u32),
    #[error("{}", tr!("Bağlantı hatası: {}", "Connection error: {}", .0))]
    Network(String),
    #[error("{}", tr!("TLS hatası: {}", "TLS error: {}", .0))]
    Tls(String),
    #[error("{0}")]
    Redirect(String),
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error("{}", tr!("Yanıt geçici dosyaya yazılamadı veya okunamadı: {}", "The response could not be written to or read from the temporary file: {}", .0))]
    Body(#[from] std::io::Error),
    #[error("{}", tr!("Belge alınamadı: {}", "The document could not be fetched: {}", .0))]
    Document(String),
    #[error(
        "{}",
        text("Bu yanıt artık açık değil", "This response is no longer open")
    )]
    ResponseGone,
    #[error("{}", tr!("Beklenmeyen hata: {}", "Unexpected error: {}", .0))]
    Internal(String),
}

impl From<HttpError> for AppError {
    fn from(error: HttpError) -> Self {
        let code = match &error {
            HttpError::InvalidRequest(_) => ErrorCode::InvalidRequest,
            HttpError::Cancelled => ErrorCode::Cancelled,
            HttpError::Timeout(_) => ErrorCode::Timeout,
            HttpError::Network(_) => ErrorCode::Network,
            HttpError::Tls(_) => ErrorCode::Tls,
            HttpError::Redirect(_) => ErrorCode::Redirect,
            HttpError::Auth(AuthError::NtlmFallback { .. }) => ErrorCode::NtlmRejected,
            HttpError::Auth(_) => ErrorCode::Auth,
            HttpError::Document(_) => ErrorCode::Import,
            HttpError::Body(_) => ErrorCode::Storage,
            HttpError::ResponseGone | HttpError::Internal(_) => ErrorCode::Internal,
        };
        AppError::new(code, error.to_string())
    }
}
