### APK 安装器 2.1.1

- **修复设备列表显示**：解决 macOS 下已识别设备、但设备行被标题栏挤压而不可见的问题。设备信息和底部安装按钮均可完整显示。
- **保证最小高度**：无设备或仅连接一台时，列表至少保留一行（35 px）。窗口随设备数量变化，最多显示十行，超出后滚动查看。
- **更新图标**：Windows、macOS 和安装窗口统一使用带 Android 机器人和向下安装箭头的手机图标。

| 系统 | 下载文件后缀 |
| --- | --- |
| Windows 10/11 x64 | `windows-x64.exe` |
| macOS 11+，Apple 芯片 | `macos-arm64.dmg` |
| macOS 11+，Intel | `macos-x64.dmg` |

内置 ADB。手机需开启 USB 调试并确认授权。Windows 使用系统 WebView2，缺失时需联网下载。macOS 使用临时签名、未做 Apple 公证，Windows 未使用商业代码签名；系统可能提示无法验证开发者。请核对来源及 `SHA256SUMS.txt`。
