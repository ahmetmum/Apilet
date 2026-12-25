//! Dil bütün süreç için geçerlidir; diğer testleri etkilememesi için bu dosyada tek test vardır.

mod support;

use client_core::import::parse;
use client_core::language::Language;
use client_storage::StorageError;
use support::open;

#[test]
fn chosen_language_is_stored_and_used_in_messages() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("apilet.db");
    {
        let database = open(&path).unwrap();
        assert_eq!(database.language().unwrap(), None);
        database.set_language(Language::English).unwrap();
    }
    let database = open(&path).unwrap();
    assert_eq!(database.language().unwrap(), Some(Language::English));
    assert_eq!(StorageError::EmptyName.to_string(), "Ad boş olamaz");

    Language::English.make_current();
    database.active_workspace().unwrap();
    assert_eq!(database.workspaces().unwrap()[0].name, "Default");
    assert_eq!(
        StorageError::EmptyName.to_string(),
        "The name cannot be empty"
    );
    assert_eq!(
        StorageError::DuplicateEnvironment("Test".into()).to_string(),
        "An environment named \"Test\" already exists"
    );
    assert_eq!(
        database
            .import_backup(r#"{"format":"x","version":1,"workspaces":[]}"#)
            .unwrap_err()
            .to_string(),
        "Invalid backup file: not an Apilet backup"
    );
    assert_eq!(
        parse("{\n x", None).err().unwrap().to_string(),
        "Not valid JSON (line 2, column 2)"
    );

    // Boş varsayılan workspace, hangi dilde oluşturulmuş olursa olsun yedeğin yanında kalmaz.
    let backup = database.export_backup().unwrap();
    Language::Turkish.make_current();
    let target = open(&folder.path().join("hedef.db")).unwrap();
    target.active_workspace().unwrap();
    target.import_backup(&backup).unwrap();
    let names: Vec<_> = target
        .workspaces()
        .unwrap()
        .into_iter()
        .map(|workspace| workspace.name)
        .collect();
    assert_eq!(names, ["Default"]);
}
