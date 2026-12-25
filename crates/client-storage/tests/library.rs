mod support;

use std::path::{Path, PathBuf};

use client_core::library::*;
use client_core::request::*;
use client_core::response::{BodyKind, ResponseHeader, ResponseSummary};
use client_core::secrets::Redactor;
use client_storage::{Database, KeyStore, MasterKey, NewHistory, StorageError};
use support::open;

const SECRET: &str = "COK-GIZLI-9f3a";

fn temp() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("apilet.db");
    (folder, path)
}

fn spec(url: &str) -> RequestSpec {
    RequestSpec {
        method: "POST".into(),
        url: url.into(),
        params: Vec::new(),
        headers: Vec::new(),
        body: Body::None,
        auth: Auth::None,
        options: RequestOptions {
            timeout_ms: 1,
            follow_redirects: true,
            max_redirects: 1,
            proxy: Proxy::System,
            extra_ca_path: None,
            verify_tls: true,
        },
    }
}

/// Sırrı destekleyen her alanda sır taşıyan istek.
fn secret_spec() -> RequestSpec {
    let field = |key: &str| Field {
        enabled: true,
        key: key.into(),
        value: SECRET.into(),
    };
    RequestSpec {
        params: vec![field("api_key")],
        headers: vec![field("Cookie"), field("X-Auth-Token")],
        body: Body::Form {
            fields: vec![field("password")],
        },
        auth: Auth::Basic {
            username: "u".into(),
            password: SECRET.into(),
        },
        ..spec(&format!("http://u:{SECRET}@h/?token={SECRET}"))
    }
}

fn json(spec: &RequestSpec) -> String {
    serde_json::to_string(spec).unwrap()
}

fn place(collection: &str, folder: Option<&str>) -> Placement {
    Placement {
        collection_id: collection.into(),
        folder_id: folder.map(Into::into),
    }
}

fn node(kind: NodeKind, id: &str) -> NodeRef {
    NodeRef {
        kind,
        id: id.into(),
    }
}

fn response(body: &[u8]) -> ResponseSummary {
    let header = |name: &str, value: &str| ResponseHeader {
        name: name.into(),
        value: value.into(),
    };
    ResponseSummary {
        status: 200,
        status_text: "OK".into(),
        http_version: "HTTP/1.1".into(),
        final_url: "http://h/".into(),
        headers: vec![
            header("content-type", "text/plain"),
            header("set-cookie", SECRET),
        ],
        redirects: Vec::new(),
        duration_ms: 5,
        size_bytes: body.len() as u64,
        kind: BodyKind::Text,
    }
}

fn add_history(database: &Database, workspace: &str, url: &str, body: Option<&[u8]>) {
    let summary = response(body.unwrap_or_default());
    database
        .add_history(NewHistory {
            workspace_id: workspace,
            request_id: None,
            spec: spec(url),
            result: Ok(&summary),
            body: body.map(Into::into),
            redactor: &Redactor::default(),
        })
        .unwrap();
}

/// Klasördeki bütün dosyalarda (WAL ve gövdeler dahil) baytları arar.
fn folder_contains(folder: &Path, needle: &str) -> bool {
    std::fs::read_dir(folder).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            return folder_contains(&path, needle);
        }
        let data = std::fs::read(&path).unwrap();
        data.windows(needle.len())
            .any(|window| window == needle.as_bytes())
    })
}

fn count(database: &Database, table: &str) -> i64 {
    database
        .read(|connection| {
            Ok(
                connection.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })?,
            )
        })
        .unwrap()
}

