//! SQLite tabanlı kalıcı depolama.

mod ai;
mod backup;
mod database;
#[cfg(windows)]
mod dpapi;
mod error;
mod history;
mod import;
mod library;
mod migrations;
mod settings;
mod spec;
mod tabs;
mod variables;
mod vault;

pub use database::Database;
pub use error::StorageError;
pub use history::NewHistory;
pub use vault::{KeyStore, MasterKey, SystemKeyStore};
