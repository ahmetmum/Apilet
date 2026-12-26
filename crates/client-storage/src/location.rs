//! Veri klasörünün seçimi ve taşınması.
//!
//! Seçilen klasörün yolu, her zaman yerinde duran varsayılan klasördeki küçük bir dosyadadır.

use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use client_core::AppError;
use client_core::data_folder::{DataFolder, DataFolders};

use crate::database::now_ms;
use crate::vault::{KEY_FILE, KeyStore};
use crate::{Database, StorageError};

const DATABASE: &str = "apilet.db";
const POINTER: &str = "data-folder.txt";
/// Yarım kalan kopya bu adla durur; veritabanı sanılmaz.
const PARTIAL: &str = "apilet-copy.tmp";
const BODIES: &str = "bodies";
/// Taşımadan önce süren veritabanı işlerinin bitmesi için beklenen süre.
const IDLE_WAIT: Duration = Duration::from_secs(10);

type Opened = Result<Arc<Database>, StorageError>;
type Keys = fn(&Path) -> Box<dyn KeyStore>;

/// Açık veritabanı ve bulunduğu klasör. Veritabanı açılamasa da başka klasör seçilebilir.
pub struct Storage {
    default: PathBuf,
    keys: Keys,
    /// Hata, seçili dilde yazılabilsin diye metne istendiğinde çevrilir.
    database: Mutex<Opened>,
}

impl Storage {
    pub fn open(default: PathBuf, keys: Keys) -> Self {
        let storage = Self {
            default,
            keys,
            database: Mutex::new(Err(StorageError::Moving)),
        };
        let opened = storage.open_current();
        *storage.slot() = opened;
        storage
    }

    pub fn database(&self) -> Result<Arc<Database>, AppError> {
        match &*self.slot() {
            Ok(database) => Ok(database.clone()),
            Err(error) => Err(AppError::new(
                client_core::ErrorCode::Storage,
                error.to_string(),
            )),
        }
    }

    pub fn folders(&self) -> Result<DataFolders, StorageError> {
        Ok(DataFolders {
            current: describe(&self.current()?),
            default: describe(&self.default),
        })
    }

    /// Seçilen klasörün kullanılabilir olduğunu denetler; hiçbir şeyi değiştirmez.
    pub fn inspect(&self, folder: &Path) -> Result<DataFolder, StorageError> {
        check(folder)?;
        Ok(describe(folder))
    }

    /// Klasörde veritabanı varsa onu açar, yoksa bütün verileri oraya taşır.
    ///
    /// Eski veritabanı silinmez; adı değiştirilip yerinde bırakılır.
    pub fn change_folder(&self, target: &Path) -> Result<(), StorageError> {
        if !same(target, &self.default) {
            check(target)?;
        }
        let current = self.current()?;
        let old = {
            let mut slot = self.slot();
            if matches!(*slot, Err(StorageError::Moving)) {
                return Err(StorageError::Moving);
            }
            if slot.is_ok() && same(target, &current) {
                return Ok(());
            }
            // Taşıma sürerken gelen işler beklemez, açık hata alır.
            std::mem::replace(&mut *slot, Err(StorageError::Moving))
        };
        let (state, result) = self.switch(old, &current, target);
        *self.slot() = state;
        result
    }

    fn switch(
        &self,
        old: Opened,
        current: &Path,
        target: &Path,
    ) -> (Opened, Result<(), StorageError>) {
        let old = match old {
            Err(_) if has_data(current) && !has_data(target) => {
                // Taşınacak veri var ama açılamamıştı; boş bir veritabanına sessizce geçilmez.
                match self.open_at(current) {
                    Ok(database) => Ok(database),
                    Err(error) => return (self.open_current(), Err(error)),
                }
            }
            old => old,
        };
        match old {
            Ok(database) if !has_data(target) => self.relocate(database, current, target),
            old => match self.open_at(target) {
                Ok(new) => match self.remember(target) {
                    Ok(()) => (Ok(new), Ok(())),
                    Err(error) => (old, Err(error)),
                },
                Err(error) => (old, Err(error)),
            },
        }
    }

    fn relocate(
        &self,
        database: Arc<Database>,
        current: &Path,
        target: &Path,
    ) -> (Opened, Result<(), StorageError>) {
        // Yeni iş alınmıyor; sürenler biterse kopyadan sonra eskiye yazılan veri kalmaz.
        let deadline = Instant::now() + IDLE_WAIT;
        while Arc::strong_count(&database) > 1 {
            if Instant::now() > deadline {
                return (Ok(database), Err(StorageError::Busy));
            }
            thread::sleep(Duration::from_millis(20));
        }
        let mut created = Vec::new();
        if let Err(error) = copy(&database, current, target, &mut created) {
            discard(&created);
            return (Ok(database), Err(error));
        }
        drop(database);
        match self.adopt(current, target) {
            Ok(new) => (Ok(new), Ok(())),
            Err(error) => {
                discard(&created);
                (self.open_at(current), Err(error))
            }
        }
    }

