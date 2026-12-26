//! Başka biçimlerden içe aktarma. Aktarılamayan her şey `notes` içinde bildirilir.

pub mod apilet;
pub mod curl;
mod openapi;
mod postman;

use crate::language::text;
use crate::tr;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use url::Url;

use crate::docs::RequestDocs;
use crate::request::RequestSpec;
use crate::template::{rename_references, rename_spec_references};
use crate::{AppError, ErrorCode};

/// Kaydedilmeye hazır koleksiyon.
pub struct Imported {
    pub root: ImportedFolder,
    pub variables: Vec<ImportedVariable>,
    pub notes: Vec<String>,
}

/// Koleksiyon ve klasör aynı biçimdedir. Yedek ve koleksiyon dosyasında da böyle yazılır.
#[derive(Default, Serialize, Deserialize)]
pub struct ImportedFolder {
    pub name: String,
    pub folders: Vec<ImportedFolder>,
    pub requests: Vec<ImportedRequest>,
}

#[derive(Serialize, Deserialize)]
pub struct ImportedRequest {
    pub name: String,
    pub spec: RequestSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<RequestDocs>,
}

#[derive(Serialize, Deserialize)]
pub struct ImportedVariable {
    pub key: String,
    /// Gizli değişkende boşsa, değeri girilene kadar istek gönderilmez.
    pub value: String,
    pub secret: bool,
}

/// İçe aktarmanın arayüzde gösterilen sonucu.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ImportSummary {
    pub name: String,
    pub request_count: u32,
    /// Eklenen değişkenlerin adları.
    pub variables: Vec<String>,
    /// Aktarılamayan veya elle tamamlanması gerekenler.
    pub notes: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("{}", tr!("Geçerli bir JSON değil (satır {line}, sütun {column})", "Not valid JSON (line {line}, column {column})"))]
    Json { line: usize, column: usize },
    #[error(
        "{}",
        text(
            "YAML desteklenmiyor; belgenin JSON halini verin (çoğu serviste swagger.json)",
            "YAML is not supported; provide the JSON version of the document (swagger.json on most services)"
        )
    )]
    Yaml,
    #[error(
        "{}",
        text(
            "Bu bir HTML sayfası; Swagger arayüzünün değil, swagger.json dosyasının adresini verin",
            "This is an HTML page; enter the address of the swagger.json file, not of the Swagger UI"
        )
    )]
    Html,
    #[error(
        "{}",
        text(
            "Biçim tanınmadı; Apilet koleksiyonu, OpenAPI 3.x, Swagger 2.0 veya Postman Collection v2.1 olmalı",
            "Unrecognized format; it must be an Apilet collection, OpenAPI 3.x, Swagger 2.0 or Postman Collection v2.1"
        )
    )]
    Unknown,
    #[error("{}", tr!("Apilet koleksiyon dosyası geçersiz: {}", "Invalid Apilet collection file: {}", .0))]
    Apilet(String),
    #[error(
        "{}",
        text(
            "Bu dosya daha yeni bir Apilet sürümüyle oluşturulmuş",
            "This file was created with a newer version of Apilet"
        )
    )]
    Newer,
    #[error(
        "{}",
        text(
            "Bu bir yedek dosyası; workspace menüsündeki \"Yedekten yükle…\" ile açın",
            "This is a backup file; open it with \"Restore from backup…\" in the workspace menu"
        )
    )]
    Backup,
    #[error("{}", tr!("Geçersiz cURL komutu: {}", "Invalid cURL command: {}", .0))]
    Curl(&'static str),
}

impl From<ImportError> for AppError {
    fn from(error: ImportError) -> Self {
        AppError::new(ErrorCode::Import, error.to_string())
    }
}

