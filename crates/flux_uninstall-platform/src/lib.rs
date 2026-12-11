//! # flux_uninstall-platform
//!
//! The operating-system backends of the Flux Uninstall rewrite.
//!
//! Every platform implements the same three contracts from [`flux_uninstall_core`]:
//! enumerating installed programs, scanning for leftovers, and removing
//! them. The [`backend`] module picks the right implementation at compile
//! time.
//!
//! | Capability          | Windows                    | macOS                  | Linux                   |
//! |---------------------|----------------------------|------------------------|-------------------------|
//! | Program enumeration | Uninstall registry keys    | `.app` bundles         | dpkg / rpm / `.desktop` |
//! | Leftover scan       | Files + registry + MSI     | Bundle + support dirs  | Package + config files  |
//! | Removal             | `SHFileOperation`, regedit | `rm -rf`, `pkgutil`    | `apt`, `rpm`, `rm -rf`  |
//! | Start-up entries    | `Run` keys + Startup folder| LaunchAgents            | XDG autostart            |

#![deny(rust_2018_idioms)]
#![warn(missing_debug_implementations)]

pub mod common;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux;

use flux_uninstall_core::error::Result;
use flux_uninstall_core::model::{InstalledProgram, LeftoverTrace, StartupEntry};
use flux_uninstall_core::scan::{ProgramEnumerator, StartupProvider};
#[cfg(target_os = "windows")]
use flux_uninstall_core::scan::TraceScanner;

/// The platform-specific backend.
#[cfg(target_os = "windows")]
pub type Platform = windows::WindowsProgramEnumerator;

/// The platform-specific backend.
#[cfg(target_os = "macos")]
pub type Platform = macos::MacProgramEnumerator;

/// The platform-specific backend.
#[cfg(target_os = "linux")]
pub type Platform = linux::LinuxProgramEnumerator;

/// The platform-specific backend.
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub type Platform = UnsupportedPlatform;

/// A backend for platforms this build does not support.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnsupportedPlatform;

impl ProgramEnumerator for UnsupportedPlatform {
    fn enumerate(&self) -> Result<Vec<InstalledProgram>> {
        Err(flux_uninstall_core::error::FluxError::Unsupported(
            "program enumeration",
        ))
    }

    fn source_name(&self) -> &'static str {
        "unsupported platform"
    }
}

/// The name of the current operating system.
pub const OS_NAME: &str = if cfg!(target_os = "windows") {
    "Windows"
} else if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(target_os = "linux") {
    "Linux"
} else {
    "unknown"
};

/// The host architecture, as shown in the About box.
#[cfg(target_os = "windows")]
pub fn host_architecture() -> &'static str {
    windows::host_architecture()
}

/// The host architecture, as shown in the About box.
#[cfg(target_os = "macos")]
pub fn host_architecture() -> &'static str {
    macos::host_architecture()
}

/// The host architecture, as shown in the About box.
#[cfg(target_os = "linux")]
pub fn host_architecture() -> &'static str {
    linux::host_architecture()
}

/// The host architecture, as shown in the About box.
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn host_architecture() -> &'static str {
    "unknown"
}

/// List every installed program on this machine.
///
/// Some installers do not write an `EstimatedSize` value, so those entries
/// arrive without a size. Measure their install directory here so the Size
/// column is populated for as many programs as possible.
pub fn enumerate_programs() -> Result<Vec<InstalledProgram>> {
    let mut programs = Platform::default().enumerate()?;

    // Count how many programs share each install location. A location used by
    // more than one program (for example the shared CUDA toolkit root) cannot
    // be attributed to a single entry, so those are left without a measured
    // size rather than all showing the same inflated number.
    use std::collections::BTreeMap;
    let mut location_users: BTreeMap<String, usize> = BTreeMap::new();
    for program in &programs {
        if let Some(location) = &program.install_location {
            let key = location.trim().trim_matches('"').to_ascii_lowercase();
            if !key.is_empty() {
                *location_users.entry(key).or_insert(0) += 1;
            }
        }
    }

    for program in &mut programs {
        if program.size_bytes.unwrap_or(0) == 0 {
            if let Some(location) = &program.install_location {
                let path = location.trim().trim_matches('"');
                let key = path.to_ascii_lowercase();
                let shared = location_users.get(&key).copied().unwrap_or(0) > 1;
                // Skip broad shared roots that obviously belong to many apps.
                let p = path.trim_end_matches(['\\', '/']).to_ascii_lowercase();
                let broad = p.ends_with("program files")
                    || p.ends_with("program files (x86)")
                    || p.ends_with("programdata")
                    || p.ends_with("windows")
                    // POSIX roots shared by many packages.
                    || p == "/usr"
                    || p.starts_with("/usr/")
                    || p == "/opt"
                    || p.starts_with("/opt/")
                    || p == "/etc"
                    || p.starts_with("/etc/")
                    || p == "/var"
                    || p.starts_with("/var/")
                    || p == "/"
                    || p.starts_with("/system")
                    || p.starts_with("/library/frameworks")
                    || p.starts_with("/applications");
                if !path.is_empty() && !shared && !broad {
                    let measured = common::directory_size(std::path::Path::new(path));
                    if measured > 0 {
                        program.size_bytes = Some(measured);
                    }
                }
            }
        }
    }
    Ok(programs)
}

