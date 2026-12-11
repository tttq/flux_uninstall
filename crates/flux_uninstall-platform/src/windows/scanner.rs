//! Windows leftover scanner.
//!
//! The stage sequence mirrors the original binary's log output exactly
//! (`[ScanFiles] start` → `ScanIntallLocation` → `FindShortCuts` →
//! `FindAppDataFolders` → `[ScanFiles] end`, then `[ScanRegistry] start` →
//! `FindAppDataRegFolder` → `RegEnumsKeys HKEY_CURRENT_USER` →
//! `RegEnumsKeys HKEY_LOCAL_MACHINE` → `[ScanRegistry] end`).
//!
//! MSI traces are handled by a dedicated pass, the same way the original
//! splits `CScannerNormal` from `CScannerMSI`.

use flux_uninstall_core::error::Result;
use flux_uninstall_core::model::{
    InstalledProgram, LeftoverTrace, TraceConfidence, TraceKind,
};
use flux_uninstall_core::scan::{
    config_folder_matches_candidates, config_name_candidates, is_shared_path, score_candidate,
};
use std::path::{Path, PathBuf};

use super::paths;
use super::registry::{self, Hive};

/// Scans the machine for artifacts left behind by a program.
#[derive(Debug, Clone, Copy)]
pub struct WindowsTraceScanner {
    /// When false, only the highest-confidence artifacts are returned.
    pub thorough: bool,
}

impl WindowsTraceScanner {
    /// Create a scanner.
    ///
    /// `thorough` corresponds to the Pro tier's "Thorough and complete
    /// removal": the free build only reports the install folder and the
    /// obvious registry leftovers.
    pub fn new(thorough: bool) -> Self {
        Self { thorough }
    }

    /// Scan the filesystem for leftovers.
    pub fn scan_files(&self, program: &InstalledProgram) -> Result<Vec<LeftoverTrace>> {
        let mut traces = Vec::new();
        tracing::info!("[ScanFiles] start");

        self.scan_install_location(program, &mut traces);
        tracing::debug!("- ScanIntallLocation done");

        self.scan_shortcuts(program, &mut traces);
        tracing::debug!("- FindShortCuts done");

        self.scan_app_data(program, &mut traces);
        tracing::debug!("- FindAppDataFolders done");

        self.scan_home_dotfolders(program, &mut traces);
        tracing::debug!("- FindHomeDotFolders done");

        tracing::info!("[ScanFiles] end");
        Ok(traces)
    }

    /// The install folder itself and everything below it.
    fn scan_install_location(
        &self,
        program: &InstalledProgram,
        traces: &mut Vec<LeftoverTrace>,
    ) {
        let Some(location) = &program.install_location else {
            return;
        };
        let location = Path::new(location.trim_matches('"'));
        if !location.is_dir() {
            return;
        }
        if paths::is_protected(location) {
            return;
        }
        push_dir(traces, location, TraceConfidence::Certain);
    }

    /// Start Menu and Desktop shortcuts that point at the program.
    fn scan_shortcuts(&self, program: &InstalledProgram, traces: &mut Vec<LeftoverTrace>) {
        let candidates = config_name_candidates(program);
        let mut roots = Vec::new();
        if let Some(p) = paths::start_menu_programs() {
            roots.push(p);
        }
        if let Some(p) = paths::start_menu_programs_user() {
            roots.push(p);
        }
        if let Some(p) = paths::desktop() {
            roots.push(p);
        }

        for root in roots {
            for entry in walkdir::WalkDir::new(&root)
                .max_depth(4)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                let path = entry.path();
                let ext = path
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                if ext != "lnk" && ext != "url" {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if config_folder_matches_candidates(&candidates, stem) {
                    traces.push(LeftoverTrace {
                        kind: TraceKind::Shortcut,
                        path: path.display().to_string(),
                        detail: format!("Shortcut {}", ext.to_uppercase()),
                        size_bytes: entry.metadata().ok().map(|m| m.len()),
                        confidence: TraceConfidence::High,
                        note: None,
                    });
                }
            }
        }
    }

