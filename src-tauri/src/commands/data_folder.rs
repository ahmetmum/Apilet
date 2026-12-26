use std::path::PathBuf;

use client_core::data_folder::{DataFolder, DataFolders};
use client_core::{AppError, ErrorCode};
use client_storage::{Storage, StorageError};
use tauri::{AppHandle, State, WebviewWindow};

use crate::apply_preferences;
use crate::state::AppState;

#[tauri::command]
pub async fn get_data_folders(state: State<'_, AppState>) -> Result<DataFolders, AppError> {
    with_storage(&state, |storage| storage.folders()).await
}

/// Klasör seçtirir ve denetler; vazgeçilirse `None` döner. Hiçbir şeyi taşımaz.
#[tauri::command]
pub async fn pick_data_folder(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<DataFolder>, AppError> {
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    with_storage(&state, move |storage| storage.inspect(folder.path()))
        .await
        .map(Some)
}

/// Verileri taşır veya klasördeki verileri açar. Arayüz ardından yeniden yüklenmelidir.
#[tauri::command]
pub async fn change_data_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), AppError> {
    with_storage(&state, move |storage| {
        storage.change_folder(&PathBuf::from(path))
    })
    .await?;
    apply_preferences(&app, &state);
    Ok(())
}

async fn with_storage<T: Send + 'static>(
    state: &AppState,
    work: impl FnOnce(&Storage) -> Result<T, StorageError> + Send + 'static,
) -> Result<T, AppError> {
    let storage = state.storage.clone();
    tauri::async_runtime::spawn_blocking(move || work(&storage))
        .await
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?
        .map_err(AppError::from)
}
