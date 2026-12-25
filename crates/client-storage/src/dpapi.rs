//! Credential Manager kapalıysa ana anahtarı kullanıcı hesabına bağlı şifreleyip dosyada tutar.
//!
//! Dosyayı yalnızca aynı Windows kullanıcısı çözebilir; yönetici yetkisi gerekmez.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use client_core::tr;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

use crate::StorageError;
use crate::vault::{KeyStore, MasterKey};

pub(crate) struct ProtectedFile {
    pub path: PathBuf,
}

impl ProtectedFile {
    fn error(&self, reason: impl std::fmt::Display) -> StorageError {
        let path = self.path.display();
        StorageError::KeyStore(tr!(
            "anahtar dosyası kullanılamadı ({path}): {reason}",
            "the key file could not be used ({path}): {reason}"
        ))
    }
}

impl KeyStore for ProtectedFile {
    fn load(&self) -> Result<Option<MasterKey>, StorageError> {
        let sealed = match fs::read(&self.path) {
            Ok(sealed) => sealed,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(self.error(error)),
        };
        let plain = convert(&sealed, false).map_err(|error| self.error(error.message()))?;
        let key = plain.try_into().map_err(|_| StorageError::Decrypt)?;
        Ok(Some(key))
    }

    fn save(&self, key: &MasterKey) -> Result<(), StorageError> {
        let sealed = convert(key, true).map_err(|error| self.error(error.message()))?;
        // Yarım yazılmış bir anahtar dosyası kalmasın diye önce geçici ada yazılır.
        let temporary = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, sealed)
            .and_then(|()| fs::rename(&temporary, &self.path))
            .map_err(|error| self.error(error))
    }
}

fn convert(input: &[u8], protect: bool) -> windows::core::Result<Vec<u8>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `source` çağrı boyunca yaşar ve yalnızca okunur. Başarılı çağrı `output`
    // alanını `LocalAlloc` ile ayırır; içeriği kopyalanıp bir kez bırakılır.
    unsafe {
        if protect {
            CryptProtectData(
                &source,
                PCWSTR::null(),
                None,
                None,
                None,
                flags,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(&source, None, None, None, None, flags, &mut output)?;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_encrypted_and_a_damaged_file_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("master.key");
        let store = ProtectedFile { path: path.clone() };
        assert!(store.load().unwrap().is_none());
        store.save(&[7; 32]).unwrap();
        assert_eq!(store.load().unwrap(), Some([7; 32]));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);

        let mut sealed = fs::read(&path).unwrap();
        assert!(!sealed.windows(8).any(|window| window == [7; 8]));
        *sealed.last_mut().unwrap() ^= 1;
        fs::write(&path, sealed).unwrap();
        assert!(matches!(store.load(), Err(StorageError::KeyStore(_))));
    }
}
