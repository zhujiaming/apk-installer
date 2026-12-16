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

fn parse_devices(text: &str) -> Result<Vec<Device>, String> {
    let mut lines = text
        .lines()
        .skip_while(|s| !s.starts_with("List of devices attached"));
    lines.next().ok_or("无法读取 ADB 设备列表")?;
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

async fn run(adb: &Path, args: &[&str], seconds: u64) -> Result<String, String> {
    let mut command = Command::new(adb);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    command.args(args).kill_on_drop(true).stdin(Stdio::null());
    let out = timeout(Duration::from_secs(seconds), command.output())
        .await
        .map_err(|_| "ADB 超时，请检查设备连接和手机端提示")?
        .map_err(|e| format!("无法运行 ADB：{e}"))?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        return Err(if text.trim().is_empty() {
            format!("ADB 异常退出：{}", out.status)
        } else {
            text.trim().into()
        });
    }
    Ok(text)
}

pub async fn devices(adb: &Path) -> Result<Vec<Device>, String> {
    parse_devices(&run(adb, &["devices", "-l"], 10).await?)
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Installed,
    Reinstalled,
    Cancelled,
}

fn conflict(error: &str) -> Option<&'static str> {
    let detail = error.rsplit_once("Failure [")?.1.split_once(']')?.0;
    let code = detail.split([':', ' ']).next()?;
    Some(match code {
        "INSTALL_FAILED_UPDATE_INCOMPATIBLE" => "应用签名或更新信息不兼容",
        "INSTALL_FAILED_VERSION_DOWNGRADE" => "新安装包的版本低于已安装版本",
        "INSTALL_FAILED_REPLACE_COULDNT_DELETE" => "系统无法替换旧应用",
        "INSTALL_FAILED_ALREADY_EXISTS" | "INSTALL_FAILED_DUPLICATE_PACKAGE" => {
            "已有同名应用，无法直接覆盖"
        }
        "INSTALL_FAILED_PERMISSION_MODEL_DOWNGRADE" => "新旧版本的权限模型不兼容",
        "INSTALL_FAILED_SANDBOX_VERSION_DOWNGRADE" => "新版本使用了更低的沙箱版本",
        "INSTALL_FAILED_UID_CHANGED" => "应用的用户标识已变更",
        "INSTALL_FAILED_SHARED_USER_INCOMPATIBLE" => "共享用户签名不兼容",
        _ => return None,
    })
}

async fn online(adb: &Path, serial: &str) -> Result<Device, String> {
    devices(adb)
        .await?
        .into_iter()
        .find(|d| d.serial == serial && d.state == "device")
        .ok_or_else(|| "设备已断开或尚未授权".into())
}

// Restrict destructive operations to an exact third-party package in the
// foreground Android profile. Never fall back to uninstalling for all users.
async fn installed_user(adb: &Path, device: &Device, package: &str) -> Result<String, String> {
    let id = &device.serial;
    if online(adb, id).await? != *device {
        return Err("设备连接已变化，未卸载".into());
    }
    let user = run(adb, &["-s", id, "shell", "am", "get-current-user"], 10)
        .await?
        .trim()
        .parse::<u32>()
        .map_err(|_| "无法核实 Android 用户，未卸载")?
        .to_string();
    let list = run(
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
        return Err("当前用户下未找到同包名的第三方应用，未卸载".into());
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
    confirm: impl FnOnce(String) -> F,
) -> Result<Outcome, String> {
    let device = online(adb, serial).await?;
    let source = Path::new(file).to_owned();
    let stamp = crate::apk::stamp(&source).ok();
    let error = match run(adb, &["-s", serial, "install", "-r", file], 180)
        .await
        .and_then(|s| install_result(&s))
    {
        Ok(()) => return Ok(Outcome::Installed),
        Err(error) => error,
    };
    let Some(reason) = conflict(&error) else {
        return Err(error);
    };
    let stamp = stamp.ok_or_else(|| format!("{error}\n无法核实文件，未卸载"))?;
    let guard = PROMPTS.lock().await;
    let (copy, package) = tokio::task::spawn_blocking(move || crate::apk::snapshot(&source, stamp))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{error}\n{e}"))?;
    let path = copy.to_str().ok_or("无法读取临时文件路径，未卸载")?;
    let user = installed_user(adb, &device, &package)
        .await
        .map_err(|e| format!("{error}\n{e}"))?;
    let filename = Path::new(file)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let message = format!("{reason}。\n\n设备：{}（{serial}）\n安装包：{filename}\n应用：{package}\n\n卸载会清除该应用在当前 Android 用户（{user}）下的本地数据，无法撤销。重新安装也可能失败。是否继续？", device.model);
    if !confirm(message).await {
        return Ok(Outcome::Cancelled);
    }
    drop(guard);
    if installed_user(adb, &device, &package).await? != user || !copy.is_file() {
        return Err("用户或安装包已变化，未卸载".into());
    }
    run(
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
    .and_then(|s| install_result(&s))
    .map_err(|e| format!("卸载未成功或结果未知，已停止重装：{e}"))?;
    // One attempt only. A second conflict must never recurse into removal.
    run(adb, &["-s", serial, "install", "--user", &user, path], 180)
        .await
        .and_then(|s| install_result(&s))
        .map_err(|e| format!("旧应用已卸载，但重装失败：{e}"))?;
    Ok(Outcome::Reinstalled)
}

fn install_result(text: &str) -> Result<(), String> {
    if text.lines().any(|s| s.trim() == "Success") {
        Ok(())
    } else {
        Err(if text.trim().is_empty() {
            "未收到安装结果".into()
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
        let list = parse_devices("* daemon started successfully *\nList of devices attached\r\n10.0.0.5:5555 device product:x model:Pixel_9_Pro transport_id:1\r\nb\toffline\r\nc unauthorized usb:1-3\n\n").unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].model, "Pixel 9 Pro");
        assert_eq!(list[0].serial, "10.0.0.5:5555");
        assert_eq!(list[1].state, "offline");
        assert_eq!(list[2].state, "unauthorized");
        assert!(parse_devices("daemon error").is_err());
        assert!(parse_devices("List of devices attached\n\n")
            .unwrap()
            .is_empty());
    }
    #[test]
    fn requires_explicit_success() {
        assert!(install_result("Performing Streamed Install\r\nSuccess\r\n").is_ok());
        assert!(install_result("Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]").is_err());
        assert!(install_result("").is_err());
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
            assert!(conflict(&format!(
                "adb: failed to install demo.apk: Failure [INSTALL_FAILED_{code}: details]"
            ))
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
            assert!(conflict(&format!("Failure [INSTALL_FAILED_{code}]")).is_none());
        }
        assert!(conflict("adb: device offline").is_none());
        assert!(conflict("INSTALL_FAILED_VERSION_DOWNGRADE.apk").is_none());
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
            let result = rt.block_on(install(
                &adb,
                "A",
                apk.to_str().unwrap(),
                |message| async move {
                    assert_ne!(mode, "missing");
                    assert!(
                        message.contains("com.example.fixture")
                            && message.contains("清除")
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
