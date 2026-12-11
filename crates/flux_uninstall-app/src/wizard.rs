//! The uninstall wizard.
//!
//! The stages mirror the original's:
//!
//! 1. *Running the uninstaller* — the vendor's own uninstall command.
//! 2. *Scanning* — the leftover scan (`[ScanFiles]` then `[ScanRegistry]`).
//! 3. *Traces* — the tree of leftover artifacts, grouped the way the original
//!    groups them (`File System (%d items)`, `Registry (%d items)`).
//! 4. *Removing* — the deletion pass.
//! 5. *Done* — `All Traces Removed`.

use flux_uninstall_core::i18n::LanguageStrings;
use flux_uninstall_core::model::{InstalledProgram, LeftoverTrace, TraceGroup};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable, Sizable as _};
use gpui_kit::*;

/// The stage the wizard is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStage {
    /// Running the vendor's uninstaller.
    Uninstalling,
    /// Scanning for leftovers.
    Scanning,
    /// Showing the traces that were found.
    Traces,
    /// Deleting the selected traces.
    Removing,
    /// Everything is done.
    Done,
    /// The uninstaller failed.
    Failed,
}

impl WizardStage {
    /// The localisation key of the status line for this stage.
    pub fn status_key(self) -> &'static str {
        match self {
            WizardStage::Uninstalling | WizardStage::Scanning => {
                "UninstallWizard/statusScanning"
            }
            WizardStage::Traces => "UninstallWizard/statusLeftOverTracesFound",
            WizardStage::Removing => "UninstallWizard/statusDeletingProgramTraces",
            WizardStage::Done => "UninstallWizard/statusAllTracesRemoved",
            WizardStage::Failed => "Messages/msgUninstallFailed",
        }
    }
}

/// The wizard's state.
#[derive(Debug)]
pub struct UninstallWizard {
    /// The program being removed.
    pub program: InstalledProgram,
    /// The current stage.
    pub stage: WizardStage,
    /// The traces that were found.
    pub traces: Vec<LeftoverTrace>,
    /// Which traces are selected for removal.
    pub selected: std::collections::BTreeSet<usize>,
    /// Whether the thorough (Pro) scan is used.
    pub thorough: bool,
    /// The message shown in the status line.
    pub message: String,
    /// Whether the wizard was dismissed.
    pub closed: bool,
}

impl UninstallWizard {
    /// Create a wizard for `program`.
    pub fn new(program: InstalledProgram, thorough: bool) -> Self {
        Self {
            program,
            stage: WizardStage::Uninstalling,
            traces: Vec::new(),
            selected: Default::default(),
            thorough,
            message: String::new(),
            closed: false,
        }
    }

    /// The traces grouped for the tree, in the original's grouping order.
    pub fn grouped(&self) -> Vec<(TraceGroup, Vec<(usize, &LeftoverTrace)>)> {
        let mut out: Vec<(TraceGroup, Vec<(usize, &LeftoverTrace)>)> = Vec::new();
        for group in [
            TraceGroup::FileSystem,
            TraceGroup::Registry,
            TraceGroup::System,
        ] {
            let items: Vec<(usize, &LeftoverTrace)> = self
                .traces
                .iter()
                .enumerate()
                .filter(|(_, t)| t.kind.group() == group)
                .collect();
            if !items.is_empty() {
                out.push((group, items));
            }
        }
        out
    }

    /// The traces that are selected for removal.
    pub fn selected_traces(&self) -> Vec<LeftoverTrace> {
        self.traces
            .iter()
            .enumerate()
            .filter(|(i, _)| self.selected.contains(i))
            .map(|(_, t)| t.clone())
            .collect()
    }

    /// Toggle the selection of one trace.
    pub fn toggle(&mut self, index: usize) {
        if self.selected.contains(&index) {
            self.selected.remove(&index);
        } else {
            self.selected.insert(index);
        }
    }

    /// Select or deselect everything.
    pub fn set_all_selected(&mut self, selected: bool) {
        if selected {
            self.selected = (0..self.traces.len()).collect();
        } else {
            self.selected.clear();
        }
    }
}

/// The wizard's view.
pub struct WizardView {
    /// The wizard state.
    pub wizard: UninstallWizard,
    /// The localised strings.
    pub lang: LanguageStrings,
}

