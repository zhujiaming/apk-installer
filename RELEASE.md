### APK 安装器 · Tauri 版

- 380 × 240 亮色小窗口，支持拖放、浏览和系统关联打开 APK。
- 再次双击复用同一窗口。默认需要点击安装；右上角可开启仅本次运行有效的自动安装。
- 自动检测设备连接和断开，显示型号、序列号及授权状态，支持同时安装到多台设备、查看逐台日志和指定 ADB。

| 系统 | 下载文件后缀 |
| --- | --- |
| Windows 10/11 x64 | `windows-x64.exe` |
| macOS 11+，Apple 芯片 | `macos-arm64.dmg` |
| macOS 11+，Intel | `macos-x64.dmg` |

内置 ADB。手机需开启 USB 调试并确认授权。Windows 使用系统 WebView2，缺失时需联网下载。macOS 使用临时签名、未做 Apple 公证，Windows 未使用商业代码签名；系统可能提示无法验证开发者。请核对来源及 `SHA256SUMS.txt`。
