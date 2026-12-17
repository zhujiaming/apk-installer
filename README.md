# APK Installer

简体中文 · [English](README.en.md)　|　[下载最新版](https://github.com/zhujiaming/apk-installer/releases/latest) · [构建记录](https://github.com/zhujiaming/apk-installer/actions/workflows/release.yml)

在 Windows 或 macOS 上双击一个 APK，选择一台或多台 Android 设备，一次完成安装。内置 ADB，无需单独安装 Android SDK。

## 界面预览

| 选择设备 | 安装日志 |
| :---: | :---: |
| <img src="snapshot/preview.png" width="380" alt="三台设备全部在线且已选中，准备批量安装"> | <img src="snapshot/log.png" width="380" alt="按时间显示每台设备的安装及重装结果"> |

截图使用示例 APK 和模拟设备。点击窗口左下角的状态文字可查看每台设备的安装结果、取消记录和 ADB 错误。日志仅保留本次运行的最近 150 条。

## 快速开始

1. 在 [Releases](https://github.com/zhujiaming/apk-installer/releases/latest) 中选择安装包：

   | 系统 | 文件后缀 |
   | --- | --- |
   | Windows 10/11 x64 | `windows-x64.exe` |
   | macOS 11+，Apple 芯片 | `macos-arm64.dmg` |
   | macOS 11+，Intel | `macos-x64.dmg` |

   macOS 打开 DMG，将应用拖入「应用程序」。Windows 若缺少 WebView2，安装程序会联网下载。macOS 使用临时签名，未做 Apple 公证；Windows 未使用商业代码签名。请核对下载来源和 `SHA256SUMS.txt`。
2. 在手机上开启 USB 调试，连接电脑并确认授权。设备列表每 2 秒刷新一次，点击刷新按钮也可立即检测。列表最少一行，最多显示十行，更多设备可滚动查看。
3. 浏览、拖入或双击打开 APK。只有一台设备首次上线时会自动选中；也可手动勾选多台或全选。离线及待授权设备不可选。
4. 点击「安装」，留意手机上的提示。再次打开 APK 会复用当前窗口并保留仍在线的选择。安装期间打开多个文件时，当前任务结束后只切换到最后一个文件。

## 语言与安装设置

<img src="snapshot/settings.png" width="380" alt="安装设置中的语言选择、自动安装和 ADB 路径">

点击右上角「···」打开设置：

- **语言**：默认「跟随系统」。中文系统显示简体中文，其他语言显示英文。也可指定「简体中文」或「English」，立即生效并在下次启动时保留。选择「跟随系统」即可清除偏好。ADB 和系统返回的原始错误保留原文。
- **再次双击 APK 时自动安装**：只对本次运行有效，目标是当前已选设备。所选设备掉线或切换 ADB 后自动关闭。请只打开可信文件。
- **ADB**：默认使用内置版本。可选择可信 Android SDK 中的 `adb` 或 `adb.exe`，仅本次运行有效。

## 无法覆盖安装时

默认使用 `adb install -r` 尝试保留数据。遇到签名不兼容、版本降级等冲突时，安装器先核对 APK 包名、目标设备、当前 Android 用户和同包名第三方应用，再逐台询问是否卸载重装。无法核实时不会卸载。自动安装也不会跳过确认。

- **取消**：保留原应用和数据。
- **卸载并重新安装**：会清除当前 Android 用户下该应用的本地数据，**无法撤销**。请先备份。卸载成功后只重试一次，其他用户或工作资料仍可能导致重装失败。

设备离线、空间不足、系统限制或安装包损坏等问题只记录日志，不会建议卸载。

## 设为 APK 默认打开方式

- **Windows**：右键 `.apk` → 打开方式 → 选择其他应用 → Apk Installer → 始终。
- **macOS**：Finder 选中 `.apk` → 显示简介 → 打开方式 → Apk Installer → 全部更改。

安装器注册 APK 文件关联，不会强制修改已有的默认打开方式。

## 开发与发布

使用 Tauri 2、Rust 和原生 HTML/CSS/JS，复用系统 WebView。安装 Node.js 24、Rust stable 和 [Tauri 平台开发依赖](https://v2.tauri.app/start/prerequisites/) 后，在项目根目录运行：

```sh
npm ci
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run dev
npm run build -- --bundles dmg   # macOS
npm run build -- --bundles nsis  # Windows
```

`src-tauri/build.rs` 从仓库中的 Platform Tools 34.0.3 提取 ADB、Windows 所需 DLL 和 NOTICE。macOS 按目标架构裁剪 ADB 并做临时签名。产物位于 `src-tauri/target/release/bundle/`。

同步更新 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`、锁文件和 `RELEASE.md` 后，推送对应的 `vX.Y.Z` 标签。GitHub Actions 仅在三个安装包全部构建成功后发布 Release 和 SHA-256 清单。对分支手动运行仅生成构建产物。
