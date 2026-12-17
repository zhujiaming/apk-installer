### APK Installer 2.2.0

- **中英双语**：默认跟随系统，中文系统使用简体中文，其他系统使用英文。右上角「···」→「语言」可手动切换，立即生效并记住选择。
- **界面和安装日志**：窗口标题、设备状态、设置、安装提示和卸载重装确认支持两种语言。切换时保留已选设备和本次日志，ADB 原始诊断信息不改写。
- **使用说明**：更新了中文和英文 README，新增安装日志、设置和新版主界面的截图。

### What's new

- The app follows your system language by default: Simplified Chinese for Chinese locales, English otherwise. Go to **··· → Language** to switch immediately. Your choice is saved.
- Window titles, device states, settings, the installation log and reinstall confirmations now support both languages. Switching preserves device selections and the session log. ADB diagnostics stay verbatim.
- The Chinese and English guides include screenshots of the main window, installation log and settings.

| Platform / 平台 | File suffix / 文件后缀 |
| --- | --- |
| Windows 10/11 x64 | `windows-x64.exe` |
| macOS 11+ · Apple silicon | `macos-arm64.dmg` |
| macOS 11+ · Intel | `macos-x64.dmg` |

macOS 使用临时签名、未公证，Windows 未签名。请核对下载来源及 `SHA256SUMS.txt`。
The macOS builds are ad hoc signed and not notarized. The Windows build is unsigned. Check the source and verify `SHA256SUMS.txt`.
