mod support;

use std::path::PathBuf;

use client_core::ai::AiSettings;
use client_core::{ThemePreference, WindowState};
use client_storage::{Database, StorageError};
use tempfile::TempDir;

fn temp() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("alt").join("apilet.db");
    (folder, path)
}

fn execute(database: &Database, sql: &'static str) -> Result<(), StorageError> {
    database.write(move |connection| Ok(connection.execute_batch(sql)?))
}

fn pragma(database: &Database, name: &'static str) -> (String, String) {
    fn get(connection: &rusqlite::Connection, name: &str) -> Result<String, StorageError> {
        let value: rusqlite::types::Value =
            connection.pragma_query_value(None, name, |row| row.get(0))?;
        Ok(format!("{value:?}"))
    }
    (
        database.read(|connection| get(connection, name)).unwrap(),
        database
            .write(move |connection| get(connection, name))
            .unwrap(),
    )
}

#[test]
fn empty_database_gets_the_full_schema() {
    let (_folder, path) = temp();
    let database = support::open(&path).unwrap();
    let tables: Vec<String> = database
        .read(|connection| {
            let mut statement = connection.prepare(
                "SELECT name FROM sqlite_schema
                 WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
            )?;
            let names = statement.query_map([], |row| row.get(0))?;
            Ok(names.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(
        tables,
        [
            "collections",
            "environments",
            "folders",
            "history",
            "requests",
            "secrets",
            "settings",
            "tabs",
            "variables",
            "workspaces"
        ]
    );
}

#[test]
fn second_open_keeps_schema_and_data() {
    let (_folder, path) = temp();
    {
        let database = support::open(&path).unwrap();
        assert_eq!(database.theme().unwrap(), ThemePreference::System);
        database.set_theme(ThemePreference::Light).unwrap();
        database.set_theme(ThemePreference::Dark).unwrap();
    }
    let database = support::open(&path).unwrap();
    assert_eq!(database.theme().unwrap(), ThemePreference::Dark);
    assert!(pragma(&database, "user_version").0.contains('2'));
}

#[test]
fn unknown_stored_theme_falls_back_to_system() {
    let (_folder, path) = temp();
    let database = support::open(&path).unwrap();
    execute(&database, "INSERT INTO settings VALUES ('theme', 'mor')").unwrap();
    assert_eq!(database.theme().unwrap(), ThemePreference::System);
}

#[test]
fn window_state_survives_reopening() {
    let (_folder, path) = temp();
    let window = WindowState {
        width: 1000,
        height: 700,
        maximized: true,
    };
    {
        let database = support::open(&path).unwrap();
        assert_eq!(database.window().unwrap(), None);
        database.set_window(window).unwrap();
    }
    let database = support::open(&path).unwrap();
    assert_eq!(database.window().unwrap(), Some(window));
}

#[test]
fn model_server_key_is_encrypted_kept_and_removed() {
    let (_folder, path) = temp();
    let settings = |has_key, key: Option<&str>| AiSettings {
        url: "http://model/v1".into(),
        model: "m".into(),
        verify_tls: true,
        has_key,
        key: key.map(str::to_owned),
    };
    {
        let database = support::open(&path).unwrap();
        assert!(database.ai_settings().unwrap().is_none());
        database
            .set_ai_settings(settings(false, Some("cok-gizli-anahtar")))
            .unwrap();
    }
    // Yeniden açılış sahipsiz sırları siler; bu anahtar kalmalı.
    let database = support::open(&path).unwrap();
    let stored = database.ai_settings().unwrap().unwrap();
    assert!(stored.has_key && stored.key.is_none());
    database.set_ai_settings(settings(true, None)).unwrap();
    assert_eq!(
        database.ai_key().unwrap().as_deref(),
        Some("cok-gizli-anahtar")
    );
    for file in std::fs::read_dir(path.parent().unwrap()).unwrap() {
        let file = file.unwrap().path();
        if file.is_file() {
            let bytes = std::fs::read(&file).unwrap();
            assert!(
                !bytes.windows(9).any(|part| part == b"cok-gizli"),
                "{file:?}"
            );
        }
    }

    database.set_ai_settings(settings(false, None)).unwrap();
    assert_eq!(database.ai_key().unwrap(), None);
    let mut removed = settings(false, Some("x"));
    removed.url = " ".into();
    database.set_ai_settings(removed).unwrap();
    assert!(database.ai_settings().unwrap().is_none());
    let secrets: i64 = database
        .read(|connection| {
            Ok(connection.query_row("SELECT count(*) FROM secrets", [], |row| row.get(0))?)
        })
        .unwrap();
    assert_eq!(secrets, 0);
}

#[test]
fn connections_use_wal_and_foreign_keys() {
    let (_folder, path) = temp();
    let database = support::open(&path).unwrap();
    let (reader, writer) = pragma(&database, "journal_mode");
    assert!(reader.contains("wal") && writer.contains("wal"));
    let (reader, writer) = pragma(&database, "foreign_keys");
    assert!(reader.contains('1') && writer.contains('1'));
    let orphan = execute(
        &database,
        "INSERT INTO collections (id, workspace_id, name) VALUES ('c', 'yok', 'c')",
    );
    assert!(orphan.is_err());
}

#[test]
fn reader_connection_cannot_write() {
    let (_folder, path) = temp();
    let database = support::open(&path).unwrap();
    let result = database
        .read(|connection| Ok(connection.execute("INSERT INTO settings VALUES ('a', 'b')", [])?));
    assert!(result.is_err());
}

#[test]
fn variable_key_is_unique_per_scope() {
    let (_folder, path) = temp();
    let database = support::open(&path).unwrap();
    execute(
        &database,
        "INSERT INTO workspaces (id, name) VALUES ('w', 'w');
         INSERT INTO variables (id, key, value) VALUES ('1', 'host', 'a');
         INSERT INTO variables (id, workspace_id, key, value) VALUES ('2', 'w', 'host', 'b');",
    )
    .unwrap();
    let duplicate = "INSERT INTO variables (id, key, value) VALUES ('3', 'host', 'c')";
    assert!(execute(&database, duplicate).is_err());
}
