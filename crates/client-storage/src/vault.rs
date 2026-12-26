//! Sırların AES-256-GCM ile şifrelenmesi. Ana anahtar işletim sisteminin kasasındadır;
//! Windows'ta kasa kapalıysa DPAPI ile şifrelenmiş dosyadadır.

use client_core::language::text;
use client_core::tr;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};

use crate::StorageError;

pub type MasterKey = [u8; 32];
const NONCE_SIZE: usize = 12;
/// Kasa kapalıyken anahtarın yazıldığı dosya; veritabanının yanındadır.
pub(crate) const KEY_FILE: &str = "master.key";

/// Ana anahtarın saklandığı yer.
pub trait KeyStore: Send + Sync {
    /// Anahtar hiç oluşturulmadıysa `None`; kasaya erişilemiyorsa hata döner.
    fn load(&self) -> Result<Option<MasterKey>, StorageError>;
    fn save(&self, key: &MasterKey) -> Result<(), StorageError>;
    /// Kasa `KeyStoreDenied` verirse kullanılacak yer.
    fn fallback(&self) -> Option<&dyn KeyStore> {
        None
    }
}

/// Windows Credential Manager, Linux'ta Secret Service.
pub struct SystemKeyStore {
    #[cfg(windows)]
    file: crate::dpapi::ProtectedFile,
}

impl SystemKeyStore {
    /// Yedek anahtar dosyası veritabanının yanında durur.
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub fn new(database: &Path) -> Self {
        Self {
            #[cfg(windows)]
            file: crate::dpapi::ProtectedFile {
                path: database.with_file_name(KEY_FILE),
            },
        }
    }

    fn entry() -> Result<keyring::Entry, StorageError> {
        keyring::Entry::new("Apilet", "master-key").map_err(key_error)
    }
}

impl KeyStore for SystemKeyStore {
    fn load(&self) -> Result<Option<MasterKey>, StorageError> {
        match Self::entry()?.get_secret() {
            Ok(bytes) => bytes.try_into().map(Some).map_err(|_| {
                StorageError::KeyStore(
                    text("ana anahtar bozuk", "the master key is corrupted").into(),
                )
            }),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(key_error(error)),
        }
    }

    fn save(&self, key: &MasterKey) -> Result<(), StorageError> {
        Self::entry()?.set_secret(key).map_err(key_error)
    }

    #[cfg(windows)]
    fn fallback(&self) -> Option<&dyn KeyStore> {
        Some(&self.file)
    }
}

fn key_error(error: keyring::Error) -> StorageError {
    // Hata nesnesi kasadaki veriyi taşıyabilir; yalnızca türü yazılır.
    StorageError::KeyStore(match error {
        keyring::Error::NoStorageAccess(_) => return StorageError::KeyStoreDenied,
        keyring::Error::PlatformFailure(source) => source.to_string(),
        _ => text("beklenmeyen yanıt", "unexpected response").into(),
    })
}

pub(crate) struct Sealed {
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

pub(crate) struct Vault {
    store: Box<dyn KeyStore>,
    cipher: Mutex<Option<Aes256Gcm>>,
    /// Açılışta şifreli veri vardı; anahtarı erişilemeyen kasada olabilir.
    encrypted: bool,
}

impl Vault {
    pub fn new(store: Box<dyn KeyStore>, encrypted: bool) -> Self {
        Self {
            store,
            cipher: Mutex::new(None),
            encrypted,
        }
    }

    /// `context`, şifreli verinin başka bir kaydın yerine konmasını engeller.
    pub fn seal(&self, context: &str, plain: &[u8]) -> Result<Sealed, StorageError> {
        let nonce: [u8; NONCE_SIZE] = random()?;
        let ciphertext = self
            .cipher(true)?
            .ok_or(StorageError::Decrypt)?
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plain,
                    aad: context.as_bytes(),
                },
            )
            .map_err(|_| StorageError::Decrypt)?;
        Ok(Sealed {
            nonce: nonce.to_vec(),
            ciphertext,
        })
    }

    pub fn open(
        &self,
        context: &str,
        nonce: &[u8],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, StorageError> {
        let nonce: [u8; NONCE_SIZE] = nonce.try_into().map_err(|_| StorageError::Decrypt)?;
        self.cipher(false)?
            .ok_or(StorageError::Decrypt)?
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad: context.as_bytes(),
                },
            )
            .map_err(|_| StorageError::Decrypt)
    }

    /// Anahtarı ilk gereken anda yükler; `create` ise yoksa üretir.
    fn cipher(&self, create: bool) -> Result<Option<Aes256Gcm>, StorageError> {
        let mut cached = self.cipher.lock().unwrap_or_else(PoisonError::into_inner);
        if cached.is_none() {
            let key = self.key(create)?;
            *cached = key.map(|key| Aes256Gcm::new(&Key::<Aes256Gcm>::from(key)));
        }
        Ok(cached.clone())
    }

    fn key(&self, create: bool) -> Result<Option<MasterKey>, StorageError> {
        let fallback = self.store.fallback();
        // Bir kez yedeğe geçildiyse veri o anahtarla şifrelidir; kasa sonradan açılsa da değişmez.
        if let Some(key) = fallback.map(KeyStore::load).transpose()?.flatten() {
            return Ok(Some(key));
        }
        let result = match self.store.load() {
            Ok(None) if create => load_or_create(self.store.as_ref()),
            other => other,
        };
        match (result, fallback) {
            // Eski veri varken yeni anahtar üretmek onu çözülemez bırakır.
            (Err(StorageError::KeyStoreDenied), Some(fallback)) if create && !self.encrypted => {
                load_or_create(fallback)
            }
            (result, _) => result,
        }
    }
}

