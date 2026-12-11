//! Shared helpers used by every platform backend.

use flux_uninstall_core::error::{FluxError, Result};
use std::path::{Path, PathBuf};

/// Recursively compute the total size of a directory tree.
///
/// Symlinks are not followed, so a self-referential link cannot cause an
/// infinite loop. Files that cannot be read are skipped rather than failing
/// the whole measurement.
pub fn directory_size(path: &Path) -> u64 {
    let mut total = 0u64;
    for entry in walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

/// The size of a single file, or `None` when it cannot be read.
pub fn file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

/// Delete a file, ignoring "not found".
pub fn remove_file(path: &Path) -> Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(FluxError::io(path.display().to_string(), e)),
    }
}

/// Delete a directory and everything below it, ignoring "not found".
pub fn remove_dir_all(path: &Path) -> Result<bool> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(FluxError::io(path.display().to_string(), e)),
    }
}

/// The per-user configuration directory for this application.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("flux_uninstall")
}

/// The per-user data directory for this application.
pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("flux_uninstall")
}

/// The user's home directory.
pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// The user's roaming application data directory (Windows) or its equivalent.
pub fn app_data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| home_dir().join(".local").join("share"))
}

/// The user's local application data directory (Windows) or its equivalent.
pub fn local_app_data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| home_dir().join(".local").join("share"))
}

/// The user's temporary directory.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

/// Normalise a path for comparison: lowercase on Windows, separators unified.
pub fn normalize_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

/// Whether `path` is inside `root` (after normalisation).
pub fn is_inside(root: &Path, path: &Path) -> bool {
    let root = normalize_path(root);
    let path = normalize_path(path);
    if root.is_empty() {
        return false;
    }
    let root = root.trim_end_matches('/');
    path == root || path.starts_with(&format!("{root}/"))
}

/// Strip a trailing `.exe` / `.com` / `.bat` suffix from a file name.
pub fn strip_executable_suffix(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for suffix in [".exe", ".com", ".bat", ".cmd"] {
        if lower.ends_with(suffix) {
            return &name[..name.len() - suffix.len()];
        }
    }
    name
}

/// Parse a Windows `FILETIME` (100 ns ticks since 1601-01-01) into a local
/// date-time. Returns `None` for zero or nonsensical values.
pub fn filetime_to_local(filetime: u64) -> Option<chrono::DateTime<chrono::Local>> {
    if filetime == 0 {
        return None;
    }
    let epoch_delta = 116_444_736_000_000_000u64; // 1601-01-01 .. 1970-01-01
    let unix_nanos = filetime.checked_sub(epoch_delta)?.checked_mul(100)?;
    let secs = (unix_nanos / 1_000_000_000) as i64;
    let nanos = (unix_nanos % 1_000_000_000) as u32;
    chrono::DateTime::from_timestamp(secs, nanos).map(|dt| dt.with_timezone(&chrono::Local))
}

