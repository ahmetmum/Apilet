use client_core::{AppError, ErrorCode};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Veritabanı hatası: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Dosya hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error(
        "Veritabanı daha yeni bir Apilet sürümüyle oluşturulmuş (şema {found}, desteklenen {supported})"
    )]
    NewerSchema { found: u32, supported: u32 },
    #[error("Veritabanı yazıcısı durdu")]
    WriterStopped,
    #[error("Kayıt bulunamadı; başka bir pencerede silinmiş olabilir")]
    NotFound,
    #[error("{0}")]
    InvalidMove(&'static str),
    #[error("\"{0}\" aynı kapsamda birden çok kez tanımlı")]
    DuplicateVariable(String),
    #[error("Değişken adı yalnızca harf, rakam, nokta, tire ve alt çizgi içerebilir: \"{0}\"")]
    InvalidVariableName(String),
    #[error("\"{0}\" gizli olmaktan çıkarılacaksa değeri yeniden yazılmalı")]
    SecretValueNeeded(String),
    #[error("\"{0}\" adlı bir ortam zaten var")]
    DuplicateEnvironment(String),
    #[error("Renk geçersiz")]
    InvalidColor,
    #[error("Ad boş olamaz")]
    EmptyName,
    #[error("Kayıtlı istek okunamadı: {0}")]
    InvalidSpec(String),
    #[error("Yedek dosyası geçersiz: {0}")]
    InvalidBackup(String),
    #[error("Sistem anahtar kasasına erişilemedi: {0}")]
    KeyStore(String),
    #[error("Şifreli veri çözülemedi")]
    Decrypt,
}

impl From<StorageError> for AppError {
    fn from(error: StorageError) -> Self {
        AppError::new(ErrorCode::Storage, error.to_string())
    }
}
