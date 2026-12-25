use client_core::AppError;
use client_core::library::{
    HistoryItem, NodeRef, Placement, SavedRequest, TabState, Tree, Workspace, WorkspaceContent,
};
use client_core::request::RequestSpec;
use tauri::{State, WebviewWindow};

use super::with_database;
use crate::state::AppState;

/// Workspace'i açar; `id` verilmezse son kullanılanı.
#[tauri::command]
pub async fn open_workspace(
    state: State<'_, AppState>,
    id: Option<String>,
) -> Result<WorkspaceContent, AppError> {
    with_database(&state, move |database| {
        let id = match id {
            Some(id) => id,
            None => database.active_workspace()?,
        };
        database.open_workspace(&id)
    })
    .await
}

/// Kaydedilecek dosyayı sorar; vazgeçilirse `false` döner.
#[tauri::command]
pub async fn export_backup(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("JSON", &["json"])
        .set_file_name("apilet-yedek.json")
        .save_file()
        .await
    else {
        return Ok(false);
    };
    with_database(&state, move |database| {
        Ok(std::fs::write(file.path(), database.export_backup()?)?)
    })
    .await?;
    Ok(true)
}

/// Seçilen yedeği ekler ve ilk workspace'inin kimliğini döndürür.
#[tauri::command]
pub async fn import_backup(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, AppError> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("JSON", &["json"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    with_database(&state, move |database| {
        database.import_backup(&std::fs::read_to_string(file.path())?)
    })
    .await
}

#[tauri::command]
pub async fn list_workspaces(state: State<'_, AppState>) -> Result<Vec<Workspace>, AppError> {
    with_database(&state, move |database| database.workspaces()).await
}

#[tauri::command]
pub async fn create_workspace(
    state: State<'_, AppState>,
    name: String,
) -> Result<Workspace, AppError> {
    with_database(&state, move |database| database.create_workspace(&name)).await
}

#[tauri::command]
pub async fn rename_workspace(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.rename_workspace(&id, &name)
    })
    .await
}

#[tauri::command]
pub async fn delete_workspace(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    with_database(&state, move |database| database.delete_workspace(&id)).await
}

#[tauri::command]
pub async fn get_tree(state: State<'_, AppState>, workspace_id: String) -> Result<Tree, AppError> {
    with_database(&state, move |database| database.tree(&workspace_id)).await
}

#[tauri::command]
pub async fn create_collection(
    state: State<'_, AppState>,
    workspace_id: String,
    name: String,
) -> Result<String, AppError> {
    with_database(&state, move |database| {
        database.create_collection(&workspace_id, &name)
    })
    .await
}

#[tauri::command]
pub async fn create_folder(
    state: State<'_, AppState>,
    place: Placement,
    name: String,
) -> Result<String, AppError> {
    with_database(&state, move |database| {
        database.create_folder(&place, &name)
    })
    .await
}

#[tauri::command]
pub async fn create_request(
    state: State<'_, AppState>,
    place: Placement,
    name: String,
    spec: RequestSpec,
) -> Result<String, AppError> {
    with_database(&state, move |database| {
        database.create_request(&place, &name, spec)
    })
    .await
}

#[tauri::command]
pub async fn update_request(
    state: State<'_, AppState>,
    id: String,
    spec: RequestSpec,
) -> Result<(), AppError> {
    with_database(&state, move |database| database.update_request(&id, spec)).await
}

#[tauri::command]
pub async fn get_request(state: State<'_, AppState>, id: String) -> Result<SavedRequest, AppError> {
    with_database(&state, move |database| database.request(&id)).await
}

#[tauri::command]
pub async fn rename_node(
    state: State<'_, AppState>,
    node: NodeRef,
    name: String,
) -> Result<(), AppError> {
    with_database(&state, move |database| database.rename_node(&node, &name)).await
}

#[tauri::command]
pub async fn delete_node(state: State<'_, AppState>, node: NodeRef) -> Result<(), AppError> {
    with_database(&state, move |database| database.delete_node(&node)).await
}

#[tauri::command]
pub async fn move_collection(
    state: State<'_, AppState>,
    id: String,
    index: usize,
) -> Result<(), AppError> {
    with_database(&state, move |database| database.move_collection(&id, index)).await
}

#[tauri::command]
pub async fn move_node(
    state: State<'_, AppState>,
    node: NodeRef,
    place: Placement,
    index: usize,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.move_node(&node, &place, index)
    })
    .await
}

#[tauri::command]
pub async fn save_tabs(
    state: State<'_, AppState>,
    workspace_id: String,
    tabs: Vec<TabState>,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.save_tabs(&workspace_id, tabs)
    })
    .await
}

#[tauri::command]
pub async fn list_history(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<HistoryItem>, AppError> {
    with_database(&state, move |database| database.history(&workspace_id)).await
}

#[tauri::command]
pub async fn clear_history(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<(), AppError> {
    with_database(&state, move |database| {
        database.clear_history(&workspace_id)
    })
    .await
}

#[tauri::command]
pub async fn get_history_limit(state: State<'_, AppState>) -> Result<u32, AppError> {
    with_database(&state, move |database| database.history_limit()).await
}

#[tauri::command]
pub async fn set_history_limit(state: State<'_, AppState>, limit: u32) -> Result<(), AppError> {
    with_database(&state, move |database| database.set_history_limit(limit)).await
}
