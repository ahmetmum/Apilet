//! Paylaşmak için tek koleksiyonluk Apilet dosyası.
//!
//! Dosya başkasına verileceği için sırlar ve bilgisayardaki dosya yolları yazılmaz.

use crate::tr;
use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use super::{ImportError, Imported, ImportedFolder, ImportedVariable, Notes, variable_name};
use crate::request::{Auth, Body, PartValue, RequestSpec};
use crate::secrets::{is_only_reference, is_sensitive_name, strip_url, take_secrets};
use crate::template::{references, spec_references};
use crate::variables::VariableSet;

pub(super) const FORMAT: &str = "apilet-collection";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    format: String,
    version: u32,
    collection: ImportedFolder,
    variables: Vec<ImportedVariable>,
    /// Alıcının elle tamamlaması gerekenler.
    notes: Vec<String>,
}

/// Koleksiyonu, kullandığı değişkenlerin seçili ortamdaki değerleriyle dosyaya çevirir.
///
/// `with_secrets`, kayıtlı sırrı olan isteklerin adlarıdır.
pub fn format(
    mut root: ImportedFolder,
    with_secrets: &[String],
    variables: &VariableSet,
) -> Result<String, serde_json::Error> {
    let mut notes = Notes::default();
    for name in with_secrets {
        notes.add(tr!(
            "{name}: parola veya token dosyada yok, yeniden girin",
            "{name}: the password or token is not in the file; enter it again"
        ));
    }
    let mut pending = Vec::new();
    root.each_request(&mut |request| {
        take_secrets(&mut request.spec);
        clear_paths(&request.name, &mut request.spec, &mut notes);
        pending.extend(spec_references(&mut request.spec));
    });

    let mut seen = BTreeSet::new();
    let mut exported = Vec::new();
    while let Some(key) = pending.pop() {
        let Some(variable) = variables.get(&key) else {
            continue;
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let value = variable.value.clone().unwrap_or_default();
        // Gizli işaretlenmemiş olsa da adı sır gibi duran değer paylaşılmaz.
        let secret = variable.secret || (is_sensitive_name(&key) && !is_only_reference(&value));
        let value = if secret {
            String::new()
        } else if value.contains("://") {
            strip_url(&value, "")
        } else {
            value
        };
        pending.extend(references(&value));
        exported.push(ImportedVariable { key, value, secret });
    }
    exported.sort_by(|a, b| a.key.cmp(&b.key));

    serde_json::to_string_pretty(&Document {
        format: FORMAT.into(),
        version: VERSION,
        collection: root,
        variables: exported,
        notes: notes.0,
    })
}

pub(super) fn parse(text: &str) -> Result<Imported, ImportError> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let invalid = |error: serde_json::Error| ImportError::Apilet(error.to_string());
    let header: Header = serde_json::from_str(text).map_err(invalid)?;
    if header.version > VERSION {
        return Err(ImportError::Newer);
    }
    let mut document: Document = serde_json::from_str(text).map_err(invalid)?;

    let mut notes = Notes(document.notes);
    document.collection.each_request(&mut |request| {
        // Başkasından gelen dosya, bu bilgisayardaki bir dosyayı seçtiremez.
        clear_paths(&request.name, &mut request.spec, &mut notes);
        if !request.spec.options.verify_tls {
            notes.add(tr!(
                "{}: SSL doğrulaması kapalı",
                "{}: SSL verification is off",
                request.name
            ));
        }
        if matches!(request.spec.auth, Auth::Kerberos { delegate: true, .. }) {
            notes.add(tr!(
                "{}: Kerberos yetki devri açık",
                "{}: Kerberos delegation is on",
                request.name
            ));
        }
    });
    let mut renames = HashMap::new();
    for variable in &document.variables {
        let name = variable_name(&variable.key);
        if name != variable.key {
            renames.insert(variable.key.clone(), name);
        }
        if variable.secret && variable.value.is_empty() {
            notes.add(tr!(
                "{}: gizli değişkenin değerini girin",
                "{}: enter the value of the secret variable",
                variable.key
            ));
        }
    }
    let mut imported = Imported {
        root: document.collection,
        variables: document.variables,
        notes: notes.0,
    };
    imported.rename_variables(&renames);
    Ok(imported)
}

fn clear_paths(name: &str, spec: &mut RequestSpec, notes: &mut Notes) {
    if spec.options.extra_ca_path.take().is_some() {
        notes.add(tr!(
            "{name}: CA sertifikası dosyasını yeniden seçin",
            "{name}: select the CA certificate file again"
        ));
    }
    if let Body::Multipart { parts } = &mut spec.body {
        for part in parts {
            if let PartValue::File { path } = &mut part.value
                && !path.is_empty()
            {
                path.clear();
                notes.add(tr!(
                    "{name}: \"{}\" dosyasını yeniden seçin",
                    "{name}: select the file for \"{}\" again",
                    part.key
                ));
            }
        }
    }
}

