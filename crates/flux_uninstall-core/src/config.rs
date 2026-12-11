//! Persistent settings and the program cache.
//!
//! The original stores its settings in an INI file (it imports
//! `GetPrivateProfileIntW` / `WritePrivateProfileStringW` /
//! `GetPrivateProfileSectionNamesW`) and caches the enumerated programs in an
//! XML document rooted at `<UninstallCache version="…">`. Both formats are
//! reproduced here so an existing installation can be migrated.

use crate::error::{FluxError, Result};
use crate::model::InstalledProgram;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The colour scheme the UI should follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorScheme {
    /// Follow the operating system's light/dark preference.
    Auto,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl ColorScheme {
    /// Stable identifier used in the configuration file.
    pub fn id(self) -> &'static str {
        match self {
            ColorScheme::Auto => "auto",
            ColorScheme::Light => "light",
            ColorScheme::Dark => "dark",
        }
    }

    /// Parse from the configuration file.
    pub fn from_id(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "auto" => ColorScheme::Auto,
            "light" => ColorScheme::Light,
            "dark" => ColorScheme::Dark,
            _ => return None,
        })
    }
}

/// Which family of programs the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgramView {
    /// Classic desktop applications.
    DesktopApps,
    /// Packaged / store applications.
    StoreApps,
}

/// Application settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Selected colour scheme.
    pub color_scheme: ColorScheme,
    /// Selected interface language.
    pub language: String,
    /// Which program family is visible.
    pub view: ProgramView,
    /// Whether the program list is sorted ascending.
    pub sort_ascending: bool,
    /// The column the list is sorted by.
    pub sort_column: String,
    /// Whether system components are shown.
    pub show_system_components: bool,
    /// Whether the "32-bit" marker is shown.
    pub show_architecture_marker: bool,
    /// Whether the installation monitor runs automatically.
    pub monitor_enabled: bool,
    /// Whether the Pro features are unlocked.
    pub pro_unlocked: bool,
    /// Last used window geometry.
    pub window_width: u32,
    /// Last used window geometry.
    pub window_height: u32,
    /// Free-form extra values, so unknown keys survive a round-trip.
    pub extra: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            color_scheme: ColorScheme::Auto,
            language: "en".into(),
            view: ProgramView::DesktopApps,
            sort_ascending: true,
            sort_column: "ProgramName".into(),
            show_system_components: false,
            show_architecture_marker: true,
            monitor_enabled: false,
            pro_unlocked: false,
            window_width: 600,
            window_height: 680,
            extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Serialise to the INI format the original uses.
    pub fn to_ini(&self) -> String {
        let mut out = String::new();
        out.push_str("[Settings]\n");
        out.push_str(&format!("ColorScheme={}\n", self.color_scheme.id()));
        out.push_str(&format!("Language={}\n", self.language));
        out.push_str(&format!(
            "View={}\n",
            match self.view {
                ProgramView::DesktopApps => "DesktopApps",
                ProgramView::StoreApps => "StoreApps",
            }
        ));
        out.push_str(&format!("SortAscending={}\n", self.sort_ascending as u8));
        out.push_str(&format!("SortColumn={}\n", self.sort_column));
        out.push_str(&format!(
            "ShowSystemComponents={}\n",
            self.show_system_components as u8
        ));
        out.push_str(&format!(
            "ShowArchitectureMarker={}\n",
            self.show_architecture_marker as u8
        ));
        out.push_str(&format!("MonitorEnabled={}\n", self.monitor_enabled as u8));
        out.push_str(&format!("ProUnlocked={}\n", self.pro_unlocked as u8));
        out.push_str(&format!("WindowWidth={}\n", self.window_width));
        out.push_str(&format!("WindowHeight={}\n", self.window_height));
        for (k, v) in &self.extra {
            out.push_str(&format!("{k}={v}\n"));
        }
        out
    }

    /// Parse the INI format produced by [`Settings::to_ini`].
    pub fn from_ini(text: &str) -> Self {
        let mut s = Settings::default();
        let mut in_settings = false;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                in_settings = line.eq_ignore_ascii_case("[Settings]");
                continue;
            }
            if !in_settings {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                "ColorScheme" => {
                    if let Some(c) = ColorScheme::from_id(v) {
                        s.color_scheme = c;
                    }
                }
                "Language" => s.language = v.to_string(),
                "View" => {
                    s.view = if v.eq_ignore_ascii_case("StoreApps") {
                        ProgramView::StoreApps
                    } else {
                        ProgramView::DesktopApps
                    }
                }
                "SortAscending" => s.sort_ascending = v == "1",
                "SortColumn" => s.sort_column = v.to_string(),
                "ShowSystemComponents" => s.show_system_components = v == "1",
                "ShowArchitectureMarker" => s.show_architecture_marker = v == "1",
                "MonitorEnabled" => s.monitor_enabled = v == "1",
                "ProUnlocked" => s.pro_unlocked = v == "1",
                "WindowWidth" => s.window_width = v.parse().unwrap_or(s.window_width),
                "WindowHeight" => s.window_height = v.parse().unwrap_or(s.window_height),
                _ => {
                    s.extra.insert(k.to_string(), v.to_string());
                }
            }
        }
        s
    }

    /// Write the settings to `path`.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| FluxError::io(parent.display().to_string(), e))?;
        }
        std::fs::write(path, self.to_ini())
            .map_err(|e| FluxError::io(path.display().to_string(), e))
    }

    /// Read the settings from `path`, falling back to the defaults.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Settings::from_ini(&text),
            Err(_) => Settings::default(),
        }
    }
}