/// Parse a Windows `InstallDate` registry value.
///
/// The value is either a Unix timestamp (seconds since 1970) or a packed
/// `YYYYMMDDHHMMSS` decimal — both forms occur in the wild.
pub fn parse_install_date(raw: &str) -> Option<chrono::DateTime<chrono::Local>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Packed decimal date: 20240311123000
    if trimmed.len() == 14 && trimmed.chars().all(|c| c.is_ascii_digit()) {
        let year: i32 = trimmed[0..4].parse().ok()?;
        let month: u32 = trimmed[4..6].parse().ok()?;
        let day: u32 = trimmed[6..8].parse().ok()?;
        let hour: u32 = trimmed[8..10].parse().ok()?;
        let minute: u32 = trimmed[10..12].parse().ok()?;
        let second: u32 = trimmed[12..14].parse().ok()?;
        let naive = chrono::NaiveDate::from_ymd_opt(year, month, day)?
            .and_hms_opt(hour, minute, second)?;
        return Some(naive.and_local_timezone(chrono::Local).single()?);
    }

    // `YYYYMMDD` only. This must be checked *before* the generic numeric
    // parse: `20261101` is a valid `i64`, but it is a date, not a timestamp.
    if trimmed.len() == 8 && trimmed.chars().all(|c| c.is_ascii_digit()) {
        let year: i32 = trimmed[0..4].parse().ok()?;
        let month: u32 = trimmed[4..6].parse().ok()?;
        let day: u32 = trimmed[6..8].parse().ok()?;
        let naive = chrono::NaiveDate::from_ymd_opt(year, month, day)?
            .and_hms_opt(0, 0, 0)?;
        return Some(naive.and_local_timezone(chrono::Local).single()?);
    }

    // Unix timestamp in seconds (or milliseconds).
    if let Ok(v) = trimmed.parse::<i64>() {
        let (secs, nanos) = if v > 100_000_000_000 {
            (v / 1000, ((v % 1000) * 1_000_000) as u32)
        } else {
            (v, 0)
        };
        return chrono::DateTime::from_timestamp(secs, nanos).map(|d| d.with_timezone(&chrono::Local));
    }

    None
}

/// Parse a `YYYY-MM-DD` or `YYYYMMDD` string into a local date-time.
pub fn parse_iso_date(raw: &str) -> Option<chrono::DateTime<chrono::Local>> {
    let trimmed = raw.trim();
    for fmt in ["%Y-%m-%d", "%Y/%m/%d", "%d.%m.%Y", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some(naive.and_local_timezone(chrono::Local).single()?);
        }
        if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, fmt) {
            return date
                .and_hms_opt(0, 0, 0)?
                .and_local_timezone(chrono::Local)
                .single();
        }
    }
    parse_install_date(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_packed_install_date() {
        let d = parse_install_date("20240311123000").unwrap();
        assert_eq!(d.format("%Y-%m-%d").to_string(), "2024-03-11");
    }

    #[test]
    fn parses_unix_install_date() {
        let d = parse_install_date("1700000000").unwrap();
        assert_eq!(d.timestamp(), 1_700_000_000);
    }

    #[test]
    fn eight_digit_dates_are_not_timestamps() {
        // `20261101` is a valid i64, but it is a date, not a Unix timestamp.
        let d = parse_install_date("20261101").unwrap();
        assert_eq!(d.format("%Y-%m-%d").to_string(), "2026-11-01");
    }

    #[test]
    fn parses_packed_datetime() {
        let d = parse_install_date("20261117120000").unwrap();
        assert_eq!(d.format("%Y-%m-%d %H:%M").to_string(), "2026-11-17 12:00");
    }

    #[test]
    fn rejects_empty_date() {
        assert!(parse_install_date("  ").is_none());
        assert!(parse_install_date("not-a-date").is_none());
    }

    #[test]
    fn converts_filetime() {
        // 2020-01-01T00:00:00Z as a FILETIME (100 ns ticks since 1601-01-01).
        let ft = 132_223_104_000_000_000u64;
        let d = filetime_to_local(ft).unwrap();
        assert_eq!(d.timestamp(), 1_577_836_800);
        assert!(filetime_to_local(0).is_none());
    }

    #[test]
    fn normalizes_and_compares_paths() {
        assert!(is_inside(
            Path::new(r"C:\Program Files\App"),
            Path::new(r"C:\Program Files\App\data")
        ));
        assert!(!is_inside(
            Path::new(r"C:\Program Files\App"),
            Path::new(r"C:\Program Files\AppOther\x")
        ));
    }

    #[test]
    fn strips_executable_suffix() {
        assert_eq!(strip_executable_suffix("setup.exe"), "setup");
        assert_eq!(strip_executable_suffix("Setup.EXE"), "Setup");
        assert_eq!(strip_executable_suffix("setup"), "setup");
    }
}