#[test]
fn secrets_survive_reopen_but_never_touch_the_disk_in_plain_text() {
    let (folder, path) = temp();
    let (workspace, request, backup);
    {
        let database = open(&path).unwrap();
        workspace = database.active_workspace().unwrap();
        let collection = database.create_collection(&workspace, "K").unwrap();
        request = database
            .create_request(&place(&collection, None), "İstek", secret_spec())
            .unwrap();
        database.update_request(&request, secret_spec()).unwrap();
        database
            .save_tabs(
                &workspace,
                vec![TabState {
                    id: "t".into(),
                    request_id: Some(request.clone()),
                    draft: Some(secret_spec()),
                    active: true,
                }],
            )
            .unwrap();
        let body = format!("yankı {SECRET}");
        database
            .add_history(NewHistory {
                workspace_id: &workspace,
                request_id: Some(&request),
                spec: secret_spec(),
                result: Ok(&response(body.as_bytes())),
                body: Some(body.into_bytes()),
                redactor: &Redactor::default(),
            })
            .unwrap();
        backup = database.export_backup().unwrap();
        // Açıkken WAL dosyası da taranır.
        assert!(!folder_contains(folder.path(), SECRET));
        assert!(folder_contains(folder.path(), "X-Auth-Token"));
    }
    assert!(!folder_contains(folder.path(), SECRET));
    assert!(!backup.contains(SECRET));

    let database = open(&path).unwrap();
    assert_eq!(
        json(&database.request(&request).unwrap().spec),
        json(&secret_spec())
    );
    let content = database.open_workspace(&workspace).unwrap();
    let draft = content.tabs[0].draft.as_ref().unwrap();
    assert_eq!(json(draft), json(&secret_spec()));

    let item = &database.history(&workspace).unwrap()[0];
    let (detail, body) = database.history_detail(&item.id).unwrap();
    assert_eq!(body.unwrap(), format!("yankı {SECRET}").as_bytes());
    assert!(!json(&detail.spec).contains(SECRET));
    assert!(!format!("{:?}", detail.response).contains(SECRET));
}

#[test]
fn lost_master_key_keeps_the_rest_of_the_request() {
    let (_folder, path) = temp();
    let id = {
        let database = open(&path).unwrap();
        let workspace = database.active_workspace().unwrap();
        let collection = database.create_collection(&workspace, "K").unwrap();
        database
            .create_request(&place(&collection, None), "a", secret_spec())
            .unwrap()
    };
    let database = Database::open(&path, Box::new(support::MemoryKeys::default())).unwrap();
    let request = database.request(&id).unwrap();
    assert!(request.secrets_lost);
    assert_eq!(request.spec.url, "http://h/?token=");
}

#[test]
fn secrets_are_removed_with_their_owner() {
    let (_folder, path) = temp();
    let database = open(&path).unwrap();
    let workspace = database.active_workspace().unwrap();
    let collection = database.create_collection(&workspace, "K").unwrap();
    let folder = database
        .create_folder(&place(&collection, None), "F")
        .unwrap();
    let request = database
        .create_request(&place(&collection, Some(&folder)), "a", secret_spec())
        .unwrap();
    let tab = |draft| TabState {
        id: "t".into(),
        request_id: Some(request.clone()),
        draft,
        active: true,
    };
    for _ in 0..3 {
        database.update_request(&request, secret_spec()).unwrap();
        database
            .save_tabs(&workspace, vec![tab(Some(secret_spec()))])
            .unwrap();
    }
    assert_eq!(count(&database, "secrets"), 2);
    database.save_tabs(&workspace, vec![tab(None)]).unwrap();
    assert_eq!(count(&database, "secrets"), 1);
    database
        .delete_node(&node(NodeKind::Folder, &folder))
        .unwrap();
    assert_eq!(
        (count(&database, "secrets"), count(&database, "requests")),
        (0, 0)
    );
    // Silinen isteğin taslaksız sekmesi geri gelmez.
    assert!(database.open_workspace(&workspace).unwrap().tabs.is_empty());
}

#[test]
fn tabs_keep_order_and_survive_request_deletion() {
    let (_folder, path) = temp();
    let database = open(&path).unwrap();
    let workspace = database.active_workspace().unwrap();
    let tab = |id: &str, active| TabState {
        id: id.into(),
        request_id: Some("yok".into()),
        draft: Some(spec(id)),
        active,
    };
    database
        .save_tabs(&workspace, vec![tab("b", false), tab("a", true)])
        .unwrap();
    let tabs = database.open_workspace(&workspace).unwrap().tabs;
    let seen: Vec<_> = tabs
        .iter()
        .map(|tab| (tab.id.as_str(), tab.active))
        .collect();
    assert_eq!(seen, [("b", false), ("a", true)]);
    assert!(tabs[0].saved.is_none());
}

