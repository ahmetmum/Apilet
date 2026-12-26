//! Modeller, değişken çözümleme ve ortak hata tipleri.

pub mod ai;
pub mod codegen;
pub mod console;
pub mod data_folder;
pub mod docs;
pub mod environment;
pub mod error;
pub mod import;
pub mod language;
pub mod library;
pub mod request;
pub mod response;
pub mod secrets;
pub mod template;
pub mod theme;
pub mod variables;
pub mod window;

pub use error::{AppError, ErrorCode};
pub use language::Language;
pub use theme::ThemePreference;
pub use window::WindowState;
