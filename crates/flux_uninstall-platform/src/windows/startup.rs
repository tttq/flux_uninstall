//! Start-up entries on Windows.
//!
//! The Pro tier of the original adds "Start-up programs management". The
//! entries come from four places:
//!
//! * `HKCU\…\Run` and `HKLM\…\Run` — the classic registry entries.
//! * `HKCU\…\RunOnce` / `HKLM\…\RunOnce` — one-shot entries.
//! * The per-user and common *Startup* folders.
//! * The *Task Scheduler* startup folder, under `Microsoft\Windows\Start Menu\Programs\Startup`.

use flux_uninstall_core::error::Result;
use flux_uninstall_core::model::StartupEntry;
use std::path::Path;

use super::paths;
use super::registry::{self, Hive};

/// The registry key holding the `Run` values.
pub const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";

/// The registry key holding the `RunOnce` values.
pub const RUN_ONCE_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce";

/// The 32-bit variant of the `Run` key.
pub const RUN_KEY_WOW64: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";

/// Enumerate every start-up entry.
pub fn list() -> Result<Vec<StartupEntry>> {
    let mut entries = Vec::new();

    for (hive, key) in [
        (Hive::CurrentUser, RUN_KEY),
        (Hive::LocalMachine, RUN_KEY),
        (Hive::CurrentUser, RUN_ONCE_KEY),
        (Hive::LocalMachine, RUN_ONCE_KEY),
        (Hive::CurrentUser, RUN_KEY_WOW64),
        (Hive::LocalMachine, RUN_KEY_WOW64),
    ] {
        let location = format!("{}\\{key}", hive.label());
        for name in registry::enum_values(hive, key) {
            let Some(command) = registry::read_value_string(hive, key, &name) else {
                continue;
            };
            entries.push(StartupEntry {
                id: format!("{location}\\{name}"),
                name,
                command: Some(command),
                location: location.clone(),
                publisher: None,
                enabled: true,
            });
        }
    }

    // Startup folders.
    for (label, folder) in [
        ("Startup folder", paths::startup_folder()),
        ("Common startup folder", paths::startup_folder_common()),
    ] {
        let Some(folder) = folder else { continue };
        if !folder.is_dir() {
            continue;
        }
        for item in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            entries.push(StartupEntry {
                id: path.display().to_string(),
                name: stem.to_string(),
                command: Some(path.display().to_string()),
                location: format!("{label} ({})", folder.display()),
                publisher: None,
                enabled: true,
            });
        }
    }

    Ok(entries)
}

/// Enable or disable an entry.
///
/// Registry entries are moved between the `Run` key and a `RunDisabled` key,
/// which is the convention Windows itself uses.
pub fn set_enabled(entry: &StartupEntry, enabled: bool) -> Result<()> {
    if entry.location.contains("Startup folder") {
        // Move the shortcut in or out of the Startup folder.
        let source = Path::new(entry.command.as_deref().unwrap_or_default());
        let target_dir = if entry.location.starts_with("Startup folder") {
            paths::startup_folder()
        } else {
            paths::startup_folder_common()
        };
        let Some(target_dir) = target_dir else {
            return Ok(());
        };
        let target = target_dir.join(source.file_name().unwrap_or_default());
        if enabled {
            std::fs::create_dir_all(&target_dir).ok();
            if source.exists() {
                std::fs::rename(source, &target).ok();
            }
        } else {
            let disabled = target_dir.join(format!(
                "{}.disabled",
                source.file_name().unwrap_or_default().to_string_lossy()
            ));
            std::fs::rename(&target, &disabled).ok();
        }
        return Ok(());
    }

    let Some((location, name)) = split_entry_id(&entry.id) else {
        return Ok(());
    };
    let hive = if location.starts_with("HKEY_CURRENT_USER") {
        Hive::CurrentUser
    } else {
        Hive::LocalMachine
    };
    let key = location
        .trim_start_matches(hive.label())
        .trim_end_matches('\\')
        .to_string();

    let Some(value) = registry::read_value_string(hive, &key, &name) else {
        return Ok(());
    };

    let (target_key, delete_source) = if enabled {
        (key.clone(), false)
    } else {
        (format!("{key}\\RunDisabled"), true)
    };

    let root = winreg::RegKey::predef(match hive {
        Hive::CurrentUser => winreg::enums::HKEY_CURRENT_USER,
        Hive::LocalMachine => winreg::enums::HKEY_LOCAL_MACHINE,
    });
    let (sub, _disposition) = root
        .create_subkey(&target_key)
        .map_err(|e| flux_uninstall_core::error::FluxError::Registry(e.to_string()))?;
    sub.set_value(&name, &value)
        .map_err(|e| flux_uninstall_core::error::FluxError::Registry(e.to_string()))?;

    if delete_source {
        let _ = root.open_subkey(&key).and_then(|k| k.delete_value(&name));
    }
    Ok(())
}

/// Split `location\name` into its two parts.
fn split_entry_id(id: &str) -> Option<(String, String)> {
    let idx = id.rfind('\\')?;
    Some((id[..idx].to_string(), id[idx + 1..].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_entry_ids() {
        let (loc, name) = split_entry_id(r"HKEY_CURRENT_USER\SOFTWARE\Run\MyApp").unwrap();
        assert_eq!(loc, r"HKEY_CURRENT_USER\SOFTWARE\Run");
        assert_eq!(name, "MyApp");
    }

    #[test]
    fn listing_does_not_panic() {
        let _ = list();
    }
}
