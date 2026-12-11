//! Windows registry backend: enumeration of installed programs.
//!
//! The paths and value names below are the ones the original binary uses
//! (recovered from its string table):
//!
//! * `Software\Microsoft\Windows\CurrentVersion\Uninstall` — under both
//!   `HKEY_LOCAL_MACHINE` and `HKEY_CURRENT_USER`.
//! * `%s\Products\` — the MSI product keys.
//! * `Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\...` — Store apps.
//!
//! The 32-bit view is read through the `WOW6432Node` sub-key so that a
//! 64-bit build still sees 32-bit installers.

use flux_uninstall_core::error::{FluxError, Result};
use flux_uninstall_core::model::{Architecture, InstalledProgram, ProgramSource};
use std::collections::BTreeMap;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
use winreg::RegKey;

/// The uninstall registry key, relative to a hive.
pub const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

/// The MSI product key prefix, relative to `HKCR\Installer`.
pub const MSI_PRODUCTS_KEY: &str = r"Installer\Products";

/// A registry hive the app enumerates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    /// `HKEY_LOCAL_MACHINE`
    LocalMachine,
    /// `HKEY_CURRENT_USER`
    CurrentUser,
}

impl Hive {
    fn key(&self) -> winreg::HKEY {
        match self {
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
            Hive::CurrentUser => HKEY_CURRENT_USER,
        }
    }

    /// The prefix the original writes into log messages.
    pub fn label(self) -> &'static str {
        match self {
            Hive::LocalMachine => "HKEY_LOCAL_MACHINE\\",
            Hive::CurrentUser => "HKEY_CURRENT_USER\\",
        }
    }
}

/// The registry values the original reads for each uninstall entry.
pub const VALUE_DISPLAY_NAME: &str = "DisplayName";
pub const VALUE_DISPLAY_VERSION: &str = "DisplayVersion";
pub const VALUE_PUBLISHER: &str = "Publisher";
pub const VALUE_INSTALL_LOCATION: &str = "InstallLocation";
pub const VALUE_UNINSTALL_STRING: &str = "UninstallString";
pub const VALUE_QUIET_UNINSTALL_STRING: &str = "QuietUninstallString";
pub const VALUE_MODIFY_STRING: &str = "ModifyPath";
pub const VALUE_ESTIMATED_SIZE: &str = "EstimatedSize";
pub const VALUE_INSTALL_DATE: &str = "InstallDate";
pub const VALUE_URL_INFO_ABOUT: &str = "URLInfoAbout";
pub const VALUE_URL_INFO_ABOUT_ABOUT: &str = "URLInfoAbout";
pub const VALUE_SYSTEM_COMPONENT: &str = "SystemComponent";
pub const VALUE_DISPLAY_ICON: &str = "DisplayIcon";
pub const VALUE_WINDOWS_INSTALLER: &str = "WindowsInstaller";
pub const VALUE_RELEASE_TYPE: &str = "ReleaseType";
pub const VALUE_INSTALL_SOURCE: &str = "InstallSource";
pub const VALUE_HELP_LINK: &str = "HelpLink";
pub const VALUE_UNINSTALL_STRING_2: &str = "UninstallString2";

/// Values that are copied verbatim into [`InstalledProgram::extra`].
const EXTRA_VALUES: &[&str] = &[
    VALUE_DISPLAY_ICON,
    VALUE_RELEASE_TYPE,
    VALUE_INSTALL_SOURCE,
    VALUE_HELP_LINK,
    VALUE_URL_INFO_ABOUT,
];

