//! JSON yedek. Sırlar yazılmaz; geri yükleme var olan kayıtlara dokunmaz.
//!
//! Gizli değişkenler değersiz gelir; değeri girilene kadar onu kullanan istek gönderilmez.

use client_core::language::text;
use client_core::tr;
use std::collections::HashMap;

use client_core::docs::RequestDocs;
use client_core::environment::VariableRecord;
use client_core::import::{ImportedFolder, ImportedRequest};
use client_core::library::{Placement, Tree};
use client_core::request::RequestSpec;
use client_core::secrets::take_secrets;
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};

use crate::library::{
    DEFAULT_WORKSPACES, clean_name, collect, insert_collection, insert_folder, insert_request,
    insert_workspace, new_id,
};
use crate::spec;
use crate::variables::{Content, clean_color, clean_key, insert_environment, insert_variable};
use crate::{Database, StorageError};

const FORMAT: &str = "apilet-backup";
/// 2: ortamlar ve değişkenler eklendi.
const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct Backup {
    format: String,
    version: u32,
    #[serde(default)]
    environments: Vec<EnvironmentBackup>,
    /// Global değişkenler.
    #[serde(default)]
    variables: Vec<VariableBackup>,
    workspaces: Vec<WorkspaceBackup>,
}

#[derive(Serialize, Deserialize)]
struct EnvironmentBackup {
    name: String,
    color: String,
}

#[derive(Serialize, Deserialize)]
struct VariableBackup {
    /// Ortamın adı; boşsa bütün ortamlar.
    environment: Option<String>,
    key: String,
    /// Gizli değişkende boştur.
    value: Option<String>,
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
struct WorkspaceBackup {
    name: String,
    /// Seçili ortamın adı.
    #[serde(default)]
    environment: Option<String>,
    #[serde(default)]
    variables: Vec<VariableBackup>,
    collections: Vec<ImportedFolder>,
}

impl Database {
    /// Bütün workspace'leri sırsız JSON olarak verir.
    pub fn export_backup(&self) -> Result<String, StorageError> {
        let environments = self.environments()?;
        let environment_name = |id: Option<String>| {
            let found = environments
                .iter()
                .find(|item| Some(&item.id) == id.as_ref());
            found.map(|item| item.name.clone())
        };
        let export_variables = |records: Vec<VariableRecord>, global: bool| {
            let mut variables: Vec<_> = records
                .into_iter()
                .filter(|record| record.global == global)
                .map(|record| VariableBackup {
                    environment: environment_name(record.environment_id),
                    key: record.key,
                    value: record.value,
                    enabled: record.enabled,
                })
                .collect();
            variables.sort_by(|a, b| (&a.key, &a.environment).cmp(&(&b.key, &b.environment)));
            variables
        };
        let mut globals = Vec::new();
        let mut workspaces = Vec::new();
        for workspace in self.workspaces()? {
            globals = export_variables(self.variables(&workspace.id)?, true);
            let tree = self.tree(&workspace.id)?;
            let mut requests = self.workspace_requests(&workspace.id)?;
            let collections = tree
                .collections
                .iter()
                .map(|collection| {
                    export_level(&tree, &mut requests, &collection.name, &collection.id, None)
                })
                .collect::<Result<_, _>>()?;
            workspaces.push(WorkspaceBackup {
                name: workspace.name,
                environment: environment_name(self.active_environment(&workspace.id)?),
                variables: export_variables(self.variables(&workspace.id)?, false),
                collections,
            });
        }
        serde_json::to_string_pretty(&Backup {
            format: FORMAT.into(),
            version: VERSION,
            variables: globals,
            workspaces,
            environments: environments
                .iter()
                .map(|item| EnvironmentBackup {
                    name: item.name.clone(),
                    color: item.color.clone(),
                })
                .collect(),
        })
        .map_err(|error| StorageError::InvalidBackup(error.to_string()))
    }

