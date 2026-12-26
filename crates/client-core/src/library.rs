//! Kalıcı kayıtların arayüze giden ve arayüzden gelen biçimleri.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::docs::RequestDocs;
use crate::request::RequestSpec;
use crate::response::ResponseSummary;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Workspace {
    pub id: String,
    pub name: String,
}

/// Sıralı düz listeler; hiyerarşi `parent_id` ve `folder_id` ile kurulur.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Tree {
    pub collections: Vec<Collection>,
    pub folders: Vec<Folder>,
    pub requests: Vec<RequestItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Collection {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Folder {
    pub id: String,
    pub collection_id: String,
    pub parent_id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RequestItem {
    pub id: String,
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub name: String,
    pub method: String,
    /// Aramada kullanılır; sırları içermez.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct NodeRef {
    pub kind: NodeKind,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NodeKind {
    Collection,
    Folder,
    Request,
}

/// Klasör veya isteğin konacağı yer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct Placement {
    pub collection_id: String,
    pub folder_id: Option<String>,
}

#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct SavedRequest {
    pub id: String,
    pub name: String,
    pub spec: RequestSpec,
    pub docs: Option<RequestDocs>,
    /// Sırlar çözülemedi (ana anahtar değişmiş); alanlar boş geldi.
    pub secrets_lost: bool,
}

/// Arayüzden kaydedilmek üzere gelen sekme.
#[derive(Clone, Deserialize, TS)]
#[ts(export)]
pub struct TabState {
    pub id: String,
    pub request_id: Option<String>,
    /// Kaydedilmemiş değişiklik yoksa boş.
    pub draft: Option<RequestSpec>,
    pub active: bool,
}

/// Açılışta geri yüklenen sekme.
#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct RestoredTab {
    pub id: String,
    /// Bağlı kayıtlı istek.
    pub saved: Option<SavedRequest>,
    pub draft: Option<RequestSpec>,
    pub active: bool,
    pub secrets_lost: bool,
}

#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceContent {
    pub workspace: Workspace,
    /// Bu workspace'te en son seçilen ortam.
    pub environment_id: Option<String>,
    pub tree: Tree,
    pub tabs: Vec<RestoredTab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryItem {
    pub id: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub error: Option<String>,
    /// Unix zamanı, milisaniye.
    #[ts(type = "number")]
    pub created_at: i64,
}

/// Geçmişten açılan kayıt. Sırlar geçmişe yazılmadığı için `spec` içinde boştur.
#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct HistoryDetail {
    pub spec: RequestSpec,
    pub response: Option<ResponseSummary>,
    pub error: Option<String>,
}

/// Tamamlanan isteğin arayüze dönen sonucu.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SendResult {
    pub response: ResponseSummary,
    /// Yanıt geldi ama geçmişe hiç veya gövdesiyle yazılamadı.
    pub history_error: Option<String>,
}
