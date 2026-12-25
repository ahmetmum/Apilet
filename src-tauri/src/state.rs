use std::path::Path;
use std::sync::Arc;

use client_core::AppError;
use client_storage::{Database, SystemKeyStore};

pub struct AppState {
    database: Result<Arc<Database>, AppError>,
}

impl AppState {
    pub fn open(path: &Path) -> Self {
        Self {
            database: Database::open(path, Box::new(SystemKeyStore))
                .map(Arc::new)
                .map_err(AppError::from),
        }
    }

    pub fn database(&self) -> Result<Arc<Database>, AppError> {
        self.database.clone()
    }
}
