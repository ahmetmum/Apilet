//! `spec_json` biçimi: sırlar ayrılır, şifrelenip `secrets` tablosuna konur.

use client_core::docs::RequestDocs;
use client_core::language::text;
use client_core::request::RequestSpec;
use client_core::secrets::{restore_secrets, take_secrets};
use client_core::tr;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::StorageError;
use crate::vault::{Sealed, Vault};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct StoredSpec {
    version: u32,
    secret_id: Option<String>,
    spec: RequestSpec,
}

/// Yazılmaya hazır, sırsız istek ve şifrelenmiş sırları.
pub(crate) struct PreparedSpec {
    pub json: String,
    pub method: String,
    pub url: String,
    secret: Option<(String, Sealed)>,
}

pub(crate) fn prepare(vault: &Vault, mut spec: RequestSpec) -> Result<PreparedSpec, StorageError> {
    let secrets = take_secrets(&mut spec);
    let secret = if secrets.is_empty() {
        None
    } else {
        let id = Uuid::now_v7().to_string();
        let plain = serde_json::to_vec(&secrets).map_err(invalid)?;
        let sealed = vault.seal(&id, &plain)?;
        Some((id, sealed))
    };
    encode(spec, secret)
}

/// Sırları şifrelemeden atar; geçmiş ve yedek için.
pub(crate) fn prepare_without_secrets(mut spec: RequestSpec) -> Result<PreparedSpec, StorageError> {
    take_secrets(&mut spec);
    encode(spec, None)
}

fn encode(
    spec: RequestSpec,
    secret: Option<(String, Sealed)>,
) -> Result<PreparedSpec, StorageError> {
    let (method, url) = (spec.method.clone(), spec.url.clone());
    let json = serde_json::to_string(&StoredSpec {
        version: VERSION,
        secret_id: secret.as_ref().map(|(id, _)| id.clone()),
        spec,
    })
    .map_err(invalid)?;
    Ok(PreparedSpec {
        json,
        method,
        url,
        secret,
    })
}

impl PreparedSpec {
    pub fn insert_secret(&self, connection: &Connection) -> Result<(), StorageError> {
        if let Some((id, sealed)) = &self.secret {
            connection.execute(
                "INSERT INTO secrets (id, nonce, ciphertext) VALUES (?1, ?2, ?3)",
                (id, &sealed.nonce, &sealed.ciphertext),
            )?;
        }
        Ok(())
    }
}

fn decode(json: &str) -> Result<StoredSpec, StorageError> {
    let stored: StoredSpec = serde_json::from_str(json).map_err(invalid)?;
    if stored.version > VERSION {
        return Err(StorageError::InvalidSpec(
            text(
                "daha yeni bir Apilet sürümüyle kaydedilmiş",
                "saved with a newer version of Apilet",
            )
            .into(),
        ));
    }
    Ok(stored)
}

/// Kaydın sırsız kısmını okur.
pub(crate) fn decode_public(json: &str) -> Result<RequestSpec, StorageError> {
    Ok(decode(json)?.spec)
}

/// İsteği sırlarıyla birlikte okur. İkinci değer, sırların çözülemediğini söyler.
///
/// Ana anahtar kaybolsa bile isteğin kalanı açılabilir.
pub(crate) fn load(
    connection: &Connection,
    vault: &Vault,
    json: &str,
) -> Result<(RequestSpec, bool), StorageError> {
    let stored = decode(json)?;
    let mut spec = stored.spec;
    let Some(id) = stored.secret_id else {
        return Ok((spec, false));
    };
    let row: Option<(Vec<u8>, Vec<u8>)> = connection
        .query_row(
            "SELECT nonce, ciphertext FROM secrets WHERE id = ?1",
            [&id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let secrets = row
        .ok_or(StorageError::Decrypt)
        .and_then(|(nonce, ciphertext)| vault.open(&id, &nonce, &ciphertext))
        .and_then(|plain| serde_json::from_slice(&plain).map_err(|_| StorageError::Decrypt));
    match secrets {
        Ok(secrets) => {
            restore_secrets(&mut spec, secrets);
            Ok((spec, false))
        }
        Err(StorageError::Decrypt) => Ok((spec, true)),
        // Kasaya erişilemiyorsa boş alan döndürmek, kaydedilince sırrı siler.
        Err(error) => Err(error),
    }
}

/// Hiçbir kaydın başvurmadığı sırları siler.
pub(crate) fn delete_orphan_secrets(connection: &Connection) -> Result<(), StorageError> {
    connection.execute(
        "DELETE FROM secrets WHERE id NOT IN (
             SELECT secret_id FROM variables WHERE secret_id IS NOT NULL
             UNION ALL
             SELECT json_extract(spec_json, '$.secret_id') FROM requests
              WHERE json_extract(spec_json, '$.secret_id') IS NOT NULL
             UNION ALL
             SELECT json_extract(draft_json, '$.secret_id') FROM tabs
              WHERE json_extract(draft_json, '$.secret_id') IS NOT NULL
             UNION ALL
             SELECT json_extract(value, '$.secret_id') FROM settings
              WHERE key = 'ai' AND json_extract(value, '$.secret_id') IS NOT NULL
         )",
        [],
    )?;
    Ok(())
}

pub(crate) fn encode_docs(docs: Option<&RequestDocs>) -> Result<Option<String>, StorageError> {
    docs.map(|docs| serde_json::to_string(docs).map_err(invalid))
        .transpose()
}

/// Belge yalnızca gösterim içindir; okunamıyorsa istek belgesiz açılır.
pub(crate) fn decode_docs(json: Option<&str>) -> Option<RequestDocs> {
    serde_json::from_str(json?).ok()
}

fn invalid(error: serde_json::Error) -> StorageError {
    // Hata metni alan değerini içerebilir; yalnızca konumu yazılır.
    StorageError::InvalidSpec(tr!(
        "satır {}, sütun {}",
        "line {}, column {}",
        error.line(),
        error.column()
    ))
}
