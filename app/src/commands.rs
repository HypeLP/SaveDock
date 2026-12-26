use std::sync::Arc;

use savedock_core::{
    files::FoundFile,
    import::ImportReport,
    scan::CustomGame,
    store::{BackupStore, Retention},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::{
    settings::backup_folder,
    state::{App, BackupReport, Overview, UiError, UiResult, same},
};

type Shared<'a> = State<'a, Arc<App>>;

/// File work runs on its own thread, so the window always stays responsive.
async fn work<T: Send + 'static>(
    app: &Shared<'_>,
    job: impl FnOnce(&App) -> UiResult<T> + Send + 'static,
) -> UiResult<T> {
    let app = Arc::clone(app.inner());
    tauri::async_runtime::spawn_blocking(move || job(&app)).await.map_err(|e| UiError::new("internal", e))?
}

#[tauri::command]
pub async fn overview(app: Shared<'_>) -> UiResult<Overview> {
    work(&app, App::overview).await
}

#[tauri::command]
pub async fn scan(app: Shared<'_>) -> UiResult<Overview> {
    work(&app, |app| {
        app.scan(None)?;
        app.overview()
    })
    .await
}

#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
    game: String,
}

#[tauri::command]
pub async fn backup(app: Shared<'_>, handle: AppHandle, name: Option<String>) -> UiResult<BackupReport> {
    work(&app, move |app| {
        app.backup(name.as_deref(), |done, total, game| {
            let _ = handle.emit("progress", Progress { done, total, game: game.to_owned() });
        })
    })
    .await
}

#[derive(Serialize)]
pub struct Saves {
    files: Vec<FoundFile>,
    registry: Vec<String>,
}

#[tauri::command]
pub async fn game_files(app: Shared<'_>, name: String) -> UiResult<Saves> {
    work(&app, move |app| {
        let game = app.library().games.into_iter().find(|game| same(&game.name, &name)).unwrap_or_default();
        Ok(Saves { files: game.files, registry: game.registry })
    })
    .await
}

#[derive(Serialize)]
pub struct RestorePlan {
    write: Vec<String>,
    /// Current saves that the version does not contain. Removing them is optional.
    extra: Vec<String>,
}

#[tauri::command]
pub async fn plan(app: Shared<'_>, name: String, id: String) -> UiResult<RestorePlan> {
    work(&app, move |app| {
        let store = app.store()?;
        let version = store.version(&name, &id)?;
        let current = app.current(&name)?;
        let always = store.plan(&version, &current, false)?;
        let mut extra = store.plan(&version, &current, true)?.remove;
        extra.retain(|path| !always.remove.contains(path));
        Ok(RestorePlan { write: always.write, extra })
    })
    .await
}

#[tauri::command]
pub async fn restore(app: Shared<'_>, name: String, id: String, exact: bool) -> UiResult<()> {
    change(app, name, move |store, app, name| Ok(store.restore(&app.current(name)?, &id, exact).map(drop)?)).await
}

#[tauri::command]
pub async fn undo(app: Shared<'_>, name: String) -> UiResult<()> {
    change(app, name, |store, app, name| Ok(store.undo(&app.current(name)?).map(drop)?)).await
}

/// Runs a job that changes the saves on this PC, then looks at them again.
async fn change(
    app: Shared<'_>,
    name: String,
    job: impl FnOnce(&BackupStore, &App, &str) -> UiResult<()> + Send + 'static,
) -> UiResult<()> {
    work(&app, move |app| {
        let result = job(&app.store()?, app, &name);
        app.scan(Some(&name))?;
        result
    })
    .await
}

#[tauri::command]
pub async fn annotate(
    app: Shared<'_>,
    name: String,
    id: String,
    note: Option<String>,
    locked: Option<bool>,
) -> UiResult<()> {
    work(&app, move |app| Ok(app.store()?.annotate(&name, &id, note, locked).map(drop)?)).await
}

#[tauri::command]
pub async fn delete_version(app: Shared<'_>, name: String, id: String) -> UiResult<()> {
    work(&app, move |app| Ok(app.store()?.delete(&name, &id)?)).await
}

