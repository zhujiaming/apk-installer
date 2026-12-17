#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod adb;
mod apk;
mod language;
use language::Language;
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
fn apk_size(path: PathBuf, lang: Language) -> Result<u64, String> {
    if !path.is_absolute() || !is_apk(&path) || !path.is_file() {
        return Err(lang
            .text("请选择有效的 .apk 文件", "Choose a valid .apk file.")
            .into());
    }
    path.metadata().map(|m| m.len()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_apk(app: AppHandle, lang: Language) -> Option<PathBuf> {
    app.dialog()
        .file()
        .set_title(lang.text("选择 APK 文件", "Choose an APK file"))
        .add_filter(lang.text("Android 安装包", "Android package"), &["apk"])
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
async fn configure_adb(
    app: AppHandle,
    reset: bool,
    lang: Language,
) -> Result<Option<PathBuf>, String> {
    let path = if reset {
        None
    } else {
        let Some(file) = app
            .dialog()
            .file()
            .set_title(lang.text(
                "选择可信的 Android SDK 中的 adb",
                "Choose adb from a trusted Android SDK",
            ))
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
            return Err(format!("{} {name}", lang.text("请选择", "Choose")));
        }
        adb::devices(&path, lang).await?;
        Some(path)
    };
    *app.state::<Session>().custom_adb.lock().unwrap() = path;
    adb_path(&app).map(Some)
}

struct WindowLayout {
    top_inset: f64,
}

impl WindowLayout {
    fn new(inner_height: f64, visible_height: f64) -> Self {
        Self {
            top_inset: (inner_height - visible_height).max(0.0),
        }
    }

    fn height(&self, count: usize) -> f64 {
        // Keep in sync with ui/style.css: header, toolbar, footer and device rows.
        self.top_inset + 58.0 + 26.0 + 52.0 + 35.0 * count.clamp(1, 10) as f64
    }
}

fn fit_devices(win: &tauri::WebviewWindow, count: usize) -> tauri::Result<()> {
    let scale = win.scale_factor()?;
    let inner = win.inner_size()?;
    let height = (win.state::<WindowLayout>().height(count) * scale).round() as u32;
    if height == inner.height {
        return Ok(());
    }
    let pos = win.outer_position()?;
    let frame = win.outer_size()?.height.saturating_sub(inner.height);
    win.set_size(tauri::PhysicalSize::new(inner.width, height))?;
    // Preserve the top-left corner unless growing would hide the footer.
    if let Some(screen) = win.current_monitor()? {
        let area = screen.work_area();
        let bottom = area.position.y + area.size.height as i32;
        let max_y = (bottom - (height + frame) as i32).max(area.position.y);
        let y = pos.y.clamp(area.position.y, max_y);
        win.set_position(tauri::PhysicalPosition::new(pos.x, y))?;
    }
    Ok(())
}

#[tauri::command]
async fn devices(
    app: AppHandle,
    window: tauri::WebviewWindow,
    lang: Language,
) -> Result<Vec<adb::Device>, String> {
    let result = adb::devices(&adb_path(&app)?, lang).await;
    // A window manager error should never prevent device enumeration.
    if let Err(err) = fit_devices(&window, result.as_ref().map_or(0, Vec::len)) {
        eprintln!("调整窗口失败：{err}");
    }
    result
}

#[tauri::command]
async fn install(
    app: AppHandle,
    path: String,
    serial: String,
    lang: Language,
) -> Result<adb::Outcome, String> {
    apk_size(PathBuf::from(&path), lang)?;
    adb::install(
        &adb_path(&app)?,
        &serial,
        &path,
        lang,
        |message| async move {
            let Some(window) = app.get_webview_window("main") else {
                return false;
            };
            let (tx, rx) = tokio::sync::oneshot::channel();
            app.dialog()
                .message(message)
                .parent(&window)
                .title(lang.text(
                    "无法覆盖安装，是否卸载后重装？",
                    "Update failed. Uninstall and reinstall?",
                ))
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    lang.text("卸载并重新安装", "Uninstall and reinstall")
                        .into(),
                    lang.text("取消", "Cancel").into(),
                ))
                .show(move |approved| {
                    let _ = tx.send(approved);
                });
            rx.await.unwrap_or(false)
        },
    )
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
            language::set_language,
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
            // On macOS the WebView frame can extend under the title bar. Measure
            // the obscured part once in logical points, before showing the window.
            #[cfg(target_os = "macos")]
            let visible_height = {
                // SAFETY: setup runs on the main thread and win owns this live NSWindow.
                let native = unsafe { &*win.ns_window()?.cast::<objc2_app_kit::NSWindow>() };
                native.contentLayoutRect().size.height
            };
            #[cfg(not(target_os = "macos"))]
            let visible_height = inner.height;
            let layout = WindowLayout::new(inner.height, visible_height);
            let minimum =
                tauri::LogicalSize::new(380.0 - (outer.width - inner.width), layout.height(0));
            app.manage(layout);
            win.set_min_size(Some(minimum))?;
            win.set_size(minimum)?;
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
    fn window_fits_one_to_ten_device_rows() {
        for (count, height) in [
            (0, 171.),
            (1, 171.),
            (2, 206.),
            (9, 451.),
            (10, 486.),
            (11, 486.),
            (100, 486.),
        ] {
            // Normal client area vs. a 171pt WebView with only 139pt visible.
            assert_eq!(WindowLayout::new(171., 171.).height(count), height);
            assert_eq!(WindowLayout::new(171., 139.).height(count), height + 32.);
        }
    }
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
