//! Linux platform backend.
//!
//! | Windows concept        | Linux equivalent                                        |
//! |------------------------|---------------------------------------------------------|
//! | Uninstall registry key | The owning package (`dpkg -S`, `rpm -qf`, `pacman -Qo`)  |
//! | `UninstallString`      | The package manager's remove command                     |
//! | `EstimatedSize`        | `dpkg-query -W -f='${Installed-Size}'`                    |
//! | Program Files          | `/usr/bin`, `/usr/share`, `/opt`, `/usr/local`            |
//! | AppData                | `~/.config`, `~/.local/share`, `~/.cache`                 |
//! | Start Menu             | `/usr/share/applications` (`.desktop` files)             |
//! | Startup programs       | `~/.config/autostart`, XDG autostart, systemd user units |
//! | Store apps             | Flatpak, Snap                                            |
//!
//! Both the package-database route and the "desktop entry" route are
//! implemented, because plenty of Linux software is installed as a plain
//! tarball with only a `.desktop` file to show for it.

pub mod actions;

pub use actions::{remove_entry, remove_trace, run_modify, run_uninstaller, scan_traces};

use flux_uninstall_core::error::{FluxError, Result};
use flux_uninstall_core::model::{Architecture, InstalledProgram, ProgramSource, StartupEntry};
use flux_uninstall_core::scan::{ProgramEnumerator, StartupProvider};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The directories holding `.desktop` entries.
pub const APPLICATION_DIRS: &[&str] = &[
    "/usr/share/applications",
    "/usr/local/share/applications",
    "/var/lib/flatpak/exports/share/applications",
    "/var/lib/snapd/desktop/applications",
];

/// Enumerates installed applications on Linux.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxProgramEnumerator;

impl ProgramEnumerator for LinuxProgramEnumerator {
    fn enumerate(&self) -> Result<Vec<InstalledProgram>> {
        let mut programs: Vec<InstalledProgram> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();

        // 1. Package databases carry the most reliable metadata.
        for p in dpkg_packages() {
            if seen.insert(p.id.clone()) {
                programs.push(p);
            }
        }
        for p in rpm_packages() {
            if seen.insert(p.id.clone()) {
                programs.push(p);
            }
        }
        for p in pacman_packages() {
            if seen.insert(p.id.clone()) {
                programs.push(p);
            }
        }

        // 2. Desktop entries cover tarball installs and Flatpak / Snap.
        for p in desktop_entries() {
            if seen.insert(p.id.clone()) {
                programs.push(p);
            }
        }

        programs.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        Ok(programs)
    }

    fn source_name(&self) -> &'static str {
        "System packages"
    }
}

/// Run a command and capture stdout, returning `None` on any failure.
fn capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Packages known to `dpkg`.
fn dpkg_packages() -> Vec<InstalledProgram> {
    let Some(out) = capture(
        "dpkg-query",
        &["-W", "-f=${Package}\t${Version}\t${Installed-Size}\t${Maintainer}\t${Status}\n"],
    ) else {
        return Vec::new();
    };

    out.lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            let name = f.next()?.trim().to_string();
            let version = f.next().unwrap_or("").trim().to_string();
            let size_kb: u64 = f.next().unwrap_or("0").trim().parse().unwrap_or(0);
            let maintainer = f.next().unwrap_or("").trim().to_string();
            let status = f.next().unwrap_or("").trim().to_string();

            if name.is_empty() || !status.starts_with("install ok installed") {
                return None;
            }
            // Skip the pseudo-packages that make no sense to "uninstall".
            if name.ends_with(":amd64") && name.starts_with("lib") {
                return None;
            }

            let mut p = InstalledProgram::new(format!("dpkg:{name}"), name.clone());
            p.version = (!version.is_empty()).then_some(version);
            p.publisher = (!maintainer.is_empty()).then_some(maintainer);
            p.size_bytes = Some(size_kb * 1024);
            p.source = ProgramSource::Registry;
            p.uninstall_string = Some(format!("sudo apt remove --purge {name}"));
            p.quiet_uninstall_string = Some(format!("sudo apt remove --purge -y {name}"));
            Some(p)
        })
        .collect()
}

/// Packages known to `rpm`.
fn rpm_packages() -> Vec<InstalledProgram> {
    let Some(out) = capture(
        "rpm",
        &["-qa", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}\t%{SIZE}\t%{VENDOR}\t%{SUMMARY}\n"],
    ) else {
        return Vec::new();
    };

    out.lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            let name = f.next()?.trim().to_string();
            let version = f.next().unwrap_or("").trim().to_string();
            let size: u64 = f.next().unwrap_or("0").trim().parse().unwrap_or(0);
            let vendor = f.next().unwrap_or("").trim().to_string();
            let summary = f.next().unwrap_or("").trim().to_string();

            if name.is_empty() {
                return None;
            }
            let mut p = InstalledProgram::new(format!("rpm:{name}"), name.clone());
            p.version = (!version.is_empty()).then_some(version);
            p.publisher = (!vendor.is_empty()).then_some(vendor);
            p.size_bytes = Some(size);
            p.source = ProgramSource::Registry;
            p.uninstall_string = Some(format!("sudo rpm -e {name}"));
            p.website = (!summary.is_empty()).then_some(summary);
            Some(p)
        })
        .collect()
}