fn load_or_create(store: &dyn KeyStore) -> Result<Option<MasterKey>, StorageError> {
    store.save(&random()?)?;
    // Aynı anda açılan ikinci uygulama da yazmış olabilir; saklanan geçerlidir.
    store.load()
}

fn random<const N: usize>() -> Result<[u8; N], StorageError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| {
        StorageError::KeyStore(tr!(
            "rastgele sayı üretilemedi: {error}",
            "a random number could not be generated: {error}"
        ))
    })?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default, Clone)]
    struct Memory(Arc<Mutex<Option<MasterKey>>>);

    impl KeyStore for Memory {
        fn load(&self) -> Result<Option<MasterKey>, StorageError> {
            Ok(*self.0.lock().unwrap())
        }
        fn save(&self, key: &MasterKey) -> Result<(), StorageError> {
            *self.0.lock().unwrap() = Some(*key);
            Ok(())
        }
    }

    struct Broken;

    impl KeyStore for Broken {
        fn load(&self) -> Result<Option<MasterKey>, StorageError> {
            Err(StorageError::KeyStore("kapalı".into()))
        }
        fn save(&self, _: &MasterKey) -> Result<(), StorageError> {
            panic!("okunamayan kasanın üzerine yazılmamalı");
        }
    }

    #[test]
    fn round_trips_with_a_fresh_nonce() {
        let store = Memory::default();
        let vault = Vault::new(Box::new(store.clone()), false);
        let first = vault.seal("a", b"gizli").unwrap();
        let second = vault.seal("a", b"gizli").unwrap();
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.ciphertext, second.ciphertext);
        // Yeniden açılan uygulama aynı anahtarla çözer.
        let reopened = Vault::new(Box::new(store), false);
        let plain = reopened.open("a", &first.nonce, &first.ciphertext);
        assert_eq!(plain.unwrap(), b"gizli");
    }

    #[test]
    fn rejects_other_context_key_and_tampering() {
        let vault = Vault::new(Box::new(Memory::default()), false);
        let mut sealed = vault.seal("a", b"gizli").unwrap();
        assert!(vault.open("b", &sealed.nonce, &sealed.ciphertext).is_err());
        let other = Vault::new(Box::new(Memory::default()), false);
        assert!(other.open("a", &sealed.nonce, &sealed.ciphertext).is_err());
        sealed.ciphertext[0] ^= 1;
        assert!(vault.open("a", &sealed.nonce, &sealed.ciphertext).is_err());
    }

    #[test]
    fn unreadable_store_is_never_overwritten() {
        let vault = Vault::new(Box::new(Broken), false);
        assert!(matches!(
            vault.seal("a", b"x"),
            Err(StorageError::KeyStore(_))
        ));
    }

    #[derive(Default, Clone)]
    struct Denied(Memory);

    impl KeyStore for Denied {
        fn load(&self) -> Result<Option<MasterKey>, StorageError> {
            Err(StorageError::KeyStoreDenied)
        }
        fn save(&self, _: &MasterKey) -> Result<(), StorageError> {
            Err(StorageError::KeyStoreDenied)
        }
        fn fallback(&self) -> Option<&dyn KeyStore> {
            Some(&self.0)
        }
    }

    #[test]
    fn denied_store_uses_the_fallback() {
        let store = Denied::default();
        let sealed = Vault::new(Box::new(store.clone()), false)
            .seal("a", b"gizli")
            .unwrap();
        // Yeniden açılışta artık şifreli veri vardır; anahtar yedekten gelir.
        let reopened = Vault::new(Box::new(store), true);
        let plain = reopened.open("a", &sealed.nonce, &sealed.ciphertext);
        assert_eq!(plain.unwrap(), b"gizli");
        assert!(reopened.seal("b", b"x").is_ok());
    }

    #[test]
    fn denied_store_with_old_data_does_not_create_a_new_key() {
        let store = Denied::default();
        let vault = Vault::new(Box::new(store.clone()), true);
        assert!(matches!(
            vault.seal("a", b"x"),
            Err(StorageError::KeyStoreDenied)
        ));
        assert!(store.0.load().unwrap().is_none());
    }

    /// Kullanıcının gerçek kasasına geçici bir kayıt yazıp siler.
    #[cfg(windows)]
    #[test]
    fn windows_credential_store_works() {
        let entry = keyring::Entry::new("Apilet-Test", "gecici").unwrap();
        entry.set_secret(&[7; 32]).unwrap();
        assert_eq!(entry.get_secret().unwrap(), [7; 32]);
        entry.delete_credential().unwrap();
        assert!(matches!(entry.get_secret(), Err(keyring::Error::NoEntry)));
    }
}