    /// Per-user application-data folders named after the program.
    fn scan_app_data(&self, program: &InstalledProgram, traces: &mut Vec<LeftoverTrace>) {
        let candidates = config_name_candidates(program);
        let mut roots = Vec::new();
        if let Some(p) = paths::local_app_data() {
            roots.push(p);
        }
        if let Some(p) = paths::roaming_app_data() {
            roots.push(p);
        }
        if let Some(p) = paths::program_data() {
            roots.push(p);
        }
        if let Some(p) = paths::startup_folder() {
            roots.push(p);
        }
        if let Some(p) = paths::startup_folder_common() {
            roots.push(p);
        }
        if let Some(p) = paths::windows_prefetch_dir() {
            roots.push(p);
        }
        roots.push(paths::temp());

        for root in roots {
            // Search deeply enough to find related files nested inside a
            // vendor folder; thorough mode goes deeper still.
            let depth = if self.thorough { 4 } else { 2 };
            for entry in walkdir::WalkDir::new(&root)
                .max_depth(depth)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                let path = entry.path();
                if paths::is_protected(path) {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !config_folder_matches_candidates(&candidates, name) {
                    continue;
                }
                if is_shared_path(&path.display().to_string()) {
                    continue;
                }
                if entry.file_type().is_dir() {
                    push_dir(traces, path, TraceConfidence::High);
                } else if self.thorough {
                    // Loose files (logs, config, caches) named after the
                    // program are associated files too.
                    traces.push(LeftoverTrace {
                        kind: TraceKind::File,
                        path: path.display().to_string(),
                        detail: "Related file".into(),
                        size_bytes: entry.metadata().ok().map(|m| m.len()),
                        confidence: TraceConfidence::High,
                        note: None,
                    });
                }
            }
        }
    }