/// Packages known to `pacman`.
fn pacman_packages() -> Vec<InstalledProgram> {
    let Some(out) = capture("pacman", &["-Q"]) else {
        return Vec::new();
    };

    out.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let name = f.next()?.to_string();
            let version = f.next().unwrap_or("").to_string();
            let mut p = InstalledProgram::new(format!("pacman:{name}"), name.clone());
            p.version = (!version.is_empty()).then_some(version);
            p.source = ProgramSource::Registry;
            p.uninstall_string = Some(format!("sudo pacman -R {name}"));
            Some(p)
        })
        .collect()
}

/// Parse a `.desktop` entry into an [`InstalledProgram`].
pub fn parse_desktop_entry(path: &Path) -> Option<InstalledProgram> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut section = String::new();

    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
            continue;
        }
        if section != "Desktop Entry" {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let name = map.get("Name")?.clone();
    let exec = map.get("Exec").cloned();
    let comment = map.get("Comment").cloned();
    let icon = map.get("Icon").cloned();
    let categories = map.get("Categories").cloned();

    let id = format!("desktop:{}", path.display());
    let mut p = InstalledProgram::new(id, name.clone());
    p.source = ProgramSource::Packaged;
    p.is_packaged = true;
    p.website = comment;
    p.extra.insert("Icon".into(), icon.unwrap_or_default());
    p.extra.insert("Categories".into(), categories.unwrap_or_default());
    p.extra.insert("Exec".into(), exec.clone().unwrap_or_default());

    // The `Exec` line often starts with the executable, which doubles as the
    // program path.
    if let Some(exec) = &exec {
        let exe = exec.split_whitespace().next().unwrap_or_default();
        p.install_location = Some(exe.to_string());
        p.uninstall_string = Some(format!("sudo apt remove --purge {}", p.id));
    }
    p.architecture = Architecture::Unknown;
    Some(p)
}

/// Every `.desktop` entry on the system.
fn desktop_entries() -> Vec<InstalledProgram> {
    let mut out = Vec::new();
    let mut dirs: Vec<PathBuf> = APPLICATION_DIRS.iter().map(PathBuf::from).collect();
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        dirs.insert(0, PathBuf::from(data_home).join("applications"));
    } else if let Some(home) = dirs::home_dir() {
        dirs.insert(0, home.join(".local").join("share").join("applications"));
    }

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e != "desktop").unwrap_or(true) {
                continue;
            }
            if let Some(p) = parse_desktop_entry(&path) {
                out.push(p);
            }
        }
    }
    out
}

/// Lists Linux start-up entries.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxStartupProvider;

impl StartupProvider for LinuxStartupProvider {
    fn list(&self) -> Result<Vec<StartupEntry>> {
        let mut entries = Vec::new();
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(config_home) = std::env::var_os("XDG_CONFIG_HOME") {
            dirs.push(PathBuf::from(config_home).join("autostart"));
        } else if let Some(home) = dirs::home_dir() {
            dirs.push(home.join(".config").join("autostart"));
        }
        dirs.push(PathBuf::from("/etc/xdg/autostart"));
        if let Some(config_home) = std::env::var_os("XDG_CONFIG_HOME") {
            dirs.push(PathBuf::from(config_home).join("systemd").join("user"));
        } else if let Some(home) = dirs::home_dir() {
            dirs.push(home.join(".config").join("systemd").join("user"));
        }

        for dir in dirs {
            let Ok(iter) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in iter.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let is_desktop = path.extension().map(|e| e == "desktop").unwrap_or(false);
                let is_service = path.extension().map(|e| e == "service").unwrap_or(false);
                if !is_desktop && !is_service {
                    continue;
                }
                let command = if is_desktop {
                    parse_desktop_entry(&path)
                        .and_then(|p| p.extra.get("Exec").cloned())
                } else {
                    Some(path.display().to_string())
                };
                entries.push(StartupEntry {
                    id: path.display().to_string(),
                    name,
                    command,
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
        let disabled = path.with_extension("disabled");
        if enabled {
            let _ = std::fs::rename(&disabled, &path);
        } else {
            let _ = std::fs::rename(&path, &disabled);
        }
        Ok(())
    }
}

/// Open a path in the system file manager.
pub fn open_in_file_manager(path: &str) -> Result<()> {
    let candidates = ["xdg-open", "gio", "nautilus", "dolphin", "thunar"];
    for candidate in candidates {
        let launched = Command::new(candidate)
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
        if launched {
            return Ok(());
        }
    }
    Err(FluxError::other("no file manager available"))
}

/// Open a URL in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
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
    fn parses_a_desktop_entry() {
        let dir = std::env::temp_dir().join("flux_uninstall-desktop-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("demo.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nName=Demo App\nExec=/usr/bin/demo %U\nComment=A demo\n",
        )
        .unwrap();
        let p = parse_desktop_entry(&path).unwrap();
        assert_eq!(p.display_name, "Demo App");
        assert_eq!(p.extra.get("Exec").map(|s| s.as_str()), Some("/usr/bin/demo %U"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enumerator_does_not_panic() {
        let _ = LinuxProgramEnumerator.enumerate();
    }
}
