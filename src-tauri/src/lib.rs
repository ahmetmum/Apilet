mod commands;
mod state;
mod window;

use std::sync::Arc;

use client_core::ThemePreference;
use client_http::HttpSession;
use tauri::{AppHandle, Manager, Theme};

use state::AppState;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_theme,
            commands::set_theme,
            commands::get_language,
            commands::set_language,
            commands::ai::get_ai_settings,
            commands::ai::save_ai_settings,
            commands::ai::list_ai_models,
            commands::ai::ai_prompt,
            commands::ai::ai_explain,
            commands::ai::ai_fill,
            commands::data_folder::get_data_folders,
            commands::data_folder::pick_data_folder,
            commands::data_folder::change_data_folder,
            commands::environments::list_environments,
            commands::environments::create_environment,
            commands::environments::update_environment,
            commands::environments::delete_environment,
            commands::environments::set_active_environment,
            commands::environments::list_variables,
            commands::environments::save_variables,
            commands::environments::preview_variables,
            commands::http::send_request,
            commands::http::cancel_request,
            commands::http::close_response,
            commands::http::read_body,
            commands::http::formatted_json,
            commands::http::open_history,
            commands::http::console_entries,
            commands::http::clear_console,
            commands::http::pick_file,
            commands::import::import_file,
            commands::import::import_url,
            commands::import::export_collection,
            commands::import::parse_curl,
            commands::import::format_code,
            commands::library::open_workspace,
            commands::library::export_backup,
            commands::library::import_backup,
            commands::library::list_workspaces,
            commands::library::create_workspace,
            commands::library::rename_workspace,
            commands::library::delete_workspace,
            commands::library::get_tree,
            commands::library::create_collection,
            commands::library::create_folder,
            commands::library::create_request,
            commands::library::update_request,
            commands::library::get_request,
            commands::library::rename_node,
            commands::library::delete_node,
            commands::library::move_collection,
            commands::library::move_node,
            commands::library::save_tabs,
            commands::library::list_history,
            commands::library::clear_history,
            commands::library::get_history_limit,
            commands::library::set_history_limit,
        ])
        .setup(|app| {
            let folder = app.path().app_local_data_dir()?;
            let state = AppState::open(folder);
            apply_preferences(app.handle(), &state);
            app.manage(state);
            app.manage(Arc::new(HttpSession::default()));
            window::open(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Apilet başlatılamadı");
}

/// Kayıtlı dili ve temayı uygular. Veritabanı açılamazsa pencere yine açılır; arayüz hatayı
/// komuttan öğrenir.
fn apply_preferences(app: &AppHandle, state: &AppState) {
    let database = state.database();
    if let Ok(database) = &database
        && let Ok(Some(language)) = database.language()
    {
        language.make_current();
    }
    let theme = database
        .and_then(|database| Ok(database.theme()?))
        .unwrap_or_default();
    apply_window_theme(app, theme);
}

fn apply_window_theme(app: &AppHandle, theme: ThemePreference) {
    app.set_theme(match theme {
        ThemePreference::System => None,
        ThemePreference::Light => Some(Theme::Light),
        ThemePreference::Dark => Some(Theme::Dark),
    });
}
