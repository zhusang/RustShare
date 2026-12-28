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
    #[cfg(any(not(target_os = "linux"), test))]
    pub const ALL: [Self; 4] = [Self::Zh, Self::En, Self::Ja, Self::Ko];

    #[cfg(not(target_os = "linux"))]
    pub fn name(self) -> &'static str {
        match self {
            Self::Zh => "简体中文",
            Self::En => "English",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
        }
    }

    pub fn tr(self, source: &str) -> &str {
        #[cfg(target_os = "macos")]
        let source = match source {
            "开机自启" => "登录时启动",
            "登录后缩小到托盘" => "登录后隐藏到菜单栏",
            "缩小到托盘" => "隐藏到菜单栏",
            "隐藏到系统托盘，继续共享" => "隐藏到菜单栏，继续共享",
            "关闭窗口将缩小到托盘，继续共享" => "关闭窗口将隐藏到菜单栏，继续共享",
            "关闭窗口可选择缩小到托盘或退出" => "关闭窗口可选择隐藏到菜单栏或退出",
            "关闭窗口将停止共享，可点击右上角隐藏到托盘" => {
                "关闭将停止共享，点击右上角可隐藏到菜单栏"
            }
            "要缩小到系统托盘还是直接退出？" => "要隐藏到菜单栏还是直接退出？",
            "缩小到托盘可继续后台共享，直接退出将停止服务。" => {
                "隐藏到菜单栏可继续共享，退出将停止服务。"
            }
            "缩小到托盘后，双击右下角托盘图标可随时恢复窗口。" => {
                "隐藏后，可从顶部菜单栏重新打开窗口。"
            }
            _ => source,
        };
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

    #[cfg(not(target_os = "linux"))]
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
