use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Zh,
    En,
}

impl Language {
    pub fn text(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Zh => zh,
            Self::En => en,
        }
    }

    // Use the user's preferred UI language, not region or WebView defaults.
    #[cfg(target_os = "macos")]
    fn system() -> Self {
        let preferred = objc2_foundation::NSLocale::preferredLanguages();
        preferred
            .firstObject()
            .map_or(Self::En, |id| Self::from_tag(&id.to_string()))
    }

    #[cfg(windows)]
    fn system() -> Self {
        use windows_sys::Win32::{
            Globalization::GetUserDefaultUILanguage, System::SystemServices::LANG_CHINESE,
        };
        // SAFETY: no parameters or memory ownership; the low 10 bits are the primary language.
        let id = unsafe { GetUserDefaultUILanguage() };
        if id & 0x03ff == LANG_CHINESE as u16 {
            Self::Zh
        } else {
            Self::En
        }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn system() -> Self {
        Self::from_tag(&std::env::var("LANG").unwrap_or_default())
    }

    #[cfg(any(not(windows), test))]
    fn from_tag(tag: &str) -> Self {
        if tag
            .split(['-', '_'])
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
        {
            Self::Zh
        } else {
            Self::En
        }
    }
}

#[tauri::command]
pub fn set_language(
    window: tauri::WebviewWindow,
    preference: Option<Language>,
) -> Result<Language, String> {
    let lang = preference.unwrap_or_else(Language::system);
    let name = lang.text("APK 安装器", "APK Installer");
    window
        .set_title(&format!("{name} · {}", env!("CARGO_PKG_VERSION")))
        .map_err(|e| e.to_string())?;
    Ok(lang)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uses_chinese_for_zh_variants_and_english_as_fallback() {
        for tag in ["zh", "zh-Hans-CN", "zh-Hant-TW", "ZH_HK"] {
            assert_eq!(Language::from_tag(tag), Language::Zh);
        }
        for tag in ["en-US", "fr", "ja-JP", "", "zhx"] {
            assert_eq!(Language::from_tag(tag), Language::En);
        }
    }
}