/// The cached program list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramCache {
    /// Cache format version. The original writes `version="%u"`.
    pub version: u32,
    /// The cached programs.
    pub programs: Vec<InstalledProgram>,
}

/// The current cache format version.
pub const CACHE_VERSION: u32 = 1;

impl ProgramCache {
    /// Serialise to the original's XML shape.
    pub fn to_xml(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>");
        out.push_str(&format!("<UninstallCache version=\"{}\">", self.version));
        for p in &self.programs {
            out.push_str(&format!(
                "\n  <Program id=\"{}\" name=\"{}\" version=\"{}\" publisher=\"{}\" location=\"{}\" uninstall=\"{}\" size=\"{}\" date=\"{}\" source=\"{}\" arch=\"{}\"/>",
                xml_escape(&p.id),
                xml_escape(&p.display_name),
                xml_escape(p.version.as_deref().unwrap_or("")),
                xml_escape(p.publisher.as_deref().unwrap_or("")),
                xml_escape(p.install_location.as_deref().unwrap_or("")),
                xml_escape(p.uninstall_string.as_deref().unwrap_or("")),
                p.size_bytes.map(|v| v.to_string()).unwrap_or_default(),
                p.install_date
                    .map(|d| d.format("%Y-%m-%dT%H:%M:%S").to_string())
                    .unwrap_or_default(),
                match p.source {
                    crate::model::ProgramSource::Registry => "registry",
                    crate::model::ProgramSource::Packaged => "packaged",
                    crate::model::ProgramSource::SystemComponent => "system",
                },
                match p.architecture {
                    crate::model::Architecture::X86 => "x86",
                    crate::model::Architecture::X64 => "x64",
                    crate::model::Architecture::Arm64 => "arm64",
                    crate::model::Architecture::Unknown => "unknown",
                },
            ));
        }
        out.push_str("\n</UninstallCache>");
        out
    }

