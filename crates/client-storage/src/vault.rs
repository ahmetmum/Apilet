//! Sırların AES-256-GCM ile şifrelenmesi. Ana anahtar işletim sisteminin kasasındadır.

use client_core::language::text;
use client_core::tr;
use std::sync::{Mutex, PoisonError};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};

use crate::StorageError;

pub type MasterKey = [u8; 32];
const NONCE_SIZE: usize = 12;

/// Ana anahtarın saklandığı yer.
pub trait KeyStore: Send + Sync {
    /// Anahtar hiç oluşturulmadıysa `None`; kasaya erişilemiyorsa hata döner.
    fn load(&self) -> Result<Option<MasterKey>, StorageError>;
    fn save(&self, key: &MasterKey) -> Result<(), StorageError>;
}

/// Windows Credential Manager, Linux'ta Secret Service.
pub struct SystemKeyStore;

impl SystemKeyStore {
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
}

fn key_error(error: keyring::Error) -> StorageError {
    // Hata nesnesi kasadaki veriyi taşıyabilir; yalnızca türü yazılır.
    StorageError::KeyStore(match error {
        keyring::Error::NoStorageAccess(_) => text("erişim reddedildi", "access denied").into(),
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
}

impl Vault {
    pub fn new(store: Box<dyn KeyStore>) -> Self {
        Self {
            store,
            cipher: Mutex::new(None),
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
            let key = match self.store.load()? {
                Some(key) => Some(key),
                None if create => {
                    self.store.save(&random()?)?;
                    // Aynı anda açılan ikinci uygulama da yazmış olabilir; kasadaki geçerlidir.
                    self.store.load()?
                }
                None => None,
            };
            *cached = key.map(|key| Aes256Gcm::new(&Key::<Aes256Gcm>::from(key)));
        }
        Ok(cached.clone())
    }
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
        let vault = Vault::new(Box::new(store.clone()));
        let first = vault.seal("a", b"gizli").unwrap();
        let second = vault.seal("a", b"gizli").unwrap();
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.ciphertext, second.ciphertext);
        // Yeniden açılan uygulama aynı anahtarla çözer.
        let reopened = Vault::new(Box::new(store));
        let plain = reopened.open("a", &first.nonce, &first.ciphertext);
        assert_eq!(plain.unwrap(), b"gizli");
    }

    #[test]
    fn rejects_other_context_key_and_tampering() {
        let vault = Vault::new(Box::new(Memory::default()));
        let mut sealed = vault.seal("a", b"gizli").unwrap();
        assert!(vault.open("b", &sealed.nonce, &sealed.ciphertext).is_err());
        let other = Vault::new(Box::new(Memory::default()));
        assert!(other.open("a", &sealed.nonce, &sealed.ciphertext).is_err());
        sealed.ciphertext[0] ^= 1;
        assert!(vault.open("a", &sealed.nonce, &sealed.ciphertext).is_err());
    }

    #[test]
    fn unreadable_store_is_never_overwritten() {
        let vault = Vault::new(Box::new(Broken));
        assert!(matches!(
            vault.seal("a", b"x"),
            Err(StorageError::KeyStore(_))
        ));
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
