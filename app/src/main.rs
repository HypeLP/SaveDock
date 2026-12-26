#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod covers;
mod icon;
mod settings;
mod state;

use std::{path::PathBuf, sync::Arc};

use savedock_core::folders::Folders;
use tauri::{
    Manager, UriSchemeContext, UriSchemeResponder, Wry,
    http::{Request, Response},
};
use tokio::sync::Semaphore;

use state::App;

/// A program without a console would otherwise just vanish when its window cannot be created.
fn report_crashes() {
    use windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
        core::{HSTRING, w},
    };
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        default(panic);
        if std::thread::current().name() == Some("main") {
            // SAFETY: both strings are NUL-terminated and live through the call.
            unsafe { MessageBoxW(None, &HSTRING::from(panic.to_string()), w!("SaveDock"), MB_ICONERROR) };
        }
    }));
}

fn main() {
    report_crashes();
    let folders = Folders::current();
    let folder = std::env::var_os("SAVEDOCK_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(folders.get("winLocalAppData").unwrap_or(".")).join("SaveDock"));
    let app = Arc::new(App::new(folder, folders));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(app)
        .manage(Arc::new(Semaphore::new(6)))
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                blend_title_bar(&window);
            }
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("cover", serve_image)
        .invoke_handler(tauri::generate_handler![
            commands::overview,
            commands::scan,
            commands::backup,
            commands::game_files,
            commands::plan,
            commands::restore,
            commands::undo,
            commands::annotate,
            commands::delete_version,
            commands::import_old,
            commands::update_settings,
            commands::pick_destination,
            commands::pick_folder,
            commands::pick_files,
            commands::save_custom_game,
            commands::hide_game,
            commands::pick_cover,
            commands::reset_cover,
            commands::reveal_save,
            commands::open_backups,
        ])
        .run(tauri::generate_context!())
        .expect("the window could not be created");
}

/// Gives the title bar the colour of the page. Windows 10 does not support this and keeps its own.
fn blend_title_bar(window: &tauri::WebviewWindow) {
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute},
    };
    let Ok(handle) = window.hwnd() else { return };
    // `--side` of the style sheet as 0x00BBGGRR.
    let color: u32 = 0x0012_100f;
    // SAFETY: the pointer and size describe `color`, which lives through the call.
    let _ = unsafe {
        DwmSetWindowAttribute(HWND(handle.0), DWMWA_CAPTION_COLOR, (&raw const color).cast(), size_of::<u32>() as u32)
    };
}

/// Serves `/cover/<game>` and `/icon/<game>` to the interface.
fn serve_image(context: UriSchemeContext<'_, Wry>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let handle = context.app_handle();
    let app = handle.state::<Arc<App>>().inner().clone();
    let limit = handle.state::<Arc<Semaphore>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        let _permit = limit.acquire_owned().await;
        let image = tauri::async_runtime::spawn_blocking(move || {
            let (kind, name) = request.uri().path().trim_start_matches('/').split_once('/')?;
            let name = decode(name)?;
            match kind {
                "cover" => app.cover(&name),
                "icon" => app.icon(&name),
                _ => None,
            }
        })
        .await
        .ok()
        .flatten();
        let response = match image {
            Some(bytes) => Response::builder()
                .header("Content-Type", covers::mime(&bytes).unwrap_or("application/octet-stream"))
                .header("Cache-Control", "max-age=3600")
                .body(bytes),
            None => Response::builder().status(404).body(Vec::new()),
        };
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        if *first == b'%' {
            let digits = std::str::from_utf8(tail.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_game_names() {
        assert_eq!(super::decode("J%C3%B6rg%27s%20Game%2F2").as_deref(), Some("Jörg's Game/2"));
        assert_eq!(super::decode("100%"), None);
    }
}
