use std::sync::Arc;

use client_core::console::ConsoleEntry;
use client_core::library::{HistoryDetail, SendResult};
use client_core::request::RequestSpec;
use client_core::response::BodyChunk;
use client_core::template::resolve_spec;
use client_core::variables::VariableSet;
use client_core::{AppError, ErrorCode};
use client_http::{HttpError, HttpSession};
use client_storage::NewHistory;
use tauri::{State, WebviewWindow};

use super::with_database;
use crate::state::AppState;

type Session<'a> = State<'a, Arc<HttpSession>>;

/// Değişkenleri çözer, isteği gönderir ve sonucu geçmişe ekler.
///
/// Geçmişe çözülmemiş hali yazılır; gizli değişkenlerin değeri oraya düşmez.
#[tauri::command]
pub async fn send_request(
    session: Session<'_>,
    state: State<'_, AppState>,
    id: String,
    spec: RequestSpec,
    workspace_id: Option<String>,
    request_id: Option<String>,
) -> Result<SendResult, AppError> {
    let variables = match workspace_id.clone() {
        Some(workspace_id) => {
            with_database(&state, move |database| database.variable_set(&workspace_id)).await?
        }
        None => VariableSet::default(),
    };
    let resolved = resolve_spec(spec.clone(), &variables)?;
    let redactor = variables.redactor();
    let result = session.send_redacted(&id, resolved, &redactor).await;
    let outcome = result.as_ref().map_err(ToString::to_string).cloned();
    let body = session.small_body(&id);
    let recorded = match workspace_id {
        Some(workspace_id) => {
            with_database(&state, move |database| {
                database.add_history(NewHistory {
                    workspace_id: &workspace_id,
                    request_id: request_id.as_deref(),
                    spec,
                    result: outcome.as_ref().map_err(Clone::clone),
                    body,
                    redactor: &redactor,
                })
            })
            .await
        }
        None => Ok(()),
    };
    Ok(SendResult {
        response: result?,
        history_error: recorded.err().map(|error| error.message),
    })
}

#[tauri::command]
pub fn cancel_request(session: Session<'_>, id: String) {
    session.cancel(&id);
}

#[tauri::command]
pub fn close_response(session: Session<'_>, id: String) {
    session.close_response(&id);
}

#[tauri::command]
pub async fn read_body(
    session: Session<'_>,
    id: String,
    offset: u64,
) -> Result<BodyChunk, AppError> {
    with_session(&session, move |session| session.read_body(&id, offset)).await
}

#[tauri::command]
pub async fn formatted_json(session: Session<'_>, id: String) -> Result<String, AppError> {
    with_session(&session, move |session| session.formatted_json(&id)).await
}

/// Geçmiş kaydını açar; kayıtlı gövde `response_id` ile okunabilir hale gelir.
#[tauri::command]
pub async fn open_history(
    session: Session<'_>,
    state: State<'_, AppState>,
    id: String,
    response_id: String,
) -> Result<HistoryDetail, AppError> {
    let (mut detail, body) =
        with_database(&state, move |database| database.history_detail(&id)).await?;
    if let (Some(response), Some(body)) = (&mut detail.response, body) {
        let content_type = response
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case("content-type"))
            .map(|header| header.value.clone());
        response.kind = with_session(&session, move |session| {
            session.open_stored(&response_id, body, content_type.as_deref())
        })
        .await?;
    }
    Ok(detail)
}

#[tauri::command]
pub fn console_entries(session: Session<'_>) -> Vec<ConsoleEntry> {
    session.console()
}

#[tauri::command]
pub fn clear_console(session: Session<'_>) {
    session.clear_console();
}

/// Dosya seçme penceresini açar; vazgeçilirse `None` döner.
#[tauri::command]
pub async fn pick_file(window: WebviewWindow) -> Option<String> {
    let file = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .pick_file()
        .await?;
    Some(file.path().to_string_lossy().into_owned())
}

pub(super) async fn with_session<T: Send + 'static>(
    session: &Arc<HttpSession>,
    work: impl FnOnce(&HttpSession) -> Result<T, HttpError> + Send + 'static,
) -> Result<T, AppError> {
    let session = session.clone();
    tauri::async_runtime::spawn_blocking(move || work(&session))
        .await
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?
        .map_err(AppError::from)
}
