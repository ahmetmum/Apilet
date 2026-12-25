use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::StorageError;
use crate::migrations::{MIGRATIONS, migrate};
use crate::spec::delete_orphan_secrets;
use crate::vault::{KeyStore, Vault};

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Bütün yazmalar tek bir thread'den, okumalar ayrı bir bağlantıdan geçer.
///
/// Çağrılar bloklar; async koddan `spawn_blocking` ile kullanılmalıdır.
pub struct Database {
    jobs: Option<mpsc::Sender<Job>>,
    writer: Option<JoinHandle<()>>,
    reader: Mutex<Connection>,
    vault: Vault,
    /// Şifreli yanıt gövdelerinin klasörü.
    bodies: PathBuf,
    bodies_lock: Mutex<()>,
}

impl Database {
    /// Veritabanını açar, gerekirse oluşturur ve şemayı günceller.
    pub fn open(path: &Path, keys: Box<dyn KeyStore>) -> Result<Self, StorageError> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut connection = connect(path)?;
        connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        migrate(&mut connection, MIGRATIONS)?;
        delete_orphan_secrets(&connection)?;

        let encrypted: bool = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM secrets)
                 OR EXISTS (SELECT 1 FROM history WHERE body_path IS NOT NULL)",
            [],
            |row| row.get(0),
        )?;

        let reader = connect(path)?;
        reader.pragma_update(None, "query_only", true)?;

        let (jobs, queue) = mpsc::channel::<Job>();
        let writer = thread::Builder::new()
            .name("db-writer".into())
            .spawn(move || {
                for job in queue {
                    job(&mut connection);
                }
            })?;
        let database = Self {
            jobs: Some(jobs),
            writer: Some(writer),
            reader: Mutex::new(reader),
            vault: Vault::new(keys, encrypted),
            bodies: path.with_file_name("bodies"),
            bodies_lock: Mutex::new(()),
        };
        database.delete_orphan_bodies()?;
        Ok(database)
    }

    pub(crate) fn vault(&self) -> &Vault {
        &self.vault
    }

    pub(crate) fn bodies(&self) -> &Path {
        &self.bodies
    }

    pub(crate) fn lock_bodies(&self) -> MutexGuard<'_, ()> {
        self.bodies_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn read<T>(
        &self,
        query: impl FnOnce(&Connection) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        query(&self.reader.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// İşi yazıcı thread'inde çalıştırır ve sonucunu bekler.
    pub fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T, StorageError> + Send + 'static,
    ) -> Result<T, StorageError> {
        let (reply, result) = mpsc::channel();
        let job: Job = Box::new(move |connection| {
            // Bekleyen taraf vazgeçmişse sonuç önemsizdir.
            let _ = reply.send(work(connection));
        });
        self.jobs
            .as_ref()
            .ok_or(StorageError::WriterStopped)?
            .send(job)
            .map_err(|_| StorageError::WriterStopped)?;
        result.recv().map_err(|_| StorageError::WriterStopped)?
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        // Kanal kapanınca yazıcı kuyruğu bitirip çıkar.
        drop(self.jobs.take());
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn connect(path: &Path) -> Result<Connection, StorageError> {
    let connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    Ok(connection)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}
