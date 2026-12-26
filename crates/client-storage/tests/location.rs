//! Veri klasörünün seçilmesi ve taşınması.

mod support;

use std::fs;
use std::path::Path;

use client_core::ThemePreference;
use client_core::ai::AiSettings;
use client_storage::{KeyStore, Storage, StorageError};
use support::MemoryKeys;

fn keys(_: &Path) -> Box<dyn KeyStore> {
    let keys = MemoryKeys::default();
    keys.save(&[42; 32]).unwrap();
    Box::new(keys)
}

struct Setup {
    _root: tempfile::TempDir,
    default: std::path::PathBuf,
    target: std::path::PathBuf,
}

fn setup() -> Setup {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("Veri Klasörü");
    fs::create_dir(&target).unwrap();
    Setup {
        default: root.path().join("varsayilan"),
        target,
        _root: root,
    }
}

impl Setup {
    fn open(&self) -> Storage {
        Storage::open(self.default.clone(), keys)
    }
}

fn set_theme(storage: &Storage, theme: ThemePreference) {
    storage.database().unwrap().set_theme(theme).unwrap();
}

fn theme(storage: &Storage) -> ThemePreference {
    storage.database().unwrap().theme().unwrap()
}

fn old_copies(folder: &Path) -> usize {
    fs::read_dir(folder)
        .unwrap()
        .filter(|file| {
            let name = file.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("apilet-old-")
        })
        .count()
}

#[test]
fn data_moves_and_is_found_on_the_next_start() {
    let setup = setup();
    let storage = setup.open();
    set_theme(&storage, ThemePreference::Dark);
    storage
        .database()
        .unwrap()
        .set_ai_settings(AiSettings {
            url: "http://model/v1".into(),
            model: "m".into(),
            verify_tls: true,
            has_key: false,
            key: Some("anahtar".into()),
        })
        .unwrap();
    fs::create_dir_all(setup.default.join("bodies")).unwrap();
    fs::write(setup.default.join("master.key"), "k").unwrap();

    assert!(!storage.inspect(&setup.target).unwrap().has_data);
    storage.change_folder(&setup.target).unwrap();
    assert_eq!(theme(&storage), ThemePreference::Dark);
    assert_eq!(fs::read(setup.target.join("master.key")).unwrap(), b"k");
    assert!(!setup.target.join("apilet-copy.tmp").exists());
    // Eski veritabanı silinmez, ama eski adıyla da durmaz.
    assert_eq!(old_copies(&setup.default), 1);
    assert!(!setup.default.join("apilet.db").exists());

    set_theme(&storage, ThemePreference::Light);
    drop(storage);
    let storage = setup.open();
    assert_eq!(theme(&storage), ThemePreference::Light);
    let key = storage.database().unwrap().ai_key().unwrap();
    assert_eq!(key.as_deref(), Some("anahtar"));

    // Varsayılana dönünce son veriler gelir, eskiler değil.
    storage.change_folder(&setup.default).unwrap();
    assert_eq!(theme(&storage), ThemePreference::Light);
    let folders = storage.folders().unwrap();
    assert_eq!(folders.current, folders.default);
    assert!(!setup.default.join("data-folder.txt").exists());
}

#[test]
fn existing_data_is_opened_and_never_overwritten() {
    let setup = setup();
    drop(support::open(&setup.target.join("apilet.db")).unwrap());
    let storage = setup.open();
    set_theme(&storage, ThemePreference::Dark);

    assert!(storage.inspect(&setup.target).unwrap().has_data);
    storage.change_folder(&setup.target).unwrap();
    assert_eq!(theme(&storage), ThemePreference::System);
    storage.change_folder(&setup.default).unwrap();
    assert_eq!(theme(&storage), ThemePreference::Dark);
    assert_eq!(old_copies(&setup.default) + old_copies(&setup.target), 0);
}

#[test]
fn missing_folder_is_reported_and_can_be_replaced() {
    let setup = setup();
    let storage = setup.open();
    set_theme(&storage, ThemePreference::Dark);
    storage.change_folder(&setup.target).unwrap();
    drop(storage);
    let unplugged = setup.target.with_file_name("cikarildi");
    fs::rename(&setup.target, &unplugged).unwrap();

    let storage = setup.open();
    let error = storage.database().err().unwrap();
    assert!(error.message.contains("Veri Klasörü"), "{}", error.message);
    assert!(!setup.default.join("apilet.db").exists());
    assert!(!storage.folders().unwrap().current.has_data);
    storage.change_folder(&unplugged).unwrap();
    assert_eq!(theme(&storage), ThemePreference::Dark);
}

#[test]
fn failed_move_keeps_the_old_data_and_cleans_up() {
    let setup = setup();
    let storage = setup.open();
    set_theme(&storage, ThemePreference::Dark);

    // Hedefte başka bir anahtar var.
    fs::write(setup.target.join("master.key"), "başka").unwrap();
    let error = storage.change_folder(&setup.target);
    assert!(matches!(error, Err(StorageError::OtherKey)));
    fs::remove_file(setup.target.join("master.key")).unwrap();

    // Veritabanını başka bir pencere kullanıyor.
    #[cfg(windows)]
    {
        let other = setup.open();
        let error = storage.change_folder(&setup.target);
        assert!(matches!(error, Err(StorageError::OpenElsewhere)));
        assert!(!setup.target.join("apilet.db").exists());
        assert!(!setup.default.join("data-folder.txt").exists());
        drop(other);
    }

    for folder in [Path::new("goreli"), &setup.target.join("yok")] {
        let error = storage.change_folder(folder);
        assert!(matches!(error, Err(StorageError::InvalidFolder)));
    }
    assert_eq!(theme(&storage), ThemePreference::Dark);
    storage.change_folder(&setup.target).unwrap();
    assert_eq!(theme(&storage), ThemePreference::Dark);
}

#[test]
fn unreadable_database_is_not_replaced_with_an_empty_one() {
    let setup = setup();
    fs::create_dir(&setup.default).unwrap();
    fs::write(setup.default.join("apilet.db"), "bozuk veri".repeat(200)).unwrap();
    let storage = setup.open();
    assert!(storage.database().is_err());
    assert!(storage.change_folder(&setup.target).is_err());
    assert!(!setup.target.join("apilet.db").exists());
    assert!(storage.database().is_err());
}