/// Scan for leftovers of `program`.
///
/// `thorough` enables the deeper search that the Pro tier offers.
pub fn scan_traces(program: &InstalledProgram, thorough: bool) -> Result<Vec<LeftoverTrace>> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsRemoverBackend { thorough }.scan(program)
    }
    #[cfg(target_os = "macos")]
    {
        Ok(macos::scan_traces(program, thorough))
    }
    #[cfg(target_os = "linux")]
    {
        Ok(linux::scan_traces(program, thorough))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (program, thorough);
        Err(flux_uninstall_core::error::FluxError::Unsupported("trace scanning"))
    }
}

/// Remove a single leftover trace.
pub fn remove_trace(trace: &LeftoverTrace) -> Result<bool> {
    #[cfg(target_os = "windows")]
    {
        windows::remover::WindowsRemover::remove(trace)
    }
    #[cfg(target_os = "macos")]
    {
        macos::remove_trace(trace)
    }
    #[cfg(target_os = "linux")]
    {
        linux::remove_trace(trace)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = trace;
        Err(flux_uninstall_core::error::FluxError::Unsupported("trace removal"))
    }
}

/// Remove the program's registry entry / package record.
pub fn remove_entry(program: &InstalledProgram) -> Result<bool> {
    #[cfg(target_os = "windows")]
    {
        windows::remover::WindowsRemover::remove_entry(program)
    }
    #[cfg(target_os = "macos")]
    {
        macos::remove_entry(program)
    }
    #[cfg(target_os = "linux")]
    {
        linux::remove_entry(program)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = program;
        Err(flux_uninstall_core::error::FluxError::Unsupported("entry removal"))
    }
}

/// List the start-up entries on this machine.
pub fn list_startup_entries() -> Result<Vec<StartupEntry>> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsStartupProvider.list()
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacStartupProvider.list()
    }
    #[cfg(target_os = "linux")]
    {
        linux::LinuxStartupProvider.list()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err(flux_uninstall_core::error::FluxError::Unsupported("startup listing"))
    }
}

/// Enable or disable a start-up entry.
pub fn set_startup_enabled(entry: &StartupEntry, enabled: bool) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsStartupProvider.set_enabled(entry, enabled)
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacStartupProvider.set_enabled(entry, enabled)
    }
    #[cfg(target_os = "linux")]
    {
        linux::LinuxStartupProvider.set_enabled(entry, enabled)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (entry, enabled);
        Err(flux_uninstall_core::error::FluxError::Unsupported("startup toggling"))
    }
}

/// Run a program's uninstaller.
pub fn run_uninstaller(program: &InstalledProgram, quiet: bool) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::remover::run_uninstaller(program, quiet)
    }
    #[cfg(target_os = "macos")]
    {
        macos::run_uninstaller(program, quiet)
    }
    #[cfg(target_os = "linux")]
    {
        linux::run_uninstaller(program, quiet)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (program, quiet);
        Err(flux_uninstall_core::error::FluxError::Unsupported("running uninstallers"))
    }
}

/// Run a program's modify / repair command.
pub fn run_modify(program: &InstalledProgram) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::remover::run_modify(program)
    }
    #[cfg(target_os = "macos")]
    {
        macos::run_modify(program)
    }
    #[cfg(target_os = "linux")]
    {
        linux::run_modify(program)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = program;
        Err(flux_uninstall_core::error::FluxError::Unsupported("modifying programs"))
    }
}

/// Reveal a path in the system file manager.
pub fn reveal_path(path: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::open_in_explorer(path)
    }
    #[cfg(target_os = "macos")]
    {
        macos::open_in_finder(path)
    }
    #[cfg(target_os = "linux")]
    {
        linux::open_in_file_manager(path)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = path;
        Err(flux_uninstall_core::error::FluxError::Unsupported("revealing paths"))
    }
}

/// Open the registry editor positioned at a program's uninstall key.
pub fn open_registry_entry(id: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        // `id` is the uninstall sub-key path (either under HKLM or HKCU).
        // regedit's `/s` switch selects a key to highlight on launch.
        let target = format!(
            "HKEY_LOCAL_MACHINE\\{}\\{}",
            windows::registry::UNINSTALL_KEY,
            id.trim_start_matches('\\')
        );
        windows::remover::spawn_detached("regedit.exe", &["/s", &target])
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = id;
        Err(flux_uninstall_core::error::FluxError::Unsupported("registry editor"))
    }
}

/// Open a URL in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows::open_url(url)
    }
    #[cfg(target_os = "macos")]
    {
        macos::open_url(url)
    }
    #[cfg(target_os = "linux")]
    {
        linux::open_url(url)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = url;
        Err(flux_uninstall_core::error::FluxError::Unsupported("opening URLs"))
    }
}
