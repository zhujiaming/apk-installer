# Apk Installer

在 Windows 和 macOS 上将 APK 安装到一台或多台 Android 设备。Tauri 2 + Rust + 原生 HTML/CSS/JS，复用系统 WebView，内置对应平台的 ADB。

[下载安装包](https://github.com/zhujiaming/apk-installer/releases/latest) · [构建记录](https://github.com/zhujiaming/apk-installer/actions/workflows/release.yml)

<img src="snapshot/preview.png" width="380" alt="安装窗口，示例设备与文件">

## 使用

1. Windows 10/11 x64 下载 `windows-x64.exe`；macOS 11 及以上按芯片选择 `macos-arm64.dmg`（Apple 芯片）或 `macos-x64.dmg`（Intel），拖入「应用程序」。安装包未商业签名或公证，请核对来源和 SHA-256。Windows 缺少 WebView2 时安装器会联网下载。
2. 手机开启 USB 调试，连接电脑并在手机上授权。列表每 2 秒自动刷新，也可以手动刷新。窗口宽度保持 380，设备区最少 1 行，最多 10 行，超过 10 台可滚动查看。仅首次检测到单台在线设备时默认选中；离线或未授权设备不可选。
3. 浏览、拖入或双击打开 APK，勾选设备后点击安装。使用 `adb -s <序列号> install -r <路径>` 覆盖安装，不自动卸载旧应用。左下角查看每台设备的结果，右上角可切换本次运行使用的可信 ADB。
4. 再次双击复用窗口，保留仍在线的选择。如需直接安装，打开右上角「再次双击 APK 时自动安装」。仅本次运行有效，所选设备掉线后自动关闭。安装期间打开多个文件只保留最后一个，待当前任务完成后切换。请只打开可信来源的 APK。

### 无法覆盖安装时

签名不兼容、版本降级、权限模型或沙箱版本降级等冲突会触发逐台确认。程序从 APK 清单读取包名，核对设备、当前 Android 用户及已安装的同包名第三方应用。若无法核实，不提供卸载操作。多台设备同时出错时，确认窗口依次出现。

- **取消**：保留原应用及数据。开启自动安装也不会跳过确认。
- **卸载并重新安装**：清除当前 Android 用户下该应用的本地数据，然后仅重试一次。**操作不可撤销，重装不保证成功**，请先备份。其他用户或工作资料中的同包名应用仍可能造成冲突。
- 设备离线、空间不足、系统限制、安装包损坏等错误仅记录日志，不会建议卸载。

### 设置 APK 默认打开方式

- **Windows**：运行安装程序后，右键 `.apk` → 打开方式 → 选择其他应用 → Apk Installer → 始终。也可在系统默认应用中按 `.apk` 查找。
- **macOS**：Finder 选中 `.apk` → 显示简介 → 打开方式 → Apk Installer → 全部更改。

应用注册可打开的文件类型，不强行更改系统已有的默认选择。

## 开发与发布

安装 Node.js 24、Rust stable 和 [Tauri 平台开发依赖](https://v2.tauri.app/start/prerequisites/)。在项目根目录运行：

```sh
npm ci
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run dev
npm run build -- --bundles dmg   # macOS
npm run build -- --bundles nsis  # Windows
```

`src-tauri/build.rs` 从原仓库的 Platform Tools 34.0.3 中仅提取 ADB、Windows 所需 DLL 和 NOTICE。macOS 按目标架构裁剪 ADB 并做临时签名。产物位于 `src-tauri/target/release/bundle/`。

更新 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`（含标题）、锁文件和 `RELEASE.md` 后，推送对应的 `vX.Y.Z` 标签。GitHub Actions 分别构建三个安装包，全部成功才发布 Release 和 SHA-256 清单。对分支手动运行仅生成构建产物。
