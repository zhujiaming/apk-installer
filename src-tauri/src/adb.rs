use crate::Language;
use serde::Serialize;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

#[derive(Serialize, Debug, PartialEq)]
pub struct Device {
    pub serial: String,
    pub model: String,
    pub state: String,
    #[serde(skip)]
    transport: Option<String>,
}

fn parse_devices(text: &str, lang: Language) -> Result<Vec<Device>, String> {
    let mut lines = text
        .lines()
        .skip_while(|s| !s.starts_with("List of devices attached"));
    lines.next().ok_or(lang.text(
        "无法读取 ADB 设备列表",
        "Could not read the ADB device list.",
    ))?;
    Ok(lines
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            let state = fields.next()?;
            let transport = fields
                .clone()
                .find_map(|f| f.strip_prefix("transport_id:"))
                .map(str::to_owned);
            let model = fields.find_map(|f| f.strip_prefix("model:")).unwrap_or("");
            Some(Device {
                serial: serial.into(),
                transport,
                model: model.replace('_', " "),
                state: state.into(),
            })
        })
        .collect())
}

async fn run(lang: Language, adb: &Path, args: &[&str], seconds: u64) -> Result<String, String> {
    let mut command = Command::new(adb);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    command.args(args).kill_on_drop(true).stdin(Stdio::null());
    let out = timeout(Duration::from_secs(seconds), command.output())
        .await
        .map_err(|_| {
            lang.text(
                "ADB 超时，请检查设备连接和手机端提示",
                "ADB timed out. Check the connection and any prompts on your device.",
            )
        })?
        .map_err(|e| format!("{}{e}", lang.text("无法运行 ADB：", "Could not run ADB: ")))?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        return Err(if text.trim().is_empty() {
            format!(
                "{}{}",
                lang.text("ADB 异常退出：", "ADB exited unexpectedly: "),
                out.status
            )
        } else {
            text.trim().into()
        });
    }
    Ok(text)
}

pub async fn devices(adb: &Path, lang: Language) -> Result<Vec<Device>, String> {
    parse_devices(&run(lang, adb, &["devices", "-l"], 10).await?, lang)
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Installed,
    Reinstalled,
    Cancelled,
}

fn conflict(error: &str, lang: Language) -> Option<&'static str> {
    let detail = error.rsplit_once("Failure [")?.1.split_once(']')?.0;
    let code = detail.split([':', ' ']).next()?;
    Some(match code {
        "INSTALL_FAILED_UPDATE_INCOMPATIBLE" => lang.text(
            "应用签名或更新信息不兼容",
            "The signatures or update metadata do not match",
        ),
        "INSTALL_FAILED_VERSION_DOWNGRADE" => lang.text(
            "新安装包的版本低于已安装版本",
            "This APK is older than the installed version",
        ),
        "INSTALL_FAILED_REPLACE_COULDNT_DELETE" => lang.text(
            "系统无法替换旧应用",
            "Android could not replace the installed app",
        ),
        "INSTALL_FAILED_ALREADY_EXISTS" | "INSTALL_FAILED_DUPLICATE_PACKAGE" => lang.text(
            "已有同名应用，无法直接覆盖",
            "An app with this package name is already installed and cannot be replaced",
        ),
        "INSTALL_FAILED_PERMISSION_MODEL_DOWNGRADE" => lang.text(
            "新旧版本的权限模型不兼容",
            "The permission models are incompatible",
        ),
        "INSTALL_FAILED_SANDBOX_VERSION_DOWNGRADE" => lang.text(
            "新版本使用了更低的沙箱版本",
            "This APK uses an older sandbox version",
        ),
        "INSTALL_FAILED_UID_CHANGED" => {
            lang.text("应用的用户标识已变更", "The app UID has changed")
        }
        "INSTALL_FAILED_SHARED_USER_INCOMPATIBLE" => lang.text(
            "共享用户签名不兼容",
            "The shared user signatures do not match",
        ),
        _ => return None,
    })
}

async fn online(adb: &Path, serial: &str, lang: Language) -> Result<Device, String> {
    devices(adb, lang)
        .await?
        .into_iter()
        .find(|d| d.serial == serial && d.state == "device")
        .ok_or_else(|| {
            lang.text(
                "设备已断开或尚未授权",
                "Device disconnected or not authorized.",
            )
            .into()
        })
}

// Restrict destructive operations to an exact third-party package in the
// foreground Android profile. Never fall back to uninstalling for all users.
async fn installed_user(
    adb: &Path,
    device: &Device,
    package: &str,
    lang: Language,
) -> Result<String, String> {
    let id = &device.serial;
    if online(adb, id, lang).await? != *device {
        return Err(lang
            .text(
                "设备连接已变化，未卸载",
                "Device connection changed. Nothing was uninstalled.",
            )
            .into());
    }
    let user = run(
        lang,
        adb,
        &["-s", id, "shell", "am", "get-current-user"],
        10,
    )
    .await?
    .trim()
    .parse::<u32>()
    .map_err(|_| {
        lang.text(
            "无法核实 Android 用户，未卸载",
            "Could not verify the Android user. Nothing was uninstalled.",
        )
    })?
    .to_string();
    let list = run(
        lang,
        adb,
        &[
            "-s", id, "shell", "pm", "list", "packages", "-3", "--user", &user, package,
        ],
        15,
    )
    .await?;
    if !list
        .lines()
        .any(|line| line.trim().strip_prefix("package:") == Some(package))
    {
        return Err(lang
            .text(
                "当前用户下未找到同包名的第三方应用，未卸载",
                "No matching third-party app for this Android user. Nothing was uninstalled.",
            )
            .into());
    }
    Ok(user)
}

