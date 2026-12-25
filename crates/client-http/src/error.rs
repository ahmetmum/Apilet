use client_auth::AuthError;
use client_core::{AppError, ErrorCode};

/// Mesajlar kullanıcıya gösterilir. URL ve header değerleri sır taşıyabileceği için eklenmez.
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("{0}")]
    InvalidRequest(String),
    #[error("İstek iptal edildi")]
    Cancelled,
    #[error("Zaman aşımı: istek {0} ms içinde tamamlanmadı")]
    Timeout(u32),
    #[error("Bağlantı hatası: {0}")]
    Network(String),
    #[error("TLS hatası: {0}")]
    Tls(String),
    #[error("{0}")]
    Redirect(String),
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error("Yanıt geçici dosyaya yazılamadı veya okunamadı: {0}")]
    Body(#[from] std::io::Error),
    #[error("Belge alınamadı: {0}")]
    Document(String),
    #[error("Bu yanıt artık açık değil")]
    ResponseGone,
    #[error("Beklenmeyen hata: {0}")]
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
