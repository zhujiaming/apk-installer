# APK Installer

[简体中文](README.md) · English　|　[Download the latest release](https://github.com/zhujiaming/apk-installer/releases/latest) · [Builds](https://github.com/zhujiaming/apk-installer/actions/workflows/release.yml)

Open an APK on Windows or macOS and install it on one or more Android devices. ADB is included, so you don't need to install the Android SDK.

## Screenshots

| Select devices | Installation log |
| :---: | :---: |
| <img src="snapshot/preview-en.png" width="380" alt="Three online devices selected and one awaiting authorization"> | <img src="snapshot/log-en.png" width="380" alt="Timestamped installation and reinstall results for each device"> |

The screenshots use a sample APK and simulated devices. Click the status in the lower left to see per-device results, cancellations and ADB errors. The log keeps the last 150 entries for this session only.

## Get started

1. Choose a file from [Releases](https://github.com/zhujiaming/apk-installer/releases/latest):

   | Platform | File suffix |
   | --- | --- |
   | Windows 10/11 x64 | `windows-x64.exe` |
   | macOS 11+ on Apple silicon | `macos-arm64.dmg` |
   | macOS 11+ on Intel | `macos-x64.dmg` |

   On macOS, open the DMG and drag the app to Applications. On Windows, the installer downloads WebView2 if needed. The macOS build is ad hoc signed and not notarized. The Windows build is unsigned. Verify the source and compare your download against `SHA256SUMS.txt`.
2. Enable USB debugging on your phone, connect it and approve the debugging prompt. The device list refreshes every two seconds or when you click Refresh. The window grows from one to ten rows, then the list scrolls.
3. Browse for an APK, drop it into the window or double-click it. A single device is selected when it first comes online. You can select multiple devices or all online devices. Offline and unauthorized devices cannot be selected.
4. Click **Install** and check your phone for prompts. Opening another APK reuses the window and keeps devices that are still online selected. If you open several files during installation, only the last one opens when the current installation finishes.

## Language and settings

<img src="snapshot/settings-en.png" width="380" alt="Settings for language, automatic installation and the ADB path">

Click **···** in the upper right:

- **Language** defaults to **System default**. The app uses Simplified Chinese for Chinese system languages and English otherwise. Select **English** or **简体中文** to switch immediately. The app remembers your choice until you select **System default** again. Raw ADB and operating system diagnostics are kept intact.
- **Auto-install** applies to subsequent APKs opened by double-clicking in this session. It targets the selected devices and turns off if a selected device disconnects or you change ADB. Only open trusted files.
- **ADB** defaults to the bundled version. You can choose a trusted Android SDK's `adb` or `adb.exe` for this session.

## When an update fails

The app first tries `adb install -r` to keep existing data. For conflicts such as incompatible signatures or a version downgrade, it verifies the APK package name, target device, active Android user and matching third-party app before asking for confirmation on each device. If verification fails, nothing is removed. Auto-install never skips confirmation.

- **Cancel** keeps the existing app and its data.
- **Uninstall and reinstall** permanently deletes the app's local data for the current Android user. **This cannot be undone.** Back up your data first. The installer retries once after removal. Other users or work profiles may still prevent installation.

Connection errors, low storage, system restrictions and invalid APKs are logged without suggesting an uninstall.

## Open APKs by default

- **Windows:** Right-click an `.apk` file → Open with → Choose another app → Apk Installer → Always.
- **macOS:** In Finder, select an `.apk` file → Get Info → Open With → Apk Installer → Change All.

The app registers APK support without overriding your current default.

## Development and releases

The app uses Tauri 2, Rust, HTML, CSS and JavaScript with the system WebView. Install Node.js 24, stable Rust and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). From the repository root:

```sh
npm ci
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run dev
npm run build -- --bundles dmg   # macOS
npm run build -- --bundles nsis  # Windows
```

`src-tauri/build.rs` bundles ADB, the required Windows DLLs and NOTICE from the repository's Platform Tools 34.0.3. On macOS it includes only the target architecture and signs ADB ad hoc. Find the bundles under `src-tauri/target/release/bundle/`.

Update `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, both lockfiles and `RELEASE.md`. Push the matching `vX.Y.Z` tag. GitHub Actions publishes a release and SHA-256 checksums only after all three builds succeed. Manual runs on branches only produce build artifacts.
