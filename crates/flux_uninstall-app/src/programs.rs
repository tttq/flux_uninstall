//! The program list: a filtered, sorted view over the enumerated programs.

use flux_uninstall_core::config::ProgramView;
use flux_uninstall_core::model::{format_size, InstalledProgram};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::table::{Column, TableDelegate, TableState};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::app::{
    ForceRemove, JumpToProgramFolder, JumpToRegistry, JumpToWebSite, RemoveEntry,
    UninstallSelected,
};

/// The columns of the program list, in display order.
pub const COLUMN_NAME: usize = 0;
pub const COLUMN_SIZE: usize = 1;
pub const COLUMN_INSTALLED_ON: usize = 2;
pub const COLUMN_TRACED: usize = 3;

/// How the list is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    /// By display name.
    Name,
    /// By size.
    Size,
    /// By installation date.
    Date,
}

/// Which programs the list shows.
///
/// `System` and `All` are kept for the filter logic and future views even
/// though the compact UI only exposes desktop/store programs.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Ordinary desktop applications.
    Apps,
    /// Packaged / store applications.
    StoreApps,
    /// System components.
    System,
    /// Everything, including hidden entries.
    All,
}

/// The table delegate holding the program list.
#[derive(Debug, Clone)]
pub struct Programs {
    /// Every enumerated program.
    pub items: Vec<InstalledProgram>,
    /// Indices into `items` that pass the current filter, in display order.
    pub rows: Vec<usize>,
    /// The free-text search query.
    pub query: String,
    /// Which category is visible.
    pub filter: Filter,
    /// How the list is sorted.
    pub sort_key: SortKey,
    /// Whether the list is sorted ascending.
    pub ascending: bool,
    /// Whether the `(32-bit)` marker is shown next to the name.
    pub show_architecture: bool,
    /// The currently selected row, mirrored from the table for highlighting.
    pub selected_row: Option<usize>,
    /// Width of the program-name column; absorbs window-width changes.
    pub name_width: f32,
    /// The programs the wizard reported traces for.
    pub traced: std::collections::BTreeSet<String>,
    /// Programs installed/changed since the previous launch; highlighted.
    pub recent: std::collections::BTreeSet<String>,
    /// The total size of the visible programs.
    pub total_size: u64,
    /// Localised strings for the context menu labels.
    pub lang: flux_uninstall_core::i18n::LanguageStrings,
    /// The root app entity, so context-menu items can dispatch by program.
    pub app_entity: Option<WeakEntity<crate::app::FluxApp>>,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            rows: Vec::new(),
            query: String::new(),
            filter: Filter::Apps,
            sort_key: SortKey::Name,
            ascending: true,
            show_architecture: true,
            selected_row: None,
            name_width: 260.0,
            traced: Default::default(),
            recent: Default::default(),
            total_size: 0,
            lang: flux_uninstall_core::i18n::LanguageStrings::parse(
                flux_uninstall_core::i18n::EN,
                "en",
                "English",
            )
            .expect("the embedded English language file must parse"),
            app_entity: None,
        }
    }
}

impl Programs {
    /// Resize the program-name column so it absorbs all horizontal space
    /// beyond the fixed size/date/traced columns.
    pub fn fit_name_column(&mut self, window_width: f32) {
        const FIXED: f32 = 88.0 + 110.0 + 48.0 + 24.0; // other columns + margin
        self.name_width = (window_width - FIXED).max(160.0);
    }

    /// Whether the given window width would change the name column width.
    pub fn name_width_would_change(&self, window_width: f32) -> bool {
        const FIXED: f32 = 88.0 + 110.0 + 48.0 + 24.0;
        let target = (window_width - FIXED).max(160.0);
        (target - self.name_width).abs() > 1.0
    }

    /// Replace the program list and rebuild the visible rows.
    pub fn set_items(&mut self, items: Vec<InstalledProgram>) {
        self.items = items;
        self.rebuild();
    }

    /// Rebuild the visible rows from the current filter, query and sort.
    pub fn rebuild(&mut self) {
        let query = self.query.trim().to_ascii_lowercase();

        let mut rows: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, p)| self.matches_filter(p))
            .filter(|(_, p)| {
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {}",
                    p.display_name,
                    p.publisher.as_deref().unwrap_or_default(),
                    p.version.as_deref().unwrap_or_default()
                )
                .to_ascii_lowercase();
                haystack.contains(&query)
            })
            .map(|(i, _)| i)
            .collect();

        match self.sort_key {
            SortKey::Name => rows.sort_by(|&a, &b| {
                self.items[a]
                    .display_name
                    .to_ascii_lowercase()
                    .cmp(&self.items[b].display_name.to_ascii_lowercase())
            }),
            SortKey::Size => rows.sort_by_key(|&i| self.items[i].size_bytes.unwrap_or(0)),
            SortKey::Date => rows.sort_by_key(|&i| {
                self.items[i]
                    .install_date
                    .map(|d| d.timestamp())
                    .unwrap_or(i64::MIN)
            }),
        }
        if !self.ascending {
            rows.reverse();
        }

        self.total_size = rows
            .iter()
            .filter_map(|&i| self.items[i].size_bytes)
            .sum();

        self.rows = rows;
    }

    /// Whether a program belongs to the currently selected category.
    fn matches_filter(&self, program: &InstalledProgram) -> bool {
        match self.filter {
            // The original's main list shows every registered desktop
            // application, including system updates/components, so don't
            // hide them here — that is what the "System" view is for.
            Filter::Apps => !program.is_packaged,
            Filter::StoreApps => program.is_packaged,
            Filter::System => program.is_system_component,
            Filter::All => true,
        }
    }

    /// The program shown at `row`.
    pub fn program(&self, row: usize) -> Option<&InstalledProgram> {
        self.rows.get(row).map(|&i| &self.items[i])
    }

    /// The row index of a program id.
    pub fn row_of(&self, id: &str) -> Option<usize> {
        self.rows.iter().position(|&i| self.items[i].id == id)
    }

    /// The text of a cell.
    pub fn cell_text(&self, row: usize, col: usize) -> Option<SharedString> {
        let program = self.program(row)?;
        Some(match col {
            COLUMN_NAME => {
                if self.show_architecture && program.architecture == flux_uninstall_core::model::Architecture::X86
                {
                    format!("{} (32-bit)", program.display_name).into()
                } else {
                    program.display_name.clone().into()
                }
            }
            COLUMN_SIZE => program.size_bytes.map(format_size).unwrap_or_default().into(),
            COLUMN_INSTALLED_ON => program
                .install_date
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
                .into(),
            COLUMN_TRACED => {
                if self.traced.contains(&program.id) {
                    "●".into()
                } else {
                    SharedString::default()
                }
            }
            _ => return None,
        })
    }

    /// The total size of the visible programs, formatted.
    pub fn total_size_display(&self) -> String {
        format_size(self.total_size)
    }
}

