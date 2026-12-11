//! The main window: menu bar, search bar, program table, status bar.

use flux_uninstall_core::config::Settings;
use flux_uninstall_core::features::{Entitlement, Feature, Tier};
use flux_uninstall_core::i18n::LanguageStrings;
use flux_uninstall_core::model::InstalledProgram;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::table::{DataTable, TableDelegate as _, TableState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::*;

use crate::programs::{Filter, Programs};
use crate::monitor::MonitorView;
use crate::startup::StartupView;
use crate::wizard::WizardView;

actions!(flux_uninstall, [
    ExportHtml,
    RefreshPrograms,
    OpenStartup,
    OpenMonitor,
    UninstallSelected,
    ShowPrograms,
    ShowStoreApps,
    SortByName,
    SortBySize,
    SortByDate,
    JumpToRegistry,
    JumpToProgramFolder,
    JumpToWebSite,
    RemoveEntry,
    ForceRemove,
    ChangeLanguage,
    ExitApp,
    ModifySelected,
    ForceRemoveBatch,
    RemoveEntryBatch,
    ResetColumns,
    ColorSchemeAuto,
    ColorSchemeLight,
    ColorSchemeDark,
    ShowAbout,
    OpenHomePage
]);

/// Which secondary view is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainView {
    /// The program list.
    Programs,
    /// The start-up program manager.
    Startup,
    /// The real-time installation monitor.
    Monitor,
}

/// The root view of the application.
pub struct FluxApp {
    /// The program table.
    pub table: Entity<TableState<Programs>>,
    /// The search input.
    pub search: Entity<InputState>,
    /// The localised strings.
    pub lang: LanguageStrings,
    /// What the current licence unlocks.
    pub entitlement: Entitlement,
    /// The persisted settings.
    pub settings: Settings,
    /// The status line.
    pub status: String,
    /// Whether the program list is being loaded.
    pub loading: bool,
    /// The last error, shown in the status bar.
    pub error: Option<String>,
    /// Which secondary view is showing.
    pub view: MainView,
    /// The uninstall wizard, when one is open.
    pub wizard: Option<Entity<WizardView>>,
    /// The start-up manager, when it is open.
    pub startup: Option<Entity<StartupView>>,
    /// The installation monitor, when it is open.
    pub monitor: Option<Entity<MonitorView>>,
    /// The category filter currently applied to the program list.
    pub current_filter: Filter,
    /// A program id whose uninstall wizard should open once the list is ready.
    pub pending_uninstall: Option<String>,
    /// Subscriptions kept alive for the lifetime of the view.
    _subscriptions: Vec<Subscription>,
}

impl FluxApp {
    /// Create the root view.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load(&flux_uninstall_core::config::settings_path());
        let lang = flux_uninstall_core::i18n::load_builtin(&settings.language)
            .unwrap_or_else(|_| {
                LanguageStrings::parse(flux_uninstall_core::i18n::EN, "en", "English")
                    .expect("the embedded English language file must parse")
            });

        // This build is the full edition: every feature is always available.
        let entitlement = Entitlement::new(Tier::Pro);

        let search = cx.new(|cx| InputState::new(window, cx));

        let mut programs = Programs::default();
        programs.lang = lang.clone();
        programs.show_architecture = settings.show_architecture_marker;
        programs.filter = crate::programs::filter_for_view(settings.view);
        let current_filter = programs.filter;
        let table = cx.new(|cx| TableState::new(programs, window, cx));
        // Keep the search input in sync with the table's filter.
        // Keep the name column sized to the window: widening the window only
        // grows the program-name column while size/date columns stay fixed.
        let initial_width = window.bounds().size.width.as_f32();
        table.update(cx, |table, cx| {
            table.delegate_mut().fit_name_column(initial_width);
            table.refresh(cx);
        });
        let bounds_events = cx.observe_window_bounds(window, move |this, window, cx| {
            let width = window.bounds().size.width.as_f32();
            this.table.update(cx, |table, table_cx| {
                if table.delegate_mut().name_width_would_change(width) {
                    table.delegate_mut().fit_name_column(width);
                    table.refresh(table_cx);
                }
            });
        });

