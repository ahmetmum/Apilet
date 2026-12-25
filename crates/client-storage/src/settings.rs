use client_core::ThemePreference;
use rusqlite::OptionalExtension;

use crate::{Database, StorageError};

const THEME: &str = "theme";

impl Database {
    /// Kayıtlı tema; kayıt yoksa veya tanınmıyorsa sistem teması.
    pub fn theme(&self) -> Result<ThemePreference, StorageError> {
        let stored = self.setting(THEME)?;
        Ok(stored
            .as_deref()
            .and_then(ThemePreference::parse)
            .unwrap_or_default())
    }

    pub fn set_theme(&self, theme: ThemePreference) -> Result<(), StorageError> {
        self.set_setting(THEME, theme.as_str())
    }

    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        self.read(|connection| {
            Ok(connection
                .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                    row.get(0)
                })
                .optional()?)
        })
    }

    pub(crate) fn set_setting(&self, key: &'static str, value: &str) -> Result<(), StorageError> {
        let value = value.to_owned();
        self.write(move |connection| {
            connection.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (key, value),
            )?;
            Ok(())
        })
    }
}
