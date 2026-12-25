//! Ortamlar ve değişkenler.

use std::collections::{HashMap, HashSet};

use client_core::environment::{Environment, VariablePreview, VariableRecord};
use client_core::secrets::is_sensitive_name;
use client_core::variables::{Layer, Variable, VariableSet};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::library::{changed, clean_name, collect, new_id};
use crate::spec::delete_orphan_secrets;
use crate::vault::{Sealed, Vault};
use crate::{Database, StorageError};

impl Database {
    pub fn environments(&self) -> Result<Vec<Environment>, StorageError> {
        self.read(|connection| {
            collect(
                connection,
                "SELECT id, name, COALESCE(color, '#64748b') FROM environments
                 ORDER BY sort_order, id",
                [],
                |row| {
                    Ok(Environment {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        color: row.get(2)?,
                    })
                },
            )
        })
    }

    pub fn create_environment(&self, name: &str, color: &str) -> Result<String, StorageError> {
        let (name, color) = (clean_name(name)?, clean_color(color)?);
        self.write(move |connection| {
            check_environment_name(connection, None, &name)?;
            insert_environment(connection, &name, &color)
        })
    }

    pub fn update_environment(
        &self,
        id: &str,
        name: &str,
        color: &str,
    ) -> Result<(), StorageError> {
        let (id, name, color) = (id.to_owned(), clean_name(name)?, clean_color(color)?);
        self.write(move |connection| {
            check_environment_name(connection, Some(&id), &name)?;
            changed(connection.execute(
                "UPDATE environments SET name = ?2, color = ?3 WHERE id = ?1",
                (id, name, color),
            )?)
        })
    }

