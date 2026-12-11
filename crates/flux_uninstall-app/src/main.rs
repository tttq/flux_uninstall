//! Flux Uninstall — a clean-room Rust rewrite of Flux Uninstall /
//! Uninstall Tool, built with GPUI Kit.
//!
//! The application:
//!
//! * lists the programs installed on the machine;
//! * runs their uninstallers and, afterwards, removes the leftovers;
//! * manages start-up programs;
//! * exports the program list as an HTML report;
//! * works on Windows, macOS and Linux.

mod app;
mod cli;
mod monitor;
mod programs;
mod startup;
mod wizard;

use gpui_kit::*;
use tracing_subscriber::EnvFilter;

use app::FluxApp;
use cli::Command;

/// The window title.
const TITLE: &str = "Flux Uninstall";

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_target(false)
        .init();

    let options = cli::parse(std::env::args().skip(1));

    match &options.command {
        Command::Help => {
            println!("{}", cli::HELP);
            return Ok(());
        }
        Command::Version => {
            println!("{} {}", flux_uninstall_core::APP_NAME, flux_uninstall_core::VERSION);
            return Ok(());
        }
        Command::ListPrograms => {
            for program in flux_uninstall_platform::enumerate_programs()? {
                println!(
                    "{}\t{}\t{}",
                    program.display_name,
                    program.size_display(),
                    program.install_date_display()
                );
            }
            return Ok(());
        }
        _ => {}
    }

    // The HTML export runs headless and exits.
    if let Some(path) = &options.export_html {
        let programs = flux_uninstall_platform::enumerate_programs()?;
        let lang = flux_uninstall_core::i18n::LanguageStrings::parse(
            flux_uninstall_core::i18n::EN,
            "en",
            "English",
        )?;
        let report_options = flux_uninstall_core::report::ReportOptions::default();
        flux_uninstall_core::report::write_to(std::path::Path::new(path), &programs, &lang, &report_options)?;
        println!("wrote {path}");
        return Ok(());
    }

    // `--uninstall-app-id=<ID>` selects a program to uninstall on start-up.
    let pending_uninstall = match &options.command {
        Command::UninstallApp(id) => Some(id.clone()),
        _ => None,
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            // Apply the saved colour scheme. `Auto` follows the OS light/dark
            // preference, which is the default on first launch.
            {
                use gpui_kit::component::theme::{Theme, ThemeMode};
                let settings = flux_uninstall_core::config::Settings::load(&flux_uninstall_core::config::settings_path());
                let mode: ThemeMode = match settings.color_scheme {
                    flux_uninstall_core::config::ColorScheme::Light => ThemeMode::Light,
                    flux_uninstall_core::config::ColorScheme::Dark => ThemeMode::Dark,
                    flux_uninstall_core::config::ColorScheme::Auto => cx.window_appearance().into(),
                };
                Theme::change(mode, None, cx);
            }

            // Open at the compact minimum size, like the original Geek
            // Uninstaller; widening the window only grows the name column.
            let bounds = Bounds::centered(None, size(px(560.), px(640.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(560.), px(640.))),
                    titlebar: Some(gpui_kit::TitlebarOptions {
                        title: Some(TITLE.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    window.set_window_title(TITLE);

                    // While the scheme is "Auto", keep following OS theme
                    // changes for the lifetime of the window.
                    {
                        use gpui_kit::component::theme::Theme;
                        let auto = flux_uninstall_core::config::Settings::load(
                            &flux_uninstall_core::config::settings_path(),
                        )
                        .color_scheme
                            == flux_uninstall_core::config::ColorScheme::Auto;
                        if auto {
                            window.observe_window_appearance(|window, cx| {
                                Theme::change(window.appearance(), None, cx);
                            })
                            .detach();
                        }
                    }

                    let view = cx.new(|cx| FluxApp::new(window, cx));
                    view.update(cx, |view, cx| view.reload(cx));

                    // `--uninstall-app-id=<ID>` starts the uninstall wizard for
                    // that program as soon as the list is ready.
                    if let Some(id) = pending_uninstall.clone() {
                        view.update(cx, |view, cx| {
                            view.pending_uninstall = Some(id);
                            cx.notify();
                        });
                    }
                    view
                },
            )
            .detach_and_log_err(cx);        });

    Ok(())
}
