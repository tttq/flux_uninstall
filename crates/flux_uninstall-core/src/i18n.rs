//! Localisation.
//!
//! The original application ships one XML file per locale in the exact same
//! format used here, so the extracted resources can be dropped in verbatim:
//!
//! ```xml
//! <LanguageStrings>
//!   <MainMenu>
//!     <mnuFile>&amp;File</mnuFile>
//!   </MainMenu>
//! </LanguageStrings>
//! ```
//!
//! Keys are addressed as `Section/element`, e.g. `MainMenu/mnuFile`.

use crate::error::{FluxError, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The English strings, embedded so the application always starts.
pub const EN: &str = include_str!("../lang/en.xml");

/// Every bundled language as `(code, native name, embedded XML)`.
///
/// Generated from `lang/*.xml` by `build.rs`, so dropping a new language file
/// into that folder automatically adds it here.
pub mod bundled {
    include!(concat!(env!("OUT_DIR"), "/languages.rs"));
}

/// Load a bundled language by code, falling back to English when unknown.
///
/// Missing keys are filled from English so a partially translated file still
/// produces a complete UI.
pub fn load_builtin(code: &str) -> Result<LanguageStrings> {
    let (xml, name) = bundled::LANGUAGES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, n, x)| (*x, *n))
        .unwrap_or((EN, "English"));

    let mut lang = LanguageStrings::parse(xml, code, name)?;
    if code != "en" {
        let english = LanguageStrings::parse(EN, "en", "English")?;
        for (key, value) in english.entries {
            lang.entries.entry(key).or_insert(value);
        }
    }
    Ok(lang)
}

/// A loaded set of localised strings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageStrings {
    /// Flattened `Section/element` → text map.
    pub entries: BTreeMap<String, String>,
    /// The locale this file describes (BCP-47-ish, e.g. `en`, `de`, `zh-CN`).
    pub locale: String,
    /// Display name of the language, e.g. `Deutsch`.
    pub display_name: String,
}

