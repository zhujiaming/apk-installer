use std::{env, fs, path::Path, process::Command};

fn main() {
    let windows = env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows";
    let source = Path::new(if windows {
        "../resource/adb_win32"
    } else {
        "../resource/adb"
    });
    println!("cargo:rerun-if-changed={}", source.display());
    let out = Path::new("tools");
    fs::create_dir_all(out).unwrap();
    fs::copy(source.join("NOTICE.txt"), out.join("NOTICE.txt")).unwrap();
    if windows {
        for file in ["adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll"] {
            fs::copy(source.join(file), out.join(file)).unwrap();
        }
    } else {
        let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
            "aarch64" => "arm64",
            "x86_64" => "x86_64",
            _ => panic!("Unsupported macOS architecture"),
        };
        assert!(Command::new("lipo")
            .arg(source.join("adb"))
            .args(["-thin", arch, "-output", "tools/adb"])
            .status()
            .unwrap()
            .success());
        assert!(Command::new("codesign")
            .args(["--force", "-s", "-", "tools/adb"])
            .status()
            .unwrap()
            .success());
    }
    tauri_build::build()
}
