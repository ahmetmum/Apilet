use std::sync::Arc;

use client_core::AppError;
use client_core::ai::{self, AiFill, AiSettings, AiTask};
use client_core::docs::RequestDocs;
use client_core::request::RequestSpec;
use client_core::template::resolve_spec;
use client_core::variables::VariableSet;
use client_http::HttpSession;
use tauri::State;

use super::http::with_session;
use super::with_database;
use crate::state::AppState;

type Session<'a> = State<'a, Arc<HttpSession>>;

#[tauri::command]
pub async fn get_ai_settings(state: State<'_, AppState>) -> Result<Option<AiSettings>, AppError> {
    with_database(&state, |database| database.ai_settings()).await
}

#[tauri::command]
pub async fn save_ai_settings(
    state: State<'_, AppState>,
    settings: AiSettings,
) -> Result<(), AppError> {
    with_database(&state, move |database| database.set_ai_settings(settings)).await
}

/// Henüz kaydedilmemiş ayarlarla sunucudaki modelleri listeler.
#[tauri::command]
pub async fn list_ai_models(
    session: Session<'_>,
    state: State<'_, AppState>,
    id: String,
    settings: AiSettings,
) -> Result<Vec<String>, AppError> {
    let key = match &settings.key {
        Some(key) => Some(key.trim().to_owned()),
        None if settings.has_key => with_database(&state, |database| database.ai_key()).await?,
        None => None,
    };
    let request = ai::models_request(&settings, key.clone())?;
    let (status, text) = session.status_and_text(&id, request).await?;
    ai::read_models(status, &text, key.as_deref())
}

/// Modele gidecek, sırları maskelenmiş metni hazırlar; hiçbir şey göndermez.
#[tauri::command]
pub async fn ai_prompt(
    session: Session<'_>,
    state: State<'_, AppState>,
    task: AiTask,
    spec: RequestSpec,
    docs: Option<RequestDocs>,
    workspace_id: Option<String>,
) -> Result<String, AppError> {
    let variables = match workspace_id {
        Some(id) => with_database(&state, move |database| database.variable_set(&id)).await?,
        None => VariableSet::default(),
    };
    let body = match &task {
        AiTask::ExplainResponse { id, .. } => {
            let id = id.clone();
            // Gövdesi saklanmamış geçmiş kaydı da gövdesiz sorulabilir.
            with_session(&session, move |session| session.text_sample(&id))
                .await
                .unwrap_or_default()
        }
        AiTask::Fill | AiTask::ExplainError { .. } => None,
    };
    let spec = match &task {
        // Öneri isteğe geri yazılır; değişken başvuruları korunmalıdır.
        AiTask::Fill => spec,
        _ => resolve_spec(spec.clone(), &variables).unwrap_or(spec),
    };
    let redactor = variables.redactor();
    Ok(ai::prompt(
        &task,
        spec,
        docs.as_ref(),
        body.as_deref(),
        &redactor,
    ))
}

#[tauri::command]
pub async fn ai_explain(
    session: Session<'_>,
    state: State<'_, AppState>,
    id: String,
    prompt: String,
    note: String,
) -> Result<String, AppError> {
    ask(&session, &state, &id, false, &prompt, &note).await
}

#[tauri::command]
pub async fn ai_fill(
    session: Session<'_>,
    state: State<'_, AppState>,
    id: String,
    prompt: String,
    note: String,
    spec: RequestSpec,
    docs: Option<RequestDocs>,
) -> Result<AiFill, AppError> {
    let answer = ask(&session, &state, &id, true, &prompt, &note).await?;
    ai::read_fill(&answer, spec, docs.as_ref())
}

async fn ask(
    session: &HttpSession,
    state: &AppState,
    id: &str,
    fill: bool,
    prompt: &str,
    note: &str,
) -> Result<String, AppError> {
    let (settings, key) = with_database(state, |database| {
        Ok((database.ai_settings()?, database.ai_key()?))
    })
    .await?;
    let settings = settings.ok_or_else(ai::not_configured)?;
    let request = ai::chat_request(&settings, key.clone(), fill, prompt, note)?;
    let (status, text) = session.status_and_text(id, request).await?;
    ai::read_answer(status, &text, key.as_deref())
}
