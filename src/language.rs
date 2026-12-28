use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

// The source text is the Simplified Chinese translation. Only UI strings go
// through this catalog, never file names, share names, accounts or URLs.
static MESSAGES: LazyLock<HashMap<String, [String; 3]>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("desktop.json")).expect("invalid desktop translations")
});

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Ja,
    Ko,
    #[default]
    #[serde(rename = "zh-CN", other)]
    Zh,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::Zh, Self::En, Self::Ja, Self::Ko];

    pub fn name(self) -> &'static str {
        match self {
            Self::Zh => "简体中文",
            Self::En => "English",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
        }
    }

    pub fn tr(self, source: &str) -> &str {
        let column = match self {
            Self::Zh => return source,
            Self::En => 0,
            Self::Ja => 1,
            Self::Ko => 2,
        };
        MESSAGES.get(source).map_or(source, |row| &row[column])
    }

    pub fn with(self, source: &str, value: impl ToString) -> String {
        self.tr(source).replacen("{}", &value.to_string(), 1)
    }

    pub fn window_title(self) -> String {
        format!(
            "RustShare {}  ·  {}",
            crate::APP_VERSION,
            self.tr("局域网文件共享")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_translations_preserve_values_and_language_codes() {
        for (language, code) in Language::ALL.into_iter().zip(["zh-CN", "en", "ja", "ko"]) {
            assert_eq!(serde_json::to_value(language).unwrap(), code);
            assert_eq!(
                serde_json::from_value::<Language>(code.into()).unwrap(),
                language
            );
        }
        for (key, translations) in MESSAGES.iter() {
            for value in translations {
                assert!(!value.trim().is_empty(), "{key}");
                assert_eq!(
                    key.matches("{}").count(),
                    value.matches("{}").count(),
                    "{key}"
                );
            }
        }
        assert_eq!(Language::Ja.with("{} 个共享项目", 3), "3 件の共有項目");
        assert_eq!(Language::Ko.tr("权限"), "권한");
        assert_eq!(Language::En.tr("地址 ABC"), "地址 ABC");
    }
}
