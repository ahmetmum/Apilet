//! Geçmiş. Kimlik bilgileri hiç yazılmaz; yanıt gövdeleri şifreli dosyalardadır.

use std::collections::HashSet;
use std::fs;

use client_core::library::{HistoryDetail, HistoryItem};
use client_core::request::RequestSpec;
use client_core::response::{BodyKind, ResponseHeader, ResponseSummary};
use client_core::secrets::{Redactor, mask_header};
use rusqlite::{Connection, OptionalExtension, params};

use crate::database::now_ms;
use crate::library::{collect, new_id};
use crate::spec;
use crate::{Database, StorageError};

const HISTORY_LIMIT: &str = "history_limit";
const DEFAULT_LIMIT: u32 = 500;
const NONCE_SIZE: usize = 12;

/// Geçmişe eklenecek istek ve sonucu.
pub struct NewHistory<'a> {
    pub workspace_id: &'a str,
    pub request_id: Option<&'a str>,
    pub spec: RequestSpec,
    pub result: Result<&'a ResponseSummary, String>,
    /// Kaydedilebilecek kadar küçük gövde.
    pub body: Option<Vec<u8>>,
    /// İstekte kullanılan gizli değişkenler; hatadan ve header'lardan silinir.
    pub redactor: &'a Redactor,
}