    /// Scan hidden dot-folders under the user's home directory.
    ///
    /// Modern AI/CLI tools (Qoder, Trae, Cursor, ...) store their state in
    /// `%USERPROFILE%\.name` folders. These live outside AppData, so the
    /// regular app-data pass never sees them.
    fn scan_home_dotfolders(&self, program: &InstalledProgram, traces: &mut Vec<LeftoverTrace>) {
        let Some(home) = paths::user_profile() else {
            return;
        };
        let candidates = config_name_candidates(program);

        for entry in std::fs::read_dir(&home).into_iter().flatten().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            // Match any plausible config name (display name, publisher,
            // install folder, tokens and acronym) against the folder name.
            if !config_folder_matches_candidates(&candidates, name) {
                continue;
            }
            if paths::is_protected(&path) || is_shared_path(&path.display().to_string()) {
                continue;
            }
            push_dir(traces, &path, TraceConfidence::High);
        }
    }

    /// Scan the registry for leftovers.
    pub fn scan_registry(&self, program: &InstalledProgram) -> Result<Vec<LeftoverTrace>> {
        let mut traces = Vec::new();
        tracing::info!("[ScanRegistry] start");

        self.scan_app_data_registry(program, &mut traces);
        tracing::debug!("- FindAppDataRegFolder done");

        for hive in [Hive::CurrentUser, Hive::LocalMachine] {
            self.scan_hive(program, hive, &mut traces);
            tracing::debug!("- RegEnumsKeys {} done", hive.label());
        }

        tracing::info!("[ScanRegistry] end");
        Ok(traces)
    }

    /// The per-user `Software\<Vendor>` keys named after the program.
    fn scan_app_data_registry(
        &self,
        program: &InstalledProgram,
        traces: &mut Vec<LeftoverTrace>,
    ) {
        let needles = name_needles(program);
        if needles.is_empty() {
            return;
        }
        let base = r"SOFTWARE";
        for sub in registry::enum_subkeys(Hive::CurrentUser, base) {
            let lower = sub.to_ascii_lowercase();
            if !needles.iter().any(|n| lower.contains(n)) {
                continue;
            }
            let path = format!("{base}\\{sub}");
            traces.push(LeftoverTrace {
                kind: TraceKind::RegistryKey,
                path: format!("{}\\{path}", Hive::CurrentUser.label()),
                detail: "Registry key".into(),
                size_bytes: None,
                confidence: TraceConfidence::Medium,
                note: None,
            });
        }
    }

    /// The uninstall key itself and the vendor keys under `SOFTWARE`.
    fn scan_hive(&self, program: &InstalledProgram, hive: Hive, traces: &mut Vec<LeftoverTrace>) {
        // The program's own uninstall entry.
        if let Some(rest) = program.id.strip_prefix(hive.label()) {
            let path = format!("{}\\{rest}", registry::UNINSTALL_KEY);
            if registry::key_exists(hive, &path) {
                traces.push(LeftoverTrace {
                    kind: TraceKind::RegistryKey,
                    path: format!("{}\\{path}", hive.label()),
                    detail: "Uninstall registry key".into(),
                    size_bytes: None,
                    confidence: TraceConfidence::Certain,
                    note: None,
                });
            }
        }

        // Vendor keys under SOFTWARE.
        let needles = name_needles(program);
        if needles.is_empty() {
            return;
        }
        for sub in registry::enum_subkeys(hive, "SOFTWARE") {
            let lower = sub.to_ascii_lowercase();
            if !needles.iter().any(|n| lower.contains(n)) {
                continue;
            }
            let path = format!(r"SOFTWARE\{sub}");
            traces.push(LeftoverTrace {
                kind: TraceKind::RegistryKey,
                path: format!("{}\\{path}", hive.label()),
                detail: "Registry key".into(),
                size_bytes: None,
                confidence: TraceConfidence::Medium,
                note: None,
            });
        }
    }

    /// Scan for MSI-specific leftovers.
    ///
    /// The original keeps this in a separate scanner (`CScannerMSI`) because
    /// MSI products are keyed by GUID rather than by display name.
    pub fn scan_msi(&self, program: &InstalledProgram) -> Result<Vec<LeftoverTrace>> {
        let mut traces = Vec::new();
        let Some(uninstall) = &program.uninstall_string else {
            return Ok(traces);
        };
        let lower = uninstall.to_ascii_lowercase();
        if !lower.contains("msiexec") {
            return Ok(traces);
        }
        // `msiexec /X{product-code}` — the product code identifies the traces.
        let Some(code) = extract_msi_product_code(uninstall) else {
            return Ok(traces);
        };
        for product in registry::enum_msi_products() {
            // MSI product keys are named after the product code with the
            // braces removed and the remaining characters inverted.
            let normalized: String = product
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .map(|c| {
                    // The MSI key scrambles the product code.
                    let b = c as u8;
                    if b.is_ascii_digit() {
                        ((b - 48 + 0x0d) % 10 + 48) as char
                    } else {
                        c
                    }
                })
                .collect();
            let target: String = code
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect();
            if normalized.eq_ignore_ascii_case(&target) {
                traces.push(LeftoverTrace {
                    kind: TraceKind::RegistryKey,
                    path: format!(
                        "HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\Installer\\Products\\{product}"
                    ),
                    detail: "MSI product key".into(),
                    size_bytes: None,
                    confidence: TraceConfidence::Certain,
                    note: Some(format!("MSI product {code}")),
                });
            }
        }
        Ok(traces)
    }
}

/// Extract the `{GUID}` product code out of an `msiexec` command line.
pub fn extract_msi_product_code(command: &str) -> Option<String> {
    let lower = command.to_ascii_lowercase();
    let idx = lower.find("/x{").or_else(|| lower.find("/i{"))?;
    let rest = &command[idx + 3..];
    let end = rest.find('}')?;
    Some(rest[..end].to_string())
}

/// Lowercase substrings of the program name that a folder might be named after.
fn name_needles(program: &InstalledProgram) -> Vec<String> {
    let mut needles = Vec::new();
    let name = program.display_name.to_ascii_lowercase();

    // The full name, minus common vendor suffixes.
    for suffix in [" (32-bit)", " (64-bit)", " (x86)", " (x64)"] {
        let trimmed = name.trim_end_matches(suffix);
        if trimmed.len() >= 4 {
            needles.push(trimmed.to_string());
        }
    }

    // Individual significant words.
    for word in name.split(|c: char| !c.is_alphanumeric()) {
        if word.len() >= 4 && !is_noise_word(word) {
            needles.push(word.to_ascii_lowercase());
        }
    }

    needles.sort();
    needles.dedup();
    needles
}

