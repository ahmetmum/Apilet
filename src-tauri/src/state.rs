use std::path::Path;
use std::sync::Arc;

use client_core::{AppError, ErrorCode};
use client_storage::{Database, StorageError, SystemKeyStore};

pub struct AppState {
    /// Hata, seçili dilde yazılabilsin diye metne istendiğinde çevrilir.
    database: Result<Arc<Database>, StorageError>,
}

impl AppState {
    pub fn open(path: &Path) -> Self {
        Self {
            database: Database::open(path, Box::new(SystemKeyStore::new(path))).map(Arc::new),
        }
    }

    pub fn database(&self) -> Result<Arc<Database>, AppError> {
        match &self.database {
            Ok(database) => Ok(database.clone()),
            Err(error) => Err(AppError::new(ErrorCode::Storage, error.to_string())),
        }
    }
}
