//! SysVitals panel host on Native Shell (nsh): the settings window and the history popup in one executable (`SysVitalsPanel --settings|--history`).

mod chart;
mod history;
mod history_view;
mod icons;
mod placement;
mod platform;
mod settings;
mod settings_config;
mod settings_view;
mod theme;
mod widget;

use std::sync::OnceLock;
use std::time::Instant;

use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;
use sysvitals_support::{log_event, sweep_panel_temp_files};

static START: OnceLock<Instant> = OnceLock::new();

pub(crate) fn mark_started() {
    let _ = START.set(Instant::now());
}

// Milliseconds since the process started (`history.rs` measures from here).
pub(crate) fn elapsed_ms() -> u128 {
    START
        .get()
        .copied()
        .unwrap_or_else(Instant::now)
        .elapsed()
        .as_millis()
}

// The app's UI set.
#[native_module("sysvitals/panel")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

// The application root: dispatches on `--settings` / `--history` and keeps
// the app host alive without a visible window of its own.
#[component]
pub fn App() -> impl IntoElement {
    sweep_panel_temp_files();
    theme::install_scrollbar_theme();
    theme::start_accent_watch();
    let mode = std::env::args()
        .skip(1)
        .find(|arg| arg == "--settings" || arg == "--history");
    match mode.as_deref() {
        Some("--settings") => settings::start(),
        Some("--history") => history::start(),
        _ => {
            log_event("WARN", "panel: missing --settings/--history mode; exiting");
            std::process::exit(2);
        }
    }
    // The app host is invisible; each mode opens its own windows. Keeping this
    // scene closed stops the root from rendering an implicit main window.
    app_window().id("host").open(false).content(view)
}
