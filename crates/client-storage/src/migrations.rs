use rusqlite::{Connection, TransactionBehavior};

use crate::StorageError;

/// Sıra numarası şema sürümüdür. Yayınlanmış bir kayıt değiştirilmez, sona yenisi eklenir.
pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_initial.sql"),
    include_str!("../migrations/0002_request_docs.sql"),
];

/// Eksik migration'ları tek transaction içinde uygular; hata olursa hiçbiri kalmaz.
pub(crate) fn migrate(
    connection: &mut Connection,
    migrations: &[&str],
) -> Result<(), StorageError> {
    // Sürüm kilit alındıktan sonra okunur; aynı anda açılan iki uygulama çakışmaz.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current: u32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let supported = migrations.len() as u32;
    if current > supported {
        return Err(StorageError::NewerSchema {
            found: current,
            supported,
        });
    }
    if current < supported {
        for sql in &migrations[current as usize..] {
            transaction.execute_batch(sql)?;
        }
        transaction.pragma_update(None, "user_version", supported)?;
    }
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(connection: &Connection) -> u32 {
        connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn applies_only_pending_migrations() {
        let mut connection = Connection::open_in_memory().unwrap();
        let first = "CREATE TABLE a (id INTEGER)";
        migrate(&mut connection, &[first]).unwrap();
        migrate(&mut connection, &[first]).unwrap();
        assert_eq!(version(&connection), 1);
        migrate(&mut connection, &[first, "CREATE TABLE b (id INTEGER)"]).unwrap();
        assert_eq!(version(&connection), 2);
        connection
            .execute_batch("SELECT * FROM a; SELECT * FROM b")
            .unwrap();
    }

    #[test]
    fn failed_migration_leaves_nothing_behind() {
        let mut connection = Connection::open_in_memory().unwrap();
        let result = migrate(
            &mut connection,
            &["CREATE TABLE a (id INTEGER)", "BOZUK SQL"],
        );
        assert!(result.is_err());
        assert_eq!(version(&connection), 0);
        assert!(!connection.table_exists(None, "a").unwrap());
    }

    #[test]
    fn requests_from_the_first_version_survive() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..1]).unwrap();
        connection
            .execute_batch(
                "INSERT INTO workspaces (id, name) VALUES ('w', 'W');
                 INSERT INTO collections (id, workspace_id, name) VALUES ('k', 'w', 'K');
                 INSERT INTO requests (id, collection_id, name, method, url, spec_json,
                                       created_at, updated_at)
                 VALUES ('r', 'k', 'R', 'GET', 'http://h', '{}', 1, 1);",
            )
            .unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let row: (String, Option<String>) = connection
            .query_row("SELECT url, docs_json FROM requests", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("http://h".into(), None));
    }

    #[test]
    fn newer_schema_is_rejected() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.pragma_update(None, "user_version", 9).unwrap();
        assert!(matches!(
            migrate(&mut connection, MIGRATIONS),
            Err(StorageError::NewerSchema { found: 9, .. })
        ));
    }
}