/// Words too common to be evidence of ownership.
fn is_noise_word(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "app" | "apps" | "application" | "program" | "software" | "setup" | "install"
            | "installer" | "update" | "updater" | "tool" | "tools" | "util" | "utility"
            | "the" | "and" | "for" | "version" | "edition" | "free" | "pro" | "plus"
            | "client" | "server" | "desktop" | "windows" | "microsoft" | "inc"
            | "corp" | "corporation" | "ltd" | "gmbh" | "llc" | "co"
    )
}

/// Push a directory and its contents as traces.
fn push_dir(traces: &mut Vec<LeftoverTrace>, path: &Path, confidence: TraceConfidence) {
    let size = super::super::common::directory_size(path);
    traces.push(LeftoverTrace {
        kind: TraceKind::Directory,
        path: path.display().to_string(),
        detail: "Folder".into(),
        size_bytes: Some(size),
        confidence,
        note: None,
    });
}

/// Score a candidate path against a program using the shared heuristics.
pub fn score(program: &InstalledProgram, path: &Path) -> Option<TraceConfidence> {
    score_candidate(program, &path.display().to_string(), TraceKind::Directory)
}

/// Convenience: the roots the scanner walks, exposed for the UI's progress bar.
pub fn scan_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for p in paths::program_files() {
        roots.push(p);
    }
    if let Some(p) = paths::local_app_data() {
        roots.push(p);
    }
    if let Some(p) = paths::roaming_app_data() {
        roots.push(p);
    }
    if let Some(p) = paths::program_data() {
        roots.push(p);
    }
    if let Some(p) = paths::user_profile() {
        roots.push(p);
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_msi_product_code() {
        assert_eq!(
            extract_msi_product_code(r"MsiExec.exe /X{12345678-1234-1234-1234-123456789ABC}"),
            Some("12345678-1234-1234-1234-123456789ABC".to_string())
        );
        assert_eq!(extract_msi_product_code(r"C:\setup.exe /x"), None);
    }

    #[test]
    fn filters_noise_words() {
        assert!(is_noise_word("Software"));
        assert!(is_noise_word("Setup"));
        assert!(!is_noise_word("Photoshop"));
    }

    #[test]
    fn builds_name_needles() {
        let mut p = InstalledProgram::new("id", "Adobe Photoshop 2024");
        p.install_location = Some(r"C:\Program Files\Adobe".into());
        let needles = name_needles(&p);
        assert!(needles.iter().any(|n| n == "adobe"));
        assert!(needles.iter().any(|n| n == "photoshop"));
        assert!(!needles.iter().any(|n| n == "software"));
    }

    #[test]
    fn qoder_needle_matches_dotfolders() {
        // Regression: "Qoder CN 0.6.2" must produce a needle that matches
        // the hidden config folders `.qoder`, `.qoder-cn` and `.qodersec`.
        let p = InstalledProgram::new("id", "Qoder CN 0.6.2");
        let needles = name_needles(&p);
        assert!(needles.iter().any(|n| n == "qoder"));
        for folder in ["qoder", "qoder-cn", "qodersec"] {
            let lower = folder.to_ascii_lowercase();
            assert!(needles.iter().any(|n| {
                n.len() >= 4
                    && (lower.contains(n.as_str()) || (lower.len() >= 4 && n.contains(&lower)))
            }), "needles {needles:?} should match .{folder}");
        }
    }

    #[test]
    fn scanner_does_not_panic() {
        let p = InstalledProgram::new("HKLM\\X", "NothingHere");
        let s = WindowsTraceScanner::new(false);
        let _ = s.scan_files(&p);
        let _ = s.scan_registry(&p);
        let _ = s.scan_msi(&p);
    }


}