    /// Ortamı, ona özel bütün değişkenlerle birlikte siler.
    pub fn delete_environment(&self, id: &str) -> Result<(), StorageError> {
        let id = id.to_owned();
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            changed(transaction.execute("DELETE FROM environments WHERE id = ?1", [id])?)?;
            delete_orphan_secrets(&transaction)?;
            Ok(transaction.commit()?)
        })
    }

    pub fn active_environment(&self, workspace_id: &str) -> Result<Option<String>, StorageError> {
        self.read(|connection| {
            connection
                .query_row(
                    "SELECT active_environment_id FROM workspaces WHERE id = ?1",
                    [workspace_id],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(StorageError::NotFound)
        })
    }

    /// Seçim workspace başına hatırlanır.
    pub fn set_active_environment(
        &self,
        workspace_id: &str,
        environment_id: Option<&str>,
    ) -> Result<(), StorageError> {
        let (workspace_id, environment_id) =
            (workspace_id.to_owned(), environment_id.map(str::to_owned));
        self.write(move |connection| {
            changed(connection.execute(
                "UPDATE workspaces SET active_environment_id = ?2 WHERE id = ?1",
                (workspace_id, environment_id),
            )?)
        })
    }

    /// Global değişkenler ve workspace'inkiler; gizli değerler boş gelir.
    pub fn variables(&self, workspace_id: &str) -> Result<Vec<VariableRecord>, StorageError> {
        self.read(|connection| {
            collect(
                connection,
                "SELECT id, workspace_id IS NULL, environment_id, key, value, enabled
                 FROM variables WHERE workspace_id IS NULL OR workspace_id = ?1
                 ORDER BY key, id",
                [workspace_id],
                |row| {
                    let value: Option<String> = row.get(4)?;
                    Ok(VariableRecord {
                        id: row.get(0)?,
                        global: row.get(1)?,
                        environment_id: row.get(2)?,
                        key: row.get(3)?,
                        secret: value.is_none(),
                        value,
                        enabled: row.get(5)?,
                    })
                },
            )
        })
    }

    /// Global değişkenleri ve workspace'inkileri verilen listeyle değiştirir.
    pub fn save_variables(
        &self,
        workspace_id: &str,
        records: Vec<VariableRecord>,
    ) -> Result<(), StorageError> {
        let mut seen = HashSet::new();
        let mut rows = Vec::with_capacity(records.len());
        for mut record in records {
            record.key = clean_key(&record.key)?;
            let scope = (
                record.global,
                record.environment_id.clone(),
                record.key.clone(),
            );
            if !seen.insert(scope) {
                return Err(StorageError::DuplicateVariable(record.key));
            }
            let content = Content::new(self.vault(), &record)?;
            rows.push((record, content));
        }
        let workspace_id = workspace_id.to_owned();
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            let stored: HashMap<String, String> = collect(
                &transaction,
                "SELECT id, secret_id FROM variables WHERE secret_id IS NOT NULL
                     AND (workspace_id IS NULL OR workspace_id = ?1)",
                [&workspace_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?
            .into_iter()
            .collect();
            transaction.execute(
                "DELETE FROM variables WHERE workspace_id IS NULL OR workspace_id = ?1",
                [&workspace_id],
            )?;
            for (record, content) in &rows {
                insert_variable(
                    &transaction,
                    (!record.global).then_some(workspace_id.as_str()),
                    record,
                    content,
                    &stored,
                )?;
            }
            delete_orphan_secrets(&transaction)?;
            Ok(transaction.commit()?)
        })
    }

    /// Workspace'in seçili ortamında geçerli olan değişkenler, sırları çözülmüş olarak.
    pub fn variable_set(&self, workspace_id: &str) -> Result<VariableSet, StorageError> {
        type Row = (
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            bool,
            Option<String>,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
        );
        let environment = self.active_environment(workspace_id)?;
        let rows: Vec<Row> = self.read(|connection| {
            collect(
                connection,
                "SELECT v.workspace_id, v.environment_id, v.key, v.value, v.enabled,
                        s.id, s.nonce, s.ciphertext
                 FROM variables v LEFT JOIN secrets s ON s.id = v.secret_id
                 WHERE v.enabled AND (v.workspace_id IS NULL OR v.workspace_id = ?1)
                     AND (v.environment_id IS NULL OR v.environment_id = ?2)",
                (workspace_id, &environment),
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
        })?;
        let mut variables = Vec::with_capacity(rows.len());
        for (workspace, scope, key, plain, enabled, id, nonce, ciphertext) in rows {
            let Some(layer) = Layer::of(
                workspace.as_deref(),
                scope.as_deref(),
                workspace_id,
                environment.as_deref(),
            ) else {
                continue;
            };
            let secret = plain.is_none();
            let value = match (plain, id, nonce, ciphertext) {
                (Some(value), ..) => Some(value),
                (None, Some(id), Some(nonce), Some(ciphertext)) => {
                    match self.vault().open(&id, &nonce, &ciphertext) {
                        // Yedekten gelen gizli değişken, değeri girilene kadar boştur.
                        Ok(plain) => String::from_utf8(plain).ok().filter(|v| !v.is_empty()),
                        Err(StorageError::Decrypt) => None,
                        Err(error) => return Err(error),
                    }
                }
                _ => None,
            };
            variables.push(Variable {
                layer,
                key,
                value,
                secret,
                enabled,
            });
        }
        Ok(VariableSet::new(variables))
    }

    pub fn variable_previews(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<VariablePreview>, StorageError> {
        Ok(self.variable_set(workspace_id)?.previews())
    }
}

/// Yazılacak değer.
pub(crate) enum Content {
    Plain(String),
    Secret(String, Sealed),
    /// Aynı kimlikli kaydın sırrı korunur.
    Keep,
}

impl Content {
    pub fn new(vault: &Vault, record: &VariableRecord) -> Result<Self, StorageError> {
        // "token" gibi adlar, işaretlenmemiş olsa da düz metin yazılmaz.
        let secret = record.secret || is_sensitive_name(&record.key);
        match (&record.value, secret) {
            (Some(value), true) => {
                let id = new_id();
                let sealed = vault.seal(&id, value.as_bytes())?;
                Ok(Self::Secret(id, sealed))
            }
            (Some(value), false) => Ok(Self::Plain(value.clone())),
            (None, true) => Ok(Self::Keep),
            (None, false) => Err(StorageError::SecretValueNeeded(record.key.clone())),
        }
    }
}

pub(crate) fn insert_variable(
    transaction: &Transaction<'_>,
    workspace_id: Option<&str>,
    record: &VariableRecord,
    content: &Content,
    stored: &HashMap<String, String>,
) -> Result<(), StorageError> {
    let (value, secret_id) = match content {
        Content::Plain(value) => (Some(value), None),
        Content::Secret(id, sealed) => {
            transaction.execute(
                "INSERT INTO secrets (id, nonce, ciphertext) VALUES (?1, ?2, ?3)",
                (id, &sealed.nonce, &sealed.ciphertext),
            )?;
            (None, Some(id))
        }
        Content::Keep => (
            None,
            Some(stored.get(&record.id).ok_or(StorageError::NotFound)?),
        ),
    };
    transaction.execute(
        "INSERT INTO variables (id, workspace_id, environment_id, key, value, secret_id, enabled)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            record.id,
            workspace_id,
            record.environment_id,
            record.key,
            value,
            secret_id,
            record.enabled
        ],
    )?;
    Ok(())
}

pub(crate) fn insert_environment(
    connection: &Connection,
    name: &str,
    color: &str,
) -> Result<String, StorageError> {
    let id = new_id();
    connection.execute(
        "INSERT INTO environments (id, name, color, sort_order)
         VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM environments))",
        (&id, name, color),
    )?;
    Ok(id)
}

fn check_environment_name(
    connection: &Connection,
    id: Option<&str>,
    name: &str,
) -> Result<(), StorageError> {
    let taken: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM environments WHERE name = ?1 AND id IS NOT ?2)",
        (name, id),
        |row| row.get(0),
    )?;
    if taken {
        return Err(StorageError::DuplicateEnvironment(name.to_owned()));
    }
    Ok(())
}

pub(crate) fn clean_color(color: &str) -> Result<String, StorageError> {
    let valid = color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit());
    if valid {
        Ok(color.to_ascii_lowercase())
    } else {
        Err(StorageError::InvalidColor)
    }
}

/// `{{ad}}` içinde ve URL'de sorun çıkarmayacak adları kabul eder.
pub(crate) fn clean_key(key: &str) -> Result<String, StorageError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(StorageError::EmptyName);
    }
    if !key
        .chars()
        .all(|letter| letter.is_alphanumeric() || "_-.".contains(letter))
    {
        return Err(StorageError::InvalidVariableName(key.to_owned()));
    }
    Ok(key.to_owned())
}