/// Koleksiyon adından Windows'ta da geçerli dosya adı.
pub fn file_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|letter| {
            if letter.is_control() || "<>:\"/\\|?*".contains(letter) {
                '_'
            } else {
                letter
            }
        })
        .take(100)
        .collect();
    format!("{}.apilet.json", name.trim().trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{ImportedRequest, parse};
    use crate::request::{Field, MultipartPart};
    use crate::variables::{Layer, Variable};

    const SECRET: &str = "COK-GIZLI-77aa";

    fn variable(key: &str, value: &str, secret: bool) -> Variable {
        Variable {
            layer: Layer::Workspace,
            key: key.into(),
            value: Some(value.into()),
            secret,
            enabled: true,
        }
    }

    #[test]
    fn file_has_what_is_needed_but_no_secrets_or_paths() {
        let mut spec = RequestSpec::new("POST", format!("{{{{baseUrl}}}}/a?token={SECRET}"));
        spec.auth = Auth::Bearer {
            token: "{{token}}".into(),
        };
        spec.headers = vec![Field {
            enabled: true,
            key: "X-Api-Key".into(),
            value: SECRET.into(),
        }];
        spec.options.extra_ca_path = Some("C:\\Users\\kisi\\ca.pem".into());
        spec.body = Body::Multipart {
            parts: vec![MultipartPart {
                enabled: true,
                key: "ek".into(),
                value: PartValue::File {
                    path: "C:\\Users\\kisi\\ek.pdf".into(),
                },
            }],
        };
        let root = ImportedFolder {
            name: "K".into(),
            folders: vec![ImportedFolder {
                name: "Alt".into(),
                requests: vec![ImportedRequest {
                    name: "Ekle".into(),
                    spec,
                    docs: None,
                }],
                ..Default::default()
            }],
            requests: vec![],
        };
        let set = VariableSet::new([
            variable("baseUrl", "https://{{host}}/api", false),
            variable("host", "ic.example", false),
            variable("token", SECRET, true),
            variable("kullanilmayan", "ozel", false),
        ]);
        let text = format(root, &["Ekle".into()], &set).unwrap();
        for hidden in [SECRET, "kisi", "ozel"] {
            assert!(!text.contains(hidden), "{hidden} dosyaya yazılmış");
        }

        let imported = parse(&text, None).unwrap();
        let keys: Vec<_> = imported
            .variables
            .iter()
            .map(|v| (v.key.as_str(), v.value.as_str(), v.secret))
            .collect();
        assert_eq!(
            keys,
            [
                ("baseUrl", "https://{{host}}/api", false),
                ("host", "ic.example", false),
                ("token", "", true)
            ]
        );
        assert_eq!(imported.request_count(), 1);
        assert_eq!(imported.root.folders[0].name, "Alt");
        assert_eq!(imported.notes.len(), 4, "{:?}", imported.notes);
    }

    #[test]
    fn unmarked_credentials_in_variables_are_not_shared() {
        let root = ImportedFolder {
            requests: vec![ImportedRequest {
                name: "a".into(),
                spec: RequestSpec::new(
                    "GET",
                    "{{adres}}/{{api_token}}/{{posta}}/{{session}}".into(),
                ),
                docs: None,
            }],
            ..Default::default()
        };
        let set = VariableSet::new([
            variable("adres", &format!("https://ali:{SECRET}@h"), false),
            variable("api_token", SECRET, false),
            variable("session", &format!("{SECRET}{{{{posta}}}}"), false),
            variable("posta", "ali@example.com", false),
        ]);
        let text = format(root, &[], &set).unwrap();
        assert!(!text.contains(SECRET));
        assert!(text.contains("ali@example.com"));
    }

    #[test]
    fn a_received_file_cannot_pick_local_files() {
        let mut spec = RequestSpec::new("GET", "http://h".into());
        spec.options.extra_ca_path = Some("C:\\x.pem".into());
        spec.options.verify_tls = false;
        let document = Document {
            format: FORMAT.into(),
            version: 1,
            collection: ImportedFolder {
                name: "K".into(),
                requests: vec![ImportedRequest {
                    name: "a".into(),
                    spec,
                    docs: None,
                }],
                ..Default::default()
            },
            variables: vec![],
            notes: vec![],
        };
        let imported = parse(&serde_json::to_string(&document).unwrap(), None).unwrap();
        assert!(
            imported.root.requests[0]
                .spec
                .options
                .extra_ca_path
                .is_none()
        );
        assert_eq!(imported.notes.len(), 2);
    }

    #[test]
    fn unusable_files_get_a_helpful_error() {
        let error = |text| parse(text, None).err().unwrap();
        assert_eq!(
            error(r#"{"format":"apilet-collection","version":2}"#),
            ImportError::Newer
        );
        assert_eq!(
            error(r#"{"format":"apilet-backup","version":2}"#),
            ImportError::Backup
        );
        assert!(matches!(
            error(r#"{"format":"apilet-collection","version":1}"#),
            ImportError::Apilet(_)
        ));
    }

    #[test]
    fn file_name_is_valid_on_windows() {
        assert_eq!(file_name("Sipariş: v1/v2."), "Sipariş_ v1_v2.apilet.json");
    }
}
