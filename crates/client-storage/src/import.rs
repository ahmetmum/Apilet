//! Koleksiyonun içe ve dışa aktarılması.

use std::collections::HashMap;

use client_core::environment::VariableRecord;
use client_core::import::{ImportSummary, Imported, apilet};
use client_core::library::Placement;

use crate::backup::{export_level, import_level, prepare_levels};
use crate::library::{collect, insert_collection, new_id};
use crate::variables::{Content, insert_variable};
use crate::{Database, StorageError};

/// Paylaşılmaya hazır koleksiyon dosyası.
pub struct CollectionFile {
    pub name: String,
    pub text: String,
}

impl Database {
    /// Koleksiyonu sırsız JSON olarak verir. Kaydedilmemiş sekme değişiklikleri katılmaz.
    pub fn export_collection(
        &self,
        workspace_id: &str,
        id: &str,
    ) -> Result<CollectionFile, StorageError> {
        let tree = self.tree(workspace_id)?;
        let collection = tree.collections.iter().find(|item| item.id == id);
        let name = &collection.ok_or(StorageError::NotFound)?.name;
        let mut requests = self.workspace_requests(workspace_id)?;
        let root = export_level(&tree, &mut requests, name, id, None)?;
        let with_secrets = self.read(|connection| {
            collect(
                connection,
                "SELECT name FROM requests WHERE collection_id = ?1
                 AND spec_json ->> 'secret_id' IS NOT NULL ORDER BY name, id",
                [id],
                |row| row.get(0),
            )
        })?;
        let variables = self.variable_set(workspace_id)?;
        Ok(CollectionFile {
            name: apilet::file_name(name),
            text: apilet::format(root, &with_secrets, &variables)
                .map_err(|error| StorageError::InvalidSpec(error.to_string()))?,
        })
    }

    /// Koleksiyonu ve değişkenlerini workspace'e ekler; var olan hiçbir kaydı değiştirmez.
    pub fn import_collection(
        &self,
        workspace_id: &str,
        mut imported: Imported,
    ) -> Result<ImportSummary, StorageError> {
        let existing = self.variables(workspace_id)?;
        let new_variables = settle_names(&mut imported, &existing);
        let summary = ImportSummary {
            name: imported.root.name.clone(),
            request_count: imported.request_count(),
            variables: new_variables
                .iter()
                .map(|record| record.key.clone())
                .collect(),
            notes: imported.notes,
        };
        let variables = new_variables
            .into_iter()
            .map(|record| Ok((Content::new(self.vault(), &record)?, record)))
            .collect::<Result<Vec<_>, StorageError>>()?;
        let levels = prepare_levels(vec![imported.root], self.vault())?;
        let workspace_id = workspace_id.to_owned();
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            for (content, record) in &variables {
                insert_variable(
                    &transaction,
                    Some(&workspace_id),
                    record,
                    content,
                    &HashMap::new(),
                )?;
            }
            for level in &levels {
                let place = Placement {
                    collection_id: insert_collection(&transaction, &workspace_id, &level.name)?,
                    folder_id: None,
                };
                import_level(&transaction, level, &place)?;
            }
            Ok(transaction.commit()?)
        })?;
        Ok(summary)
    }
}

/// Eklenecek değişkenleri seçer; başka anlamda kullanılan adları `baseUrl2` gibi değiştirir.
fn settle_names(imported: &mut Imported, existing: &[VariableRecord]) -> Vec<VariableRecord> {
    let mut renames = HashMap::new();
    let mut reused = Vec::new();
    let mut taken: Vec<String> = existing.iter().map(|record| record.key.clone()).collect();
    taken.extend(imported.variables.iter().map(|v| v.key.clone()));
    for variable in &imported.variables {
        let same_key: Vec<_> = existing
            .iter()
            .filter(|record| record.key == variable.key)
            .collect();
        match same_key[..] {
            [] => {}
            // Aynı servis ikinci kez aktarılıyorsa değişkeni ortaktır.
            [record]
                if !record.global
                    && record.enabled
                    && record.environment_id.is_none()
                    && !variable.secret
                    && record.value.as_ref() == Some(&variable.value) =>
            {
                reused.push(variable.key.clone());
            }
            _ => {
                let mut number = 2;
                let name = loop {
                    let name = format!("{}{number}", variable.key);
                    if !taken.contains(&name) {
                        break name;
                    }
                    number += 1;
                };
                taken.push(name.clone());
                renames.insert(variable.key.clone(), name);
            }
        }
    }
    imported.rename_variables(&renames);
    imported
        .variables
        .iter()
        .filter(|variable| !reused.contains(&variable.key))
        .map(|variable| VariableRecord {
            id: new_id(),
            global: false,
            environment_id: None,
            key: variable.key.clone(),
            value: Some(variable.value.clone()),
            secret: variable.secret,
            enabled: true,
        })
        .collect()
}
