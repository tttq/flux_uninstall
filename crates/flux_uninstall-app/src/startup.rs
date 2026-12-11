//! The start-up programs manager — a Pro feature of the original.

use flux_uninstall_core::model::StartupEntry;
use gpui_kit::component::button::Button;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::*;

/// The start-up manager's state.
#[derive(Debug, Default)]
pub struct StartupManager {
    /// The entries that were found.
    pub entries: Vec<StartupEntry>,
    /// The status line.
    pub status: String,
    /// The last error.
    pub error: Option<String>,
}

/// The start-up manager's view.
pub struct StartupView {
    /// The manager's state.
    pub manager: StartupManager,
}

impl StartupView {
    /// Create the view.
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            manager: StartupManager::default(),
        }
    }

    /// Re-read the start-up entries from the platform.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        match flux_uninstall_platform::list_startup_entries() {
            Ok(entries) => {
                self.manager.entries = entries;
                self.manager.error = None;
                self.manager.status = String::new();
            }
            Err(e) => self.manager.error = Some(e.to_string()),
        }
        cx.notify();
    }

    /// Enable or disable an entry.
    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.manager.entries.get(index).cloned() else {
            return;
        };
        let target = !entry.enabled;
        match flux_uninstall_platform::set_startup_enabled(&entry, target) {
            Ok(()) => {
                self.manager.entries[index].enabled = target;
                self.manager.status = format!(
                    "{} {}",
                    if target { "Enabled" } else { "Disabled" },
                    entry.name
                );
                self.manager.error = None;
            }
            Err(e) => self.manager.error = Some(e.to_string()),
        }
        cx.notify();
    }
}

impl Render for StartupView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("startup-manager")
            .key_context("StartupManager")
            .size_full()
            .p_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Label::new("Start-up programs").font_weight(FontWeight::BOLD),
                    )
                    .child(
                        Button::new("startup-refresh")
                            .small()
                            .label("Refresh")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload(cx);
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("startup-entries")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_1()
                    .children(self.manager.entries.iter().enumerate().map(|(index, entry)| {
                        let enabled = entry.enabled;
                        let command = entry.command.clone().unwrap_or_default();
                        let location = entry.location.clone();
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new(format!("startup-toggle-{index}"))
                                    .small()
                                    .label(if enabled { "☑" } else { "☐" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle(index, cx);
                                    })),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .child(Label::new(entry.name.clone()))
                                    .child(
                                        Label::new(format!("{command} — {location}"))
                                            .text_color(cx.theme().muted_foreground),
                                    ),
                            )
                    })),
            )
            .child(
                Label::new(if let Some(e) = &self.manager.error {
                    e.clone()
                } else {
                    self.manager.status.clone()
                })
                .text_color(cx.theme().muted_foreground),
            )
    }
}
