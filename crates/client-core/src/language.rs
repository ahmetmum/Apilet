//! Arayüz dili. Kullanıcıya gösterilen Rust mesajları iki dilde yan yana yazılır.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Language {
    #[serde(rename = "tr")]
    Turkish,
    #[serde(rename = "en")]
    English,
}

impl Language {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Turkish => "tr",
            Self::English => "en",
        }
    }

    /// Saklanan değeri okur; tanınmayan değer için `None` döner.
    pub fn parse(value: &str) -> Option<Self> {
        [Self::Turkish, Self::English]
            .into_iter()
            .find(|language| language.as_str() == value)
    }

    /// Bundan sonra üretilen mesajların dili; bütün süreç için geçerlidir.
    pub fn make_current(self) {
        ENGLISH.store(self == Self::English, Ordering::Relaxed);
    }

    pub fn current() -> Self {
        if ENGLISH.load(Ordering::Relaxed) {
            Self::English
        } else {
            Self::Turkish
        }
    }
}

/// Geçerli dildeki sabit metin.
pub fn text(turkish: &'static str, english: &'static str) -> &'static str {
    match Language::current() {
        Language::Turkish => turkish,
        Language::English => english,
    }
}

/// `format!` gibidir; geçerli dilin kalıbını kullanır: `tr!("{n} istek", "{n} requests")`.
#[macro_export]
macro_rules! tr {
    ($turkish:literal, $english:literal $(, $argument:expr)* $(,)?) => {
        match $crate::Language::current() {
            $crate::Language::Turkish => format!($turkish $(, $argument)*),
            $crate::Language::English => format!($english $(, $argument)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_and_ipc_spellings_match() {
        for language in [Language::Turkish, Language::English] {
            assert_eq!(Language::parse(language.as_str()), Some(language));
            assert_eq!(serde_json::to_value(language).unwrap(), language.as_str());
        }
        assert_eq!(Language::parse("de"), None);
    }
}