// Installs stay parallel. Only conflicts queue, so prompts cannot overlap or
// authorize a different device, even when multiple devices fail together.
static PROMPTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn install<F: std::future::Future<Output = bool>>(
    adb: &Path,
    serial: &str,
    file: &str,
    lang: Language,
    confirm: impl FnOnce(String) -> F,
) -> Result<Outcome, String> {
    let device = online(adb, serial, lang).await?;
    let source = Path::new(file).to_owned();
    let stamp = crate::apk::stamp(&source).ok();
    let error = match run(lang, adb, &["-s", serial, "install", "-r", file], 180)
        .await
        .and_then(|s| install_result(&s, lang))
    {
        Ok(()) => return Ok(Outcome::Installed),
        Err(error) => error,
    };
    let Some(reason) = conflict(&error, lang) else {
        return Err(error);
    };
    let stamp = stamp.ok_or_else(|| {
        format!(
            "{error}\n{}",
            lang.text(
                "无法核实文件，未卸载",
                "Could not verify the APK. Nothing was uninstalled."
            )
        )
    })?;
    let guard = PROMPTS.lock().await;
    let (copy, package) =
        tokio::task::spawn_blocking(move || crate::apk::snapshot(&source, stamp, lang))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{error}\n{e}"))?;
    let path = copy.to_str().ok_or(lang.text(
        "无法读取临时文件路径，未卸载",
        "Invalid temporary file path. Nothing was uninstalled.",
    ))?;
    let user = installed_user(adb, &device, &package, lang)
        .await
        .map_err(|e| format!("{error}\n{e}"))?;
    let filename = Path::new(file)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let message = match lang {
        Language::Zh => format!("{reason}。\n\n设备：{}（{serial}）\n安装包：{filename}\n应用：{package}\n\n卸载会清除该应用在当前 Android 用户（{user}）下的本地数据，无法撤销。重新安装也可能失败。是否继续？", device.model),
        Language::En => format!("{reason}.\n\nDevice: {} ({serial})\nAPK: {filename}\nPackage: {package}\n\nUninstalling will permanently delete this app's local data for Android user {user}. This cannot be undone. Reinstallation may still fail. Continue?", device.model),
    };
    if !confirm(message).await {
        return Ok(Outcome::Cancelled);
    }
    drop(guard);
    if installed_user(adb, &device, &package, lang).await? != user || !copy.is_file() {
        return Err(lang
            .text(
                "用户或安装包已变化，未卸载",
                "The Android user or APK changed. Nothing was uninstalled.",
            )
            .into());
    }
    run(
        lang,
        adb,
        &[
            "-s",
            serial,
            "shell",
            "pm",
            "uninstall",
            "--user",
            &user,
            &package,
        ],
        90,
    )
    .await
    .and_then(|s| install_result(&s, lang))
    .map_err(|e| {
        format!(
            "{}{e}",
            lang.text(
                "卸载未成功或结果未知，已停止重装：",
                "Uninstall failed or could not be verified. Reinstall stopped: "
            )
        )
    })?;
    // One attempt only. A second conflict must never recurse into removal.
    run(
        lang,
        adb,
        &["-s", serial, "install", "--user", &user, path],
        180,
    )
    .await
    .and_then(|s| install_result(&s, lang))
    .map_err(|e| {
        format!(
            "{}{e}",
            lang.text(
                "旧应用已卸载，但重装失败：",
                "The old app was removed, but reinstall failed: "
            )
        )
    })?;
    Ok(Outcome::Reinstalled)
}

