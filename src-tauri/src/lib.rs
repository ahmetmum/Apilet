mod commands;
mod state;

use std::sync::Arc;

use client_core::ThemePreference;
use client_http::HttpSession;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, Theme, Url, WebviewWindowBuilder};

use state::AppState;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_theme,
            commands::set_theme,
            commands::get_language,
            commands::set_language,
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
            let path = app.path().app_local_data_dir()?.join("apilet.db");
            let state = AppState::open(&path);
            if let Ok(database) = state.database()
                && let Ok(Some(language)) = database.language()
            {
                language.make_current();
            }
            // Veritabanı açılamazsa pencere yine açılır; arayüz hatayı komuttan öğrenir.
            let theme = state
                .database()
                .and_then(|database| Ok(database.theme()?))
                .unwrap_or_default();
            app.manage(state);
            app.manage(Arc::new(HttpSession::default()));
            apply_window_theme(app.handle(), theme);
            open_main_window(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Apilet başlatılamadı");
}

/// Pencere, boş beyaz ekran görünmesin diye sayfa yüklenince gösterilir.
fn open_main_window(app: &AppHandle) -> tauri::Result<()> {
    let config = app.config();
    let dev_url = config.build.dev_url.clone().filter(|_| tauri::is_dev());
    WebviewWindowBuilder::from_config(app, &config.app.windows[0])?
        // Forma yazılan sırlar WebView2 profiline kaydedilmesin.
        .general_autofill_enabled(false)
        .on_navigation(move |url| is_app_url(url, dev_url.as_ref()))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = window.show();
            }
        })
        .build()?;
    Ok(())
}

fn is_app_url(url: &Url, dev_url: Option<&Url>) -> bool {
    // Windows'ta `http(s)://tauri.localhost`, diğerlerinde `tauri://localhost`.
    url.host_str() == Some("tauri.localhost")
        || url.scheme() == "tauri"
        || dev_url.is_some_and(|dev| dev.origin() == url.origin())
}

fn apply_window_theme(app: &AppHandle, theme: ThemePreference) {
    app.set_theme(match theme {
        ThemePreference::System => None,
        ThemePreference::Light => Some(Theme::Light),
        ThemePreference::Dark => Some(Theme::Dark),
    });
}
