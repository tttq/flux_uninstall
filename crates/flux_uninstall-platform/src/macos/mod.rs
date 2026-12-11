//! macOS platform backend.
//!
//! The original binary is Windows-only (Delphi + FMX), so the macOS and Linux
//! backends are designed from the platform conventions rather than from the
//! binary. The mapping is:
//!
//! | Windows concept            | macOS equivalent                                |
//! |----------------------------|-------------------------------------------------|
//! | Uninstall registry key     | `Info.plist` of an `.app` bundle                 |
//! | `UninstallString`          | the bundle's own uninstaller, or `pkgutil --forget` |
//! | `EstimatedSize`            | the size of the `.app` bundle                    |
//! | Program Files              | `/Applications`                                   |
//! | AppData                    | `~/Library/Application Support`                  |
//! | Start Menu                 | `/Applications`                                  |
//! | Startup programs (Run key) | `~/Library/LaunchAgents`, `/Library/LaunchAgents` |
//! | Start-up programs          | `login items` (`SMLoginItemSetEnabled`)          |

pub mod actions;

pub use actions::{remove_entry, remove_trace, run_modify, run_uninstaller, scan_traces};

use flux_uninstall_core::error::{FluxError, Result};
use flux_uninstall_core::model::{Architecture, InstalledProgram, ProgramSource, StartupEntry};
use flux_uninstall_core::scan::{ProgramEnumerator, StartupProvider};
use std::path::{Path, PathBuf};

/// The directories that hold application bundles.
pub const APPLICATION_DIRS: &[&str] = &[
    "/Applications",
    "/Applications/Utilities",
    "/System/Applications",
    "/System/Applications/Utilities",
];

/// Enumerates installed applications on macOS.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacProgramEnumerator;

impl ProgramEnumerator for MacProgramEnumerator {
    fn enumerate(&self) -> Result<Vec<InstalledProgram>> {
        let mut programs = Vec::new();
        let mut seen = std::collections::BTreeSet::new();

        for dir in APPLICATION_DIRS {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.extension().map(|e| e == "app").unwrap_or(false) {
                    continue;
                }
                let Some(program) = read_bundle(&path) else {
                    continue;
                };
                if !seen.insert(program.id.clone()) {
                    continue;
                }
                programs.push(program);
            }
        }

        // Homebrew casks and formulae are package-manager installs too.
        programs.extend(read_homebrew());

        programs.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        Ok(programs)
    }

    fn source_name(&self) -> &'static str {
        "Application bundles"
    }
}

/// Read an `.app` bundle's `Info.plist`.
fn read_bundle(path: &Path) -> Option<InstalledProgram> {
    let plist = path.join("Contents").join("Info.plist");
    let dict = read_plist(&plist);

    let display_name = dict
        .get("CFBundleDisplayName")
        .or_else(|| dict.get("CFBundleName"))
        .cloned()
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        });

    let bundle_id = dict.get("CFBundleIdentifier").cloned().unwrap_or_default();
    let version = dict.get("CFBundleShortVersionString").cloned();
    let publisher = dict.get("CFBundleDeveloperName").cloned();

    let size = super::common::directory_size(path);

    let mut p = InstalledProgram::new(
        format!("bundle:{bundle_id}:{}", path.display()),
        display_name.clone(),
    );
    p.version = version;
    p.publisher = publisher;
    p.install_location = Some(path.display().to_string());
    p.size_bytes = Some(size);
    p.source = ProgramSource::Packaged;
    p.is_packaged = true;
    p.architecture = Architecture::Unknown;

    // A bundle may ship its own uninstaller.
    let uninstaller = path
        .join("Contents")
        .join("MacOS")
        .join("uninstall")
        .to_string_lossy()
        .to_string();
    if Path::new(&uninstaller).exists() {
        p.uninstall_string = Some(uninstaller);
    }

    Some(p)
}

/// A deliberately small `Info.plist` reader.
///
/// A full plist parser is out of scope; the keys this backend needs are plain
/// `<string>` elements.
fn read_plist(path: &Path) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return out;
    };
    let mut current_key: Option<String> = None;
    let mut in_value = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("<key>") {
            current_key = Some(
                trimmed
                    .trim_start_matches("<key>")
                    .trim_end_matches("</key>")
                    .trim()
                    .to_string(),
            );
            continue;
        }
        if trimmed.starts_with("<string>") {
            if let Some(k) = &current_key {
                let value = trimmed
                    .trim_start_matches("<string>")
                    .trim_end_matches("</string>")
                    .trim();
                out.insert(k.clone(), value.to_string());
            }
            in_value = true;
            continue;
        }
        if trimmed.starts_with("</string>") {
            in_value = false;
            continue;
        }
        if trimmed.starts_with("</dict>") {
            current_key = None;
        }
    }
    let _ = in_value;
    out
}

/// Read the Homebrew casks installed on this machine.
fn read_homebrew() -> Vec<InstalledProgram> {
    let mut out = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return out;
    };
    let cellar = home.join("homebrew").join("Cellar");
    let Ok(entries) = std::fs::read_dir(&cellar) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let mut p = InstalledProgram::new(format!("brew:{name}"), name.clone());
        p.source = ProgramSource::Packaged;
        p.is_packaged = true;
        p.install_location = Some(entry.path().display().to_string());
        p.size_bytes = Some(super::common::directory_size(&entry.path()));
        p.uninstall_string = Some(format!("brew uninstall --force {name}"));
        out.push(p);
    }
    out
}

/// Lists macOS start-up items.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacStartupProvider;

impl StartupProvider for MacStartupProvider {
    fn list(&self) -> Result<Vec<StartupEntry>> {
        let mut entries = Vec::new();
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(home) = dirs::home_dir() {
            dirs.push(home.join("Library").join("LaunchAgents"));
        }
        dirs.push(PathBuf::from("/Library/LaunchAgents"));
        dirs.push(PathBuf::from("/Library/LaunchDaemons"));

        for dir in dirs {
            let Ok(entries_iter) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries_iter.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e != "plist").unwrap_or(true) {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                entries.push(StartupEntry {
                    id: path.display().to_string(),
                    name: stem.to_string(),
                    command: Some(path.display().to_string()),
                    location: dir.display().to_string(),
                    publisher: None,
                    enabled: true,
                });
            }
        }
        Ok(entries)
    }

    fn set_enabled(&self, entry: &StartupEntry, enabled: bool) -> Result<()> {
        let path = PathBuf::from(&entry.id);
        if enabled {
            let _ = std::fs::rename(&path, path.with_extension("plist.disabled"));
        } else {
            let _ = std::fs::rename(&path, path.with_extension("plist.disabled"));
        }
        Ok(())
    }
}

/// Open a path in the Finder.
pub fn open_in_finder(path: &str) -> Result<()> {
    std::process::Command::new("open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| FluxError::io(path.to_string(), e))
}

/// Open a URL in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| FluxError::io(url.to_string(), e))
}

/// The host architecture label.
pub fn host_architecture() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "64-bit"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerator_does_not_panic() {
        let e = MacProgramEnumerator;
        let _ = e.enumerate();
    }

    #[test]
    fn reads_a_minimal_plist() {
        let dir = std::env::temp_dir().join("flux_uninstall-plist-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Info.plist");
        std::fs::write(
            &path,
            "<plist><dict><key>CFBundleName</key><string>Demo</string></dict></plist>",
        )
        .unwrap();
        let dict = read_plist(&path);
        assert_eq!(dict.get("CFBundleName").map(|s| s.as_str()), Some("Demo"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
