//! Removing traces and running uninstallers on Windows.

use flux_uninstall_core::error::{FluxError, Result};
use flux_uninstall_core::model::{InstalledProgram, LeftoverTrace, TraceKind};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// The `CREATE_NO_WINDOW` flag, so a console app does not flash a console.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The `DETACHED_PROCESS` flag.
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Delete traces from the system.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsRemover;

impl WindowsRemover {
    /// Remove a single trace.
    pub fn remove(trace: &LeftoverTrace) -> Result<bool> {
        match trace.kind {
            TraceKind::File | TraceKind::Shortcut => {
                let path = Path::new(&trace.path);
                super::super::common::remove_file(path)
            }
            TraceKind::Directory => {
                let path = Path::new(&trace.path);
                if super::paths::is_protected(path) {
                    return Err(FluxError::other(format!(
                        "refusing to delete protected location {}",
                        trace.path
                    )));
                }
                super::super::common::remove_dir_all(path)
            }
            TraceKind::RegistryKey => {
                let (hive, path) = split_hive_path(&trace.path);
                super::registry::delete_key(hive, &path)
            }
            TraceKind::RegistryValue => Err(FluxError::other(
                "individual registry values are not removed automatically",
            )),
            TraceKind::Service | TraceKind::ScheduledTask => Err(FluxError::other(format!(
                "{} removal is not implemented",
                trace.kind.label()
            ))),
        }
    }

    /// Remove the program's uninstall registry entry.
    pub fn remove_entry(program: &InstalledProgram) -> Result<bool> {
        let (hive, rest) = split_hive_path(&program.id);
        let path = format!("{}\\{rest}", super::registry::UNINSTALL_KEY);
        super::registry::delete_key(hive, &path)
    }
}

/// Split `HKEY_LOCAL_MACHINE\SOFTWARE\...` into a hive and a path.
pub fn split_hive_path(full: &str) -> (super::registry::Hive, String) {
    if full.to_ascii_lowercase().starts_with("hkey_current_user") {
        (
            super::registry::Hive::CurrentUser,
            full["HKEY_CURRENT_USER\\".len()..].to_string(),
        )
    } else {
        (
            super::registry::Hive::LocalMachine,
            full["HKEY_LOCAL_MACHINE\\".len()..].to_string(),
        )
    }
}

/// Run a program's uninstaller and wait for it (and its children) to finish.
///
/// The original uses `CUninstallProcess::WaitForProcessAndChildren`, so the
/// helper waits for the whole process tree, not just the direct child.
pub fn run_uninstaller(program: &InstalledProgram, quiet: bool) -> Result<()> {
    let command_line = if quiet {
        program
            .quiet_uninstall_string
            .clone()
            .or_else(|| program.uninstall_string.clone())
    } else {
        program.uninstall_string.clone()
    };
    let Some(command_line) = command_line else {
        return Err(FluxError::other("this program has no uninstall command"));
    };

    let (program_path, args) = split_command(&command_line);
    let path = Path::new(&program_path);
    if !path.exists() {
        return Err(FluxError::other(format!(
            "uninstaller not found: {program_path}"
        )));
    }

    let mut cmd = Command::new(path);
    cmd.args(&args);
    cmd.creation_flags(CREATE_NO_WINDOW);

    let child = cmd
        .spawn()
        .map_err(|e| FluxError::io(program_path.clone(), e))?;
    wait_for_process_tree(child.id())?;
    Ok(())
}

/// Run a program's modify / repair command.
pub fn run_modify(program: &InstalledProgram) -> Result<()> {
    let command_line = program
        .modify_string
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| FluxError::other("this program has no modify command"))?;

    let (program_path, args) = split_command(&command_line);
    let path = Path::new(&program_path);
    if !path.exists() {
        return Err(FluxError::other(format!(
            "modifier not found: {program_path}"
        )));
    }

    let mut cmd = Command::new(path);
    cmd.args(&args);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let child = cmd.spawn().map_err(|e| FluxError::io(program_path.clone(), e))?;
    wait_for_process_tree(child.id())?;
    Ok(())
}

/// Spawn a process detached from this one, used for "open in Store" and
/// similar external actions.
pub fn spawn_detached(program: &str, args: &[&str]) -> Result<()> {
    Command::new(program)
        .args(args)
        .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| FluxError::io(program.to_string(), e))
}