        // Mirror the table's selected row into the delegate so we can draw a
        // clear selection highlight.
        let table_events = cx.subscribe(&table, |this, _table, event, cx| {
            use gpui_kit::component::table::TableEvent;
            let row = match event {
                TableEvent::SelectRow(r) => Some(*r),
                TableEvent::SelectCell(r, _) => Some(*r),
                _ => return,
            };
            this.table.update(cx, |table, table_cx| {
                table.delegate_mut().selected_row = row;
                table.refresh(table_cx);
            });
            cx.notify();
        });

        let search_events = cx.subscribe(&search, |this, _input, event, cx| {
            if matches!(event, InputEvent::Change) {
                let query = this.search.read(cx).value().trim().to_string();
                this.table.update(cx, |table, cx| {
                    table.delegate_mut().query = query;
                    table.delegate_mut().rebuild();
                    table.refresh(cx);
                });
                this.update_status(cx);
                cx.notify();
            }
        });

        Self {
            table,
            search,
            lang,
            entitlement,
            settings,
            status: String::new(),
            loading: true,
            error: None,
            view: MainView::Programs,
            wizard: None,
            startup: None,
            monitor: None,
            current_filter,
            pending_uninstall: None,
            _subscriptions: vec![search_events, bounds_events, table_events],
        }
    }

    /// Replace the program list.
    pub fn set_programs(&mut self, programs: Vec<InstalledProgram>, cx: &mut Context<Self>) {
        self.loading = false;

        // Work out which programs were installed or changed since the last
        // launch by comparing against the persisted cache, then immediately
        // save the new snapshot so the highlight shows only once (the second
        // launch looks uniform again), like the original's orange markers.
        use flux_uninstall_core::config::{ProgramCache, CACHE_VERSION};
        let cache_path = flux_uninstall_core::config::cache_path();
        let previous = std::fs::read_to_string(&cache_path)
            .ok()
            .and_then(|s| ProgramCache::from_xml(&s).ok());
        let had_baseline = previous.is_some();
        let prev_dates: std::collections::BTreeMap<String, Option<i64>> = previous
            .as_ref()
            .map(|c| {
                c.programs
                    .iter()
                    .map(|p| (p.id.clone(), p.install_date.map(|d| d.timestamp())))
                    .collect()
            })
            .unwrap_or_default();

        let mut recent = std::collections::BTreeSet::new();
        // On the very first launch there is no baseline; build one silently
        // instead of highlighting every program.
        if had_baseline {
        for p in &programs {
            let now = p.install_date.map(|d| d.timestamp());
            let is_new = match prev_dates.get(&p.id) {
                None => true,
                Some(before) => match (now, *before) {
                    (Some(n), Some(b)) => n > b,
                    (Some(_), None) => true,
                    _ => false,
                },
            };
            if is_new {
                recent.insert(p.id.clone());
            }
        }
        }

        // Persist the current snapshot for the next launch.
        let snapshot = ProgramCache {
            version: CACHE_VERSION,
            programs: programs.clone(),
        };
        let _ = std::fs::write(&cache_path, snapshot.to_xml());

        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.recent = recent;
            delegate.set_items(programs);
            table.refresh(cx);
        });
        self.update_status(cx);

        // A pending `--uninstall-app-id` request can now be honoured.
        if let Some(id) = self.pending_uninstall.take() {
            if !self.uninstall_by_id(&id, cx) {
                self.error = Some(format!("No program with the id `{id}`."));
            }
        }
        cx.notify();
    }

    /// Re-enumerate the installed programs on a background thread.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { flux_uninstall_platform::enumerate_programs() });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(programs) => this.set_programs(programs, cx),
                    Err(e) => {
                        this.loading = false;
                        this.error = Some(e.to_string());
                        cx.notify();
                    }
                }
                this.save_settings();
            })
            .ok();
        })
        .detach();
    }

    /// Recompute the status line.
    pub fn update_status(&mut self, cx: &mut Context<Self>) {
        let count = self.table.read(cx).delegate().rows_count(cx);
        let size = self.table.read(cx).delegate().total_size_display();
        self.status = self
            .lang
            .format("Misc/statusTotalInfo", &[&count.to_string(), &size]);
    }

    /// The program currently selected in the table.
    pub fn selected_program(&self, cx: &App) -> Option<InstalledProgram> {
        let table = self.table.read(cx);
        let row = match table.selection() {
            gpui_kit::component::table::TableSelection::Row(row)
            | gpui_kit::component::table::TableSelection::Cell(row, _) => row,
            _ => return None,
        };
        table.delegate().program(row).cloned()
    }

    /// Open the uninstall wizard for the selected program.
    pub fn open_wizard(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.selected_program(cx) else {
            return;
        };
        let thorough = self.entitlement.allows(Feature::ThoroughRemoval);
        let lang = self.lang.clone();
        let wizard = cx.new(|cx| WizardView::new(program, thorough, lang, cx));
        wizard.update(cx, |wizard, cx| wizard.start(cx));
        self.wizard = Some(wizard);
        cx.notify();
    }

    /// Open the start-up manager.
    pub fn open_startup(&mut self, cx: &mut Context<Self>) {
        let view = cx.new(|cx| StartupView::new(cx));
        view.update(cx, |view, cx| view.reload(cx));
        self.startup = Some(view);
        self.view = MainView::Startup;
        cx.notify();
    }

    /// Switch the category filter.
    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.view = MainView::Programs;
        self.current_filter = filter;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().filter = filter;
            table.delegate_mut().rebuild();
            table.refresh(cx);
        });
        self.update_status(cx);
        cx.notify();
    }

    /// Select the program with the given id and open its uninstall wizard.
    ///
    /// This is what `--uninstall-app-id=<ID>` does.
    pub fn uninstall_by_id(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let row = self.table.read(cx).delegate().row_of(id);
        let Some(row) = row else {
            return false;
        };
        let Some(program) = self.table.read(cx).delegate().program(row).cloned() else {
            return false;
        };
        let thorough = self.entitlement.allows(Feature::ThoroughRemoval);
        let lang = self.lang.clone();
        let wizard = cx.new(|cx| WizardView::new(program, thorough, lang, cx));
        wizard.update(cx, |wizard, cx| wizard.start(cx));
        self.wizard = Some(wizard);
        cx.notify();
        true
    }

    /// Persist the current settings to disk.
    pub fn save_settings(&self) {
        let mut settings = self.settings.clone();
        settings.pro_unlocked = true;
        settings.view = match self.current_filter {
            Filter::StoreApps => flux_uninstall_core::config::ProgramView::StoreApps,
            _ => flux_uninstall_core::config::ProgramView::DesktopApps,
        };
        let _ = settings.save(&flux_uninstall_core::config::settings_path());
    }

    /// Open the installation monitor.
    pub fn open_monitor(&mut self, cx: &mut Context<Self>) {
        let view = cx.new(|cx| MonitorView::new(cx));
        self.monitor = Some(view);
        self.view = MainView::Monitor;
        cx.notify();
    }

    /// Sort the program list by the given key.
    pub fn set_sort(&mut self, key: crate::programs::SortKey, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.sort_key = key;
            delegate.ascending = true;
            delegate.rebuild();
            table.refresh(cx);
        });
        self.update_status(cx);
        cx.notify();
    }

    /// Switch the interface language and refresh every translated string.
    pub fn set_language(&mut self, code: &str, cx: &mut Context<Self>) {
        match flux_uninstall_core::i18n::load_builtin(code) {
            Ok(lang) => {
                self.lang = lang.clone();
                self.table.update(cx, |table, cx| {
                    table.delegate_mut().lang = lang;
                    table.refresh(cx);
                });
                self.settings.language = code.to_string();
                self.update_status(cx);
                self.save_settings();
                cx.notify();
            }
            Err(e) => {
                self.error = Some(e.to_string());
                cx.notify();
            }
        }
    }

    /// Open the selected program's installation folder in Explorer.
    pub fn jump_to_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(program) = self.selected_program(cx) {
            if let Some(path) = &program.install_location {
                let path = path.trim_matches('"').to_string();
                let _ = flux_uninstall_platform::reveal_path(&path);
            }
        }
    }

    /// Open the selected program's uninstall key in the registry editor.
    ///
    /// On non-Windows platforms there is no registry; fall back to revealing
    /// the program's installation folder so the action still does something
    /// useful everywhere.
    pub fn jump_to_registry(&mut self, cx: &mut Context<Self>) {
        if let Some(program) = self.selected_program(cx) {
            let id = program.id.clone();
            if flux_uninstall_platform::OS_NAME == "Windows" {
                let _ = flux_uninstall_platform::open_registry_entry(&id);
            } else if let Some(location) = &program.install_location {
                let _ = flux_uninstall_platform::reveal_path(location.trim().trim_matches('"'));
            } else {
                // No install folder either — reveal the parent of the id when
                // it happens to be a path (e.g. a Homebrew prefix).
                let _ = flux_uninstall_platform::reveal_path(&id);
            }
        }
    }

    /// Open the selected program's website.
    pub fn jump_to_website(&mut self, cx: &mut Context<Self>) {
        if let Some(program) = self.selected_program(cx) {
            if let Some(url) = &program.website {
                let _ = flux_uninstall_platform::open_url(url);
            }
        }
    }

    /// Select a program row (used when a context menu is opened on a row that
    /// was not previously selected).
    pub fn select_program_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            table.set_selection(gpui_kit::component::table::TableSelection::Row(row), cx);
            table.delegate_mut().selected_row = Some(row);
        });
        cx.notify();
    }

    /// Remove the selected program's registry entry without running its
    /// uninstaller.
    pub fn remove_entry(&mut self, cx: &mut Context<Self>) {
        if let Some(program) = self.selected_program(cx) {
            let _ = flux_uninstall_platform::remove_entry(&program);
            self.reload(cx);
        }
    }

    /// Run the selected program's modify / repair command.
    pub fn modify_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(program) = self.selected_program(cx) {
            if let Err(e) = flux_uninstall_platform::run_modify(&program) {
                self.error = Some(e.to_string());
                cx.notify();
            }
        }
    }

    /// Force-remove every program in the current view (batch force removal).
    ///
    /// Runs each uninstaller in the background, then scans and removes all
    /// traces and registry entries for each program in turn.
    pub fn force_remove_batch(&mut self, cx: &mut Context<Self>) {
        let programs: Vec<_> = self.table.read(cx).delegate().items.clone();
        self.status = self.lang.get("UninstallWizard/statusScanning").to_string();
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let mut done = 0usize;
            for program in &programs {
                let _ = flux_uninstall_platform::run_uninstaller(program, true);
                if let Ok(traces) = flux_uninstall_platform::scan_traces(program, true) {
                    for trace in &traces {
                        let _ = flux_uninstall_platform::remove_trace(trace);
                    }
                }
                let _ = flux_uninstall_platform::remove_entry(program);
                done += 1;
            }
            done
        });

        cx.spawn(async move |this, cx| {
            let done = task.await;
            this.update(cx, |this, cx| {
                this.status = format!("Force-removed {done} programs");
                this.reload(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Remove the registry entries of every program in the current view.
    pub fn remove_entry_batch(&mut self, cx: &mut Context<Self>) {
        let programs: Vec<_> = self.table.read(cx).delegate().items.clone();
        for program in &programs {
            let _ = flux_uninstall_platform::remove_entry(program);
        }
        self.status = format!("Removed {} entries", programs.len());
        self.reload(cx);
    }

    /// Reset the list columns to their default widths.
    pub fn reset_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let programs = self.table.read(cx).delegate().items.clone();
        let mut delegate = crate::programs::Programs::default();
        delegate.lang = self.lang.clone();
        delegate.app_entity = Some(cx.entity().downgrade());
        delegate.show_architecture = self.settings.show_architecture_marker;
        delegate.name_width = self.table.read(cx).delegate().name_width;
        delegate.set_items(programs);
        let table = cx.new(|cx| TableState::new(delegate, window, cx));
        self.table = table;
        self.update_status(cx);
        cx.notify();
    }

    /// Apply a colour scheme.
    pub fn set_color_scheme(&mut self, scheme: flux_uninstall_core::config::ColorScheme, cx: &mut Context<Self>) {
        use gpui_kit::component::theme::{Theme, ThemeMode};
        let mode = match scheme {
            flux_uninstall_core::config::ColorScheme::Light => ThemeMode::Light,
            flux_uninstall_core::config::ColorScheme::Dark => ThemeMode::Dark,
            flux_uninstall_core::config::ColorScheme::Auto => ThemeMode::default(),
        };
        // Theme::change only needs `&mut App`; `Context` derefs to it.
        Theme::change(mode, None, &mut *cx);
        self.settings.color_scheme = scheme;
        self.save_settings();
    }

    /// Show the About information in the status bar.
    pub fn show_about(&mut self, cx: &mut Context<Self>) {
        self.status = format!(
            "{} {} — MIT / Apache-2.0",
            flux_uninstall_core::APP_NAME,
            flux_uninstall_core::VERSION
        );
        cx.notify();
    }

    /// Open the program's home page.
    pub fn open_home_page(&mut self, cx: &mut Context<Self>) {
        const HOME: &str = "https://github.com/example/flux_uninstall";
        if let Err(e) = flux_uninstall_platform::open_url(HOME) {
            self.error = Some(e.to_string());
            cx.notify();
        }
    }


    /// Export the program list as an HTML report.
    pub fn export_html(&mut self, cx: &mut Context<Self>) {
        let programs = self.table.read(cx).delegate().items.clone();
        let task = cx.background_executor().spawn(async move {
            let lang = LanguageStrings::parse(flux_uninstall_core::i18n::EN, "en", "English")?;
            let options = flux_uninstall_core::report::ReportOptions::default();
            let path = std::env::temp_dir().join("flux_uninstall-report.html");
            flux_uninstall_core::report::write_to(&path, &programs, &lang, &options)?;
            Ok::<_, flux_uninstall_core::FluxError>(path)
        });

        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            this.update(cx, |this, cx| {
                match outcome {
                    Ok(path) => {
                        this.status = format!("Exported to {}", path.display());
                        let _ = flux_uninstall_platform::open_url(&path.display().to_string());
                    }
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for FluxApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Keep the delegate's app handle fresh so context-menu items can
        // select the row they were opened on.
        let app_entity = cx.entity().downgrade();
        self.table.update(cx, |table, cx| {
            table.delegate_mut().app_entity = Some(app_entity);
            let _ = cx;
        });

        v_flex()
            .id("flux-app")
            .key_context("FluxApp")
            .size_full()
            .on_action(cx.listener(|this, _: &ExportHtml, _, cx| {
                this.export_html(cx);
            }))
            .on_action(cx.listener(|this, _: &RefreshPrograms, _, cx| {
                this.reload(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenStartup, _, cx| {
                this.open_startup(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenMonitor, _, cx| {
                this.open_monitor(cx);
            }))
            .on_action(cx.listener(|this, _: &UninstallSelected, _, cx| {
                this.open_wizard(cx);
            }))
            .on_action(cx.listener(|this, _: &ForceRemove, _, cx| {
                this.open_wizard(cx);
            }))
            .on_action(cx.listener(|this, _: &JumpToRegistry, _, cx| {
                this.jump_to_registry(cx);
            }))
            .on_action(cx.listener(|this, _: &JumpToProgramFolder, _, cx| {
                this.jump_to_folder(cx);
            }))
            .on_action(cx.listener(|this, _: &JumpToWebSite, _, cx| {
                this.jump_to_website(cx);
            }))
            .on_action(cx.listener(|this, _: &RemoveEntry, _, cx| {
                this.remove_entry(cx);
            }))
            .on_action(cx.listener(|this, _: &ShowPrograms, _, cx| {
                this.set_filter(Filter::Apps, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowStoreApps, _, cx| {
                this.set_filter(Filter::StoreApps, cx);
            }))
            .on_action(cx.listener(|this, _: &SortByName, _, cx| {
                this.set_sort(crate::programs::SortKey::Name, cx);
            }))
            .on_action(cx.listener(|this, _: &SortBySize, _, cx| {
                this.set_sort(crate::programs::SortKey::Size, cx);
            }))
            .on_action(cx.listener(|this, _: &SortByDate, _, cx| {
                this.set_sort(crate::programs::SortKey::Date, cx);
            }))
            .on_action(cx.listener(|_this, _: &ExitApp, window, _| {
                window.remove_window();
            }))
            .on_action(cx.listener(|this, _: &ModifySelected, _, cx| {
                this.modify_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &ForceRemoveBatch, _, cx| {
                this.force_remove_batch(cx);
            }))
            .on_action(cx.listener(|this, _: &RemoveEntryBatch, _, cx| {
                this.remove_entry_batch(cx);
            }))
            .on_action(cx.listener(|this, _: &ResetColumns, window, cx| {
                this.reset_columns(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ColorSchemeAuto, _, cx| {
                this.set_color_scheme(flux_uninstall_core::config::ColorScheme::Auto, cx);
            }))
            .on_action(cx.listener(|this, _: &ColorSchemeLight, _, cx| {
                this.set_color_scheme(flux_uninstall_core::config::ColorScheme::Light, cx);
            }))
            .on_action(cx.listener(|this, _: &ColorSchemeDark, _, cx| {
                this.set_color_scheme(flux_uninstall_core::config::ColorScheme::Dark, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowAbout, _, cx| {
                this.show_about(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenHomePage, _, cx| {
                this.open_home_page(cx);
            }))
            .child(self.render_menu_bar(window, cx))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(match self.view {
                        MainView::Programs => {
                            DataTable::new(&self.table).stripe(true).into_any_element()
                        }
                        MainView::Startup => self
                            .startup
                            .clone()
                            .map(|v| v.into_any_element())
                            .unwrap_or_else(|| div().into_any_element()),
                        MainView::Monitor => self
                            .monitor
                            .clone()
                            .map(|v| v.into_any_element())
                            .unwrap_or_else(|| div().into_any_element()),
                    }),
            )
            .child(match &self.wizard {
                Some(wizard) => wizard.clone().into_any_element(),
                None => div().into_any_element(),
            })
            .child(self.render_status_bar(cx))
    }
}

impl FluxApp {
    /// The menu bar.
    fn render_menu_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang_file = self.lang.clone();
        let lang_action = self.lang.clone();
        let lang_view = self.lang.clone();
        let lang_help = self.lang.clone();
        let entitlement_action = self.entitlement.clone();
        let has_selection = self.table.read(cx).delegate().rows_count(cx) > 0;
        let color_scheme = self.settings.color_scheme;

        // Build the language submenu up front: the dropdown closure is `Fn`,
        // so it cannot create entities or borrow `window`/`cx` mutably.
        let language_menu =
            language_submenu(self.lang.clone(), cx.entity().downgrade(), window, cx);

        h_flex()
            .id("menu-bar")
            .gap_1()
            .p_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("menu-file")
                    .label(lang_file.get("MainMenu/mnuFile").to_string())
                    .dropdown_menu(move |menu, _window, _cx| {
                        menu.item(
                            PopupMenuItem::new(lang_file.get("MainMenu/mnuFileExport").to_string())
                                .action(Box::new(ExportHtml)),
                        )
                        .item(PopupMenuItem::separator())
                        .item(
                            PopupMenuItem::new(
                                lang_file.get("MainMenu/mnuFileExit").to_string(),
                            )
                            .action(Box::new(ExitApp)),
                        )
                    }),
            )
            .child(
                Button::new("menu-action")
                    .label(lang_action.get("MainMenu/mnuAction").to_string())
                    .dropdown_menu(move |menu, _window, _cx| {
                        menu.item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionUninstall").to_string(),
                            )
                            .action(Box::new(UninstallSelected))
                            .disabled(!has_selection),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionModify").to_string(),
                            )
                            .action(Box::new(ModifySelected))
                            .disabled(!has_selection),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionDelete").to_string(),
                            )
                            .action(Box::new(ForceRemove))
                            .disabled(!has_selection),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionDeleteBatch").to_string(),
                            )
                            .action(Box::new(ForceRemoveBatch))
                            .disabled(!entitlement_action.allows(Feature::BatchForceRemoval)),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionRemoveEntry").to_string(),
                            )
                            .action(Box::new(RemoveEntry))
                            .disabled(!has_selection),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionRemoveEntryBatch").to_string(),
                            )
                            .action(Box::new(RemoveEntryBatch))
                            .disabled(!entitlement_action.allows(Feature::BatchRemoveEntries)),
                        )
                        .item(PopupMenuItem::separator())
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionJumpToRegistry").to_string(),
                            )
                            .action(Box::new(JumpToRegistry))
                            .disabled(!has_selection),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionJumpToProgramFolder").to_string(),
                            )
                            .action(Box::new(JumpToProgramFolder))
                            .disabled(!has_selection),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_action.get("MainMenu/mnuActionJumpToWebSite").to_string(),
                            )
                            .action(Box::new(JumpToWebSite))
                            .disabled(!has_selection),
                        )
                    }),
            )
            .child(
                Button::new("menu-view")
                    .label(lang_view.get("MainMenu/mnuView").to_string())
                    .dropdown_menu(move |menu, _window, _cx| {
                        menu.item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewDesktopApps").to_string(),
                            )
                            .action(Box::new(ShowPrograms)),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewWinStoreApps").to_string(),
                            )
                            .action(Box::new(ShowStoreApps)),
                        )
                        .item(PopupMenuItem::separator())
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewRefresh").to_string(),
                            )
                            .action(Box::new(RefreshPrograms)),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewListColumnsReset").to_string(),
                            )
                            .action(Box::new(ResetColumns)),
                        )
                        .item(PopupMenuItem::separator())
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("SecondaryToolbar/btnSortByName").to_string(),
                            )
                            .action(Box::new(SortByName)),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("SecondaryToolbar/btnSortBySize").to_string(),
                            )
                            .action(Box::new(SortBySize)),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("SecondaryToolbar/btnSortByDate").to_string(),
                            )
                            .action(Box::new(SortByDate)),
                        )
                        .item(PopupMenuItem::separator())
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewColorSchemeAuto").to_string(),
                            )
                            .action(Box::new(ColorSchemeAuto))
                            .checked(color_scheme == flux_uninstall_core::config::ColorScheme::Auto),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewColorSchemeLight").to_string(),
                            )
                            .action(Box::new(ColorSchemeLight))
                            .checked(color_scheme == flux_uninstall_core::config::ColorScheme::Light),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_view.get("MainMenu/mnuViewColorSchemeDark").to_string(),
                            )
                            .action(Box::new(ColorSchemeDark))
                            .checked(color_scheme == flux_uninstall_core::config::ColorScheme::Dark),
                        )
                        .item(PopupMenuItem::separator())
                        .item(PopupMenuItem::submenu(
                            lang_view.get("MainMenu/mnuViewLanguage").to_string(),
                            language_menu.clone(),
                        ))
                    }),
            )
            .child(
                Button::new("menu-help")
                    .label(lang_help.get("MainMenu/mnuHelp").to_string())
                    .dropdown_menu(move |menu, _window, _cx| {
                        menu.item(
                            PopupMenuItem::new(
                                lang_help.get("MainMenu/mnuHelpAbout").to_string(),
                            )
                            .action(Box::new(ShowAbout)),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang_help.get("MainMenu/mnuHelpHomePage").to_string(),
                            )
                            .action(Box::new(OpenHomePage)),
                        )
                    }),
            )
    }

    /// The quick-search bar.
    ///
    /// The original Flux Uninstall keeps its top edge clean: every action
    /// lives in the menu bar or the row's context menu. Only the quick-search
    /// input stays visible here.
    fn render_toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang.clone();

        h_flex()
            .id("toolbar")
            .gap_2()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Input::new(&self.search)
                    .small()
                    .cleanable(true)
                    .aria_label(lang.get("ExplorerBar/itemShortSearchTip").to_string()),
            )
    }

    /// The status bar.
    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = if let Some(error) = &self.error {
            error.clone()
        } else if self.loading {
            self.lang.get("ListCtrl/staticLoading").to_string()
        } else {
            self.status.clone()
        };

        h_flex()
            .id("status-bar")
            .gap_2()
            .px_2()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(Label::new(text).text_color(cx.theme().muted_foreground))
    }
}

/// Build the "Interface Language" submenu from the bundled languages.
///
/// Selecting an entry switches the whole UI to that language immediately.
fn language_submenu(
    lang: LanguageStrings,
    app_entity: WeakEntity<FluxApp>,
    window: &mut Window,
    cx: &mut Context<FluxApp>,
) -> Entity<PopupMenu> {
    PopupMenu::build(window, cx, |menu, _window, menu_cx| {
        let mut menu = menu;
        let current = lang.locale.clone();
        for (code, name, _) in flux_uninstall_core::i18n::bundled::LANGUAGES {
            let code = (*code).to_string();
            let checked = code == current;
            let entity = app_entity.clone();
            menu = menu.item(
                PopupMenuItem::new(name.to_string())
                    .checked(checked)
                    .on_click(move |_, window, app| {
                        let code = code.clone();
                        let entity = entity.clone();
                        // Defer so the language change never re-enters the
                        // menu that is currently dispatching this click.
                        window.defer(app, move |_, app| {
                            if let Some(entity) = entity.upgrade() {
                                app.update_entity(&entity, move |this: &mut FluxApp, cx| {
                                    this.set_language(&code, cx);
                                });
                            }
                        });
                    }),
            );
        }
        let _ = menu_cx;
        menu
    })
}
