//! Ortam ve değişkenlerin arayüzle paylaşılan biçimleri.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::variables::Layer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Environment {
    pub id: String,
    pub name: String,
    /// `#rrggbb`.
    pub color: String,
}

/// Düzenlenen değişken. Gizli değer arayüze hiç gönderilmez.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct VariableRecord {
    pub id: String,
    /// `false` ise açık workspace'e aittir.
    pub global: bool,
    /// Boşsa bütün ortamlarda geçerlidir.
    pub environment_id: Option<String>,
    pub key: String,
    /// Gizli değişkende boş: okurken "gizli", yazarken "kayıtlı değeri koru".
    pub value: Option<String>,
    pub secret: bool,
    pub enabled: bool,
}

/// Seçili ortamda geçerli olan değişken.
#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct VariablePreview {
    pub key: String,
    pub layer: Layer,
    /// Çözülmüş değer; içindeki sırlar maskelidir. `error` varsa boştur.
    pub value: String,
    pub error: Option<String>,
}