#[test]
fn nodes_move_and_reorder() {
    let (_folder, path) = temp();
    let database = open(&path).unwrap();
    let workspace = database.active_workspace().unwrap();
    let first = database.create_collection(&workspace, "1").unwrap();
    let second = database.create_collection(&workspace, "2").unwrap();
    let outer = database.create_folder(&place(&first, None), "dış").unwrap();
    let inner = database
        .create_folder(&place(&first, Some(&outer)), "iç")
        .unwrap();
    let request = |name: &str, folder: Option<&str>| {
        database
            .create_request(&place(&first, folder), name, spec("http://h"))
            .unwrap()
    };
    let (a, b, c) = (request("a", None), request("b", None), request("c", None));
    let deep = request("derin", Some(&inner));
    let names = |collection: &str, folder: Option<&str>| -> String {
        let tree = database.tree(&workspace).unwrap();
        tree.requests
            .iter()
            .filter(|r| r.collection_id == collection && r.folder_id.as_deref() == folder)
            .map(|r| r.name.as_str())
            .collect()
    };
    let move_request = |id: &str, to: &Placement, index| {
        database.move_node(&node(NodeKind::Request, id), to, index)
    };

    move_request(&c, &place(&first, None), 0).unwrap();
    assert_eq!(names(&first, None), "cab");
    move_request(&c, &place(&first, None), 99).unwrap();
    assert_eq!(names(&first, None), "abc");
    move_request(&a, &place(&first, Some(&inner)), 0).unwrap();
    assert_eq!(names(&first, Some(&inner)), "aderin");

    // Klasör, alt klasörü ve istekleriyle birlikte koleksiyon değiştirir.
    let folder = node(NodeKind::Folder, &outer);
    database
        .move_node(&folder, &place(&second, None), 0)
        .unwrap();
    assert_eq!(names(&second, Some(&inner)), "aderin");
    assert_eq!(names(&first, None), "bc");

    for target in [&outer, &inner] {
        let result = database.move_node(&folder, &place(&second, Some(target)), 0);
        assert!(matches!(result, Err(StorageError::InvalidMove(_))));
    }
    // Klasör ile koleksiyonu uyuşmayan hedef reddedilir.
    assert!(move_request(&b, &place(&first, Some(&outer)), 0).is_err());
    let other = database.create_workspace("Diğer").unwrap();
    let foreign = database.create_collection(&other.id, "3").unwrap();
    assert!(matches!(
        move_request(&deep, &place(&foreign, None), 0),
        Err(StorageError::InvalidMove(_))
    ));

    database.move_collection(&second, 0).unwrap();
    let tree = database.tree(&workspace).unwrap();
    assert_eq!(tree.collections[0].id, second);
}

#[test]
fn workspaces_are_managed_and_the_last_one_is_remembered() {
    let (_folder, path) = temp();
    let database = open(&path).unwrap();
    let first = database.active_workspace().unwrap();
    assert_eq!(database.active_workspace().unwrap(), first);
    assert!(matches!(
        database.create_workspace("  "),
        Err(StorageError::EmptyName)
    ));
    let second = database.create_workspace(" İş ").unwrap();
    assert_eq!(second.name, "İş");
    database.open_workspace(&second.id).unwrap();
    database.rename_workspace(&second.id, "Ev").unwrap();
    drop(database);

    let database = open(&path).unwrap();
    assert_eq!(database.active_workspace().unwrap(), second.id);
    add_history(&database, &second.id, "http://h", Some(b"x"));
    database.delete_workspace(&second.id).unwrap();
    assert_eq!(database.active_workspace().unwrap(), first);
    let bodies = path.with_file_name("bodies");
    assert_eq!(std::fs::read_dir(bodies).unwrap().count(), 0);
    assert!(matches!(
        database.delete_workspace(&second.id),
        Err(StorageError::NotFound)
    ));
}

#[test]
fn history_is_limited_and_its_files_are_removed() {
    let (_folder, path) = temp();
    let database = open(&path).unwrap();
    let workspace = database.active_workspace().unwrap();
    let files = || {
        std::fs::read_dir(path.with_file_name("bodies"))
            .unwrap()
            .count()
    };
    let urls = || -> Vec<String> {
        let items = database.history(&workspace).unwrap();
        items.into_iter().map(|item| item.url).collect()
    };
    database.set_history_limit(3).unwrap();
    for index in 0..5 {
        add_history(
            &database,
            &workspace,
            &format!("http://{index}"),
            Some(b"x"),
        );
    }
    assert_eq!(urls(), ["http://4", "http://3", "http://2"]);
    assert_eq!(files(), 3);

    // Sınır workspace başınadır.
    let other = database.create_workspace("Diğer").unwrap();
    add_history(&database, &other.id, "http://o", None);
    assert_eq!(urls().len(), 3);

    let newest = database.history(&workspace).unwrap()[0].id.clone();
    std::fs::remove_file(path.with_file_name("bodies").join(format!("{newest}.bin"))).unwrap();
    let (detail, body) = database.history_detail(&newest).unwrap();
    assert!(body.is_none());
    assert_eq!(detail.response.unwrap().kind, BodyKind::NotStored);

    database.set_history_limit(0).unwrap();
    add_history(&database, &workspace, "http://yazılmaz", Some(b"x"));
    assert_eq!((urls().len(), files()), (0, 0));
}

