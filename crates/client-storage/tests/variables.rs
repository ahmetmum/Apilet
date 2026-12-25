mod support;

use client_core::environment::VariableRecord;
use client_core::variables::Layer;
use client_storage::{Database, StorageError};
use support::open;

const SECRET: &str = "COK-GIZLI-4b1d";

fn variable(global: bool, environment: Option<&str>, key: &str, value: &str) -> VariableRecord {
    VariableRecord {
        id: format!("{global}-{environment:?}-{key}"),
        global,
        environment_id: environment.map(Into::into),
        key: key.into(),
        value: Some(value.into()),
        secret: false,
        enabled: true,
    }
}

fn secret(key: &str, value: Option<&str>) -> VariableRecord {
    VariableRecord {
        secret: true,
        value: value.map(Into::into),
        ..variable(false, None, key, "")
    }
}

fn setup() -> (tempfile::TempDir, Database, String) {
    let folder = tempfile::tempdir().unwrap();
    let database = open(&folder.path().join("apilet.db")).unwrap();
    let workspace = database.active_workspace().unwrap();
    (folder, database, workspace)
}

fn resolve(database: &Database, workspace: &str, template: &str) -> String {
    let set = database.variable_set(workspace).unwrap();
    set.resolve(template).unwrap()
}

#[test]
fn workspace_beats_global_and_the_environment_is_remembered_per_workspace() {
    let (folder, database, first) = setup();
    let second = database.create_workspace("İkinci").unwrap().id;
    let test = database.create_environment("Test", "#00AA00").unwrap();
    let live = database.create_environment("Canlı", "#aa0000").unwrap();
    database
        .save_variables(
            &first,
            vec![
                variable(true, None, "host", "global"),
                variable(true, Some(&test), "host", "global-test"),
                variable(false, None, "host", "lokal"),
                variable(false, Some(&live), "host", "lokal-canlı"),
            ],
        )
        .unwrap();
    let seen = |workspace: &str, environment: Option<&str>| {
        database
            .set_active_environment(workspace, environment)
            .unwrap();
        resolve(&database, workspace, "{{host}}")
    };
    // Ortama özel global değer bile workspace değerini ezemez.
    assert_eq!(seen(&first, Some(&test)), "lokal");
    assert_eq!(seen(&first, None), "lokal");
    assert_eq!(seen(&first, Some(&live)), "lokal-canlı");
    assert_eq!(seen(&second, None), "global");
    assert_eq!(seen(&second, Some(&test)), "global-test");
    let preview = &database.variable_previews(&second).unwrap()[0];
    assert_eq!(preview.layer, Layer::GlobalEnvironment);
    drop(database);

    let database = open(&folder.path().join("apilet.db")).unwrap();
    let content = |id: &str| database.open_workspace(id).unwrap().environment_id;
    assert_eq!(content(&first), Some(live.clone()));
    assert_eq!(content(&second), Some(test));
    // Ortam silinince seçim ve ona özel değerler de gider.
    database.delete_environment(&live).unwrap();
    assert_eq!(content(&first), None);
    assert_eq!(database.variables(&first).unwrap().len(), 3);
}