/// Biçimi tanır ve çevirir. `source`, belgenin alındığı adrestir.
pub fn parse(text: &str, source: Option<&Url>) -> Result<Imported, ImportError> {
    let text = text.trim_start_matches('\u{feff}').trim();
    let root: Value = serde_json::from_str(text).map_err(|error| {
        let start = text.get(..500).unwrap_or(text).to_ascii_lowercase();
        if start.starts_with('<') {
            ImportError::Html
        } else if ["openapi:", "swagger:"]
            .iter()
            .any(|key| start.lines().any(|line| line.starts_with(key)))
        {
            ImportError::Yaml
        } else {
            ImportError::Json {
                line: error.line(),
                column: error.column(),
            }
        }
    })?;
    let schema = |value: &Value| {
        let schema = value["info"]["schema"].as_str().unwrap_or_default();
        schema.contains("/collection/v2.")
    };
    match root["format"].as_str() {
        Some(apilet::FORMAT) => return apilet::parse(text),
        Some("apilet-backup") => return Err(ImportError::Backup),
        _ => {}
    }
    if root["openapi"]
        .as_str()
        .is_some_and(|v| v.starts_with("3."))
        || root["swagger"].as_str() == Some("2.0")
    {
        Ok(openapi::convert(&root, source))
    } else if schema(&root) {
        Ok(postman::convert(&root))
    } else if schema(&root["collection"]) {
        // Postman API'sinin verdiği sarmalanmış biçim.
        Ok(postman::convert(&root["collection"]))
    } else {
        Err(ImportError::Unknown)
    }
}

impl Imported {
    pub fn request_count(&self) -> u32 {
        fn count(folder: &ImportedFolder) -> u32 {
            folder.requests.len() as u32 + folder.folders.iter().map(count).sum::<u32>()
        }
        count(&self.root)
    }

    /// Değişkenleri, bütün istekler ve değerlerdeki başvurularıyla birlikte yeniden adlandırır.
    pub fn rename_variables(&mut self, names: &HashMap<String, String>) {
        if names.is_empty() {
            return;
        }
        for variable in &mut self.variables {
            if let Some(name) = names.get(&variable.key) {
                variable.key.clone_from(name);
            }
            variable.value = rename_references(&variable.value, names);
        }
        self.root
            .each_request(&mut |request| rename_spec_references(&mut request.spec, names));
    }
}

impl ImportedFolder {
    fn each_request(&mut self, visit: &mut impl FnMut(&mut ImportedRequest)) {
        for request in &mut self.requests {
            visit(request);
        }
        for folder in &mut self.folders {
            folder.each_request(visit);
        }
    }
}

/// Tekrarsız notlar, ilk görülme sırasıyla.
#[derive(Default)]
struct Notes(Vec<String>);

impl Notes {
    fn add(&mut self, note: impl Into<String>) {
        let note = note.into();
        if !self.0.contains(&note) {
            self.0.push(note);
        }
    }
}

/// Değişken adında izin verilmeyen karakterleri `_` yapar.
fn variable_name(text: &str) -> String {
    let name: String = text
        .trim()
        .chars()
        .map(|letter| {
            if letter.is_alphanumeric() || "_-.".contains(letter) {
                letter
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        crate::language::text("degisken", "variable").into()
    } else {
        name
    }
}

/// Metinse kendisi, `null` ise boş, değilse JSON yazımı.
fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn name_or(text: Option<&str>, fallback: &str) -> String {
    let text = text.unwrap_or_default().split_whitespace();
    let text = text.collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        fallback.to_owned()
    } else {
        text
    }
}

fn has_header(spec: &RequestSpec, name: &str) -> bool {
    spec.headers
        .iter()
        .any(|field| field.enabled && field.key.trim().eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_documents_get_a_helpful_error() {
        for (text, expected) in [
            ("<!DOCTYPE html><html>", ImportError::Html),
            ("openapi: 3.0.1\ninfo:", ImportError::Yaml),
            ("{\n x", ImportError::Json { line: 2, column: 2 }),
            ("{}", ImportError::Unknown),
            (r#"{"swagger":"1.2"}"#, ImportError::Unknown),
            ("[]", ImportError::Unknown),
        ] {
            assert_eq!(parse(text, None).err(), Some(expected), "{text}");
        }
    }
}
