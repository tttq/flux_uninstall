//! Core domain model: installed programs, startup entries, and uninstall traces.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a program entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProgramSource {
    /// Classic Windows uninstall registry keys.
    Registry,
    /// A packaged desktop app: `.app` bundle (macOS), `.desktop` (Linux), MSIX (Windows).
    Packaged,
    /// A system component such as a driver or OS feature — hidden by default.
    SystemComponent,
}

impl ProgramSource {
    /// Human readable label used in the UI and the HTML report.
    pub fn label(self) -> &'static str {
        match self {
            ProgramSource::Registry => "Registry",
            ProgramSource::Packaged => "Packaged app",
            ProgramSource::SystemComponent => "System component",
        }
    }
}

/// The architecture an installed program targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Architecture {
    /// 32-bit on a 64-bit host (WOW64).
    X86,
    /// 64-bit native.
    X64,
    /// Arm64 native.
    Arm64,
    /// Architecture could not be determined.
    Unknown,
}

impl Architecture {
    /// Short label, matching the original's `(32-bit)` marker style.
    pub fn label(self) -> &'static str {
        match self {
            Architecture::X86 => "32-bit",
            Architecture::X64 => "64-bit",
            Architecture::Arm64 => "arm64",
            Architecture::Unknown => "unknown",
        }
    }

    /// Parse from a registry `InstallerLocation` / MSI style hint.
    pub fn from_hint(hint: &str) -> Architecture {
        let h = hint.to_ascii_lowercase();
        if h.contains("arm64") || h.contains("aarch64") {
            Architecture::Arm64
        } else if h.contains("x64") || h.contains("amd64") || h.contains("64-bit") {
            Architecture::X64
        } else if h.contains("x86") || h.contains("32-bit") || h.contains("intel") {
            Architecture::X86
        } else {
            Architecture::Unknown
        }
    }
}

/// A single installed program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledProgram {
    /// Stable identifier: the registry sub-key path, bundle id, or package id.
    pub id: String,
    /// Name shown in the list (`DisplayName`).
    pub display_name: String,
    /// Optional version string.
    pub version: Option<String>,
    /// Optional publisher / vendor.
    pub publisher: Option<String>,
    /// Where the program files live.
    pub install_location: Option<String>,
    /// The command used to uninstall.
    pub uninstall_string: Option<String>,
    /// A quieter variant of the uninstall command, when the vendor supplies one.
    pub quiet_uninstall_string: Option<String>,
    /// Repair / modify command.
    pub modify_string: Option<String>,
    /// Estimated size in bytes.
    pub size_bytes: Option<u64>,
    /// Installation timestamp.
    pub install_date: Option<chrono::DateTime<chrono::Local>>,
    /// Website advertised by the vendor.
    pub website: Option<String>,
    /// Where this entry was discovered.
    pub source: ProgramSource,
    /// Target architecture.
    pub architecture: Architecture,
    /// Whether this entry belongs to a Microsoft Store / packaged app.
    pub is_packaged: bool,
    /// Whether the entry is a Windows Update / OS component.
    pub is_system_component: bool,
    /// Extra registry values kept verbatim, useful for round-tripping.
    pub extra: BTreeMap<String, String>,
}

impl InstalledProgram {
    /// Create a program with only the mandatory fields populated.
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            version: None,
            publisher: None,
            install_location: None,
            uninstall_string: None,
            quiet_uninstall_string: None,
            modify_string: None,
            size_bytes: None,
            install_date: None,
            website: None,
            source: ProgramSource::Registry,
            architecture: Architecture::Unknown,
            is_packaged: false,
            is_system_component: false,
            extra: BTreeMap::new(),
        }
    }

    /// The path of the uninstall executable, extracted from `uninstall_string`.
    ///
    /// The original application shows the *Installation Folder* and runs the
    /// uninstaller directly, so we need the leading executable out of a
    /// possibly quoted command line such as
    /// `"C:\Program Files\App\unins000.exe" /SILENT`.
    pub fn uninstall_executable(&self) -> Option<String> {
        self.uninstall_string
            .as_deref()
            .map(parse_executable_path)
            .filter(|p| !p.is_empty())
    }

    /// Human readable size, e.g. `1.2 GB`.
    pub fn size_display(&self) -> String {
        match self.size_bytes {
            Some(n) => format_size(n),
            None => "unknown".to_string(),
        }
    }

    /// Human readable install date, e.g. `2024-03-11`.
    pub fn install_date_display(&self) -> String {
        match self.install_date {
            Some(d) => d.format("%Y-%m-%d").to_string(),
            None => "unknown".to_string(),
        }
    }
}

