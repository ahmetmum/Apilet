mod support;

use client_core::environment::VariableRecord;
use client_core::import::parse;
use client_core::request::{Auth, Field};
use client_core::template::resolve_spec;
use support::open;
use url::Url;

const SECRET: &str = "COK-GIZLI-77aa";

const SWAGGER: &str = r#"{"swagger": "2.0", "info": {"title": "Servis"}, "host": "h", "schemes": ["http"],
    "security": [{"b": []}], "securityDefinitions": {"b": {"type": "basic"}},
    "paths": {"/a": {"get": {"tags": ["T"], "summary": "Getir"}}}}"#;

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