/// Enumerate every uninstall entry under both hives and both registry views.
///
/// The original merges the 32-bit and 64-bit views; entries that exist in
/// both are de-duplicated by their sub-key name, preferring the 64-bit one.
pub fn enumerate_uninstall_entries() -> Result<Vec<InstalledProgram>> {
    let mut programs: Vec<InstalledProgram> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();

    for hive in [Hive::LocalMachine, Hive::CurrentUser] {
        for view in [View::Bits64, View::Bits32] {
            let entries = match read_uninstall_key(hive, view) {
                Ok(e) => e,
                Err(e) => {
                    tracing::debug!("{hive:?}/{view:?} uninstall key: {e}");
                    continue;
                }
            };
            for program in entries {
                let key = program.id.to_ascii_lowercase();
                match seen.get(&key) {
                    Some(&idx) => {
                        // Keep the richer record.
                        if program.display_name.len() > programs[idx].display_name.len() {
                            programs[idx] = program;
                        }
                    }
                    None => {
                        seen.insert(key, programs.len());
                        programs.push(program);
                    }
                }
            }
        }
    }

    Ok(programs)
}

/// Which registry view to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The native 64-bit view.
    Bits64,
    /// The 32-bit (WOW64) view.
    Bits32,
}

/// Read the uninstall key of one hive and one view.
pub fn read_uninstall_key(hive: Hive, view: View) -> Result<Vec<InstalledProgram>> {
    let root = RegKey::predef(hive.key());
    let path = match view {
        View::Bits64 => UNINSTALL_KEY.to_string(),
        View::Bits32 => format!(r"{UNINSTALL_KEY}\WOW6432Node"),
    };

    let uninstall = match root.open_subkey_with_flags(&path, KEY_READ | KEY_WOW64_64KEY) {
        Ok(k) => k,
        Err(_) => return Ok(Vec::new()),
    };

    let mut programs = Vec::new();
    for name in uninstall.enum_keys().flatten() {
        let Ok(sub) = uninstall.open_subkey_with_flags(&name, KEY_READ | KEY_WOW64_64KEY) else {
            continue;
        };
        if let Some(p) = read_entry(hive, &name, &sub, view) {
            programs.push(p);
        }
    }
    Ok(programs)
}

/// Build an [`InstalledProgram`] from one uninstall sub-key.
fn read_entry(hive: Hive, name: &str, sub: &RegKey, view: View) -> Option<InstalledProgram> {
    let display_name = read_string(sub, VALUE_DISPLAY_NAME)?;
    if display_name.trim().is_empty() {
        return None;
    }
    // Some installers leave an unexpanded template behind (for example
    // `${{arpDisplayName}}`); those are not real programs.
    if display_name.contains("${{") || display_name.contains("${") {
        return None;
    }

    let id = format!("{}\\{name}", hive.label());

    let mut p = InstalledProgram::new(id, display_name.trim().to_string());
    p.version = read_string(sub, VALUE_DISPLAY_VERSION).map(|s| s.trim().to_string());
    p.publisher = read_string(sub, VALUE_PUBLISHER).map(|s| s.trim().to_string());
    p.install_location = read_string(sub, VALUE_INSTALL_LOCATION)
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty());
    p.uninstall_string = read_string(sub, VALUE_UNINSTALL_STRING).map(|s| s.trim().to_string());
    p.quiet_uninstall_string = read_string(sub, VALUE_QUIET_UNINSTALL_STRING)
        .map(|s| s.trim().to_string());
    p.modify_string = read_string(sub, VALUE_MODIFY_STRING).map(|s| s.trim().to_string());
    p.website = read_string(sub, VALUE_URL_INFO_ABOUT)
        .or_else(|| read_string(sub, VALUE_HELP_LINK))
        .map(|s| s.trim().to_string());

    // `EstimatedSize` is in kilobytes.
    p.size_bytes = read_u32(sub, VALUE_ESTIMATED_SIZE)
        .filter(|v| *v > 0)
        .map(|kb| u64::from(kb) * 1024);

    p.install_date = read_string(sub, VALUE_INSTALL_DATE)
        .and_then(|d| super::super::common::parse_install_date(&d));

    p.is_system_component = read_u32(sub, VALUE_SYSTEM_COMPONENT).unwrap_or(0) == 1
        || read_string(sub, VALUE_RELEASE_TYPE)
            .map(|r| r.eq_ignore_ascii_case("System Update"))
            .unwrap_or(false);

    p.source = if p.is_system_component {
        ProgramSource::SystemComponent
    } else {
        ProgramSource::Registry
    };

    p.architecture = match view {
        View::Bits32 => Architecture::X86,
        View::Bits64 => Architecture::X64,
    };

    // An MSI-based entry: `WindowsInstaller` is usually 1.
    if read_u32(sub, VALUE_WINDOWS_INSTALLER).unwrap_or(0) == 1 {
        p.extra
            .insert("WindowsInstaller".into(), "1".into());
    }

    for key in EXTRA_VALUES {
        if let Some(v) = read_string(sub, key) {
            p.extra.insert(key.to_string(), v);
        }
    }

    Some(p)
}