    /// Parse the original's XML shape.
    pub fn from_xml(xml: &str) -> Result<Self> {
        let mut cache = ProgramCache {
            version: CACHE_VERSION,
            programs: Vec::new(),
        };
        let mut reader = quick_xml::Reader::from_str(xml);
        reader.config_mut().trim_text(true);
        let mut buf = Vec::new();
        let mut current: Option<InstalledProgram> = None;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(quick_xml::events::Event::Start(e)) => {
                    let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                    if name == "UninstallCache" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"version" {
                                cache.version = String::from_utf8_lossy(&attr.value)
                                    .parse()
                                    .unwrap_or(CACHE_VERSION);
                            }
                        }
                    } else if name == "Program" {
                        let mut p = InstalledProgram::new(String::new(), String::new());
                        apply_program_attributes(&mut p, &e);
                        current = Some(p);
                    }
                }
                Ok(quick_xml::events::Event::Empty(e)) => {
                    // A self-closing element, e.g. `<Program ... />`.
                    let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                    if name == "UninstallCache" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"version" {
                                cache.version = String::from_utf8_lossy(&attr.value)
                                    .parse()
                                    .unwrap_or(CACHE_VERSION);
                            }
                        }
                    } else if name == "Program" {
                        cache.programs.push(read_program_attributes(&e));
                    }
                }
                Ok(quick_xml::events::Event::End(e)) => {
                    if String::from_utf8_lossy(e.local_name().as_ref()) == "Program" {
                        if let Some(p) = current.take() {
                            cache.programs.push(p);
                        }
                    }
                }
                Ok(quick_xml::events::Event::Eof) => break,
                Err(e) => return Err(FluxError::other(format!("invalid cache xml: {e}"))),
                _ => {}
            }
            buf.clear();
        }
        Ok(cache)
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Read a `<Program …/>` element's attributes into `p`.
fn apply_program_attributes(p: &mut InstalledProgram, e: &quick_xml::events::BytesStart<'_>) {
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
        let val = String::from_utf8_lossy(&attr.value).into_owned();
        match key.as_str() {
            "id" => p.id = val,
            "name" => p.display_name = val,
            "version" => p.version = Some(val).filter(|s| !s.is_empty()),
            "publisher" => p.publisher = Some(val).filter(|s| !s.is_empty()),
            "location" => p.install_location = Some(val).filter(|s| !s.is_empty()),
            "uninstall" => p.uninstall_string = Some(val).filter(|s| !s.is_empty()),
            "size" => p.size_bytes = val.parse().ok().filter(|v: &u64| *v > 0),
            "date" => {
                p.install_date = val
                    .parse::<chrono::NaiveDateTime>()
                    .ok()
                    .map(|d| d.and_utc())
                    .map(|d| d.with_timezone(&chrono::Local));
            }
            "source" => {
                p.source = match val.as_str() {
                    "packaged" => crate::model::ProgramSource::Packaged,
                    "system" => crate::model::ProgramSource::SystemComponent,
                    _ => crate::model::ProgramSource::Registry,
                }
            }
            "arch" => {
                p.architecture = match val.as_str() {
                    "x86" => crate::model::Architecture::X86,
                    "x64" => crate::model::Architecture::X64,
                    "arm64" => crate::model::Architecture::Arm64,
                    _ => crate::model::Architecture::Unknown,
                }
            }
            _ => {}
        }
    }
}

/// Build a program from a `<Program …/>` element.
fn read_program_attributes(e: &quick_xml::events::BytesStart<'_>) -> InstalledProgram {
    let mut p = InstalledProgram::new(String::new(), String::new());
    apply_program_attributes(&mut p, e);
    p
}

/// The per-user configuration directory.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("flux_uninstall")
}

/// The default settings file path.
pub fn settings_path() -> PathBuf {
    config_dir().join("settings.ini")
}

/// The default cache file path.
pub fn cache_path() -> PathBuf {
    config_dir().join("cache.xml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_round_trips() {
        let mut s = Settings::default();
        s.color_scheme = ColorScheme::Dark;
        s.language = "de".into();
        s.sort_ascending = false;
        s.window_width = 1200;
        let text = s.to_ini();
        let back = Settings::from_ini(&text);
        assert_eq!(s, back);
    }

    #[test]
    fn ini_ignores_foreign_sections() {
        let text = "[Other]\nLanguage=zz\n[Settings]\nLanguage=fr\n";
        let s = Settings::from_ini(text);
        assert_eq!(s.language, "fr");
    }

    #[test]
    fn cache_xml_round_trips() {
        let mut p = InstalledProgram::new("id1", "App One");
        p.version = Some("1.2.3".into());
        p.size_bytes = Some(4096);
        p.install_date = Some(
            chrono::NaiveDate::from_ymd_opt(2024, 3, 11)
                .unwrap()
                .and_hms_opt(10, 30, 0)
                .unwrap()
                .and_utc()
                .with_timezone(&chrono::Local),
        );
        let cache = ProgramCache {
            version: CACHE_VERSION,
            programs: vec![p],
        };
        let xml = cache.to_xml();
        assert!(xml.contains("<UninstallCache version=\"1\">"));
        let back = ProgramCache::from_xml(&xml).unwrap();
        assert_eq!(back.programs.len(), 1);
        assert_eq!(back.programs[0].display_name, "App One");
        assert_eq!(back.programs[0].size_bytes, Some(4096));
        assert_eq!(back.programs[0].version.as_deref(), Some("1.2.3"));
    }
}