    /// Yedekteki workspace'leri ekler ve ilkinin kimliğini döndürür.
    ///
    /// Uygulamanın ilk açılışta oluşturduğu boş workspace kullanılmamışsa kaldırılır.
    pub fn import_backup(&self, json: &str) -> Result<Option<String>, StorageError> {
        let backup: Backup = serde_json::from_str(json).map_err(|error| {
            StorageError::InvalidBackup(tr!(
                "satır {}, sütun {}",
                "line {}, column {}",
                error.line(),
                error.column()
            ))
        })?;
        if backup.format != FORMAT {
            return Err(StorageError::InvalidBackup(
                text("Apilet yedeği değil", "not an Apilet backup").into(),
            ));
        }
        if backup.version > VERSION {
            return Err(StorageError::InvalidBackup(
                text(
                    "daha yeni bir Apilet sürümüyle alınmış",
                    "created with a newer version of Apilet",
                )
                .into(),
            ));
        }
        let vault = self.vault();
        // Elle düzenlenmiş bir yedek sır içerebilir; şifreleme yazıcı thread'inden önce yapılır.
        let environments = backup
            .environments
            .into_iter()
            .map(|item| Ok((clean_name(&item.name)?, clean_color(&item.color)?)))
            .collect::<Result<Vec<_>, StorageError>>()?;
        let globals = prepare_variables(backup.variables, true, vault)?;
        let workspaces = backup
            .workspaces
            .into_iter()
            .map(|workspace| {
                Ok((
                    clean_name(&workspace.name)?,
                    workspace.environment,
                    prepare_variables(workspace.variables, false, vault)?,
                    prepare_levels(workspace.collections, vault)?,
                ))
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            if !workspaces.is_empty() {
                transaction.execute(
                    "DELETE FROM workspaces WHERE (SELECT COUNT(*) FROM workspaces) = 1
                         AND name IN (?1, ?2)
                         AND id NOT IN (SELECT workspace_id FROM collections)
                         AND id NOT IN (SELECT workspace_id FROM tabs WHERE draft_json IS NOT NULL
                             AND json_extract(draft_json, '$.spec.url') <> '')
                         AND id NOT IN (SELECT workspace_id FROM history)
                         AND id NOT IN (SELECT workspace_id FROM variables
                             WHERE workspace_id IS NOT NULL)",
                    DEFAULT_WORKSPACES,
                )?;
            }
            for (name, color) in &environments {
                let exists: bool = transaction.query_row(
                    "SELECT EXISTS (SELECT 1 FROM environments WHERE name = ?1)",
                    [name],
                    |row| row.get(0),
                )?;
                if !exists {
                    insert_environment(&transaction, name, color)?;
                }
            }
            let ids: HashMap<String, String> = collect(
                &transaction,
                "SELECT name, id FROM environments",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?
            .into_iter()
            .collect();
            import_variables(&transaction, None, &globals, &ids)?;
            let mut first = None;
            for (name, environment, variables, collections) in &workspaces {
                let workspace = insert_workspace(&transaction, name)?;
                import_variables(&transaction, Some(&workspace.id), variables, &ids)?;
                transaction.execute(
                    "UPDATE workspaces SET active_environment_id = ?2 WHERE id = ?1",
                    (&workspace.id, find_environment(&ids, environment.as_ref())?),
                )?;
                for collection in collections {
                    let id = insert_collection(&transaction, &workspace.id, &collection.name)?;
                    import_level(
                        &transaction,
                        collection,
                        &Placement {
                            collection_id: id,
                            folder_id: None,
                        },
                    )?;
                }
                first.get_or_insert(workspace.id);
            }
            transaction.commit()?;
            Ok(first)
        })
    }

    /// İsteklerin sırsız hallerini ve belgelerini kimlikleriyle okur.
    pub(crate) fn workspace_requests(
        &self,
        workspace_id: &str,
    ) -> Result<HashMap<String, StoredRequest>, StorageError> {
        let rows: Vec<(String, String, Option<String>)> = self.read(|connection| {
            collect(
                connection,
                "SELECT r.id, r.spec_json, r.docs_json FROM requests r
                 JOIN collections c ON c.id = r.collection_id WHERE c.workspace_id = ?1",
                [workspace_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
        })?;
        rows.into_iter()
            .map(|(id, json, docs)| {
                let mut spec = spec::decode_public(&json)?;
                // Ayırma kuralı sonradan genişlemişse eski kayıtta açık değer kalmış olabilir.
                take_secrets(&mut spec);
                Ok((id, (spec, spec::decode_docs(docs.as_deref()))))
            })
            .collect()
    }
}

type StoredRequest = (RequestSpec, Option<RequestDocs>);
type PreparedVariable = (Option<String>, VariableRecord, Content);

fn prepare_variables(
    variables: Vec<VariableBackup>,
    global: bool,
    vault: &crate::vault::Vault,
) -> Result<Vec<PreparedVariable>, StorageError> {
    variables
        .into_iter()
        .map(|item| {
            let record = VariableRecord {
                id: new_id(),
                global,
                environment_id: None,
                key: clean_key(&item.key)?,
                secret: item.value.is_none(),
                value: Some(item.value.unwrap_or_default()),
                enabled: item.enabled,
            };
            let content = Content::new(vault, &record)?;
            Ok((item.environment, record, content))
        })
        .collect()
}

/// Aynı kapsamda zaten bulunan değişkene dokunmaz.
fn import_variables(
    transaction: &Transaction<'_>,
    workspace_id: Option<&str>,
    variables: &[PreparedVariable],
    environments: &HashMap<String, String>,
) -> Result<(), StorageError> {
    for (environment, record, content) in variables {
        let record = VariableRecord {
            environment_id: find_environment(environments, environment.as_ref())?.cloned(),
            ..record.clone()
        };
        let exists: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM variables WHERE workspace_id IS ?1
                 AND environment_id IS ?2 AND key = ?3)",
            (workspace_id, &record.environment_id, &record.key),
            |row| row.get(0),
        )?;
        if !exists {
            insert_variable(transaction, workspace_id, &record, content, &HashMap::new())?;
        }
    }
    Ok(())
}

fn find_environment<'a>(
    ids: &'a HashMap<String, String>,
    name: Option<&String>,
) -> Result<Option<&'a String>, StorageError> {
    name.map(|name| {
        ids.get(name).ok_or_else(|| {
            StorageError::InvalidBackup(tr!(
                "\"{name}\" adlı ortam yedekte yok",
                "the backup has no environment named \"{name}\""
            ))
        })
    })
    .transpose()
}