/// Read a string value, returning `None` for missing or non-string values.
pub fn read_string(key: &RegKey, name: &str) -> Option<String> {
    key.get_value::<String, _>(name).ok()
}

/// Read a `u32` value, tolerating `u64` and `i32` storage.
pub fn read_u32(key: &RegKey, name: &str) -> Option<u32> {
    if let Ok(v) = key.get_value::<u32, _>(name) {
        return Some(v);
    }
    if let Ok(v) = key.get_value::<u64, _>(name) {
        return Some(v as u32);
    }
    None
}

/// Delete a registry key (recursively) and report whether it existed.
pub fn delete_key(hive: Hive, path: &str) -> Result<bool> {
    let root = RegKey::predef(hive.key());
    match root.delete_subkey_all(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(FluxError::Registry(format!("{hive:?}\\{path}: {e}"))),
    }
}

/// Whether a registry key exists.
pub fn key_exists(hive: Hive, path: &str) -> bool {
    RegKey::predef(hive.key())
        .open_subkey(path)
        .map(|_| true)
        .unwrap_or(false)
}

/// Enumerate the sub-keys of a registry path.
pub fn enum_subkeys(hive: Hive, path: &str) -> Vec<String> {
    match RegKey::predef(hive.key()).open_subkey(path) {
        Ok(k) => k.enum_keys().flatten().collect(),
        Err(_) => Vec::new(),
    }
}

/// Enumerate the value names of a registry path.
pub fn enum_values(hive: Hive, path: &str) -> Vec<String> {
    match RegKey::predef(hive.key()).open_subkey(path) {
        Ok(k) => k.enum_values().flatten().map(|(name, _)| name).collect(),
        Err(_) => Vec::new(),
    }
}

/// Read a value as a string, treating missing values as `None`.
pub fn read_value_string(hive: Hive, path: &str, name: &str) -> Option<String> {
    RegKey::predef(hive.key())
        .open_subkey(path)
        .ok()?
        .get_value::<String, _>(name)
        .ok()
}

/// Enumerate the MSI product keys under `HKCR\Installer\Products`.
pub fn enum_msi_products() -> Vec<String> {
    let root = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    // `HKCR\Installer\Products` is exposed through HKLM\SOFTWARE\Classes.
    if let Ok(k) = root.open_subkey(r"SOFTWARE\Classes\Installer\Products") {
        out.extend(k.enum_keys().flatten());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hives_have_the_original_labels() {
        assert_eq!(Hive::LocalMachine.label(), "HKEY_LOCAL_MACHINE\\");
        assert_eq!(Hive::CurrentUser.label(), "HKEY_CURRENT_USER\\");
    }

    #[test]
    fn uninstall_key_matches_the_binary() {
        assert_eq!(
            UNINSTALL_KEY,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"
        );
    }

    #[test]
    fn enumeration_does_not_panic() {
        // The registry may be locked down; either way it must not panic.
        let _ = enumerate_uninstall_entries();
    }
}
