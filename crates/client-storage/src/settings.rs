use client_core::{Language, ThemePreference, WindowState};
use rusqlite::OptionalExtension;

use crate::{Database, StorageError};

const THEME: &str = "theme";
const LANGUAGE: &str = "language";
const WINDOW: &str = "window";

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

    /// Kayıtlı dil; henüz seçilmediyse veya tanınmıyorsa `None`.
    pub fn language(&self) -> Result<Option<Language>, StorageError> {
        let stored = self.setting(LANGUAGE)?;
        Ok(stored.as_deref().and_then(Language::parse))
    }

    pub fn set_language(&self, language: Language) -> Result<(), StorageError> {
        self.set_setting(LANGUAGE, language.as_str())
    }

    /// Pencerenin son hali; kayıt yoksa veya bozuksa `None`.
    pub fn window(&self) -> Result<Option<WindowState>, StorageError> {
        let stored = self.setting(WINDOW)?;
        Ok(stored.as_deref().and_then(WindowState::parse))
    }

    pub fn set_window(&self, window: WindowState) -> Result<(), StorageError> {
        self.set_setting(WINDOW, &window.encode())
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