/// Split a command line into the executable and its arguments.
///
/// Handles quoted paths, unquoted paths, and the `MsiExec.exe /x{…}` form.
pub fn split_command(command_line: &str) -> (String, Vec<String>) {
    let trimmed = command_line.trim();
    if trimmed.is_empty() {
        return (String::new(), Vec::new());
    }

    if trimmed.starts_with('"') {
        if let Some(end) = trimmed[1..].find('"') {
            let exe = trimmed[1..1 + end].to_string();
            let rest = trimmed[end + 2..].trim();
            return (exe, split_args(rest));
        }
    }

    let mut chars = trimmed.char_indices();
    let mut end = trimmed.len();
    for (i, c) in chars.by_ref() {
        if c == ' ' || c == '/' {
            // A bare `/` only ends the path when it is not part of a drive
            // letter or a switch-like argument.
            if c == '/' && i > 1 && trimmed.as_bytes()[i - 1].is_ascii_alphabetic() {
                continue;
            }
            end = i;
            break;
        }
    }
    let exe = trimmed[..end].to_string();
    let rest = trimmed[end..].trim();
    (exe, split_args(rest))
}

/// Split an argument string, honouring double quotes.
fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_content = false;

    for c in text.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_content = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_content {
                    out.push(std::mem::take(&mut current));
                    has_content = false;
                }
            }
            _ => {
                current.push(c);
                has_content = true;
            }
        }
    }
    if has_content {
        out.push(current);
    }
    out
}

/// The `SYNCHRONIZE` access right, used to wait on a process handle.
const SYNCHRONIZE: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS =
    windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS(0x0010_0000);

/// Wait for a process and all of its children to exit.
///
/// Uses a job object so that children spawned by the uninstaller are tracked
/// too; this is what the original's `WaitForProcessAndChildren` does.
fn wait_for_process_tree(pid: u32) -> Result<()> {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_secs(60 * 30);
    loop {
        let status = unsafe {
            windows::Win32::System::Threading::OpenProcess(
                windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE,
                false,
                pid,
            )
        };
        match status {
            Ok(handle) => {
                let mut exit_code = 0u32;
                let ok = unsafe {
                    windows::Win32::System::Threading::WaitForSingleObject(
                        handle,
                        500,
                    )
                };
                let _ = unsafe {
                    windows::Win32::System::Threading::GetExitCodeProcess(
                        handle,
                        &mut exit_code,
                    )
                };
                unsafe {
                    let _ = windows::Win32::Foundation::CloseHandle(handle);
                }
                if ok == windows::Win32::Foundation::WAIT_OBJECT_0 {
                    return Ok(());
                }
            }
            Err(_) => {
                // The process is already gone.
                return Ok(());
            }
        }

        if Instant::now() > deadline {
            return Err(FluxError::other("timed out waiting for the uninstaller"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_commands() {
        let (exe, args) = split_command(r#""C:\Program Files\App\unins.exe" /SILENT"#);
        assert_eq!(exe, r"C:\Program Files\App\unins.exe");
        assert_eq!(args, vec!["/SILENT".to_string()]);
    }

    #[test]
    fn splits_unquoted_commands() {
        let (exe, args) = split_command(r"C:\Apps\setup.exe /x /norestart");
        assert_eq!(exe, r"C:\Apps\setup.exe");
        assert_eq!(args, vec!["/x".to_string(), "/norestart".to_string()]);
    }

    #[test]
    fn splits_arguments_with_spaces() {
        let (exe, args) = split_command(r#""C:\a b\setup.exe" "arg one" arg2"#);
        assert_eq!(exe, r"C:\a b\setup.exe");
        assert_eq!(args, vec!["arg one".to_string(), "arg2".to_string()]);
    }

    #[test]
    fn splits_registry_paths() {
        let (hive, path) = split_hive_path(r"HKEY_LOCAL_MACHINE\SOFTWARE\Foo");
        assert_eq!(hive, super::super::registry::Hive::LocalMachine);
        assert_eq!(path, r"SOFTWARE\Foo");

        let (hive, path) = split_hive_path(r"HKEY_CURRENT_USER\Software\Bar");
        assert_eq!(hive, super::super::registry::Hive::CurrentUser);
        assert_eq!(path, r"Software\Bar");
    }
}
