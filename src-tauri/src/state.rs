use std::path::{Path, PathBuf};
use std::sync::Arc;

use client_core::AppError;
use client_storage::{Database, KeyStore, Storage, SystemKeyStore};

pub struct AppState {
    pub storage: Arc<Storage>,
}

impl AppState {
    pub fn open(folder: PathBuf) -> Self {
        let keys = |path: &Path| Box::new(SystemKeyStore::new(path)) as Box<dyn KeyStore>;
        Self {
            storage: Arc::new(Storage::open(folder, keys)),
        }
    }

    pub fn database(&self) -> Result<Arc<Database>, AppError> {
        self.storage.database()
    }
}