impl TableDelegate for Programs {
    fn columns_count(&self, _: &App) -> usize {
        4
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col: usize, _: &App) -> Column {
        let lang = &self.lang;
        match col {
            // Only the program-name column is resizable; the numeric/date
            // columns keep a fixed width so widening the window only grows
            // the name column, like the original Geek layout.
            COLUMN_NAME => Column::new("program", lang.get("ListCtrl/columnProgramName"))
                .width(px(self.name_width))
                .min_width(px(160.))
                .resizable(true),
            COLUMN_SIZE => Column::new("size", lang.get("ListCtrl/columnSize"))
                .width(px(88.))
                .text_right()
                .resizable(false),
            COLUMN_INSTALLED_ON => Column::new("installed", lang.get("ListCtrl/columnInstallationDate"))
                .width(px(110.))
                .resizable(false),
            _ => Column::new("traced", "●")
                .width(px(48.))
                .text_right()
                .resizable(false),
        }
    }

    fn render_tr(
        &mut self,
        row: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        match self.program(row) {
            Some(program) => {
                let base = div().id(format!("program-{}", program.id));
                // Selection wins over the recent-install marker so the active
                // row is always clearly visible.
                if self.selected_row == Some(row) {
                    base.bg(cx.theme().accent.opacity(0.28))
                        .border_l_2()
                        .border_color(cx.theme().accent)
                } else if self.recent.contains(&program.id) {
                    // Recently installed/changed programs use a warm accent,
                    // mirroring the original's orange highlight.
                    base.bg(cx.theme().warning.opacity(0.20))
                } else {
                    base
                }
            }
            None => div().id(("filler", row)),
        }
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        self.cell_text(row, col)
    }

    fn context_menu(
        &mut self,
        row: usize,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        // This delegate is currently leased by the table's render pass.
        // Updating the table here would trigger GPUI's double-lease panic, so
        // defer the selection until the current update has finished.
        let app_entity = self.app_entity.clone();
        window.defer(cx, move |_, app| {
            if let Some(entity) = app_entity.as_ref().and_then(|e| e.upgrade()) {
                app.update_entity(&entity, move |this: &mut crate::app::FluxApp, cx| {
                    this.select_program_row(row, cx);
                });
            }
        });

        let lang = &self.lang;
        menu.item(
            PopupMenuItem::new(lang.get("MainMenu/mnuActionUninstall").to_string())
                .action(Box::new(UninstallSelected)),
        )
        .item(
            PopupMenuItem::new(lang.get("MainMenu/mnuActionDelete").to_string())
                .action(Box::new(ForceRemove)),
        )
        .item(PopupMenuItem::separator())
        .item(
            PopupMenuItem::new(lang.get("MainMenu/mnuActionJumpToRegistry").to_string())
                .action(Box::new(JumpToRegistry)),
        )
        .item(
            PopupMenuItem::new(lang.get("MainMenu/mnuActionJumpToProgramFolder").to_string())
                .action(Box::new(JumpToProgramFolder)),
        )
        .item(
            PopupMenuItem::new(lang.get("MainMenu/mnuActionJumpToWebSite").to_string())
                .action(Box::new(JumpToWebSite)),
        )
        .item(PopupMenuItem::separator())
        .item(
            PopupMenuItem::new(lang.get("MainMenu/mnuActionRemoveEntry").to_string())
                .action(Box::new(RemoveEntry)),
        )
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        if col == COLUMN_TRACED {
            if self.traced.contains(
                &self
                    .program(row)
                    .map(|p| p.id.clone())
                    .unwrap_or_default(),
            ) {
                return div()
                    .text_color(cx.theme().danger)
                    .child("●")
                    .into_any_element();
            }
        }
        div().children(self.cell_text(row, col)).into_any_element()
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        gpui_kit::component::h_flex()
            .size_full()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child("No items matching the filter. Press ESC to reset.")
    }
}

/// The view selected in the settings maps onto a filter.
pub fn filter_for_view(view: ProgramView) -> Filter {
    match view {
        ProgramView::DesktopApps => Filter::Apps,
        ProgramView::StoreApps => Filter::StoreApps,
    }
}
