mod support;

use client_core::environment::VariableRecord;
use client_core::import::parse;
use client_core::library::Placement;
use client_core::request::{Auth, Field, RequestSpec};
use client_core::template::resolve_spec;
use support::open;
use url::Url;

const SECRET: &str = "COK-GIZLI-77aa";

const SWAGGER: &str = r#"{"swagger": "2.0", "info": {"title": "Servis"}, "host": "h", "schemes": ["http"],
    "security": [{"b": []}], "securityDefinitions": {"b": {"type": "basic"}},
    "paths": {"/a": {"get": {"tags": ["T"], "summary": "Getir",
        "description": "Kayıtları verir", "responses": {"200": {"description": "Tamam"}}}}}}"#;

#[test]
fn importing_twice_never_touches_existing_records() {
    let folder = tempfile::tempdir().unwrap();
    let database = open(&folder.path().join("apilet.db")).unwrap();
    let workspace = database.active_workspace().unwrap();
    let global = VariableRecord {
        id: "g".into(),
        global: true,
        environment_id: None,
        key: "username".into(),
        value: Some("genel".into()),
        secret: false,
        enabled: true,
    };
    database.save_variables(&workspace, vec![global]).unwrap();

    let import = || {
        let imported = parse(SWAGGER, None).unwrap();
        database.import_collection(&workspace, imported).unwrap()
    };
    // Globali ezmemek için kullanıcı adı yeni bir değişken alır.
    assert_eq!(import().variables, ["baseUrl", "username2", "password"]);
    // Aynı adresli `baseUrl` ortak kullanılır; sırlar paylaşılmaz.
    assert_eq!(import().variables, ["username3", "password2"]);

    let tree = database.tree(&workspace).unwrap();
    assert_eq!((tree.collections.len(), tree.requests.len()), (2, 2));
    assert_eq!(tree.folders[0].name, "T");
    assert_eq!(tree.requests[0].url, "{{baseUrl}}/a");
    let spec = database.request(&tree.requests[1].id).unwrap().spec;
    assert!(matches!(&spec.auth, Auth::Basic { username, password }
        if username == "{{username3}}" && password == "{{password2}}"));

    let set = database.variable_set(&workspace).unwrap();
    assert_eq!(
        set.resolve("{{username}} {{baseUrl}}").unwrap(),
        "genel http://h"
    );
    // Parola girilmeden istek gönderilmez.
    let error = resolve_spec(spec, &set).err().unwrap();
    assert_eq!(error.unreadable, ["password2"]);
}

#[test]
fn imported_secrets_are_encrypted() {
    let folder = tempfile::tempdir().unwrap();
    let database = open(&folder.path().join("apilet.db")).unwrap();
    let workspace = database.active_workspace().unwrap();
    let collection = format!(
        r#"{{"info": {{"name": "P", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"}},
        "variable": [{{"key": "gizli", "value": "{SECRET}", "type": "secret"}}, {{"key": "api_token", "value": "{SECRET}"}}],
        "item": [{{"name": "a", "request": {{"url": "http://h?token={SECRET}", "header": [{{"key": "X-Api-Key", "value": "{SECRET}"}}],
        "auth": {{"type": "bearer", "bearer": [{{"key": "token", "value": "{SECRET}"}}]}}}}}}]}}"#
    );
    let imported = parse(&collection, None).unwrap();
    database.import_collection(&workspace, imported).unwrap();
    let item = &database.tree(&workspace).unwrap().requests[0];
    let spec = database.request(&item.id).unwrap().spec;
    assert_eq!(spec.url, format!("http://h?token={SECRET}"));
    assert!(matches!(&spec.headers[..], [Field { value, .. }] if value == SECRET));
    drop(database);
    for entry in std::fs::read_dir(folder.path()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let found = bytes
            .windows(SECRET.len())
            .any(|part| part == SECRET.as_bytes());
        assert!(!found, "sır düz metin olarak yazılmış");
    }
}

