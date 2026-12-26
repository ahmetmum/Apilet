//! İçe aktarılan belgedeki açıklama ve örnekler. Yalnızca gösterilir, isteği değiştirmez.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(default)]
pub struct RequestDocs {
    pub description: String,
    pub parameters: Vec<ParameterDocs>,
    pub body_description: String,
    pub body: Vec<FieldDocs>,
    pub responses: Vec<ResponseDocs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum ParameterPlace {
    Path,
    Query,
    Header,
    Cookie,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ParameterDocs {
    pub place: ParameterPlace,
    pub field: FieldDocs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldDocs {
    /// Gövdede tam yol: `siparis.satirlar[].adet`.
    pub name: String,
    /// JSON Schema türü; dizide `integer[]`, bilinmiyorsa boş.
    pub kind: String,
    /// `date-time` gibi ek biçim; yoksa boş.
    pub format: String,
    /// İzin verilen değerler; boşsa sınır yoktur.
    pub allowed: Vec<String>,
    pub required: bool,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResponseDocs {
    /// `200`, `4XX` veya `default`.
    pub status: String,
    pub description: String,
    pub media_type: String,
    pub example: String,
    /// Örnek belgede yazılı değil, şemadan üretildi.
    pub generated: bool,
    pub fields: Vec<FieldDocs>,
}

impl RequestDocs {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