#[test]
fn history_is_kept_without_the_body_when_the_key_is_unavailable() {
    struct NoKeys;
    impl KeyStore for NoKeys {
        fn load(&self) -> Result<Option<MasterKey>, StorageError> {
            Err(StorageError::KeyStoreDenied)
        }
        fn save(&self, _: &MasterKey) -> Result<(), StorageError> {
            Err(StorageError::KeyStoreDenied)
        }
    }
    let (_folder, path) = temp();
    let database = Database::open(&path, Box::new(NoKeys)).unwrap();
    let workspace = database.active_workspace().unwrap();
    let result = database.add_history(NewHistory {
        workspace_id: &workspace,
        request_id: None,
        spec: spec("http://h"),
        result: Ok(&response(b"x")),
        body: Some(b"x".to_vec()),
        redactor: &Redactor::default(),
    });
    assert!(matches!(result, Err(StorageError::KeyStoreDenied)));
    let item = &database.history(&workspace).unwrap()[0];
    let (detail, body) = database.history_detail(&item.id).unwrap();
    assert!(body.is_none());
    assert_eq!(detail.response.unwrap().kind, BodyKind::NotStored);
}

#[test]
fn backup_rebuilds_the_same_tree_in_an_empty_database() {
    let (_folder, path) = temp();
    let source = open(&path).unwrap();
    let workspace = source.active_workspace().unwrap();
    source.rename_workspace(&workspace, "İş").unwrap();
    let first = source.create_collection(&workspace, "K1").unwrap();
    source.create_collection(&workspace, "K2").unwrap();
    let outer = source.create_folder(&place(&first, None), "dış").unwrap();
    let inner = source
        .create_folder(&place(&first, Some(&outer)), "iç")
        .unwrap();
    for (name, folder) in [("b", None), ("a", None), ("derin", Some(inner.as_str()))] {
        source
            .create_request(&place(&first, folder), name, secret_spec())
            .unwrap();
    }
    source.create_workspace("Boş").unwrap();
    let backup = source.export_backup().unwrap();

    let (_other_folder, other_path) = temp();
    let target = open(&other_path).unwrap();
    target.active_workspace().unwrap();
    let opened = target.import_backup(&backup).unwrap().unwrap();
    let names = |database: &Database| -> Vec<String> {
        let workspaces = database.workspaces().unwrap();
        workspaces.into_iter().map(|item| item.name).collect()
    };
    assert_eq!(names(&target), ["İş", "Boş"]);
    assert_eq!(target.active_workspace().unwrap(), opened);
    // Ağacın adları, sırası, hiyerarşisi ve istek içerikleri aynıdır.
    assert_eq!(target.export_backup().unwrap(), backup);

    // İkinci yükleme var olanlara dokunmadan ekler.
    target.import_backup(&backup).unwrap();
    assert_eq!(names(&target).len(), 4);
}

#[test]
fn records_without_the_tls_setting_keep_verification_on() {
    let mut value = serde_json::to_value(spec("http://h")).unwrap();
    let options = value["options"].as_object_mut().unwrap();
    options.remove("verify_tls").unwrap();
    let spec: RequestSpec = serde_json::from_value(value).unwrap();
    assert!(spec.options.verify_tls);
}

#[test]
fn invalid_backup_changes_nothing() {
    let (_folder, path) = temp();
    let database = open(&path).unwrap();
    database.active_workspace().unwrap();
    for text in [
        "",
        "{}",
        r#"{"format":"baska","version":1,"workspaces":[]}"#,
        r#"{"format":"apilet-backup","version":3,"workspaces":[]}"#,
        r#"{"format":"apilet-backup","version":1,"workspaces":[{"name":" ","collections":[]}]}"#,
    ] {
        assert!(database.import_backup(text).is_err(), "{text}");
    }
    assert_eq!(count(&database, "workspaces"), 1);
}