#[test]
fn secret_values_are_encrypted_hidden_and_kept() {
    let (folder, database, workspace) = setup();
    database
        .save_variables(
            &workspace,
            vec![
                secret("sifre", Some(SECRET)),
                // Adı sır gibi olan değişken, işaretlenmese de gizli yazılır.
                variable(true, None, "api_token", SECRET),
            ],
        )
        .unwrap();
    let mut records = database.variables(&workspace).unwrap();
    assert!(records.iter().all(|r| r.secret && r.value.is_none()));
    for file in ["apilet.db", "apilet.db-wal"] {
        let data = std::fs::read(folder.path().join(file)).unwrap();
        assert!(!data.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()));
    }

    // Değeri yazılmadan kaydedilen gizli değişken eski değerini ve kimliğini korur.
    records[1].enabled = true;
    records.push(variable(false, None, "url", "h/{{sifre}}"));
    database
        .save_variables(&workspace, records.clone())
        .unwrap();
    let expected = format!("h/{SECRET}");
    assert_eq!(resolve(&database, &workspace, "{{url}}"), expected);
    let previews = database.variable_previews(&workspace).unwrap();
    assert!(previews.iter().all(|item| !item.value.contains(SECRET)));

    // Gizlilik, değer yeniden yazılmadan kaldırılamaz; hata hiçbir şeyi değiştirmez.
    let mut opened = records.clone();
    opened.iter_mut().for_each(|record| record.secret = false);
    let result = database.save_variables(&workspace, opened);
    assert!(matches!(result, Err(StorageError::SecretValueNeeded(_))));
    assert_eq!(resolve(&database, &workspace, "{{url}}"), expected);

    database.save_variables(&workspace, Vec::new()).unwrap();
    let left: i64 = database
        .read(|connection| {
            Ok(connection.query_row("SELECT COUNT(*) FROM secrets", [], |row| row.get(0))?)
        })
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn invalid_variables_and_environments_are_rejected() {
    let (_folder, database, workspace) = setup();
    let save = |records| database.save_variables(&workspace, records);
    let same = variable(false, None, "a", "1");
    let result = save(vec![
        same.clone(),
        VariableRecord {
            id: "2".into(),
            ..same
        },
    ]);
    assert!(matches!(result, Err(StorageError::DuplicateVariable(_))));
    for key in ["a b", "a/b", "{{a}}", "a}"] {
        let result = save(vec![variable(false, None, key, "1")]);
        assert!(
            matches!(result, Err(StorageError::InvalidVariableName(_))),
            "{key}"
        );
    }
    let unknown = save(vec![secret("yeni", None)]);
    assert!(matches!(unknown, Err(StorageError::NotFound)));
    assert!(save(vec![variable(true, None, "çok.uzun-ad_1", "1")]).is_ok());

    let id = database.create_environment("Test", "#000000").unwrap();
    let again = database.create_environment(" Test ", "#000000");
    assert!(matches!(again, Err(StorageError::DuplicateEnvironment(_))));
    database.update_environment(&id, "Test", "#ffffff").unwrap();
    assert!(database.update_environment(&id, "Test", "red").is_err());
}

#[test]
fn backup_carries_environments_and_variables_without_secrets() {
    let (_folder, source, workspace) = setup();
    source.rename_workspace(&workspace, "İş").unwrap();
    let test = source.create_environment("Test", "#00aa00").unwrap();
    source
        .save_variables(
            &workspace,
            vec![
                variable(true, None, "host", "global"),
                variable(false, Some(&test), "host", "lokal"),
                secret("sifre", Some(SECRET)),
            ],
        )
        .unwrap();
    source
        .set_active_environment(&workspace, Some(&test))
        .unwrap();
    let backup = source.export_backup().unwrap();
    assert!(!backup.contains(SECRET));

    let (_other, target, _) = setup();
    let opened = target.import_backup(&backup).unwrap().unwrap();
    assert_eq!(target.export_backup().unwrap(), backup);
    assert_eq!(resolve(&target, &opened, "{{host}}"), "lokal");
    // Değeri gelmeyen sır, boş değerle istek göndermek yerine engeller.
    let error = target.variable_set(&opened).unwrap().resolve("{{sifre}}");
    assert_eq!(error.unwrap_err().unreadable, ["sifre"]);

    // Var olan global değişkenin üzerine yazılmaz.
    let mut records = target.variables(&opened).unwrap();
    records.retain(|record| record.global);
    records[0].value = Some("değişti".into());
    target.save_variables(&opened, records).unwrap();
    target.import_backup(&backup).unwrap();
    assert_eq!(resolve(&target, &opened, "{{host}}"), "değişti");
    assert_eq!(target.environments().unwrap().len(), 1);
}

#[test]
fn backups_from_the_previous_version_still_load() {
    let (_folder, database, _) = setup();
    let old = r#"{"format":"apilet-backup","version":1,
        "workspaces":[{"name":"Eski","collections":[]}]}"#;
    let id = database.import_backup(old).unwrap().unwrap();
    assert_eq!(database.open_workspace(&id).unwrap().workspace.name, "Eski");
}