pub(crate) fn export_level(
    tree: &Tree,
    stored: &mut HashMap<String, StoredRequest>,
    name: &str,
    collection_id: &str,
    parent: Option<&str>,
) -> Result<ImportedFolder, StorageError> {
    let mut folders = Vec::new();
    for folder in &tree.folders {
        if folder.collection_id == collection_id && folder.parent_id.as_deref() == parent {
            folders.push(export_level(
                tree,
                stored,
                &folder.name,
                collection_id,
                Some(&folder.id),
            )?);
        }
    }
    let requests = tree
        .requests
        .iter()
        .filter(|item| item.collection_id == collection_id && item.folder_id.as_deref() == parent)
        // Ağaç okunduktan sonra silinen istek atlanır.
        .filter_map(|item| {
            let (spec, docs) = stored.remove(&item.id)?;
            Some(ImportedRequest {
                name: item.name.clone(),
                spec,
                docs,
            })
        })
        .collect();
    Ok(ImportedFolder {
        name: name.to_owned(),
        folders,
        requests,
    })
}

pub(crate) struct PreparedLevel {
    pub name: String,
    folders: Vec<PreparedLevel>,
    /// Ad, istek ve varsa belgesi (JSON).
    requests: Vec<(String, spec::PreparedSpec, Option<String>)>,
}

pub(crate) fn prepare_levels(
    levels: Vec<ImportedFolder>,
    vault: &crate::vault::Vault,
) -> Result<Vec<PreparedLevel>, StorageError> {
    levels
        .into_iter()
        .map(|level| {
            Ok(PreparedLevel {
                name: clean_name(&level.name)?,
                folders: prepare_levels(level.folders, vault)?,
                requests: level
                    .requests
                    .into_iter()
                    .map(|request| {
                        Ok((
                            clean_name(&request.name)?,
                            spec::prepare(vault, request.spec)?,
                            spec::encode_docs(request.docs.as_ref())?,
                        ))
                    })
                    .collect::<Result<_, StorageError>>()?,
            })
        })
        .collect()
}

pub(crate) fn import_level(
    transaction: &Transaction<'_>,
    level: &PreparedLevel,
    place: &Placement,
) -> Result<(), StorageError> {
    for folder in &level.folders {
        let id = insert_folder(transaction, place, &folder.name)?;
        let inside = Placement {
            collection_id: place.collection_id.clone(),
            folder_id: Some(id),
        };
        import_level(transaction, folder, &inside)?;
    }
    for (name, prepared, docs) in &level.requests {
        insert_request(transaction, place, name, prepared, docs.as_deref())?;
    }
    Ok(())
}
