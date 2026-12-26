use serde::Serialize;
use ts_rs::TS;

/// Veritabanının durduğu veya taşınabileceği klasör.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DataFolder {
    pub path: String,
    /// İçinde Apilet veritabanı var. Bu klasöre geçilirse üzerine yazılmaz, o veriler açılır.
    pub has_data: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DataFolders {
    pub current: DataFolder,
    pub default: DataFolder,
}
