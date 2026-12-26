mod support;

use std::path::PathBuf;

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
