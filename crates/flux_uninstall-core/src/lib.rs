//! # flux_uninstall-core
//!
//! Platform-agnostic core of the Flux Uninstall rewrite.
//!
//! The crate holds the domain model (installed programs, startup entries,
//! leftover traces), the scanning and removal contracts implemented by the
//! per-OS backends, the feature-tier gate that mirrors the original's
//! Free/Pro split, the localisation layer and the HTML report generator.
//!
//! Nothing in here touches the operating system directly, so the same logic
//! runs on Windows, macOS and Linux.

#![deny(rust_2018_idioms)]
#![warn(missing_debug_implementations)]

pub mod config;
pub mod error;
pub mod features;
pub mod i18n;
pub mod model;
pub mod report;
pub mod scan;

pub use error::{FluxError, Result};
pub use features::{Entitlement, Feature, Tier};
pub use model::{
    Architecture, InstalledProgram, LeftoverTrace, ProgramSource, RemovalPlan, StartupEntry,
    TraceConfidence, TraceGroup, TraceKind,
};
pub use scan::{
    InstallationMonitor, MonitorEvent, MonitorEventKind, ProgramEnumerator, Remover, RemovalReport,
    StartupProvider, TraceScanner,
};

/// The product name shown in the UI and in reports.
pub const APP_NAME: &str = "Flux Uninstall";

/// The upstream project this rewrite is modelled on.
pub const HOMEPAGE: &str = "https://fluxuninstall.dev";

/// The version of the rewrite.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The upstream release feed used by the "new version available" check.
pub const VERSION_CHECK_URL: &str = "https://fluxuninstall.dev/download/?version=";
