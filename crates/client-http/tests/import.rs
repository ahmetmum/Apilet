//! Servisin swagger.json adresinden çalışan isteğe kadar bütün yol.

mod support;

use client_core::import::parse;
use client_core::template::resolve_spec;
use client_http::{HttpError, HttpSession};
use client_storage::{Database, KeyStore, MasterKey, StorageError};
use support::*;

struct FixedKey;

impl KeyStore for FixedKey {
    fn load(&self) -> Result<Option<MasterKey>, StorageError> {
        Ok(Some([7; 32]))
    }

    fn save(&self, _: &MasterKey) -> Result<(), StorageError> {
        Ok(())
    }
}

const SWAGGER: &str = r##"{"openapi": "3.0.1", "info": {"title": "Kişiler"},
    "servers": [{"url": "/api"}], "paths": {"/kisi/{id}": {"put": {"summary": "Güncelle",
      "parameters": [{"name": "id", "in": "path", "example": 7}, {"name": "dil", "in": "query", "required": true, "example": "tr"}],
      "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/Kisi"}}}}}}},
    "components": {"schemas": {"Kisi": {"type": "object", "properties": {"ad": {"type": "string", "example": "Ayşe"}}}}}}"##;

#[tokio::test]
async fn a_service_address_becomes_a_working_collection() {
    let server = Server::start(|request| match request.target.as_str() {
        "/swagger.json" => reply(302, &[("Location", "/v1/swagger.json")], ""),
        "/v1/swagger.json" => reply(200, &[("Content-Type", "application/json")], SWAGGER),
        _ => reply(204, &[], ""),
    })
    .await;
    let session = HttpSession::default();
    let document = get(format!("{}/swagger.json", server.base));
    let (text, source) = session.fetch_text("belge", document).await.unwrap();
    // Belge açık yanıt olarak kalmaz.
    assert!(matches!(
        session.read_body("belge", 0),
        Err(HttpError::ResponseGone)
    ));

    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(&folder.path().join("a.db"), Box::new(FixedKey)).unwrap();
    let workspace = database.active_workspace().unwrap();
    let imported = parse(&text, Some(&source)).unwrap();
    let summary = database.import_collection(&workspace, imported).unwrap();
    assert_eq!((summary.request_count, summary.notes.len()), (1, 0));

    let item = &database.tree(&workspace).unwrap().requests[0];
    let spec = database.request(&item.id).unwrap().spec;
    let set = database.variable_set(&workspace).unwrap();
    let response = session
        .send("1", resolve_spec(spec, &set).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status, 204);
    let sent = server.received().pop().unwrap();
    assert_eq!(
        (&*sent.method, &*sent.target),
        ("PUT", "/api/kisi/7?dil=tr")
    );
    assert_eq!(sent.text(), "{\n  \"ad\": \"Ayşe\"\n}");
}

#[tokio::test]
async fn an_error_page_is_not_imported() {
    let server = Server::start(|_| reply(404, &[], "yok")).await;
    let session = HttpSession::default();
    let error = session
        .fetch_text("1", get(&server.base))
        .await
        .unwrap_err();
    assert!(matches!(error, HttpError::Document(ref text) if text.contains("404")));
}