/// Extract the leading executable path out of a command line.
///
/// Handles quoted paths, unquoted paths terminated by a space, and the
/// `MsiExec.exe /x{...}` form used by MSI installers.
pub fn parse_executable_path(cmd: &str) -> String {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return String::new();
    }

    // `MsiExec.exe` style: keep the whole thing, the platform layer re-parses it.
    if cmd.to_ascii_lowercase().contains("msiexec") {
        return cmd.to_string();
    }

    if let Some(stripped) = cmd.strip_prefix('"') {
        if let Some(end) = stripped.find('"') {
            return stripped[..end].to_string();
        }
        return stripped.to_string();
    }

    // Unquoted: take everything up to the first argument-ish boundary.
    let stop = cmd
        .find(|c: char| c == '/' || c == ' ')
        ;
    let candidate = &cmd[..stop.unwrap_or(cmd.len())];
    candidate.to_string()
}

/// Format a byte count using binary units, mirroring the original's report.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} {}", UNITS[0]);
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

/// A startup entry (Run key, Startup folder, scheduled task, launchd agent, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupEntry {
    /// Stable identifier for the entry.
    pub id: String,
    /// Display name.
    pub name: String,
    /// The command executed at logon.
    pub command: Option<String>,
    /// Where the entry is declared.
    pub location: String,
    /// Publisher / owner, when discoverable.
    pub publisher: Option<String>,
    /// Whether the entry is currently enabled.
    pub enabled: bool,
}

impl StartupEntry {
    /// Create an enabled startup entry.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        command: Option<String>,
        location: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            command,
            location: location.into(),
            publisher: None,
            enabled: true,
        }
    }
}

/// A file or registry artifact that appears to be leftover from an uninstall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftoverTrace {
    /// Filesystem or registry.
    pub kind: TraceKind,
    /// Absolute path (filesystem) or registry key path.
    pub path: String,
    /// What the artifact is: a file, a folder, a registry value, a service, …
    pub detail: String,
    /// Human readable size for filesystem items.
    pub size_bytes: Option<u64>,
    /// Confidence that this really belongs to the program being removed.
    pub confidence: TraceConfidence,
    /// Extra explanation shown in the wizard.
    pub note: Option<String>,
}

/// The kind of leftover artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TraceKind {
    /// A file on disk.
    File,
    /// A directory on disk.
    Directory,
    /// A registry key.
    RegistryKey,
    /// A single registry value.
    RegistryValue,
    /// A Windows service / launchd job / systemd unit.
    Service,
    /// A scheduled task / cron entry.
    ScheduledTask,
    /// A shortcut (.lnk / .desktop).
    Shortcut,
}

impl TraceKind {
    /// Icon / label key used by the UI.
    pub fn label(self) -> &'static str {
        match self {
            TraceKind::File => "File",
            TraceKind::Directory => "Folder",
            TraceKind::RegistryKey => "Registry key",
            TraceKind::RegistryValue => "Registry value",
            TraceKind::Service => "Service",
            TraceKind::ScheduledTask => "Scheduled task",
            TraceKind::Shortcut => "Shortcut",
        }
    }

    /// Grouping used by the wizard tree ("File System" vs "Registry").
    pub fn group(self) -> TraceGroup {
        match self {
            TraceKind::File | TraceKind::Directory | TraceKind::Shortcut => TraceGroup::FileSystem,
            TraceKind::RegistryKey | TraceKind::RegistryValue => TraceGroup::Registry,
            TraceKind::Service | TraceKind::ScheduledTask => TraceGroup::System,
        }
    }
}

/// Top-level grouping of traces in the uninstall wizard tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TraceGroup {
    /// Files and folders.
    FileSystem,
    /// Registry keys and values.
    Registry,
    /// Services, scheduled tasks and other system objects.
    System,
}

