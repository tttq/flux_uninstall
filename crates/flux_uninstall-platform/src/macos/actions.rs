//! Scanning, removal and uninstalling on macOS.

use flux_uninstall_core::error::{FluxError, Result};
use flux_uninstall_core::model::{
    InstalledProgram, LeftoverTrace, TraceConfidence, TraceKind,
};
use flux_uninstall_core::scan::{config_folder_matches_candidates, config_name_candidates};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Scan for artifacts left behind by a macOS application.
pub fn scan_traces(program: &InstalledProgram, thorough: bool) -> Vec<LeftoverTrace> {
    let mut traces = Vec::new();

    // The application bundle itself.
    if let Some(location) = &program.install_location {
        let path = Path::new(location);
        if path.is_dir() {
            traces.push(LeftoverTrace {
                kind: TraceKind::Directory,
                path: path.display().to_string(),
                detail: "Application bundle".into(),
                size_bytes: Some(super::super::common::directory_size(path)),
                confidence: TraceConfidence::Certain,
                note: None,
            });
        }
    }

    // Per-user support files named after the program.
    {
        let candidates = config_name_candidates(program);
        let mut roots = Vec::new();
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Library").join("Application Support"));
            roots.push(home.join("Library").join("Caches"));
            roots.push(home.join("Library").join("Preferences"));
            roots.push(home.join("Library").join("Logs"));
            // Dot-folders directly under $HOME used by CLI/AI tools.
            roots.push(home.clone());
        }
        roots.push(PathBuf::from("/Library/Application Support"));
        roots.push(PathBuf::from("/Library/Logs"));

        let depth = if thorough { 2 } else { 1 };
        for root in roots {
            for entry in walkdir::WalkDir::new(&root)
                .max_depth(depth)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if !entry.file_type().is_dir() {
                    continue;
                }
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !config_folder_matches_candidates(&candidates, name) {
                    continue;
                }
                traces.push(LeftoverTrace {
                    kind: TraceKind::Directory,
                    path: path.display().to_string(),
                    detail: "Folder".into(),
                    size_bytes: Some(super::super::common::directory_size(path)),
                    confidence: TraceConfidence::High,
                    note: None,
                });
            }
        }
    }

    traces
}

/// Remove a leftover artifact.
pub fn remove_trace(trace: &LeftoverTrace) -> Result<bool> {
    match trace.kind {
        TraceKind::File | TraceKind::Shortcut => {
            super::super::common::remove_file(Path::new(&trace.path))
        }
        TraceKind::Directory => super::super::common::remove_dir_all(Path::new(&trace.path)),
        _ => Err(FluxError::other(format!(
            "{} removal is not implemented on macOS",
            trace.kind.label()
        ))),
    }
}

/// Remove the package record of a program.
pub fn remove_entry(program: &InstalledProgram) -> Result<bool> {
    let Some(command) = &program.uninstall_string else {
        return Ok(false);
    };
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(command)
        .status()
        .map_err(|e| FluxError::io(command.clone(), e))?;
    Ok(status.success())
}

/// Run a program's uninstaller.
pub fn run_uninstaller(program: &InstalledProgram, quiet: bool) -> Result<()> {
    let command = if quiet {
        program
            .quiet_uninstall_string
            .clone()
            .or_else(|| program.uninstall_string.clone())
    } else {
        program.uninstall_string.clone()
    };
    let Some(command) = command else {
        return Err(FluxError::other("this program has no uninstall command"));
    };
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(&command)
        .status()
        .map_err(|e| FluxError::io(command.clone(), e))?;
    if status.success() {
        Ok(())
    } else {
        Err(FluxError::other(format!(
            "the uninstaller exited with {}",
            status.code().unwrap_or(-1)
        )))
    }
}

/// Run a program's modify / repair command.
pub fn run_modify(program: &InstalledProgram) -> Result<()> {
    let command = program
        .modify_string
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| FluxError::other("this program has no modify command"))?;
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(&command)
        .status()
        .map_err(|e| FluxError::io(command.clone(), e))?;
    if status.success() {
        Ok(())
    } else {
        Err(FluxError::other(format!(
            "the modifier exited with {}",
            status.code().unwrap_or(-1)
        )))
    }
}

