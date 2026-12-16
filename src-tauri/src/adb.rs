use serde::Serialize;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

#[derive(Serialize, Debug, PartialEq)]
pub struct Device {
    pub serial: String,
    pub model: String,
    pub state: String,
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
            let model = fields.find_map(|f| f.strip_prefix("model:")).unwrap_or("");
            Some(Device {
                serial: serial.into(),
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

pub async fn install(adb: &Path, serial: &str, file: &str) -> Result<(), String> {
    if !devices(adb)
        .await?
        .iter()
        .any(|d| d.serial == serial && d.state == "device")
    {
        return Err("设备已断开或尚未授权".into());
    }
    let text = run(adb, &["-s", serial, "install", "-r", file], 180).await?;
    install_result(&text)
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
}
