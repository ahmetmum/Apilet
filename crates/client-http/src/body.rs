use client_core::language::text;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::{Mutex, PoisonError};

use client_core::response::{BodyChunk, BodyKind};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

use crate::json;

/// Bundan büyük gövdeler geçici dosyada tutulur ve JSON olarak biçimlendirilmez.
pub(crate) const MEMORY_LIMIT: usize = 1024 * 1024;
/// Arayüze tek seferde geçen en büyük parça.
pub(crate) const CHUNK_SIZE: usize = 256 * 1024;

/// Gelen parçaları önce bellekte, sınır aşılınca geçici dosyada biriktirir.
#[derive(Default)]
pub(crate) struct BodyWriter {
    memory: Vec<u8>,
    file: Option<File>,
    len: u64,
}

impl BodyWriter {
    pub fn write(&mut self, chunk: &[u8]) -> io::Result<()> {
        self.len += chunk.len() as u64;
        if self.memory.len() + chunk.len() > MEMORY_LIMIT {
            self.spill()?;
        }
        if chunk.len() > MEMORY_LIMIT {
            return self.file()?.write_all(chunk);
        }
        self.memory.extend_from_slice(chunk);
        Ok(())
    }

    /// Dosyanın adı yoktur; uygulama çökse bile işletim sistemi siler.
    fn file(&mut self) -> io::Result<&mut File> {
        if self.file.is_none() {
            self.file = Some(tempfile::tempfile()?);
        }
        self.file.as_mut().ok_or_else(|| {
            io::Error::other(text("geçici dosya yok", "the temporary file is missing"))
        })
    }

    fn spill(&mut self) -> io::Result<()> {
        let pending = std::mem::take(&mut self.memory);
        self.file()?.write_all(&pending)
    }

    pub fn finish(mut self, content_type: Option<&str>) -> io::Result<StoredBody> {
        let data = if self.file.is_some() {
            self.spill()?;
            Data::File(Mutex::new(self.file.take().ok_or_else(|| {
                io::Error::other(text("geçici dosya yok", "the temporary file is missing"))
            })?))
        } else {
            Data::Memory(self.memory)
        };
        StoredBody::new(data, self.len, content_type)
    }
}

enum Data {
    Memory(Vec<u8>),
    File(Mutex<File>),
}

pub(crate) struct StoredBody {
    data: Data,
    len: u64,
    encoding: &'static Encoding,
    kind: BodyKind,
}

impl StoredBody {
    fn new(data: Data, len: u64, content_type: Option<&str>) -> io::Result<Self> {
        let mut body = Self {
            data,
            len,
            encoding: UTF_8,
            kind: BodyKind::Empty,
        };
        let start = body.read(0, 1024)?;
        body.encoding = detect_encoding(content_type, &start);
        body.kind = if len == 0 {
            BodyKind::Empty
        } else if is_binary(content_type, &start, body.encoding) {
            BodyKind::Binary
        } else if body.formatted_json()?.is_some() {
            BodyKind::Json
        } else {
            BodyKind::Text
        };
        Ok(body)
    }

    /// Geçmişten okunan gövde.
    pub fn from_bytes(bytes: Vec<u8>, content_type: Option<&str>) -> io::Result<Self> {
        let len = bytes.len() as u64;
        Self::new(Data::Memory(bytes), len, content_type)
    }

    /// Gövde bellekteyse baytları; dosyaya taşmışsa `None`.
    pub fn in_memory(&self) -> Option<&[u8]> {
        match &self.data {
            Data::Memory(bytes) => Some(bytes),
            Data::File(_) => None,
        }
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn kind(&self) -> BodyKind {
        self.kind
    }

    fn read(&self, offset: u64, limit: usize) -> io::Result<Vec<u8>> {
        match &self.data {
            Data::Memory(bytes) => {
                let start = usize::try_from(offset)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                let end = start.saturating_add(limit).min(bytes.len());
                Ok(bytes[start..end].to_vec())
            }
            Data::File(file) => {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                file.seek(SeekFrom::Start(offset))?;
                let mut bytes = Vec::new();
                (&mut *file).take(limit as u64).read_to_end(&mut bytes)?;
                Ok(bytes)
            }
        }
    }

    /// `offset`'ten başlayan parçayı metne çevirir.
    ///
    /// UTF-8 karakterler parça sınırında bölünmez. Diğer çok baytlı kodlamalarda
    /// sınırdaki tek karakter bozuk görünebilir.
    pub fn chunk(&self, offset: u64) -> io::Result<BodyChunk> {
        let mut bytes = self.read(offset, CHUNK_SIZE)?;
        let mut next = offset + bytes.len() as u64;
        if next < self.len && self.encoding == UTF_8 {
            let cut = incomplete_utf8_tail(&bytes);
            bytes.truncate(bytes.len() - cut);
            next -= cut as u64;
        }
        let (text, _) = if offset == 0 {
            self.encoding.decode_with_bom_removal(&bytes)
        } else {
            self.encoding.decode_without_bom_handling(&bytes)
        };
        Ok(BodyChunk {
            text: text.into_owned(),
            next_offset: (next < self.len).then_some(next),
        })
    }

    /// Bellekteki gövde geçerli JSON ise girintilenmiş hali.
    pub fn formatted_json(&self) -> io::Result<Option<String>> {
        let Data::Memory(bytes) = &self.data else {
            return Ok(None);
        };
        let (text, _) = self.encoding.decode_with_bom_removal(bytes);
        // Yalın sayı veya metin de geçerli JSON'dur ama biçimlendirmek işe yaramaz.
        if !text.trim_start().starts_with(['{', '[']) {
            return Ok(None);
        }
        Ok(json::format(&text))
    }
}

/// Sonda yarım kalan UTF-8 karakterinin bayt sayısı.
fn incomplete_utf8_tail(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let byte = bytes[bytes.len() - back];
        let needed = match byte {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            0x80..=0xBF => continue,
            _ => return 0,
        };
        return if needed > back { back } else { 0 };
    }
    0
}

