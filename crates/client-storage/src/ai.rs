//! Model sunucusunun ayarları; erişim anahtarı `secrets` tablosunda şifreli durur.

use client_core::ai::AiSettings;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::spec::delete_orphan_secrets;
use crate::{Database, StorageError};

/// `delete_orphan_secrets` de bu adı kullanır.
const AI: &str = "ai";

#[derive(Serialize, Deserialize)]
struct Stored {
    url: String,
    model: String,
    verify_tls: bool,
    secret_id: Option<String>,
}

impl Database {
    /// Kayıtlı model sunucusu; girilmediyse `None`. Anahtarın kendisini taşımaz.
    pub fn ai_settings(&self) -> Result<Option<AiSettings>, StorageError> {
        Ok(self.stored_ai()?.map(|stored| AiSettings {
            url: stored.url,
            model: stored.model,
            verify_tls: stored.verify_tls,
            has_key: stored.secret_id.is_some(),
            key: None,
        }))
    }

    /// Kaydeder; adres boşsa ayarı ve anahtarı siler.
    pub fn set_ai_settings(&self, settings: AiSettings) -> Result<(), StorageError> {
        let old = self.stored_ai()?.and_then(|stored| stored.secret_id);
        let key = settings.key.as_deref().map(str::trim);
        let sealed = match key.filter(|key| !key.is_empty()) {
            Some(key) => {
                let id = Uuid::now_v7().to_string();
                Some((id.clone(), self.vault().seal(&id, key.as_bytes())?))
            }
            None => None,
        };
        let secret_id = match &sealed {
            Some((id, _)) => Some(id.clone()),
            None => old.filter(|_| settings.has_key),
        };
        let stored = Stored {
            url: settings.url.trim().to_owned(),
            model: settings.model.trim().to_owned(),
            verify_tls: settings.verify_tls,
            secret_id,
        };
        let json = if stored.url.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&stored).map_err(|_| StorageError::Decrypt)?)
        };
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            transaction.execute("DELETE FROM settings WHERE key = ?1", [AI])?;
            if let Some(json) = json {
                if let Some((id, sealed)) = sealed {
                    transaction.execute(
                        "INSERT INTO secrets (id, nonce, ciphertext) VALUES (?1, ?2, ?3)",
                        (id, sealed.nonce, sealed.ciphertext),
                    )?;
                }
                transaction.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)",
                    (AI, json),
                )?;
            }
            delete_orphan_secrets(&transaction)?;
            transaction.commit()?;
            Ok(())
        })
    }

    /// Kayıtlı erişim anahtarı.
    pub fn ai_key(&self) -> Result<Option<String>, StorageError> {
        let Some(id) = self.stored_ai()?.and_then(|stored| stored.secret_id) else {
            return Ok(None);
        };
        let (nonce, ciphertext): (Vec<u8>, Vec<u8>) = self
            .read(|connection| {
                Ok(connection
                    .query_row(
                        "SELECT nonce, ciphertext FROM secrets WHERE id = ?1",
                        [&id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?)
            })?
            .ok_or(StorageError::Decrypt)?;
        let plain = self.vault().open(&id, &nonce, &ciphertext)?;
        String::from_utf8(plain)
            .map(Some)
            .map_err(|_| StorageError::Decrypt)
    }

    /// Okunamayan kayıt, girilmemiş sayılır.
    fn stored_ai(&self) -> Result<Option<Stored>, StorageError> {
        let value = self.setting(AI)?;
        Ok(value.and_then(|value| serde_json::from_str(&value).ok()))
    }
}
