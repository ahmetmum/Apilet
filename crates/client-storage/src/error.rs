use client_core::language::text;
use client_core::tr;
use client_core::{AppError, ErrorCode};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("{}", tr!("Veritabanı hatası: {}", "Database error: {}", .0))]
    Sqlite(#[from] rusqlite::Error),
    #[error("{}", tr!("Dosya hatası: {}", "File error: {}", .0))]
    Io(#[from] std::io::Error),
    #[error("{}", tr!("Veritabanı daha yeni bir Apilet sürümüyle oluşturulmuş (şema {found}, desteklenen {supported})", "The database was created with a newer version of Apilet (schema {found}, supported {supported})"))]
    NewerSchema { found: u32, supported: u32 },
    #[error(
        "{}",
        text("Veritabanı yazıcısı durdu", "The database writer has stopped")
    )]
    WriterStopped,
    #[error(
        "{}",
        text(
            "Kayıt bulunamadı; başka bir pencerede silinmiş olabilir",
            "The record was not found; it may have been deleted in another window"
        )
    )]
    NotFound,
    #[error("{0}")]
    InvalidMove(&'static str),
    #[error("{}", tr!("\"{}\" aynı kapsamda birden çok kez tanımlı", "\"{}\" is defined more than once in the same scope", .0))]
    DuplicateVariable(String),
    #[error("{}", tr!("Değişken adı yalnızca harf, rakam, nokta, tire ve alt çizgi içerebilir: \"{}\"", "A variable name can contain only letters, digits, dots, hyphens and underscores: \"{}\"", .0))]
    InvalidVariableName(String),
    #[error("{}", tr!("\"{}\" gizli olmaktan çıkarılacaksa değeri yeniden yazılmalı", "To make \"{}\" no longer secret, enter its value again", .0))]
    SecretValueNeeded(String),
    #[error("{}", tr!("\"{}\" adlı bir ortam zaten var", "An environment named \"{}\" already exists", .0))]
    DuplicateEnvironment(String),
    #[error("{}", text("Renk geçersiz", "Invalid color"))]
    InvalidColor,
    #[error("{}", text("Ad boş olamaz", "The name cannot be empty"))]
    EmptyName,
    #[error("{}", tr!("Kayıtlı istek okunamadı: {}", "The saved request could not be read: {}", .0))]
    InvalidSpec(String),
    #[error("{}", tr!("Yedek dosyası geçersiz: {}", "Invalid backup file: {}", .0))]
    InvalidBackup(String),
    #[error("{}", tr!("Sistem anahtar kasasına erişilemedi: {}", "The system key vault could not be accessed: {}", .0))]
    KeyStore(String),
    /// Kasa bu oturumda hiç kullanılamıyor; ör. grup ilkesiyle kapatılmış.
    #[error(
        "{}",
        text(
            "Sistem anahtar kasasına erişilemedi: erişim reddedildi",
            "The system key vault could not be accessed: access denied"
        )
    )]
    KeyStoreDenied,
    #[error(
        "{}",
        text("Şifreli veri çözülemedi", "The encrypted data could not be decrypted")
    )]
    Decrypt,
    #[error("{}", tr!("Veri klasörüne ulaşılamıyor: {}. Sürücüyü bağlayıp Apilet'i yeniden açın veya Uygulama ayarları'ndan klasör seçin.", "The data folder cannot be reached: {}. Connect the drive and reopen Apilet, or choose a folder in Settings.", .0))]
    FolderMissing(String),
    #[error(
        "{}",
        text(
            "Veriler taşınıyor; bitince yeniden deneyin",
            "The data is being moved; try again when it is done"
        )
    )]
    Moving,
    #[error(
        "{}",
        text(
            "Süren işlemler bitmediği için veriler taşınmadı; yeniden deneyin",
            "The data was not moved because other work is still running; try again"
        )
    )]
    Busy,
    #[error(
        "{}",
        text(
            "Veriler taşınmadı: başka bir Apilet penceresi veritabanını kullanıyor. Onu kapatıp yeniden deneyin.",
            "The data was not moved: another Apilet window is using the database. Close it and try again."
        )
    )]
    OpenElsewhere,
    #[error(
        "{}",
        text(
            "Bu klasör kullanılamaz; var olan başka bir klasör seçin",
            "This folder cannot be used; choose another existing folder"
        )
    )]
    InvalidFolder,
    #[error(
        "{}",
        text(
            "Ağ klasörü kullanılamaz: veritabanı ağ üzerinde bozulabilir. Bu bilgisayardaki bir klasörü seçin.",
            "A network folder cannot be used: the database could be damaged over a network. Choose a folder on this computer."
        )
    )]
    NetworkFolder,
    #[error(
        "{}",
        text(
            "Bu klasörde başka bir Apilet kurulumunun anahtar dosyası (master.key) var. Başka bir klasör seçin.",
            "This folder contains the key file (master.key) of another Apilet installation. Choose another folder."
        )
    )]
    OtherKey,
    #[error(
        "{}",
        text(
            "Kopyalanan veritabanı denetimden geçmedi; veriler taşınmadı",
            "The copied database failed its check; the data was not moved"
        )
    )]
    BadCopy,
}

impl From<StorageError> for AppError {
    fn from(error: StorageError) -> Self {
        AppError::new(ErrorCode::Storage, error.to_string())
    }
}