#[tauri::command]
pub async fn import_old(app: Shared<'_>) -> UiResult<ImportReport> {
    work(&app, |app| {
        let report = app.store()?.import_old()?;
        app.scan(None)?;
        Ok(report)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsChange {
    language: Option<String>,
    retention: Option<Retention>,
    online_covers: Option<bool>,
}

#[tauri::command]
pub async fn update_settings(app: Shared<'_>, change: SettingsChange) -> UiResult<()> {
    work(&app, move |app| {
        app.change_settings(|settings| {
            if let Some(language) = change.language.filter(|language| ["de", "en"].contains(&language.as_str())) {
                settings.language = Some(language);
            }
            if let Some(Retention { last, daily, weekly }) = change.retention {
                settings.retention =
                    Retention { last: last.clamp(1, 999), daily: daily.min(365), weekly: weekly.min(520) };
            }
            settings.online_covers = change.online_covers.unwrap_or(settings.online_covers);
        })
    })
    .await
}

/// Returns false if the user cancelled.
#[tauri::command]
pub async fn pick_destination(app: Shared<'_>, handle: AppHandle) -> UiResult<bool> {
    let Some(folder) = pick_folder(handle).await? else { return Ok(false) };
    work(&app, move |app| {
        app.change_settings(|settings| settings.destination = Some(backup_folder(&folder)))?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn pick_folder(handle: AppHandle) -> UiResult<Option<String>> {
    pick(move || Some(vec![handle.dialog().file().blocking_pick_folder()?])).await.map(|mut paths| paths.pop())
}

#[tauri::command]
pub async fn pick_files(handle: AppHandle) -> UiResult<Vec<String>> {
    pick(move || handle.dialog().file().blocking_pick_files()).await
}

async fn pick(
    show: impl FnOnce() -> Option<Vec<tauri_plugin_dialog::FilePath>> + Send + 'static,
) -> UiResult<Vec<String>> {
    let picked = tauri::async_runtime::spawn_blocking(show).await.map_err(|e| UiError::new("internal", e))?;
    let paths =
        picked.into_iter().flatten().filter_map(|path| path.into_path().ok()?.into_os_string().into_string().ok());
    Ok(paths.collect())
}

/// Adds or replaces a game with its own save paths. Without paths the entry is removed.
#[tauri::command]
pub async fn save_custom_game(app: Shared<'_>, name: String, paths: Vec<String>) -> UiResult<()> {
    work(&app, move |app| {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(UiError::new("no_name", ""));
        }
        app.change_settings(|settings| {
            settings.custom_games.retain(|game| !same(&game.name, &name));
            if !paths.is_empty() {
                settings.custom_games.push(CustomGame { name: name.clone(), paths });
            }
        })?;
        app.scan(Some(&name)).map(drop)
    })
    .await
}

#[tauri::command]
pub async fn hide_game(app: Shared<'_>, name: String, hidden: bool) -> UiResult<()> {
    work(&app, move |app| {
        app.change_settings(|settings| {
            settings.hidden.retain(|known| !same(known, &name));
            if hidden {
                settings.hidden.insert(name);
            }
        })
    })
    .await
}

#[tauri::command]
pub async fn pick_cover(app: Shared<'_>, handle: AppHandle, name: String) -> UiResult<bool> {
    let show = move || {
        let images = handle.dialog().file().add_filter("JPG, PNG, WebP", &["jpg", "jpeg", "png", "webp"]);
        Some(vec![images.blocking_pick_file()?])
    };
    let Some(path) = pick(show).await?.pop() else { return Ok(false) };
    work(&app, move |app| {
        if crate::covers::image(path.as_ref()).is_none() {
            return Err(UiError::new("bad_image", path));
        }
        app.change_settings(|settings| {
            settings.covers.retain(|game, _| !same(game, &name));
            settings.covers.insert(name, path);
        })?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn reset_cover(app: Shared<'_>, name: String) -> UiResult<()> {
    work(&app, move |app| app.change_settings(|settings| settings.covers.retain(|game, _| !same(game, &name)))).await
}

/// Shows a save in Explorer. Only paths found by the last scan are accepted.
#[tauri::command]
pub async fn reveal_save(app: Shared<'_>, handle: AppHandle, name: String, path: String) -> UiResult<()> {
    work(&app, move |app| {
        let library = app.library();
        let mut games = library.games.iter().filter(|game| same(&game.name, &name));
        if !games.any(|game| game.files.iter().any(|file| file.path == path)) {
            return Err(UiError::new("bad_path", path));
        }
        handle.opener().reveal_item_in_dir(path).map_err(|e| UiError::new("io", e))
    })
    .await
}

#[tauri::command]
pub async fn open_backups(app: Shared<'_>, handle: AppHandle) -> UiResult<()> {
    work(&app, move |app| {
        let folder = app.settings().destination.ok_or(UiError::new("no_destination", ""))?;
        handle.opener().open_path(folder, None::<&str>).map_err(|e| UiError::new("io", e))
    })
    .await
}