impl LanguageStrings {
    /// Parse the XML format described in the module docs.
    pub fn parse(xml: &str, locale: &str, display_name: &str) -> Result<Self> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);

        let mut entries = BTreeMap::new();
        let mut stack: Vec<String> = Vec::new();
        let mut buf = Vec::new();

        // Keys are `Section/element`; the document root (`LanguageStrings`)
        // is not part of the key.
        fn key_of(stack: &[String]) -> Option<String> {
            if stack.len() < 2 {
                return None;
            }
            Some(stack[1..].join("/"))
        }

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    stack.push(String::from_utf8_lossy(e.local_name().as_ref()).into_owned());
                }
                Ok(Event::End(_)) => {
                    stack.pop();
                }
                Ok(Event::Empty(e)) => {
                    // A self-closing element is a leaf with no text.
                    let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                    stack.push(name);
                    if let Some(key) = key_of(&stack) {
                        entries.insert(key, String::new());
                    }
                    stack.pop();
                }
                Ok(Event::Text(t)) => {
                    let text = t.unescape().map_err(|e| FluxError::other(e.to_string()))?;
                    if let Some(key) = key_of(&stack) {
                        entries.insert(key, text.to_string());
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(FluxError::other(format!("invalid language xml: {e}"))),
                _ => {}
            }
            buf.clear();
        }

        Ok(Self {
            entries,
            locale: locale.to_string(),
            display_name: display_name.to_string(),
        })
    }

    /// Load a language file from disk.
    pub fn load(path: &Path, locale: &str, display_name: &str) -> Result<Self> {
        let xml = std::fs::read_to_string(path).map_err(|e| FluxError::io(path.display().to_string(), e))?;
        Self::parse(&xml, locale, display_name)
    }

    /// Look up `Section/element`, falling back to the key itself.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.entries.get(key).map(|s| s.as_str()).unwrap_or(key)
    }

    /// Look up `Section/element` and substitute the arguments.
    ///
    /// The original's strings use C-style placeholders (`%s`, `%d`), which are
    /// filled positionally; `{0}`-style placeholders are supported too.
    pub fn format(&self, key: &str, args: &[&str]) -> String {
        let template = self.get(key);
        let mut out = String::with_capacity(template.len() + args.len() * 8);

        // C-style placeholders, filled in order.
        let mut next_arg = 0usize;
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.peek() {
                Some('%') => {
                    chars.next();
                    out.push('%');
                }
                Some('s') | Some('d') | Some('u') | Some('f') => {
                    chars.next();
                    if let Some(arg) = args.get(next_arg) {
                        out.push_str(arg);
                        next_arg += 1;
                    }
                }
                _ => out.push('%'),
            }
        }

        // Brace-style placeholders.
        for (i, arg) in args.iter().enumerate() {
            out = out.replace(&format!("{{{i}}}"), arg);
        }
        out
    }

    /// Whether the key exists in this language.
    pub fn contains(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Number of translated entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the language file is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The languages the application ships with.
///
/// The display names come from the original's language picker.
pub const SHIPPED_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ar", "العربية"),
    ("bg", "Български"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("es", "Español"),
    ("fa", "فارسی"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("he", "עברית"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("lt", "Lietuvių"),
    ("nl", "Nederlands"),
    ("no", "Norsk"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("pt-BR", "Português (Brasil)"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("sr", "Српски"),
    ("sv", "Svenska"),
    ("th", "ไทย"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_original_format() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LanguageStrings>
    <MainMenu>
        <mnuFile>&amp;File</mnuFile>
        <mnuFileExit>E&amp;xit</mnuFileExit>
    </MainMenu>
    <Messages>
        <msgNewVersionAvailable>New version %s is available</msgNewVersionAvailable>
    </Messages>
</LanguageStrings>"#;
        let ls = LanguageStrings::parse(xml, "en", "English").unwrap();
        assert_eq!(ls.get("MainMenu/mnuFile"), "&File");
        assert_eq!(ls.get("MainMenu/mnuFileExit"), "E&xit");
        assert_eq!(ls.len(), 3);
    }

    #[test]
    fn missing_key_falls_back_to_itself() {
        let ls = LanguageStrings::parse(EN, "en", "English").unwrap();
        assert_eq!(ls.get("Nope/nothing"), "Nope/nothing");
    }

    #[test]
    fn embedded_english_is_complete() {
        let ls = LanguageStrings::parse(EN, "en", "English").unwrap();
        // A handful of keys the UI cannot work without.
        for key in [
            "MainMenu/mnuFile",
            "MainMenu/mnuActionUninstall",
            "MainMenu/mnuActionDelete",
            "ListCtrl/columnProgramName",
            "UninstallWizard/statusScanning",
            "UninstallWizard/btnFinish",
            "ProVersion/statusMessage",
            "ProVersion/Feature1",
            "Misc/btnOK",
        ] {
            assert!(ls.contains(key), "missing key {key}");
        }
        assert!(ls.len() >= 80, "english file looks truncated: {}", ls.len());
    }

    #[test]
    fn substitutes_placeholders() {
        let ls = LanguageStrings::parse(EN, "en", "English").unwrap();
        let out = ls.format("Misc/statusTotalInfo", &["12", "3 GB"]);
        assert!(out.contains("12"));
        assert!(out.contains("3 GB"));
    }

    #[test]
    fn bundled_chinese_is_translated_and_complete() {
        let zh = load_builtin("zh-CN").unwrap();
        assert_eq!(zh.locale, "zh-CN");
        assert_eq!(zh.get("MainMenu/mnuFile"), "文件(&F)");
        assert_eq!(zh.get("SecondaryToolbar/btnMonitor"), "安装监视器");
        // Missing keys are filled from English.
        assert!(zh.contains("Misc/btnOK"));
        assert!(zh.get("Misc/btnOK").contains("确定"));

        let tw = load_builtin("zh-TW").unwrap();
        assert_eq!(tw.get("MainMenu/mnuFile"), "檔案(&F)");
    }

    #[test]
    fn unknown_language_falls_back_to_english() {
        let ls = load_builtin("xx-XX").unwrap();
        assert_eq!(ls.get("MainMenu/mnuFile"), "&File");
    }
}