    /// Kopyaya geçer. Uygulama hangi adımda kapanırsa kapansın veriler bulunabilir kalır.
    fn adopt(&self, current: &Path, target: &Path) -> Opened {
        let new = self.open_at(target)?;
        self.remember(target)?;
        // Eski ad boşalmazsa bu klasöre geri dönüldüğünde eski veriler açılırdı. Windows'ta ad,
        // dosyayı başka bir Apilet penceresi kullanıyorsa değiştirilemez.
        let retired = current.join(format!("apilet-old-{}.db", now_ms()));
        if fs::rename(current.join(DATABASE), retired).is_err() {
            self.remember(current)?;
            return Err(StorageError::OpenElsewhere);
        }
        Ok(new)
    }

    fn slot(&self) -> MutexGuard<'_, Opened> {
        self.database.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open_current(&self) -> Opened {
        let folder = self.current()?;
        // Sürücü takılı değilken boş bir veritabanı oluşturmak veriler silinmiş gibi gösterirdi.
        if !same(&folder, &self.default) && !has_data(&folder) {
            return Err(StorageError::FolderMissing(folder.display().to_string()));
        }
        self.open_at(&folder)
    }

    fn open_at(&self, folder: &Path) -> Opened {
        let path = folder.join(DATABASE);
        Database::open(&path, (self.keys)(&path)).map(Arc::new)
    }

    fn current(&self) -> Result<PathBuf, StorageError> {
        match fs::read_to_string(self.default.join(POINTER)) {
            Ok(path) if !path.trim().is_empty() => Ok(PathBuf::from(path.trim())),
            Ok(_) => Ok(self.default.clone()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(self.default.clone()),
            Err(error) => Err(error.into()),
        }
    }

    fn remember(&self, folder: &Path) -> Result<(), StorageError> {
        let pointer = self.default.join(POINTER);
        if same(folder, &self.default) {
            return match fs::remove_file(pointer) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            };
        }
        let path = folder.to_str().ok_or(StorageError::InvalidFolder)?;
        fs::create_dir_all(&self.default)?;
        let partial = pointer.with_extension("tmp");
        fs::write(&partial, path)?;
        fs::rename(partial, pointer)?;
        Ok(())
    }
}

fn describe(folder: &Path) -> DataFolder {
    DataFolder {
        path: folder.display().to_string(),
        has_data: has_data(folder),
    }
}

fn has_data(folder: &Path) -> bool {
    folder.join(DATABASE).is_file()
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn check(folder: &Path) -> Result<(), StorageError> {
    if !folder.is_absolute() || !folder.is_dir() || folder.ends_with(BODIES) {
        return Err(StorageError::InvalidFolder);
    }
    // Harf verilmiş ağ sürücüsü de gerçek yolunda sunucu adı taşır.
    let real = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    if [folder, &real].into_iter().any(is_network) {
        return Err(StorageError::NetworkFolder);
    }
    Ok(())
}

fn is_network(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// Oluşturduğu dosyaları `created` listesine ekler. Veritabanı en son yerine konur.
fn copy(
    database: &Database,
    current: &Path,
    target: &Path,
    created: &mut Vec<PathBuf>,
) -> Result<(), StorageError> {
    // Hedefte kalmış başka bir anahtar, taşınan sırları okunamaz yapardı.
    let key = read_if_exists(&current.join(KEY_FILE))?;
    let target_key = read_if_exists(&target.join(KEY_FILE))?;
    if target_key.is_some() && target_key != key {
        return Err(StorageError::OtherKey);
    }
    if let (Some(key), None) = (key, target_key) {
        created.push(target.join(KEY_FILE));
        fs::write(target.join(KEY_FILE), key)?;
    }

    let bodies = current.join(BODIES);
    if bodies.is_dir() {
        let copies = target.join(BODIES);
        fs::create_dir_all(&copies)?;
        for file in fs::read_dir(bodies)? {
            let file = file?;
            let copy = copies.join(file.file_name());
            if file.file_type()?.is_file() && !copy.exists() {
                created.push(copy.clone());
                fs::copy(file.path(), copy)?;
            }
        }
    }

    let partial = target.join(PARTIAL);
    match fs::remove_file(&partial) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    created.push(partial.clone());
    let destination = partial
        .to_str()
        .ok_or(StorageError::InvalidFolder)?
        .to_owned();
    database.write(move |connection| {
        connection.execute("VACUUM INTO ?1", [destination])?;
        Ok(())
    })?;
    let copied = rusqlite::Connection::open(&partial)?;
    let state: String = copied.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    drop(copied);
    if state != "ok" {
        return Err(StorageError::BadCopy);
    }
    let path = target.join(DATABASE);
    created.extend([
        path.with_extension("db-wal"),
        path.with_extension("db-shm"),
        path.clone(),
    ]);
    fs::rename(partial, path)?;
    Ok(())
}

fn read_if_exists(path: &Path) -> Result<Option<Vec<u8>>, StorageError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Başarısız taşımanın kendi oluşturduğu dosyaları geri alır.
fn discard(created: &[PathBuf]) {
    for file in created {
        let _ = fs::remove_file(file);
    }
}
