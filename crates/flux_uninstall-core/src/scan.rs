//! Platform-agnostic scanning contracts and the heuristics that decide whether a
//! leftover artifact really belongs to the program being removed.

use crate::error::Result;
use crate::model::{InstalledProgram, LeftoverTrace, StartupEntry, TraceConfidence, TraceKind};
use std::collections::BTreeSet;
use std::path::Path;

/// Enumerates installed programs.
pub trait ProgramEnumerator {
    /// List every installed program the platform knows about.
    fn enumerate(&self) -> Result<Vec<InstalledProgram>>;

    /// Human readable name of the backing store, e.g. `Windows registry`.
    fn source_name(&self) -> &'static str;
}

/// Finds leftover artifacts of an already-uninstalled program.
pub trait TraceScanner {
    /// Scan the system for traces left behind by `program`.
    fn scan(&self, program: &InstalledProgram) -> Result<Vec<LeftoverTrace>>;
}

/// Deletes leftover artifacts.
pub trait Remover {
    /// Delete a single trace. Returns `true` when the artifact was removed.
    fn remove_trace(&self, trace: &LeftoverTrace) -> Result<bool>;

    /// Delete a batch of traces, reporting how many succeeded.
    fn remove_traces(&self, traces: &[LeftoverTrace]) -> Result<RemovalReport> {
        let mut report = RemovalReport::default();
        for trace in traces {
            match self.remove_trace(trace) {
                Ok(true) => report.removed += 1,
                Ok(false) => report.skipped += 1,
                Err(e) => {
                    report.failed += 1;
                    report.errors.push((trace.path.clone(), e.to_string()));
                }
            }
        }
        Ok(report)
    }
}

/// Summary of a removal run.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RemovalReport {
    /// Number of artifacts successfully deleted.
    pub removed: usize,
    /// Number of artifacts that were already gone.
    pub skipped: usize,
    /// Number of artifacts that could not be deleted.
    pub failed: usize,
    /// Per-artifact error messages.
    pub errors: Vec<(String, String)>,
}

/// Lists and manipulates start-up entries.
pub trait StartupProvider {
    /// Enumerate start-up entries.
    fn list(&self) -> Result<Vec<StartupEntry>>;

    /// Enable or disable an entry.
    fn set_enabled(&self, entry: &StartupEntry, enabled: bool) -> Result<()>;
}

/// A change observed by the installation monitor.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MonitorEvent {
    /// When the change happened.
    pub at: chrono::DateTime<chrono::Local>,
    /// What kind of change it was.
    pub kind: MonitorEventKind,
    /// The path that changed.
    pub path: String,
    /// Optional program name inferred from the change.
    pub program: Option<String>,
}

/// The kind of change seen by the installation monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MonitorEventKind {
    /// A new file or directory appeared.
    Created,
    /// An existing file or directory changed.
    Modified,
    /// A file or directory disappeared.
    Removed,
    /// A registry key or value appeared.
    RegistryCreated,
    /// A registry key or value changed.
    RegistryModified,
    /// A registry key or value disappeared.
    RegistryRemoved,
}

impl MonitorEventKind {
    /// Whether the event represents an addition.
    pub fn is_creation(self) -> bool {
        matches!(
            self,
            MonitorEventKind::Created | MonitorEventKind::RegistryCreated
        )
    }
}

/// Watches the system for installations happening in the background.
pub trait InstallationMonitor {
    /// Start watching. Returns a handle that stops the monitor when dropped.
    fn start(&mut self) -> Result<()>;
    /// Drain the events collected so far.
    fn drain_events(&mut self) -> Vec<MonitorEvent>;
    /// Whether the monitor is currently running.
    fn is_running(&self) -> bool;
}

/// Names that are too generic to be trusted as evidence of ownership.
const GENERIC_NAMES: &[&str] = &[
    "app", "application", "program", "setup", "install", "installer", "update", "updater",
    "helper", "tool", "util", "utility", "common", "core", "data", "files", "file", "tmp",
    "temp", "cache", "log", "logs", "config", "configurations", "default", "resources", "res",
    "bin", "lib", "share", "local", "roaming", "programs", "software", "new folder", "misc",
    "windows", "system32", "syswow64", "users", "user data", "userdata", "unicorn", "crash",
    "crashpad", "squirrel", "package", "packages", "vcredist", "dotnet", "vcruntime",
];

/// Words that indicate a shared runtime rather than a program-specific folder.
const SHARED_MARKERS: &[&str] = &[
    "vcredist", "vcruntime", "msvc", "redistributable", "dotnet", "directx", "webview",
    "runtime", "runtimeapi", "common files", "shared", "playready", "windows kits",
];

/// A normalised token extracted from a program or folder name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameToken {
    /// The lowercased token.
    pub token: String,
    /// Whether the token is a known-generic word.
    pub generic: bool,
}

