#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod adb;
mod apk;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[derive(Default)]
struct Session {
    pending: Mutex<Option<PathBuf>>,
    custom_adb: Mutex<Option<PathBuf>>,
}

fn is_apk(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
}

fn file_arg(args: impl Iterator<Item = PathBuf>, cwd: &Path) -> Option<PathBuf> {
    args.skip(1)
        .filter(|p| is_apk(p))
        .last()
        .map(|p| cwd.join(p))
}

// Keep the latest request until the webview has subscribed, even at cold start.
fn opened(app: &AppHandle, file: Option<PathBuf>) {
    if let Some(file) = file {
        *app.state::<Session>().pending.lock().unwrap() = Some(file);
        let _ = app.emit("open-apk", ());
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn take_open(session: State<'_, Session>) -> Option<PathBuf> {
    session.pending.lock().unwrap().take()
}

#[tauri::command]
fn apk_size(path: PathBuf) -> Result<u64, String> {
    if !path.is_absolute() || !is_apk(&path) || !path.is_file() {
        return Err("请选择有效的 .apk 文件".into());
    }
    path.metadata().map(|m| m.len()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_apk(app: AppHandle) -> Option<PathBuf> {
    app.dialog()
        .file()
        .add_filter("Android 安装包", &["apk"])
        .blocking_pick_file()?
        .into_path()
        .ok()
}

fn adb_path(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(path) = app.state::<Session>().custom_adb.lock().unwrap().clone() {
        return Ok(path);
    }
    let name = if cfg!(windows) { "adb.exe" } else { "adb" };
    Ok(app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("tools")
        .join(name))
}

#[tauri::command]
async fn configure_adb(app: AppHandle, reset: bool) -> Result<Option<PathBuf>, String> {
    let path = if reset {
        None
    } else {
        let Some(file) = app
            .dialog()
            .file()
            .set_title("选择可信的 Android SDK 中的 adb")
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let name = if cfg!(windows) { "adb.exe" } else { "adb" };
        if !path.is_file()
            || !path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return Err(format!("请选择 {name}"));
        }
        adb::devices(&path).await?;
        Some(path)
    };
    *app.state::<Session>().custom_adb.lock().unwrap() = path;
    adb_path(&app).map(Some)
}

#[tauri::command]
async fn devices(app: AppHandle) -> Result<Vec<adb::Device>, String> {
    adb::devices(&adb_path(&app)?).await
}

#[tauri::command]
async fn install(app: AppHandle, path: String, serial: String) -> Result<adb::Outcome, String> {
    apk_size(PathBuf::from(&path))?;
    adb::install(&adb_path(&app)?, &serial, &path, |message| async move {
        let Some(window) = app.get_webview_window("main") else {
            return false;
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog()
            .message(message)
            .parent(&window)
            .title("无法覆盖安装，是否卸载后重装？")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                "卸载并重新安装".into(),
                "取消".into(),
            ))
            .show(move |approved| {
                let _ = tx.send(approved);
            });
        rx.await.unwrap_or(false)
    })
    .await
}

fn main() {
    let initial = file_arg(
        std::env::args_os().map(PathBuf::from),
        &std::env::current_dir().unwrap_or_default(),
    );
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            opened(
                app,
                file_arg(args.into_iter().map(PathBuf::from), Path::new(&cwd)),
            );
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Session {
            pending: Mutex::new(initial),
            ..Session::default()
        })
        .invoke_handler(tauri::generate_handler![
            take_open,
            apk_size,
            pick_apk,
            configure_adb,
            devices,
            install
        ])
        .setup(|app| {
            let win = app.get_webview_window("main").unwrap();
            // Electron specified outer bounds; Tauri's config specifies the client area.
            let scale = win.scale_factor()?;
            let inner = win.inner_size()?.to_logical::<f64>(scale);
            let outer = win.outer_size()?.to_logical::<f64>(scale);
            win.set_size(tauri::LogicalSize::new(
                380.0 - (outer.width - inner.width),
                240.0 - (outer.height - inner.height),
            ))?;
            win.center()?;
            win.show()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("无法启动 APK 安装器")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                opened(
                    _app,
                    urls.into_iter()
                        .rev()
                        .filter_map(|url| url.to_file_path().ok())
                        .find(|p| is_apk(p)),
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_relative_and_mixed_case_paths() {
        let args = ["installer", "a.apk", "目录/foo & bar.APK", "bad.apk.zip"]
            .into_iter()
            .map(PathBuf::from);
        assert_eq!(
            file_arg(args, Path::new("downloads")),
            Some(PathBuf::from("downloads/目录/foo & bar.APK"))
        );
        assert!(!is_apk(Path::new("app.apk.bak")));
    }
}
