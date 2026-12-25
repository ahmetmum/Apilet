use client_core::AppError;
use client_core::environment::{Environment, VariablePreview, VariableRecord};
use tauri::State;

use super::with_database;
use crate::state::AppState;

#[tauri::command]
pub async fn list_environments(state: State<'_, AppState>) -> Result<Vec<Environment>, AppError> {
    with_database(&state, move |database| database.environments()).await
}

#[tauri::command]
pub async fn create_environment(
    state: State<'_, AppState>,
    name: String,
    color: String,
) -> Result<String, AppError> {
    with_database(&state, move |database| {
        database.create_environment(&name, &color)
    })
    .await
}

#[tauri::command]
pub async fn update_environment(
    state: State<'_, AppState>,
    id: String,
    name: String,
    color: String,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.update_environment(&id, &name, &color)
    })
    .await
}

#[tauri::command]
pub async fn delete_environment(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    with_database(&state, move |database| database.delete_environment(&id)).await
}

#[tauri::command]
pub async fn set_active_environment(
    state: State<'_, AppState>,
    workspace_id: String,
    environment_id: Option<String>,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.set_active_environment(&workspace_id, environment_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn list_variables(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<VariableRecord>, AppError> {
    with_database(&state, move |database| database.variables(&workspace_id)).await
}

#[tauri::command]
pub async fn save_variables(
    state: State<'_, AppState>,
    workspace_id: String,
    records: Vec<VariableRecord>,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.save_variables(&workspace_id, records)
    })
    .await
}

#[tauri::command]
pub async fn preview_variables(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<VariablePreview>, AppError> {
    with_database(&state, move |database| {
        database.variable_previews(&workspace_id)
    })
    .await
}