fn detect_encoding(content_type: Option<&str>, start: &[u8]) -> &'static Encoding {
    if let Some((encoding, _)) = Encoding::for_bom(start) {
        return encoding;
    }
    content_type
        .into_iter()
        .flat_map(|value| value.split(';').skip(1))
        .filter_map(|parameter| parameter.split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("charset"))
        .and_then(|(_, label)| Encoding::for_label(label.trim().trim_matches('"').as_bytes()))
        .unwrap_or(UTF_8)
}

fn is_binary(content_type: Option<&str>, start: &[u8], encoding: &'static Encoding) -> bool {
    let media_type = content_type
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if media_type != "image/svg+xml"
        && ["image/", "audio/", "video/", "font/"]
            .iter()
            .any(|prefix| media_type.starts_with(prefix))
    {
        return true;
    }
    matches!(
        media_type.as_str(),
        "application/pdf" | "application/zip" | "application/gzip"
    ) || (encoding != UTF_16LE && encoding != UTF_16BE && start.contains(&0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(bytes: &[u8], content_type: Option<&str>) -> StoredBody {
        let mut writer = BodyWriter::default();
        for chunk in bytes.chunks(70_001) {
            writer.write(chunk).unwrap();
        }
        writer.finish(content_type).unwrap()
    }

    fn read_all(body: &StoredBody) -> String {
        let mut text = String::new();
        let mut offset = Some(0);
        while let Some(at) = offset {
            let chunk = body.chunk(at).unwrap();
            assert!(chunk.text.len() <= CHUNK_SIZE);
            text.push_str(&chunk.text);
            offset = chunk.next_offset;
        }
        text
    }

    #[test]
    fn large_body_moves_to_a_file_and_reads_back_in_chunks() {
        // 3 baytlık karakterler parça sınırlarına denk gelir.
        let text = "a€ş".repeat(400_000);
        let body = stored(text.as_bytes(), Some("text/plain"));
        assert!(matches!(body.data, Data::File(_)));
        assert_eq!(body.len(), text.len() as u64);
        assert!(read_all(&body) == text);
    }

    #[test]
    fn body_at_the_limit_stays_in_memory() {
        let body = stored(&vec![b'a'; MEMORY_LIMIT], None);
        assert!(matches!(body.data, Data::Memory(_)));
        let body = stored(&vec![b'a'; MEMORY_LIMIT + 1], None);
        assert!(matches!(body.data, Data::File(_)));
        assert_eq!(read_all(&body).len(), MEMORY_LIMIT + 1);
    }

    #[test]
    fn declared_charset_and_bom_are_honoured() {
        let body = stored(b"\xDEi\xFE", Some("text/plain; Charset=\"windows-1254\""));
        assert_eq!(read_all(&body), "Şiş");
        let body = stored(b"\xEF\xBB\xBF{\"a\":1}", Some("application/json"));
        assert_eq!(body.kind(), BodyKind::Json);
        assert_eq!(read_all(&body), "{\"a\":1}");
        let body = stored(b"\xFF\xFEa\0b\0", None);
        assert_eq!(
            (body.kind(), read_all(&body)),
            (BodyKind::Text, "ab".into())
        );
    }

    #[test]
    fn kind_is_detected() {
        for (bytes, content_type, kind) in [
            (&b""[..], None, BodyKind::Empty),
            (b"[1]", Some("text/plain"), BodyKind::Json),
            (b"{bozuk", Some("application/json"), BodyKind::Text),
            (b"42", Some("application/json"), BodyKind::Text),
            (b"a\0b", None, BodyKind::Binary),
            (b"abc", Some("image/png"), BodyKind::Binary),
            (b"<svg/>", Some("image/svg+xml"), BodyKind::Text),
        ] {
            assert_eq!(stored(bytes, content_type).kind(), kind);
        }
    }

    #[test]
    fn broken_utf8_never_stalls_reading() {
        let body = stored(&vec![0xE2; MEMORY_LIMIT + 5], None);
        assert!(!read_all_lossy(&body).is_empty());
    }

    fn read_all_lossy(body: &StoredBody) -> String {
        let mut text = String::new();
        let mut offset = Some(0);
        while let Some(at) = offset {
            let chunk = body.chunk(at).unwrap();
            assert!(chunk.next_offset.is_none_or(|next| next > at));
            text.push_str(&chunk.text);
            offset = chunk.next_offset;
        }
        text
    }
}
