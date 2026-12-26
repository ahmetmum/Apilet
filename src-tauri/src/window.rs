use std::sync::Mutex;

use client_core::WindowState;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, Url, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::state::AppState;

/// Pencereyi kapatıldığı ölçüde ve ekranın ortasında açar. Boş beyaz ekran görünmesin diye
/// sayfa yüklenince gösterilir.
pub fn open(app: &AppHandle) -> tauri::Result<()> {
    let config = app.config();
    let dev_url = config.build.dev_url.clone().filter(|_| tauri::is_dev());
    let window_config = &config.app.windows[0];
    let stored = app
        .state::<AppState>()
        .database()
        .ok()
        .and_then(|database| database.window().ok().flatten());
    let state = stored.unwrap_or(WindowState {
        width: window_config.width as u32,
        height: window_config.height as u32,
        maximized: false,
    });
    let window = WebviewWindowBuilder::from_config(app, window_config)?
        .inner_size(state.width.into(), state.height.into())
        // Kayıttan sonra daha küçük bir ekrana geçilmiş olabilir.
        .prevent_overflow()
        .center()
        .maximized(state.maximized)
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
    remember(&window, state, stored);
    Ok(())
}

/// Ölçü değişikliklerini bellekte izler; kapanırken ve odak başka pencereye geçince yazar.
/// Odak kaybı, Windows'un kapanma olayı göndermeden sonlandırdığı oturum kapanışı içindir.
fn remember(window: &WebviewWindow, state: WindowState, stored: Option<WindowState>) {
    let tracked = Mutex::new((state, stored));
    let target = window.clone();
    window.on_window_event(move |event| {
        let Ok(mut tracked) = tracked.lock() else {
            return;
        };
        let (state, stored) = &mut *tracked;
        match event {
            WindowEvent::Resized(size) => {
                if let (Ok(scale), Ok(maximized)) = (target.scale_factor(), target.is_maximized()) {
                    let size = size.to_logical::<u32>(scale);
                    state.resized(size.width, size.height, maximized);
                }
            }
            WindowEvent::CloseRequested { .. } | WindowEvent::Focused(false)
                if *stored != Some(*state) =>
            {
                // Yazılamazsa yalnızca pencere ölçüsü hatırlanmaz; kapanış engellenmez.
                if let Ok(database) = target.state::<AppState>().database()
                    && database.set_window(*state).is_ok()
                {
                    *stored = Some(*state);
                }
            }
            _ => {}
        }
    });
}

fn is_app_url(url: &Url, dev_url: Option<&Url>) -> bool {
    // Windows'ta `http(s)://tauri.localhost`, diğerlerinde `tauri://localhost`.
    url.host_str() == Some("tauri.localhost")
        || url.scheme() == "tauri"
        || dev_url.is_some_and(|dev| dev.origin() == url.origin())
}
