//! Windows platform backend.

pub mod paths;
pub mod registry;
pub mod remover;
pub mod scanner;
pub mod startup;

use flux_uninstall_core::error::Result;
use flux_uninstall_core::model::{InstalledProgram, LeftoverTrace, StartupEntry};
use flux_uninstall_core::scan::{ProgramEnumerator, Remover, StartupProvider, TraceScanner};

/// Enumerates installed programs from the Windows registry.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsProgramEnumerator;

impl ProgramEnumerator for WindowsProgramEnumerator {
    fn enumerate(&self) -> Result<Vec<InstalledProgram>> {
        let mut programs = registry::enumerate_uninstall_entries()?;
        programs.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        Ok(programs)
    }

    fn source_name(&self) -> &'static str {
        "Windows registry"
    }
}

/// Scans for and removes leftovers on Windows.
#[derive(Debug, Clone, Copy)]
pub struct WindowsRemoverBackend {
    /// Whether to run the thorough (Pro) scan.
    pub thorough: bool,
}

impl Remover for WindowsRemoverBackend {
    fn remove_trace(&self, trace: &LeftoverTrace) -> Result<bool> {
        remover::WindowsRemover::remove(trace)
    }
}

impl TraceScanner for WindowsRemoverBackend {
    fn scan(&self, program: &InstalledProgram) -> Result<Vec<LeftoverTrace>> {
        let scanner = scanner::WindowsTraceScanner::new(self.thorough);
        let mut traces = scanner.scan_files(program)?;
        traces.extend(scanner.scan_registry(program)?);
        traces.extend(scanner.scan_msi(program)?);
        Ok(traces)
    }
}

/// Lists and toggles start-up entries on Windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsStartupProvider;

impl StartupProvider for WindowsStartupProvider {
    fn list(&self) -> Result<Vec<StartupEntry>> {
        startup::list()
    }

    fn set_enabled(&self, entry: &StartupEntry, enabled: bool) -> Result<()> {
        startup::set_enabled(entry, enabled)
    }
}

/// The host architecture, as reported to the user.
pub fn host_architecture() -> &'static str {
    if cfg!(target_arch = "x86") {
        "32-bit"
    } else if cfg!(target_arch = "x86_64") {
        "64-bit"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "unknown"
    }
}

/// Whether the process is running under WOW64 (a 32-bit process on 64-bit Windows).
pub fn is_wow64() -> bool {
    use windows::Win32::System::Threading::IsWow64Process;
    unsafe {
        let mut wow64: windows::Win32::Foundation::BOOL = windows::Win32::Foundation::BOOL(0);
        let _ = IsWow64Process(
            windows::Win32::System::Threading::GetCurrentProcess(),
            &mut wow64,
        );
        wow64.as_bool()
    }
}

/// Open a path in the system file manager.
pub fn open_in_explorer(path: &str) -> Result<()> {
    remover::spawn_detached("explorer.exe", &[path])
}

/// Open a URL in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    remover::spawn_detached("explorer.exe", &[url])
}