fn install_result(text: &str, lang: Language) -> Result<(), String> {
    if text.lines().any(|s| s.trim() == "Success") {
        Ok(())
    } else {
        Err(if text.trim().is_empty() {
            lang.text("未收到安装结果", "No installation result received.")
                .into()
        } else {
            text.trim().into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_states_and_wireless_serials() {
        let list = parse_devices("* daemon started successfully *\nList of devices attached\r\n10.0.0.5:5555 device product:x model:Pixel_9_Pro transport_id:1\r\nb\toffline\r\nc unauthorized usb:1-3\n\n", Language::Zh).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].model, "Pixel 9 Pro");
        assert_eq!(list[0].serial, "10.0.0.5:5555");
        assert_eq!(list[1].state, "offline");
        assert_eq!(list[2].state, "unauthorized");
        assert!(parse_devices("daemon error", Language::En).is_err());
        assert!(parse_devices("List of devices attached\n\n", Language::En)
            .unwrap()
            .is_empty());
    }
    #[test]
    fn requires_explicit_success() {
        assert!(install_result("Performing Streamed Install\r\nSuccess\r\n", Language::En).is_ok());
        assert!(
            install_result("Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]", Language::En).is_err()
        );
        assert!(install_result("", Language::Zh).is_err());
    }
    #[test]
    fn only_known_replacement_failures_prompt() {
        for code in [
            "UPDATE_INCOMPATIBLE",
            "VERSION_DOWNGRADE",
            "ALREADY_EXISTS",
            "REPLACE_COULDNT_DELETE",
            "DUPLICATE_PACKAGE",
            "UID_CHANGED",
            "SHARED_USER_INCOMPATIBLE",
            "SANDBOX_VERSION_DOWNGRADE",
            "PERMISSION_MODEL_DOWNGRADE",
        ] {
            assert!(conflict(
                &format!(
                    "adb: failed to install demo.apk: Failure [INSTALL_FAILED_{code}: details]"
                ),
                Language::Zh
            )
            .is_some());
        }
        for code in [
            "INVALID_APK",
            "INSUFFICIENT_STORAGE",
            "USER_RESTRICTED",
            "CONFLICTING_PROVIDER",
            "DUPLICATE_PERMISSION",
            "NO_MATCHING_ABIS",
        ] {
            assert!(conflict(&format!("Failure [INSTALL_FAILED_{code}]"), Language::En).is_none());
        }
        assert!(conflict("adb: device offline", Language::En).is_none());
        assert!(conflict("INSTALL_FAILED_VERSION_DOWNGRADE.apk", Language::En).is_none());
    }

    // A private fake ADB records every invocation. No physical device is used.
    #[cfg(unix)]
    #[test]
    fn recovery_requires_confirmation_and_never_loops() {
        use std::{fs, io::Write, os::unix::fs::PermissionsExt};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let apk = root.join("demo test.apk");
        let mut zip = zip::ZipWriter::new(fs::File::create(&apk).unwrap());
        zip.start_file(
            "AndroidManifest.xml",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(include_bytes!("../tests/fixtures/AndroidManifest.axml"))
            .unwrap();
        zip.finish().unwrap();
        let adb = root.join("adb");
        fs::write(&adb,r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
echo "$*" >> calls
mode=$(cat mode)
case "$*" in
  'devices -l') echo 'List of devices attached'; echo "A device model:Pixel transport_id:$(cat transport)" ;;
  '-s A install -r '*) echo 'Failure [INSTALL_FAILED_VERSION_DOWNGRADE]' >&2; exit 1 ;;
  '-s A shell am get-current-user') echo 10 ;;
  '-s A shell pm list packages -3 --user 10 com.example.fixture')
    echo 'package:com.example.fixture.other'
    if [ "$mode" != missing ]; then echo 'package:com.example.fixture'; fi ;;
  '-s A shell pm uninstall --user 10 com.example.fixture')
    if [ "$mode" = denied ]; then echo 'Failure [DELETE_FAILED]'; else echo Success; fi ;;
  '-s A install --user 10 '*)
    test -f "$6" || exit 1
    if [ "$mode" = retry ]; then echo 'Failure [INSTALL_FAILED_VERSION_DOWNGRADE]'; else echo Success; fi ;;
  *) exit 2 ;;
esac
"#).unwrap();
        fs::set_permissions(&adb, fs::Permissions::from_mode(0o700)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for mode in ["cancel", "missing", "disconnect", "denied", "retry", "ok"] {
            fs::write(root.join("transport"), "1").unwrap();
            fs::write(root.join("mode"), mode).unwrap();
            fs::write(root.join("calls"), "").unwrap();
            let lang = if mode == "cancel" {
                Language::En
            } else {
                Language::Zh
            };
            let result = rt.block_on(install(
                &adb,
                "A",
                apk.to_str().unwrap(),
                lang,
                |message| async move {
                    assert_ne!(mode, "missing");
                    assert!(
                        message.contains("com.example.fixture")
                            && message.contains(lang.text("清除", "permanently delete"))
                            && message.contains(lang.text("无法撤销", "cannot be undone"))
                            && message.contains(lang.text("可能失败", "may still fail"))
                            && message.contains(lang.text("低于", "older than"))
                            && message.contains("10")
                            && message.contains("Pixel")
                    );
                    if mode == "disconnect" {
                        fs::write(root.join("transport"), "2").unwrap();
                    }
                    mode != "cancel"
                },
            ));
            let calls = fs::read_to_string(root.join("calls")).unwrap();
            assert_eq!(
                calls.matches("pm uninstall").count(),
                usize::from(matches!(mode, "denied" | "retry" | "ok")),
                "{mode}: {result:?}"
            );
            assert_eq!(
                calls.matches("install --user 10 /").count(),
                usize::from(matches!(mode, "retry" | "ok"))
            );
            match mode {
                "cancel" => assert_eq!(result, Ok(Outcome::Cancelled)),
                "ok" => assert_eq!(result, Ok(Outcome::Reinstalled)),
                "retry" => assert!(result.unwrap_err().contains("旧应用已卸载")),
                _ => assert!(result.is_err()),
            }
        }
    }
}