impl Database {
    /// Workspace başına saklanan kayıt sayısı; 0 ise geçmiş tutulmaz.
    pub fn history_limit(&self) -> Result<u32, StorageError> {
        Ok(self
            .setting(HISTORY_LIMIT)?
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_LIMIT))
    }

    pub fn set_history_limit(&self, limit: u32) -> Result<(), StorageError> {
        self.set_setting(HISTORY_LIMIT, &limit.to_string())?;
        self.write(move |connection| prune(connection, limit))?;
        self.delete_orphan_bodies()
    }

    /// Gövde saklanamazsa kayıt gövdesiz yazılır, ardından hata döner.
    pub fn add_history(&self, entry: NewHistory<'_>) -> Result<(), StorageError> {
        let limit = self.history_limit()?;
        if limit == 0 {
            return Ok(());
        }
        let _guard = self.lock_bodies();
        let id = new_id();
        let request = spec::prepare_without_secrets(entry.spec)?;
        let (body_path, body_error) = match entry.body {
            Some(body) if !body.is_empty() => match self.write_body(&id, &body) {
                Ok(name) => (Some(name), None),
                Err(error) => (None, Some(error)),
            },
            _ => (None, None),
        };
        let (response, error) = match entry.result {
            Ok(response) => (Some(response), None),
            Err(error) => (None, Some(entry.redactor.redact(&error))),
        };
        let headers = response
            .map(|response| {
                let masked: Vec<_> = response
                    .headers
                    .iter()
                    .map(|header| ResponseHeader {
                        name: header.name.clone(),
                        value: entry
                            .redactor
                            .redact(&mask_header(&header.name, &header.value)),
                    })
                    .collect();
                serde_json::to_string(&masked)
                    .map_err(|error| StorageError::InvalidSpec(error.to_string()))
            })
            .transpose()?;
        let status = response.map(|response| response.status);
        let duration = response.map(|response| response.duration_ms);
        let size = response.map(|response| response.size_bytes as i64);
        let workspace_id = entry.workspace_id.to_owned();
        let request_id = entry.request_id.map(str::to_owned);
        self.write(move |connection| {
            connection.execute(
                "INSERT INTO history (id, workspace_id, request_id, request_json, status, error,
                     duration_ms, size_bytes, response_headers_json, body_path, created_at)
                 VALUES (?1, ?2, (SELECT id FROM requests WHERE id = ?3),
                         ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    workspace_id,
                    request_id,
                    request.json,
                    status,
                    error,
                    duration,
                    size,
                    headers,
                    body_path,
                    now_ms()
                ],
            )?;
            Ok(())
        })?;
        self.write(move |connection| prune(connection, limit))?;
        // Kayıt yazıldı; silinemeyen eski dosya sonraki kayıtta yeniden denenir.
        let _ = self.remove_unlisted_bodies();
        body_error.map_or(Ok(()), Err)
    }

    /// Yeniden eskiye.
    pub fn history(&self, workspace_id: &str) -> Result<Vec<HistoryItem>, StorageError> {
        self.read(|connection| {
            collect(
                connection,
                "SELECT id, json_extract(request_json, '$.spec.method'),
                        json_extract(request_json, '$.spec.url'), status, error, created_at
                 FROM history WHERE workspace_id = ?1 ORDER BY created_at DESC, id DESC",
                [workspace_id],
                |row| {
                    Ok(HistoryItem {
                        id: row.get(0)?,
                        method: row.get(1)?,
                        url: row.get(2)?,
                        status: row.get(3)?,
                        error: row.get(4)?,
                        created_at: row.get(5)?,
                    })
                },
            )
        })
    }

    /// Kaydı ve varsa çözülmüş yanıt gövdesini okur.
    pub fn history_detail(
        &self,
        id: &str,
    ) -> Result<(HistoryDetail, Option<Vec<u8>>), StorageError> {
        self.read(|connection| {
            struct Row {
                request: String,
                status: Option<u16>,
                error: Option<String>,
                duration: Option<u32>,
                size: Option<i64>,
                headers: Option<String>,
                body: Option<String>,
            }
            let row = connection
                .query_row(
                    "SELECT request_json, status, error, duration_ms, size_bytes,
                            response_headers_json, body_path
                     FROM history WHERE id = ?1",
                    [id],
                    |row| {
                        Ok(Row {
                            request: row.get(0)?,
                            status: row.get(1)?,
                            error: row.get(2)?,
                            duration: row.get(3)?,
                            size: row.get(4)?,
                            headers: row.get(5)?,
                            body: row.get(6)?,
                        })
                    },
                )
                .optional()?
                .ok_or(StorageError::NotFound)?;
            let (spec, _) = spec::load(connection, self.vault(), &row.request)?;
            // Dosya silinmiş veya anahtar değişmişse kaydın kalanı yine açılır.
            let body = row.body.and_then(|name| self.read_body(id, &name).ok());
            let size = row.size.unwrap_or_default() as u64;
            let response = row.status.map(|status| ResponseSummary {
                status,
                status_text: String::new(),
                http_version: String::new(),
                final_url: spec.url.clone(),
                headers: row
                    .headers
                    .and_then(|json| serde_json::from_str(&json).ok())
                    .unwrap_or_default(),
                redirects: Vec::new(),
                duration_ms: row.duration.unwrap_or_default(),
                size_bytes: size,
                kind: if size == 0 {
                    BodyKind::Empty
                } else {
                    BodyKind::NotStored
                },
            });
            Ok((
                HistoryDetail {
                    spec,
                    response,
                    error: row.error,
                },
                body,
            ))
        })
    }

    pub fn clear_history(&self, workspace_id: &str) -> Result<(), StorageError> {
        let workspace_id = workspace_id.to_owned();
        self.write(move |connection| {
            connection.execute(
                "DELETE FROM history WHERE workspace_id = ?1",
                [workspace_id],
            )?;
            Ok(())
        })?;
        self.delete_orphan_bodies()
    }

    fn write_body(&self, id: &str, body: &[u8]) -> Result<String, StorageError> {
        let sealed = self.vault().seal(id, body)?;
        let name = format!("{id}.bin");
        fs::create_dir_all(self.bodies())?;
        fs::write(
            self.bodies().join(&name),
            [sealed.nonce, sealed.ciphertext].concat(),
        )?;
        Ok(name)
    }

    fn read_body(&self, id: &str, name: &str) -> Result<Vec<u8>, StorageError> {
        let data = fs::read(self.bodies().join(name))?;
        let (nonce, ciphertext) = data
            .split_at_checked(NONCE_SIZE)
            .ok_or(StorageError::Decrypt)?;
        self.vault().open(id, nonce, ciphertext)
    }

    /// Hiçbir geçmiş kaydının başvurmadığı gövde dosyalarını siler.
    pub(crate) fn delete_orphan_bodies(&self) -> Result<(), StorageError> {
        let _guard = self.lock_bodies();
        self.remove_unlisted_bodies()
    }

    /// Kilit, kaydı henüz eklenmemiş taze dosyanın silinmesini önler.
    fn remove_unlisted_bodies(&self) -> Result<(), StorageError> {
        let Ok(files) = fs::read_dir(self.bodies()) else {
            // Klasör ilk gövdeyle oluşur.
            return Ok(());
        };
        let used: HashSet<String> = self.read(body_paths)?.into_iter().collect();
        for file in files {
            let file = file?;
            if !used.contains(file.file_name().to_string_lossy().as_ref()) {
                remove_file(&file.path())?;
            }
        }
        Ok(())
    }
}

fn remove_file(path: &std::path::Path) -> Result<(), StorageError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn body_paths(connection: &Connection) -> Result<Vec<String>, StorageError> {
    collect(
        connection,
        "SELECT body_path FROM history WHERE body_path IS NOT NULL",
        [],
        |row| row.get(0),
    )
}

/// Her workspace'te en yeni `limit` kaydı bırakır.
fn prune(connection: &mut Connection, limit: u32) -> Result<(), StorageError> {
    connection.execute(
        "DELETE FROM history WHERE id IN (
             SELECT id FROM (
                 SELECT id, ROW_NUMBER() OVER (
                     PARTITION BY workspace_id ORDER BY created_at DESC, id DESC
                 ) AS position FROM history
             ) WHERE position > ?1
         )",
        [limit],
    )?;
    Ok(())
}
