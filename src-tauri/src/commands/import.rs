use client_core::language::text;
use client_core::tr;
use std::sync::Arc;

use client_core::codegen::{self, CodeTarget};
use client_core::import::curl::{self, CurlImport};
use client_core::import::{ImportSummary, Imported, parse};
use client_core::request::{Auth, RequestSpec};
use client_core::template::resolve_spec;
use client_core::variables::VariableSet;
use client_core::{AppError, ErrorCode};
use client_http::HttpSession;
use tauri::{State, WebviewWindow};

use super::with_database;
use crate::state::AppState;

/// Seçilen dosyayı içe aktarır; vazgeçilirse `None` döner.
#[tauri::command]
pub async fn import_file(
    window: WebviewWindow,
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Option<ImportSummary>, AppError> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("JSON", &["json"])
        .add_filter(text("Bütün dosyalar", "All files"), &["*"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let imported = blocking(move || {
        let bytes = std::fs::read(file.path()).map_err(|error| {
            AppError::new(
                ErrorCode::Import,
                tr!(
                    "Dosya okunamadı: {error}",
                    "The file could not be read: {error}"
                ),
            )
        })?;
        Ok(parse(&String::from_utf8_lossy(&bytes), None)?)
    })
    .await?;
    store(&state, workspace_id, imported).await.map(Some)
}

/// Belgeyi verilen adresten alıp içe aktarır. İstek konsolda görünür, geçmişe yazılmaz.
#[tauri::command]
pub async fn import_url(
    session: State<'_, Arc<HttpSession>>,
    state: State<'_, AppState>,
    id: String,
    workspace_id: String,
    url: String,
    verify_tls: bool,
    kerberos: bool,
) -> Result<ImportSummary, AppError> {
    let mut spec = RequestSpec::new("GET", url);
    spec.options.verify_tls = verify_tls;
    if kerberos {
        spec.auth = Auth::Kerberos {
            spn: None,
            delegate: false,
        };
    }
    let (text, source) = session.fetch_text(&id, spec).await?;
    let imported = blocking(move || Ok(parse(&text, Some(&source))?)).await?;
    store(&state, workspace_id, imported).await
}

/// Koleksiyonu seçilen dosyaya yazar; vazgeçilirse `false` döner.
#[tauri::command]
pub async fn export_collection(
    window: WebviewWindow,
    state: State<'_, AppState>,
    workspace_id: String,
    id: String,
) -> Result<bool, AppError> {
    let exported = with_database(&state, move |database| {
        database.export_collection(&workspace_id, &id)
    })
    .await?;
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("JSON", &["json"])
        .set_file_name(&exported.name)
        .save_file()
        .await
    else {
        return Ok(false);
    };
    blocking(move || {
        std::fs::write(file.path(), exported.text).map_err(|error| {
            AppError::new(
                ErrorCode::Import,
                tr!(
                    "Dosya yazılamadı: {error}",
                    "The file could not be written: {error}"
                ),
            )
        })
    })
    .await?;
    Ok(true)
}

async fn store(
    state: &AppState,
    workspace_id: String,
    imported: Imported,
) -> Result<ImportSummary, AppError> {
    with_database(state, move |database| {
        database.import_collection(&workspace_id, imported)
    })
    .await
}

/// Büyük belge okunurken diğer komutlar beklemesin.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?
}

#[tauri::command]
pub fn parse_curl(command: String) -> Result<CurlImport, AppError> {
    Ok(curl::parse(&command)?)
}

/// İsteği değişkenleri çözülmüş koda çevirir; istenmedikçe sırlar maskelidir.
#[tauri::command]
pub async fn format_code(
    state: State<'_, AppState>,
    spec: RequestSpec,
    target: CodeTarget,
    workspace_id: Option<String>,
    include_secrets: bool,
) -> Result<String, AppError> {
    let variables = match workspace_id {
        Some(id) => with_database(&state, move |database| database.variable_set(&id)).await?,
        None => VariableSet::default(),
    };
    let resolved = resolve_spec(spec, &variables)?;
    Ok(if include_secrets {
        codegen::format(&resolved, target)
    } else {
        codegen::format_masked(resolved, target, &variables.redactor())
    })
}
