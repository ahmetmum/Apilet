use std::path::Path;
use std::sync::{Arc, Mutex};

use client_storage::{Database, KeyStore, MasterKey, StorageError};

/// Bütün testlerde aynı anahtarı veren kasa; yeniden açılışta sırlar çözülebilir.
#[derive(Default, Clone)]
pub struct MemoryKeys(Arc<Mutex<Option<MasterKey>>>);

impl KeyStore for MemoryKeys {
    fn load(&self) -> Result<Option<MasterKey>, StorageError> {
        Ok(*self.0.lock().unwrap())
    }

    fn save(&self, key: &MasterKey) -> Result<(), StorageError> {
        *self.0.lock().unwrap() = Some(*key);
        Ok(())
    }
}

pub fn open(path: &Path) -> Result<Database, StorageError> {
    let keys = MemoryKeys::default();
    keys.save(&[42; 32])?;
    Database::open(path, Box::new(keys))
}