/// Split a name into comparable tokens.
///
/// CamelCase boundaries, `.`, `_`, `-` and spaces all separate tokens, and
/// digits are stripped so `Foo2` and `Foo` compare equal.
pub fn tokenize(name: &str) -> Vec<NameToken> {
    let mut raw: Vec<String> = Vec::new();
    let mut current = String::new();

    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() {
            // Split camelCase: a lower/digit followed by an upper.
            if c.is_uppercase() {
                if let Some(prev) = current.chars().last() {
                    if prev.is_lowercase() || prev.is_ascii_digit() {
                        raw.push(std::mem::take(&mut current));
                    }
                }
            }
            current.push(c);
        } else {
            if !current.is_empty() {
                raw.push(std::mem::take(&mut current));
            }
        }
    }
    if !current.is_empty() {
        raw.push(current);
    }

    raw.into_iter()
        .map(|t| {
            let lowered = t.to_ascii_lowercase();
            let stripped: String = lowered.chars().filter(|c| !c.is_ascii_digit()).collect();
            let generic = GENERIC_NAMES.contains(&stripped.as_str())
                || SHARED_MARKERS.iter().any(|m| lowered.contains(m));
            NameToken {
                token: if stripped.is_empty() {
                    lowered
                } else {
                    stripped
                },
                generic,
            }
        })
        .filter(|t| !t.token.is_empty())
        .collect()
}

/// Decide whether a candidate path belongs to `program`.
///
/// The scoring mirrors the original's behaviour of separating "certain" traces
/// (the install folder itself, the uninstall key) from plausible ones.
pub fn score_candidate(
    program: &InstalledProgram,
    candidate: &str,
    kind: TraceKind,
) -> Option<TraceConfidence> {
    let cand_lower = candidate.to_ascii_lowercase();

    // Certain: the install location itself, or a direct child of it.
    if let Some(loc) = &program.install_location {
        let loc = loc.trim_end_matches(['\\', '/']);
        if !loc.is_empty() {
            let cand_norm = cand_lower.trim_end_matches(['\\', '/']);
            let loc_norm = loc.to_ascii_lowercase();
            if cand_norm == loc_norm {
                return Some(TraceConfidence::Certain);
            }
            if cand_norm.starts_with(&format!("{loc_norm}/")) || cand_norm.starts_with(&format!("{loc_norm}\\")) {
                return Some(TraceConfidence::Certain);
            }
        }
    }

    // Certain: the program's own uninstall registry key.
    if kind.group() == crate::model::TraceGroup::Registry && cand_lower == program.id.to_ascii_lowercase() {
        return Some(TraceConfidence::Certain);
    }

    // The whole program name, compacted, appearing inside the candidate is
    // the strongest textual signal: `MyApp` inside
    // `C:\Users\me\AppData\Local\MyApp\cache`.
    let program_normalized = normalize(&program.display_name);
    let candidate_normalized = normalize(candidate);
    if program_normalized.len() >= 4
        && !is_generic_normalized(&program_normalized)
        && candidate_normalized.contains(&program_normalized)
    {
        return Some(TraceConfidence::High);
    }

    let program_tokens = tokenize(&program.display_name);
    let meaningful: BTreeSet<&str> = program_tokens
        .iter()
        .filter(|t| !t.generic && t.token.len() > 2)
        .map(|t| t.token.as_str())
        .collect();

    if meaningful.is_empty() {
        return None;
    }

    let cand_tokens = tokenize(candidate);
    let cand_meaningful: BTreeSet<&str> = cand_tokens
        .iter()
        .filter(|t| !t.generic && t.token.len() > 2)
        .map(|t| t.token.as_str())
        .collect();

    if cand_meaningful.is_empty() {
        return None;
    }

    // Every meaningful program token appears in the candidate → strong match.
    if meaningful.iter().all(|t| cand_meaningful.contains(t)) {
        return Some(TraceConfidence::High);
    }

    // One significant token in common → medium.
    if meaningful
        .iter()
        .any(|t| cand_meaningful.contains(t) && t.len() >= 4)
    {
        return Some(TraceConfidence::Medium);
    }

    None
}

/// All the names a program might reasonably use for its config folders.
///
/// Beyond the display name this includes the publisher, the install-directory
/// name and useful tokens from each, so a folder such as `.vscode` is found
/// for "Visual Studio Code" and `.trae-cn` for "TRAE CN (User)".
///
/// Returned values are lowercase and already stripped of generic/shared noise.
pub fn config_name_candidates(program: &InstalledProgram) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    let mut push = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let norm = normalize(trimmed);
        if norm.len() >= 3 && !is_generic_normalized(&norm) {
            out.push(norm);
        }
        // Significant individual tokens (length >= 3, non-generic).
        for token in tokenize(trimmed) {
            if !token.generic && token.token.len() >= 3 && !is_generic_normalized(&token.token) {
                out.push(token.token);
            }
        }
        // Acronym: first letter of each significant word, e.g. "Visual Studio
        // Code" -> "vsc" so `.vsc` / `.vscode` style folders are considered.
        let words: Vec<&str> = trimmed
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 2)
            .collect();
        if words.len() >= 2 {
            let acronym: String = words
                .iter()
                .filter_map(|w| w.chars().next())
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if acronym.len() >= 2 && !is_generic_normalized(&acronym) {
                out.push(acronym);
            }
        }
    };

    push(&program.display_name);
    if let Some(publisher) = &program.publisher {
        push(publisher);
    }
    if let Some(location) = &program.install_location {
        let path = Path::new(location.trim().trim_matches(['"', '\'']));
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            push(name);
        }
    }

    out.sort();
    out.dedup();
    out
}

