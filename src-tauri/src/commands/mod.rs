pub mod ai;
pub mod data_folder;
pub mod environments;
pub mod http;
pub mod import;
pub mod library;

use client_core::{AppError, ErrorCode, Language, ThemePreference};
use client_storage::{Database, StorageError};
use tauri::{AppHandle, State};

use crate::apply_window_theme;
use crate::state::AppState;

#[tauri::command]
pub async fn get_theme(state: State<'_, AppState>) -> Result<ThemePreference, AppError> {
    with_database(&state, |database| database.theme()).await
}

#[tauri::command]
pub async fn set_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    theme: ThemePreference,
) -> Result<(), AppError> {
    with_database(&state, move |database| database.set_theme(theme)).await?;
    apply_window_theme(&app, theme);
    Ok(())
}

/// Kayıtlı dil; ilk açılışta `None` döner, arayüz sistem diline göre seçip kaydeder.
#[tauri::command]
pub async fn get_language(state: State<'_, AppState>) -> Result<Option<Language>, AppError> {
    with_database(&state, |database| database.language()).await
}

/// Dil, veritabanına yazılamasa bile bu oturumda geçerli olur.
#[tauri::command]
pub async fn set_language(state: State<'_, AppState>, language: Language) -> Result<(), AppError> {
    language.make_current();
    with_database(&state, move |database| database.set_language(language)).await
}

/// Bloklayan veritabanı işini async thread'lerin dışında çalıştırır.
async fn with_database<T: Send + 'static>(
    state: &AppState,
    work: impl FnOnce(&Database) -> Result<T, StorageError> + Send + 'static,
) -> Result<T, AppError> {
    let database = state.database()?;
    tauri::async_runtime::spawn_blocking(move || work(&database))
        .await
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?
        .map_err(AppError::from)
}
