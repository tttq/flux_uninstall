//! Well-known Windows paths and the folders the leftover scanner probes.

use std::path::PathBuf;

/// `%ProgramFiles%` (64-bit) and `%ProgramFiles(x86)%` (32-bit).
pub fn program_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(p) = std::env::var_os(var) {
            let p = PathBuf::from(p);
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// `%ProgramData%` (the shared `C:\ProgramData`).
pub fn program_data() -> Option<PathBuf> {
    std::env::var_os("ProgramData").map(PathBuf::from)
}

/// `%LOCALAPPDATA%`.
pub fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// `%APPDATA%` (roaming).
pub fn roaming_app_data() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// `%TEMP%`.
pub fn temp() -> PathBuf {
    std::env::var_os("TEMP")
        .or_else(|| std::env::var_os("TMP"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// The Start Menu programs folder.
pub fn start_menu_programs() -> Option<PathBuf> {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft").join("Windows").join("Start Menu").join("Programs"))
}

/// The per-user Start Menu programs folder.
pub fn start_menu_programs_user() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft").join("Windows").join("Start Menu").join("Programs"))
}

/// The Desktop folder.
pub fn desktop() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| {
        PathBuf::from(p)
            .join("Desktop")
    })
}

/// The current user's home directory.
///
/// Many modern apps (especially AI/CLI tools such as Qoder, Cursor and Trae)
/// keep their config in dot-folders directly under `%USERPROFILE%` rather than
/// in AppData, so the leftover scanner must inspect it too.
pub fn user_profile() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// The per-user Startup folder (the `Run` at logon).
pub fn startup_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup"))
}

/// The common Startup folder.
pub fn startup_folder_common() -> Option<PathBuf> {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup"))
}

/// The Windows directory.
pub fn windows_dir() -> Option<PathBuf> {
    std::env::var_os("SystemRoot").map(PathBuf::from)
}

/// The `Windows\Installer` folder — MSI's own cache.
pub fn windows_installer_dir() -> Option<PathBuf> {
    windows_dir().map(|p| p.join("Installer"))
}

/// The `Windows\Logs` folder.
pub fn windows_logs_dir() -> Option<PathBuf> {
    windows_dir().map(|p| p.join("Logs"))
}

/// The `Windows\Prefetch` folder.
pub fn windows_prefetch_dir() -> Option<PathBuf> {
    windows_dir().map(|p| p.join("Prefetch"))
}

/// The `Windows\SoftwareDistribution\Download` folder.
pub fn windows_update_download_dir() -> Option<PathBuf> {
    windows_dir().map(|p| p.join("SoftwareDistribution").join("Download"))
}

/// Folders that must never be deleted, even if they match a program's name.
pub fn protected_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(w) = windows_dir() {
        out.push(w.clone());
        out.push(w.join("System32"));
        out.push(w.join("SysWOW64"));
        out.push(w.join("Installer"));
        out.push(w.join("assembly"));
        out.push(w.join("WinSxS"));
    }
    for p in program_files() {
        out.push(p);
    }
    if let Some(p) = program_data() {
        out.push(p);
    }
    out
}

/// Whether `path` is inside a protected location.
pub fn is_protected(path: &std::path::Path) -> bool {
    use super::super::common::is_inside;
    protected_paths().iter().any(|root| is_inside(root, path))
}
