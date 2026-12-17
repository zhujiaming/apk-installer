//! Read only the manifest root (Android ResourceTypes.h, ResXMLTree_*).
//! Neither an APK filename nor ADB diagnostic text is a safe uninstall target.
use crate::Language;
use std::{fs::File, io::Read, path::Path, time::SystemTime};
use tempfile::TempPath;

pub fn stamp(path: &Path) -> std::io::Result<(u64, SystemTime)> {
    let meta = path.metadata()?;
    Ok((meta.len(), meta.modified()?))
}

// The source may be overwritten while the user considers the prompt. Retry
// with a private copy of the exact APK whose package name was displayed.
pub fn snapshot(
    path: &Path,
    before: (u64, SystemTime),
    lang: Language,
) -> Result<(TempPath, String), String> {
    let copy = || -> std::io::Result<TempPath> {
        let mut tmp = tempfile::Builder::new().suffix(".apk").tempfile()?;
        let len = std::io::copy(&mut File::open(path)?, &mut tmp)?;
        tmp.as_file().sync_all()?;
        if len != before.0 || stamp(path)? != before {
            return Err(std::io::Error::other(lang.text(
                "安装包已更改，请重新选择",
                "The APK changed. Select it again.",
            )));
        }
        Ok(tmp.into_temp_path())
    };
    let tmp = copy().map_err(|e| {
        format!(
            "{}{e}",
            lang.text(
                "无法准备重装文件：",
                "Could not prepare APK for reinstall: "
            )
        )
    })?;
    let package = package_name(&tmp).ok_or(lang.text(
        "无法安全确认 APK 包名，未卸载",
        "Could not verify the APK package name. Nothing was uninstalled.",
    ))?;
    Ok((tmp, package))
}

fn package_name(path: &Path) -> Option<String> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut archive = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let manifest = archive.by_name("AndroidManifest.xml").ok()?;
    if manifest.size() > LIMIT {
        return None;
    }
    let mut data = Vec::new();
    manifest.take(LIMIT + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > LIMIT {
        return None;
    }
    manifest_package(&data).filter(|p| valid_package(p))
}

fn valid_package(name: &str) -> bool {
    name.len() <= 255
        && name.contains('.')
        && name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
}

fn short(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn word(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn pool_string(pool: &[u8], index: usize) -> Option<String> {
    if index >= word(pool, 8)? {
        return None;
    }
    let offset = word(pool, short(pool, 2)? + 4 * index)?;
    let s = pool.get(word(pool, 20)? + offset..)?;
    if word(pool, 16)? & 0x100 != 0 {
        // UTF-8 strings store both UTF-16 length and byte length.
        let mut bytes = s.iter().copied();
        let mut length = || {
            let a = bytes.next()? as usize;
            Some(if a < 128 {
                a
            } else {
                ((a & 127) << 8) | bytes.next()? as usize
            })
        };
        length()?;
        let size = length()?;
        let start = s.len() - bytes.len();
        if size > 255 || *s.get(start + size)? != 0 {
            return None;
        }
        std::str::from_utf8(s.get(start..start + size)?)
            .ok()
            .map(str::to_owned)
    } else {
        let size = short(s, 0)?;
        if size > 255 || short(s, 2 + size * 2)? != 0 {
            return None;
        }
        let chars: Vec<_> = s
            .get(2..2 + size * 2)?
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect();
        String::from_utf16(&chars).ok()
    }
}

fn manifest_package(data: &[u8]) -> Option<String> {
    if short(data, 0)? != 3 || word(data, 4)? != data.len() {
        return None;
    }
    let mut rest = data.get(short(data, 2)?..)?;
    let mut pool = None;
    while !rest.is_empty() {
        let header = short(rest, 2)?;
        let size = word(rest, 4)?;
        if header < 8 || size < header {
            return None;
        }
        let chunk = rest.get(..size)?;
        rest = rest.get(size..)?;
        match short(chunk, 0)? {
            1 if header >= 28 && pool.is_none() => pool = Some(chunk),
            0x180 | 0x100 => continue, // resource IDs and namespace declarations
            0x102 if header == 16 => {
                let pool = pool?;
                let tag = chunk.get(header..)?;
                if pool_string(pool, word(tag, 4)?)? != "manifest" {
                    return None;
                }
                let (start, stride, count) = (short(tag, 8)?, short(tag, 10)?, short(tag, 12)?);
                if start < 20 || stride < 20 {
                    return None;
                }
                let mut found = None;
                for attr in tag.get(start..start + stride * count)?.chunks_exact(stride) {
                    if word(attr, 0)? != u32::MAX as usize
                        || pool_string(pool, word(attr, 4)?)? != "package"
                    {
                        continue;
                    }
                    if found.is_some() || attr[15] != 3 {
                        return None;
                    }
                    let value = pool_string(pool, word(attr, 16)?)?;
                    let raw = word(attr, 8)?;
                    if raw != u32::MAX as usize && pool_string(pool, raw)? != value {
                        return None;
                    }
                    found = Some(value);
                }
                return found;
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aapt2_manifest_and_truncated_inputs() {
        let data = include_bytes!("../tests/fixtures/AndroidManifest.axml");
        assert_eq!(
            manifest_package(data).as_deref(),
            Some("com.example.fixture")
        );
        for end in 0..data.len() {
            assert!(manifest_package(&data[..end]).is_none());
        }
        for name in [
            "android",
            "com..app",
            "com.app;id",
            "a.b c",
            "-k",
            "foo.123",
        ] {
            assert!(!valid_package(name));
        }
        assert!(valid_package("com.example.App_2"));
    }
}