/// Decide whether a config folder/file name looks like it belongs to `program`.
///
/// Used when walking the user's home directory, where folder names rarely
/// equal the full display name (`.qoder`, `.vscode`, `.trae-cn`, ...).
pub fn config_folder_matches(program: &InstalledProgram, folder_name: &str) -> bool {
    let candidates = config_name_candidates(program);
    config_folder_matches_candidates(&candidates, folder_name)
}

/// Like [`config_folder_matches`], but takes pre-computed candidates so a
/// directory walk can compute them once instead of per entry.
pub fn config_folder_matches_candidates(candidates: &[String], folder_name: &str) -> bool {
    let stripped = folder_name
        .strip_prefix('.')
        .unwrap_or(folder_name)
        .to_ascii_lowercase();
    let norm = normalize(&stripped);
    if norm.len() < 3 {
        return false;
    }
    candidates.iter().any(|c| {
        // Folder name contains a program name/token, or the program name
        // contains the folder name (handles suffixed folders like
        // ".qodersec" and versioned ones like ".trae-cn").
        (c.len() >= 3 && norm.contains(c.as_str()))
            || (norm.len() >= 4 && c.contains(&norm))
    })
}

/// Normalise a name to its alphanumeric lowercase form.
///
/// `"MyApp"` becomes `"myapp"` and `"C:\Users\me\AppData\Local\MyApp"` becomes
/// `"cusersmeappdatalocalmyapp"`.
pub fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Whether a compacted name is one of the generic words.
fn is_generic_normalized(normalized: &str) -> bool {
    GENERIC_NAMES.contains(&normalized)
        || SHARED_MARKERS
            .iter()
            .any(|m| normalized.contains(&normalize(m)))
}

/// Heuristic check whether a path looks like a shared runtime folder.
pub fn is_shared_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    SHARED_MARKERS.iter().any(|m| lower.contains(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ProgramSource;

    #[test]
    fn tokenizes_camel_case() {
        let t = tokenize("AdobePhotoshop");
        let names: Vec<&str> = t.iter().map(|x| x.token.as_str()).collect();
        assert!(names.contains(&"adobe"));
        assert!(names.contains(&"photoshop"));
    }

    #[test]
    fn marks_generic_tokens() {
        let t = tokenize("Common Files");
        assert!(t.iter().all(|x| x.generic));
    }

    #[test]
    fn detects_shared_runtime_paths() {
        assert!(is_shared_path(r"C:\Program Files\Common Files\Foo"));
        assert!(!is_shared_path(r"C:\Program Files\MyApp"));
    }

    #[test]
    fn install_location_is_certain() {
        let mut p = InstalledProgram::new("HKLM\\X", "MyApp");
        p.install_location = Some(r"C:\Program Files\MyApp".into());
        let score = score_candidate(&p, r"C:\Program Files\MyApp\data.txt", TraceKind::File);
        assert_eq!(score, Some(TraceConfidence::Certain));
    }

    #[test]
    fn name_match_is_high_confidence() {
        let p = InstalledProgram::new("HKLM\\X", "MyApp");
        let score = score_candidate(&p, r"C:\Users\me\AppData\Local\MyApp\cache", TraceKind::Directory);
        assert_eq!(score, Some(TraceConfidence::High));
    }

    #[test]
    fn unrelated_path_is_not_a_trace() {
        let p = InstalledProgram::new("HKLM\\X", "MyApp");
        assert_eq!(
            score_candidate(&p, r"C:\Windows\System32\kernel32.dll", TraceKind::File),
            None
        );
    }

    #[test]
    fn program_source_default_is_registry() {
        let p = InstalledProgram::new("a", "b");
        assert_eq!(p.source, ProgramSource::Registry);
    }

    #[test]
    fn config_folder_matches_various_software() {
        // The exact display name rarely equals the config folder name.
        let cases: &[(&str, &[&str])] = &[
            ("Qoder CN 0.6.2", &[".qoder", ".qoder-cn", ".qodersec"]),
            ("TRAE CN (User)", &[".trae-cn", "trae"]),
            ("Visual Studio Code", &[".vscode", "code"]),
            ("Google Chrome", &[".chrome", "google"]),
            ("Microsoft Edge", &[".edge"]),
        ];
        for (name, folders) in cases {
            let p = InstalledProgram::new("id", *name);
            for folder in *folders {
                assert!(
                    config_folder_matches(&p, folder),
                    "{name} should match config folder {folder}"
                );
            }
        }
        // Unrelated folders must not match.
        let p = InstalledProgram::new("id", "Qoder CN 0.6.2");
        assert!(!config_folder_matches(&p, ".rustup"));
        assert!(!config_folder_matches(&p, ".cargo"));
    }
}