impl WizardView {
    /// Create the view.
    pub fn new(
        program: InstalledProgram,
        thorough: bool,
        lang: LanguageStrings,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            wizard: UninstallWizard::new(program, thorough),
            lang,
        }
    }

    /// Start the removal pipeline: run the uninstaller, then scan, then show
    /// the traces.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        let program = self.wizard.program.clone();

        self.wizard.stage = WizardStage::Uninstalling;
        self.wizard.message = self
            .lang
            .get("UninstallWizard/statusScanning")
            .to_string();
        cx.notify();

        // Phase 1 — run the vendor's uninstaller.
        let uninstall_task = cx.background_executor().spawn(async move {
            flux_uninstall_platform::run_uninstaller(&program, false)
        });

        cx.spawn(async move |this, cx| {
            let uninstall = uninstall_task.await;

            // Phase 2 — scan for whatever it left behind.
            this.update(cx, |this, cx| {
                this.wizard.stage = WizardStage::Scanning;
                cx.notify();

                let program = this.wizard.program.clone();
                let thorough = this.wizard.thorough;
                let scan_task = cx.background_executor().spawn(async move {
                    flux_uninstall_platform::scan_traces(&program, thorough).unwrap_or_default()
                });

                cx.spawn(async move |this, cx| {
                    let traces = scan_task.await;
                    this.update(cx, |this, cx| {
                        match uninstall {
                            Ok(()) => {
                                this.wizard.traces = traces;
                                // Select every associated file and registry
                                // trace so a completed wizard removes all of
                                // the program's traces, not just the obvious
                                // ones.
                                this.wizard.selected =
                                    (0..this.wizard.traces.len()).collect();
                                this.wizard.stage = if this.wizard.traces.is_empty() {
                                    WizardStage::Done
                                } else {
                                    WizardStage::Traces
                                };
                                if this.wizard.traces.is_empty() {
                                    this.wizard.message = this
                                        .lang
                                        .get("UninstallWizard/statusNothingFound")
                                        .to_string();
                                }
                            }
                            Err(e) => {
                                this.wizard.stage = WizardStage::Failed;
                                this.wizard.message = e.to_string();
                            }
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            })
            .ok();
        })
        .detach();
    }

    /// Delete the selected traces.
    pub fn remove_selected(&mut self, cx: &mut Context<Self>) {
        let traces = self.wizard.selected_traces();
        self.wizard.stage = WizardStage::Removing;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { traces });

        cx.spawn(async move |this, cx| {
            let traces = task.await;
            let removed = this.update(cx, |this, cx| {
                let mut removed = 0usize;
                for trace in &traces {
                    match flux_uninstall_platform::remove_trace(trace) {
                        Ok(true) => removed += 1,
                        Ok(false) => {}
                        Err(e) => this.wizard.message = e.to_string(),
                    }
                }
                // Delete the program's own uninstall registry entry so no
                // association is left behind.
                let program = this.wizard.program.clone();
                let _ = flux_uninstall_platform::remove_entry(&program);
                this.wizard.stage = WizardStage::Done;
                this.wizard.message = this.lang.get("UninstallWizard/statusAllTracesRemoved").to_string();
                cx.notify();
                removed
            });
            let _ = removed;
        })
        .detach();
    }
}

impl Render for WizardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang.clone();
        let status = lang
            .get(self.wizard.stage.status_key())
            .to_string();

        v_flex()
            .id("uninstall-wizard")
            .key_context("UninstallWizard")
            .size_full()
            .p_4()
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Label::new(self.wizard.program.display_name.clone())
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(
                        Label::new(if self.wizard.message.is_empty() {
                            status
                        } else {
                            self.wizard.message.clone()
                        })
                        .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(self.render_body(cx))
            .child(self.render_footer(cx))
    }
}

impl WizardView {
    /// The stage-specific body of the wizard.
    fn render_body(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        match self.wizard.stage {
            WizardStage::Traces | WizardStage::Removing => {
                self.render_traces(cx).into_any_element()
            }
            _ => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Label::new(self.wizard.message.clone()))
                .into_any_element(),
        }
    }

    /// The tree of leftover traces.
    fn render_traces(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = self.wizard.grouped();

        v_flex()
            .id("wizard-traces")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .children(groups.into_iter().map(|(group, entries)| {
                v_flex()
                    .gap_1()
                    .child(Label::new(group.label(entries.len())).font_weight(FontWeight::BOLD))
                    .children(entries.into_iter().map(|(index, trace)| {
                        let checked = self.wizard.selected.contains(&index);
                        let path = trace.path.clone();
                        let detail = trace.detail.clone();
                        let confidence = trace.confidence;
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new(format!("trace-{index}"))
                                    .small()
                                    .label(if checked { "☑" } else { "☐" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.wizard.toggle(index);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Label::new(format!("{detail}: {path}"))
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                Label::new(confidence.label())
                                    .text_color(cx.theme().muted_foreground),
                            )
                    }))
            }))
    }

    /// The wizard's buttons.
    fn render_footer(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let can_finish =
            !self.wizard.selected.is_empty() && self.wizard.stage == WizardStage::Traces;
        let can_cancel = self.wizard.stage != WizardStage::Removing;

        h_flex()
            .justify_between()
            .gap_2()
            .child(
                Button::new("wizard-select-all")
                    .small()
                    .label(self.lang.get("SecondaryToolbar/btnSelectAll").to_string())
                    .disabled(self.wizard.stage != WizardStage::Traces)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wizard.set_all_selected(true);
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("wizard-cancel")
                            .label(self.lang.get("UninstallWizard/btnCancel").to_string())
                            .disabled(!can_cancel)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.wizard.closed = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("wizard-finish")
                            .primary()
                            .label(self.lang.get("UninstallWizard/btnFinish").to_string())
                            .disabled(!can_finish)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.remove_selected(cx);
                            })),
                    ),
            )
    }
}
