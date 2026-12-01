//! Cấu hình dùng chung giữa tiến trình nền (hook) và cửa sổ cài đặt.

use crate::charset::Charset;
use crate::engine::{Method, Options};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hotkey {
    CtrlShift,
    AltZ,
    CtrlSpace,
    None,
}

impl Hotkey {
    pub const ALL: [Hotkey; 4] = [
        Hotkey::CtrlShift,
        Hotkey::AltZ,
        Hotkey::CtrlSpace,
        Hotkey::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Hotkey::CtrlShift => "Ctrl + Shift",
            Hotkey::AltZ => "Alt + Z",
            Hotkey::CtrlSpace => "Ctrl + Space",
            Hotkey::None => "Không dùng phím tắt",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Macro {
    pub key: String,
    pub text: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub method: Method,
    pub charset: Charset,
    pub hotkey: Hotkey,
    pub spell_check: bool,
    pub old_tone: bool,
    pub show_toast: bool,
    pub auto_update: bool,
    /// Kho lưu trữ GitHub (`owner/repo`) dùng để kiểm tra cập nhật; rỗng = dùng mặc định khi build.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub update_repo: String,
    /// Tên file .exe (chữ thường) mà ở đó bộ gõ tự tắt.
    pub excluded_apps: Vec<String>,
    pub macros: Vec<Macro>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            method: Method::Telex,
            charset: Charset::Unicode,
            hotkey: Hotkey::CtrlShift,
            spell_check: true,
            old_tone: false,
            show_toast: true,
            auto_update: true,
            update_repo: String::new(),
            excluded_apps: Vec::new(),
            macros: Vec::new(),
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("unikey-rs").join("config.json"))
    }

    pub fn exists() -> bool {
        Self::path().is_some_and(|p| p.exists())
    }

    /// Đọc cấu hình. Chịu được BOM UTF-8 (Notepad/PowerShell hay thêm vào). File hỏng được
    /// sao lưu sang `config.json.bak` rồi dùng mặc định, không làm mất dữ liệu của người dùng.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match Self::parse(&text) {
            Some(s) => s,
            None => {
                let _ = std::fs::copy(&path, path.with_extension("json.bak"));
                Self::default()
            }
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    }

    /// Ghi nguyên tử (ghi file tạm rồi đổi tên) để tiến trình khác không đọc phải file dở dang.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::path() else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_string_pretty(self).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(tmp, path)
    }

    pub fn engine_options(&self) -> Options {
        Options {
            spell_check: self.spell_check,
            old_tone: self.old_tone,
            charset: self.charset,
        }
    }

    pub fn effective_repo(&self) -> &str {
        let custom = self.update_repo.trim();
        if custom.is_empty() {
            env!("UNIKEY_REPO")
        } else {
            custom
        }
    }

    pub fn is_excluded(&self, exe: &str) -> bool {
        !exe.is_empty()
            && self
                .excluded_apps
                .iter()
                .any(|a| a.eq_ignore_ascii_case(exe))
    }

    /// Tìm bản mở rộng của gõ tắt cho từ vừa gõ xong.
    pub fn expand(&self, word: &str) -> Option<&str> {
        if word.is_empty() {
            return None;
        }
        self.macros
            .iter()
            .find(|m| m.key == word)
            .or_else(|| {
                self.macros
                    .iter()
                    .find(|m| m.key.eq_ignore_ascii_case(word))
            })
            .filter(|m| !m.key.is_empty() && !m.text.is_empty())
            .map(|m| m.text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_defaults() {
        let mut s = Settings {
            method: Method::Vni,
            hotkey: Hotkey::AltZ,
            ..Settings::default()
        };
        s.macros.push(Macro {
            key: "tks".into(),
            text: "cảm ơn".into(),
        });
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
        // thiếu trường -> dùng mặc định; trường lạ bị bỏ qua
        let partial: Settings = serde_json::from_str(r#"{"method":"vni","future":1}"#).unwrap();
        assert_eq!(partial.method, Method::Vni);
        assert_eq!(partial.charset, Charset::Unicode); // cấu hình cũ chưa có bảng mã
        assert!(partial.enabled && partial.spell_check);
        // file hỏng -> None (load() sẽ dùng mặc định, không panic)
        assert!(Settings::parse("{oops").is_none());
        // BOM UTF-8 ở đầu file vẫn đọc được
        let bom = format!("\u{feff}{json}");
        assert_eq!(Settings::parse(&bom), Some(s));
    }

    #[test]
    fn macro_expand_and_exclusion() {
        let mut s = Settings::default();
        s.macros.push(Macro {
            key: "tks".into(),
            text: "cảm ơn".into(),
        });
        s.macros.push(Macro {
            key: "".into(),
            text: "x".into(),
        });
        assert_eq!(s.expand("tks"), Some("cảm ơn"));
        assert_eq!(s.expand("TKS"), Some("cảm ơn"));
        assert_eq!(s.expand("tk"), None);
        assert_eq!(s.expand(""), None);
        s.excluded_apps.push("game.exe".into());
        assert!(s.is_excluded("Game.EXE"));
        assert!(!s.is_excluded(""));
    }
}
