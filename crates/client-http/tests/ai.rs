//! OpenAI uyumlu sunucuyla uçtan uca konuşma.

mod support;

use client_core::ai::{AiSettings, chat_request, models_request, read_answer, read_models};
use client_http::HttpSession;
use support::*;

#[tokio::test]
async fn talks_to_an_openai_compatible_server() {
    let server = Server::start(|request| match request.target.as_str() {
        "/v1/models" => reply(200, &[], r#"{"data":[{"id":"yerel"}]}"#),
        "/v1/chat/completions" if request.header("authorization") == Some("Bearer anahtar") => {
            let answer = r#"{"choices":[{"message":{"content":"Tutar sayı olmalı."}}]}"#;
            reply(200, &[("Content-Type", "application/json")], answer)
        }
        _ => reply(401, &[], r#"{"error":{"message":"anahtar yok"}}"#),
    })
    .await;
    let settings = AiSettings {
        url: server.base.clone(),
        model: "yerel".into(),
        verify_tls: true,
        has_key: true,
        key: None,
    };
    let session = HttpSession::default();
    let ask = |key: Option<&str>| {
        chat_request(&settings, key.map(str::to_owned), false, "istem", "")
            .unwrap_or_else(|_| panic!())
    };

    let list = models_request(&settings, None).unwrap_or_else(|_| panic!());
    let (status, text) = session.status_and_text("1", list).await.unwrap();
    assert_eq!(read_models(status, &text, None).unwrap(), ["yerel"]);

    let (status, text) = session
        .status_and_text("2", ask(Some("anahtar")))
        .await
        .unwrap();
    assert_eq!(
        read_answer(status, &text, None).unwrap(),
        "Tutar sayı olmalı."
    );
    assert!(server.received().pop().unwrap().text().contains("istem"));

    let (status, text) = session.status_and_text("3", ask(None)).await.unwrap();
    let error = read_answer(status, &text, None).unwrap_err();
    assert!(error.message.contains("401") && error.message.contains("anahtar yok"));

    // Yanıt açık kalmaz; konsol kaydında anahtar maskelidir.
    assert!(session.read_body("2", 0).is_err());
    let console = serde_json::to_string(&session.console()).unwrap();
    assert!(!console.contains("Bearer anahtar"));
}
