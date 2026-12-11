//! The real-time installation monitor — a Pro feature of the original.
//!
//! The monitor watches the directories an installer typically writes to and
//! reports what changed, so a new program can be spotted before the user has
//! even restarted the machine.

use flux_uninstall_core::scan::{MonitorEvent, MonitorEventKind};
use gpui_kit::component::button::Button;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A snapshot of one watched path.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    modified: SystemTime,
    len: u64,
}

/// The monitor's state.
#[derive(Debug, Default)]
pub struct InstallationMonitor {
    /// The watched roots.
    roots: Vec<PathBuf>,
    /// The last known state of every watched file.
    known: BTreeMap<PathBuf, Snapshot>,
    /// The events collected since the last poll.
    events: Vec<MonitorEvent>,
    /// Whether the monitor is running.
    running: bool,
}

impl InstallationMonitor {
    /// Create a monitor that watches the given roots.
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            known: BTreeMap::new(),
            events: Vec::new(),
            running: false,
        }
    }

    /// Take the first snapshot, without reporting anything.
    pub fn prime(&mut self) {
        self.known.clear();
        for root in &self.roots {
            for (path, snap) in snapshot(root) {
                self.known.insert(path, snap);
            }
        }
    }

    /// Compare the current state against the snapshot and collect the changes.
    pub fn poll(&mut self) {
        self.running = true;
        let mut current = BTreeMap::new();
        for root in &self.roots {
            for (path, snap) in snapshot(root) {
                current.insert(path, snap);
            }
        }

        for (path, snap) in &current {
            match self.known.get(path) {
                None => self.events.push(MonitorEvent {
                    at: chrono::Local::now(),
                    kind: MonitorEventKind::Created,
                    path: path.display().to_string(),
                    program: None,
                }),
                Some(old) if old != snap => self.events.push(MonitorEvent {
                    at: chrono::Local::now(),
                    kind: MonitorEventKind::Modified,
                    path: path.display().to_string(),
                    program: None,
                }),
                _ => {}
            }
        }

        for path in self.known.keys() {
            if !current.contains_key(path) {
                self.events.push(MonitorEvent {
                    at: chrono::Local::now(),
                    kind: MonitorEventKind::Removed,
                    path: path.display().to_string(),
                    program: None,
                });
            }
        }

        self.known = current;
    }

    /// Whether the monitor is running.
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Take the events collected so far.
    pub fn drain_events(&mut self) -> Vec<MonitorEvent> {
        std::mem::take(&mut self.events)
    }
}

/// Snapshot every file below `root`.
fn snapshot(root: &Path) -> Vec<(PathBuf, Snapshot)> {
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .max_depth(3)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_noise(e.path()))
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        out.push((
            entry.path().to_path_buf(),
            Snapshot {
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                len: meta.len(),
            },
        ));
    }
    out
}

/// Paths that change constantly and would drown the monitor.
fn is_noise(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.contains("\\temp\\") || lower.contains("\\tmp\\") || lower.contains("/tmp/") {
        return true;
    }
    if lower.ends_with(".log") || lower.ends_with(".tmp") || lower.ends_with(".etl") {
        return true;
    }
    if lower.contains("\\$recycle.bin\\") || lower.contains("/.trash/") {
        return true;
    }
    false
}

/// The monitor's view.
pub struct MonitorView {
    /// The monitor's state.
    pub monitor: InstallationMonitor,
    /// The events shown in the list.
    pub events: Vec<MonitorEvent>,
    /// The status line.
    pub status: String,
}

impl MonitorView {
    /// Create the view, watching the platform's usual install roots.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut monitor = InstallationMonitor::new(default_roots());
        monitor.prime();
        let mut view = Self {
            monitor,
            events: Vec::new(),
            status: "Monitoring…".into(),
        };
        view.poll(cx);
        view
    }

    /// Poll the watched roots and refresh the list.
    pub fn poll(&mut self, cx: &mut Context<Self>) {
        self.monitor.poll();
        self.events = self.monitor.drain_events();
        self.status = if self.events.is_empty() {
            format!("{} — no changes detected.", self.state_label())
        } else {
            format!("{} — {} change(s) detected", self.state_label(), self.events.len())
        };
        cx.notify();
    }

    /// A short label describing the monitor's state.
    fn state_label(&self) -> &'static str {
        if self.monitor.is_running() {
            "Monitoring"
        } else {
            "Idle"
        }
    }
}

/// The directories the monitor watches by default.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(p) = std::env::var_os("ProgramFiles") {
        roots.push(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(p));
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".local").join("share"));
    }
    roots.push(PathBuf::from("/Applications"));
    roots
}

impl Render for MonitorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("installation-monitor")
            .key_context("InstallationMonitor")
            .size_full()
            .p_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Label::new("Installation monitor").font_weight(FontWeight::BOLD),
                    )
                    .child(
                        Button::new("monitor-poll")
                            .small()
                            .label("Poll now")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.poll(cx);
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("monitor-events")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_1()
                    .children(self.events.iter().map(|event| {
                        h_flex()
                            .gap_2()
                            .child(
                                Label::new(format!("{:?}", event.kind))
                                    .text_color(cx.theme().danger),
                            )
                            .child(
                                Label::new(event.path.clone())
                                    .text_color(cx.theme().muted_foreground),
                            )
                    })),
            )
            .child(Label::new(self.status.clone()).text_color(cx.theme().muted_foreground))
    }
}