#[test]
fn relative_server_is_completed_from_the_source() {
    let folder = tempfile::tempdir().unwrap();
    let database = open(&folder.path().join("apilet.db")).unwrap();
    let workspace = database.active_workspace().unwrap();
    let text =
        r#"{"openapi": "3.0.0", "servers": [{"url": "/api"}], "paths": {"/x": {"get": {}}}}"#;
    let source = Url::parse("https://ic:8443/swagger/v1/swagger.json").unwrap();
    let imported = parse(text, Some(&source)).unwrap();
    database.import_collection(&workspace, imported).unwrap();
    let set = database.variable_set(&workspace).unwrap();
    assert_eq!(set.resolve("{{baseUrl}}").unwrap(), "https://ic:8443/api");
}

#[test]
fn exported_collection_opens_in_another_database_without_secrets() {
    let folder = tempfile::tempdir().unwrap();
    let source = open(&folder.path().join("a.db")).unwrap();
    let workspace = source.active_workspace().unwrap();
    source
        .import_collection(&workspace, parse(SWAGGER, None).unwrap())
        .unwrap();
    let mut spec = RequestSpec::new("GET", "{{baseUrl}}/b".into());
    spec.auth = Auth::Bearer {
        token: SECRET.into(),
    };
    let first = source.tree(&workspace).unwrap().collections[0].id.clone();
    let place = Placement {
        collection_id: first.clone(),
        folder_id: None,
    };
    source.create_request(&place, "Tokenli", spec).unwrap();
    // Başka koleksiyon dosyaya girmez.
    source.create_collection(&workspace, "Diğer").unwrap();

    let file = source.export_collection(&workspace, &first).unwrap();
    assert_eq!(file.name, "Servis.apilet.json");
    assert!(!file.text.contains(SECRET) && !file.text.contains("Diğer"));

    let target = open(&folder.path().join("b.db")).unwrap();
    let workspace = target.active_workspace().unwrap();
    let summary = target
        .import_collection(&workspace, parse(&file.text, None).unwrap())
        .unwrap();
    assert_eq!(
        (summary.name.as_str(), summary.request_count),
        ("Servis", 2)
    );
    assert!(
        summary
            .notes
            .iter()
            .any(|note| note.starts_with("Tokenli:"))
    );
    assert_eq!(summary.variables, ["baseUrl", "password", "username"]);
    let tree = target.tree(&workspace).unwrap();
    assert_eq!(
        (tree.collections.len(), tree.folders[0].name.as_str()),
        (1, "T")
    );
    // Belge dosyayla taşınır; elle eklenen istekte yoktur.
    let docs = |name: &str| {
        let item = tree.requests.iter().find(|item| item.name == name).unwrap();
        target.request(&item.id).unwrap().docs
    };
    let imported = docs("Getir").unwrap();
    assert_eq!(imported.description, "Kayıtları verir");
    assert_eq!(imported.responses[0].description, "Tamam");
    assert!(docs("Tokenli").is_none());
    // İstek düzenlenince belge kalır, yedekle de taşınır.
    let id = &tree.requests.iter().find(|r| r.name == "Getir").unwrap().id;
    let edited = RequestSpec::new("GET", "http://baska".into());
    target.update_request(id, edited).unwrap();
    assert_eq!(docs("Getir"), Some(imported.clone()));
    let backup = target.export_backup().unwrap();
    let restored = open(&folder.path().join("c.db")).unwrap();
    let copy = restored.import_backup(&backup).unwrap().unwrap();
    let copied = restored.tree(&copy).unwrap().requests;
    let item = copied.iter().find(|item| item.name == "Getir").unwrap();
    assert_eq!(restored.request(&item.id).unwrap().docs, Some(imported));

    let set = target.variable_set(&workspace).unwrap();
    assert_eq!(set.resolve("{{baseUrl}}").unwrap(), "http://h");
    assert!(set.resolve("{{password}}").is_err());
}