impl TraceGroup {
    /// Display label; the original renders `File System (%d items)`.
    pub fn label(self, count: usize) -> String {
        match self {
            TraceGroup::FileSystem => format!("File System ({count} items)"),
            TraceGroup::Registry => format!("Registry ({count} items)"),
            TraceGroup::System => format!("System ({count} items)"),
        }
    }
}

/// How sure the scanner is that a trace belongs to the removed program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TraceConfidence {
    /// A direct, unambiguous match (the install folder itself, its uninstall key).
    Certain,
    /// A strong match (name contains the program name inside a known root).
    High,
    /// A plausible match (shared dependency, generic folder name).
    Medium,
    /// A weak, heuristic match.
    Low,
}

impl TraceConfidence {
    /// Whether the trace should be pre-selected for removal.
    pub fn auto_select(self) -> bool {
        matches!(
            self,
            TraceConfidence::Certain | TraceConfidence::High | TraceConfidence::Medium
        )
    }

    /// Short label for the UI.
    pub fn label(self) -> &'static str {
        match self {
            TraceConfidence::Certain => "Certain",
            TraceConfidence::High => "High",
            TraceConfidence::Medium => "Medium",
            TraceConfidence::Low => "Low",
        }
    }
}

/// A removal plan: the program plus the traces that will be deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovalPlan {
    /// The program being removed.
    pub program: InstalledProgram,
    /// Everything that will be deleted.
    pub traces: Vec<LeftoverTrace>,
}

impl RemovalPlan {
    /// Create a plan for `program`.
    pub fn new(program: InstalledProgram) -> Self {
        Self {
            program,
            traces: Vec::new(),
        }
    }

    /// Total number of traces in the plan.
    pub fn trace_count(&self) -> usize {
        self.traces.len()
    }

    /// Total size of all filesystem traces.
    pub fn total_size(&self) -> u64 {
        self.traces.iter().filter_map(|t| t.size_bytes).sum()
    }

    /// Group the traces for the wizard tree.
    pub fn grouped(&self) -> Vec<(TraceGroup, Vec<&LeftoverTrace>)> {
        let mut out: Vec<(TraceGroup, Vec<&LeftoverTrace>)> = Vec::new();
        for group in [
            TraceGroup::FileSystem,
            TraceGroup::Registry,
            TraceGroup::System,
        ] {
            let items: Vec<&LeftoverTrace> =
                self.traces.iter().filter(|t| t.kind.group() == group).collect();
            if !items.is_empty() {
                out.push((group, items));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_uninstall_path() {
        assert_eq!(
            parse_executable_path(r#""C:\Program Files\App\unins000.exe" /SILENT"#),
            r"C:\Program Files\App\unins000.exe"
        );
    }

    #[test]
    fn parses_unquoted_uninstall_path() {
        assert_eq!(
            parse_executable_path(r"C:\Apps\setup.exe /x"),
            r"C:\Apps\setup.exe"
        );
    }

    #[test]
    fn keeps_msiexec_intact() {
        let cmd = r"MsiExec.exe /X{1234-5678}";
        assert_eq!(parse_executable_path(cmd), cmd);
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(512), "512 bytes");
        assert_eq!(format_size(2048), "2.00 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.00 MB");
    }

    #[test]
    fn groups_traces() {
        let mut plan = RemovalPlan::new(InstalledProgram::new("id", "App"));
        plan.traces.push(LeftoverTrace {
            kind: TraceKind::File,
            path: "/tmp/a".into(),
            detail: "file".into(),
            size_bytes: Some(10),
            confidence: TraceConfidence::Certain,
            note: None,
        });
        plan.traces.push(LeftoverTrace {
            kind: TraceKind::RegistryKey,
            path: "HKLM\\Software\\App".into(),
            detail: "key".into(),
            size_bytes: None,
            confidence: TraceConfidence::High,
            note: None,
        });
        let grouped = plan.grouped();
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].0, TraceGroup::FileSystem);
        assert_eq!(grouped[1].0, TraceGroup::Registry);
        assert_eq!(plan.total_size(), 10);
    }
}
