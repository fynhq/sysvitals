//! Settings window lifecycle: one-shot host, state, saving and window requests.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nsh_core::desktop::{
    Backdrop, CloseReason, QuitMode, WindowAttributes, WindowKind, WindowPosition,
};
use nsh_core::element::desktop::{
    displays, on_app_quit, open_window, quit, set_quit_mode, window, OpenChange, WindowRef,
};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;

use sysvitals_core::config::{ALLOWED_INTERVAL_MS, ALLOWED_LEFT_MARGIN_PX, MAX_PREFIX_CHARS};
use sysvitals_core::i18n::t;
use sysvitals_core::{Anchor, Config, Language, Theme};
use sysvitals_support::{
    acquire_instance_lock, anchor_arg, install_panic_hook, log_event, log_sanitize_issues,
    parent_pid_arg, ready_file_arg, resolve_panel_target, take_panel_request, InstanceLock,
    PanelAction, PanelTarget, PANEL_REQUEST_MAX_AGE_MS, PANEL_REQUEST_POLL_MS, PANEL_SETTINGS,
    SV_BUILD_ID,
};

use crate::placement::{self, Placement};
use crate::platform;
use crate::settings_config::{load_config_with_backup, ConfigLoadNotice, LoadedConfig};
use crate::theme;

#[cfg(windows)]
const INSTANCE_LOCK_NAME: &str = "Local\\SysVitalsSettings_SingleInstance";
#[cfg(not(windows))]
const INSTANCE_LOCK_NAME: &str = "settings.lock";

static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_gen() -> u64 {
    NEXT_GEN.fetch_add(1, Ordering::Relaxed)
}

// The reactive form state. Every field is a signal owned by the app root so
// it survives window replacement and is readable from close handlers.
#[derive(Clone, Copy)]
pub(crate) struct Form {
    pub(crate) lang: Signal<Language>,
    pub(crate) interval_idx: Signal<usize>,
    pub(crate) margin_idx: Signal<usize>,
    pub(crate) anchor_idx: Signal<usize>,
    pub(crate) theme_idx: Signal<usize>,
    pub(crate) dual_row: Signal<bool>,
    pub(crate) show_resources: Signal<bool>,
    pub(crate) show_network: Signal<bool>,
    pub(crate) auto_start: Signal<bool>,
    pub(crate) prefix_cpu: Signal<String>,
    pub(crate) prefix_mem: Signal<String>,
    pub(crate) prefix_up: Signal<String>,
    pub(crate) prefix_down: Signal<String>,
    pub(crate) save_failed: Signal<bool>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) layout_available: Signal<bool>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) vertical_taskbar: Signal<bool>,
}

impl Form {
    fn from_config(cfg: &Config) -> Self {
        let interval_idx = ALLOWED_INTERVAL_MS
            .iter()
            .position(|v| *v == cfg.sample.interval_ms)
            .unwrap_or(0);
        let margin_idx = ALLOWED_LEFT_MARGIN_PX
            .iter()
            .position(|v| *v == cfg.windows.left_margin_px)
            .unwrap_or(0);
        let anchor_idx = if cfg.windows.anchor == Anchor::Left {
            1
        } else {
            0
        };
        let theme_idx = match cfg.display.theme {
            Theme::Auto => 0,
            Theme::Light => 1,
            Theme::Dark => 2,
        };
        Self {
            lang: signal(cfg.display.language),
            interval_idx: signal(interval_idx),
            margin_idx: signal(margin_idx),
            anchor_idx: signal(anchor_idx),
            theme_idx: signal(theme_idx),
            dual_row: signal(cfg.display.dual_row),
            show_resources: signal(cfg.display.show_resources),
            show_network: signal(cfg.display.show_network),
            auto_start: signal(cfg.startup.auto_start),
            prefix_cpu: signal(cfg.display.prefix.cpu.clone()),
            prefix_mem: signal(cfg.display.prefix.mem.clone()),
            prefix_up: signal(cfg.display.prefix.up.clone()),
            prefix_down: signal(cfg.display.prefix.down.clone()),
            save_failed: signal(false),
            layout_available: signal(platform::layout_available()),
            vertical_taskbar: signal(platform::taskbar_is_vertical()),
        }
    }

    pub(crate) fn current_lang(&self) -> Language {
        self.lang.get_untracked()
    }
}

// Shared, non-reactive settings bookkeeping and the save pipeline.
pub(crate) struct Core {
    pub(crate) form: Form,
    pub(crate) save_enabled: bool,
    pub(crate) notice: Option<ConfigLoadNotice>,
    base: RefCell<Config>,
    last_saved_toml: RefCell<Option<String>>,
    debounce_seq: Cell<u64>,
}

impl Core {
    fn new(loaded: LoadedConfig) -> Self {
        let last_saved_toml = loaded.config.to_toml_string().ok();
        let form = Form::from_config(&loaded.config);
        Self {
            form,
            save_enabled: loaded.save_enabled,
            notice: loaded.notice,
            base: RefCell::new(loaded.config),
            last_saved_toml: RefCell::new(last_saved_toml),
            debounce_seq: Cell::new(0),
        }
    }

    pub(crate) fn collect_ui(&self) -> Config {
        let f = self.form;
        let mut cfg = self.base.borrow().clone();
        cfg.display.language = f.lang.get_untracked();
        cfg.sample.interval_ms = ALLOWED_INTERVAL_MS[f.interval_idx.get_untracked()];
        cfg.windows.left_margin_px = ALLOWED_LEFT_MARGIN_PX[f.margin_idx.get_untracked()];
        cfg.windows.anchor = if f.anchor_idx.get_untracked() == 1 {
            Anchor::Left
        } else {
            Anchor::Right
        };
        cfg.display.theme = match f.theme_idx.get_untracked() {
            1 => Theme::Light,
            2 => Theme::Dark,
            _ => Theme::Auto,
        };
        cfg.display.dual_row = f.dual_row.get_untracked();
        cfg.display.show_resources = f.show_resources.get_untracked();
        cfg.display.show_network = f.show_network.get_untracked();
        cfg.startup.auto_start = f.auto_start.get_untracked();
        cfg.display.prefix.cpu = f.prefix_cpu.get_untracked();
        cfg.display.prefix.mem = f.prefix_mem.get_untracked();
        cfg.display.prefix.up = f.prefix_up.get_untracked();
        cfg.display.prefix.down = f.prefix_down.get_untracked();
        cfg.sanitize();
        cfg
    }

    pub(crate) fn save(&self) -> bool {
        if !self.save_enabled {
            return false;
        }
        let ui = self.collect_ui();
        let Ok(path) = sysvitals_core::config::config_path() else {
            log_event(
                "WARN",
                "settings: cannot resolve the config path; save skipped",
            );
            self.form.save_failed.set(true);
            return false;
        };
        let mut cfg = match Config::load(&path) {
            Ok((disk, issues)) => {
                log_sanitize_issues("settings: config merge repair", &issues);
                disk
            }
            Err(e) => {
                log_event(
                    "WARN",
                    &format!("settings: config merge read failed: {e}; save skipped"),
                );
                self.form.save_failed.set(true);
                return false;
            }
        };
        let disk_auto_start_explicit = cfg.startup.auto_start_explicit;
        cfg.overlay_ui_from(&ui);
        cfg.startup.auto_start_explicit |= disk_auto_start_explicit;
        cfg.sanitize();
        let text = match cfg.to_toml_string() {
            Ok(text) => text,
            Err(e) => {
                log_event("WARN", &format!("settings: config serialize failed: {e}"));
                self.form.save_failed.set(true);
                return false;
            }
        };
        if self.last_saved_toml.borrow().as_deref() == Some(text.as_str()) {
            return true;
        }
        let result = cfg.save(&path);
        if let Err(e) = &result {
            log_event("WARN", &format!("settings: config save failed: {e}"));
        } else {
            log_event(
                "INFO",
                &format!(
                    "settings: config saved (interval={}ms, language={:?}, theme={:?}, \
                     dual_row={}, show_resources={}, show_network={}, \
                     auto_start={})",
                    cfg.sample.interval_ms,
                    cfg.display.language,
                    cfg.display.theme,
                    cfg.display.dual_row,
                    cfg.display.show_resources,
                    cfg.display.show_network,
                    cfg.startup.auto_start,
                ),
            );
            *self.base.borrow_mut() = cfg;
            *self.last_saved_toml.borrow_mut() = Some(text);
        }
        self.form.save_failed.set(result.is_err());
        result.is_ok()
    }

    // Saves after a short quiet period; the prefix text fields call this on
    // every keystroke so the file is not written mid-edit.
    pub(crate) fn schedule_save(self: &Rc<Self>) {
        let seq = self.debounce_seq.get().wrapping_add(1);
        self.debounce_seq.set(seq);
        let core = Rc::clone(self);
        spawn(async move {
            timer(Duration::from_millis(280)).await;
            if core.debounce_seq.get() == seq {
                core.save();
            }
        });
    }

    // Truncates one prefix field to the maximum length (on submit/blur).
    pub(crate) fn commit_prefix(&self, field: Signal<String>) {
        let current = field.get_untracked();
        let cleaned: String = current.chars().take(MAX_PREFIX_CHARS).collect();
        if cleaned != current {
            field.set(cleaned);
        }
        self.save();
    }

    pub(crate) fn set_auto_start(&self, checked: bool) {
        self.form.auto_start.set(checked);
        self.base.borrow_mut().startup.auto_start_explicit = true;
        self.save();
    }
}

#[derive(Clone)]
struct SettingsWindow {
    r: WindowRef,
    display: Option<nsh_core::desktop::DisplayId>,
    gen: u64,
}

fn write_ready_marker(path: Option<&std::path::Path>) {
    let Some(path) = path else {
        return;
    };
    if let Err(error) = std::fs::write(path, std::process::id().to_string()) {
        log_event(
            "WARN",
            &format!("settings: ready marker write failed: {error}"),
        );
    }
}

// Starts the settings mode: loads the config, opens the window and starts
// the panel request loop. Returns once the window is open.
pub(crate) fn start() {
    install_panic_hook();
    let started = Instant::now();
    let _instance = match acquire_instance_lock(INSTANCE_LOCK_NAME) {
        InstanceLock::Acquired(guard) => Some(Box::leak(Box::new(guard))),
        InstanceLock::Busy => {
            log_event(
                "WARN",
                "settings: another settings host is already running; exiting",
            );
            quit();
            return;
        }
        InstanceLock::Unavailable(error) => {
            log_event(
                "WARN",
                &format!("settings: instance guard unavailable: {error}; continuing"),
            );
            None
        }
    };
    log_event(
        "INFO",
        &format!(
            "settings: starting (version={}, build={}, parent_pid={:?})",
            env!("CARGO_PKG_VERSION"),
            SV_BUILD_ID,
            parent_pid_arg()
        ),
    );
    platform::set_per_monitor_dpi_aware();
    platform::watch_parent("settings");
    log_event(
        "INFO",
        &format!(
            "settings: taskbar vertical={} win11_centered={}",
            platform::taskbar_is_vertical(),
            platform::layout_available()
        ),
    );
    log_event(
        "INFO",
        &format!(
            "settings: application built at {}ms",
            started.elapsed().as_millis()
        ),
    );
    set_quit_mode(QuitMode::LastWindowClosed);

    let loaded = load_config_with_backup();
    let core = Rc::new(Core::new(loaded));
    let slot: Rc<RefCell<Option<SettingsWindow>>> = Rc::new(RefCell::new(None));
    let ready_file = ready_file_arg();
    let anchor = anchor_arg();
    let displays = displays();
    let placement = placement::settings_placement(anchor.as_ref(), &displays);

    // Bring the process into the Dock before the window appears (macOS).
    let core_open = Rc::clone(&core);
    let slot_open = Rc::clone(&slot);
    let ready_open = ready_file.clone();
    spawn(async move {
        log_event(
            "INFO",
            &format!(
                "settings: app run entered at {}ms",
                started.elapsed().as_millis()
            ),
        );
        platform::activate_regular_policy().await;
        log_event(
            "INFO",
            &format!(
                "settings: config loaded at {}ms",
                started.elapsed().as_millis()
            ),
        );
        if open_settings_window(
            &core_open,
            &slot_open,
            placement,
            next_gen(),
            Instant::now(),
        )
        .is_none()
        {
            log_event("WARN", "settings: open window failed");
            quit();
            return;
        }
        write_ready_marker(ready_open.as_deref());
        log_event(
            "INFO",
            &format!(
                "settings: window built at {}ms",
                started.elapsed().as_millis()
            ),
        );
    });

    // Native events must be polled from the engine thread: taskbar shape for
    // the Windows layout card.
    #[cfg(windows)]
    {
        let form = core.form;
        set_interval(Duration::from_secs(1), move || {
            let vertical = platform::taskbar_is_vertical();
            if vertical != form.vertical_taskbar.get_untracked() {
                form.vertical_taskbar.set(vertical);
            }
            let available = platform::layout_available();
            if available != form.layout_available.get_untracked() {
                form.layout_available.set(available);
            }
        });
    }

    // Save pending edits on any quit path and clear the ready marker.
    let core_quit = Rc::clone(&core);
    let ready_quit = ready_file.clone();
    on_app_quit(move || {
        core_quit.save();
        if let Some(path) = &ready_quit {
            let _ = std::fs::remove_file(path);
        }
        async {}
    });

    start_request_loop(Rc::clone(&core), Rc::clone(&slot));
}

fn start_request_loop(core: Rc<Core>, slot: Rc<RefCell<Option<SettingsWindow>>>) {
    set_interval(Duration::from_millis(PANEL_REQUEST_POLL_MS), move || {
        let request = match take_panel_request(PANEL_SETTINGS) {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(error) => {
                log_event("WARN", &format!("settings: {error}"));
                return;
            }
        };
        if request.is_stale(PANEL_REQUEST_MAX_AGE_MS) {
            log_event("INFO", "settings: stale panel request ignored");
            return;
        }
        if request.action != PanelAction::Open {
            log_event("WARN", "settings: unsupported panel request ignored");
            return;
        }
        let request_started = Instant::now();
        let displays_now = displays();
        let placement = placement::settings_placement(request.anchor.as_ref(), &displays_now);
        let existing = slot.borrow().clone().filter(|w| w.r.state().is_some());
        match existing {
            Some(current) => {
                let same_monitor =
                    placement.display.is_none() || current.display == placement.display;
                match resolve_panel_target(request.action, same_monitor, true) {
                    PanelTarget::Focus => {
                        current.r.focus();
                        log_event("INFO", "settings: existing window focused");
                    }
                    PanelTarget::Move => {
                        if !core.save() {
                            log_event(
                                "WARN",
                                "settings: keeping the existing window because it could not be saved before the move",
                            );
                            return;
                        }
                        log_event(
                            "INFO",
                            "settings: moving the window to the requested display",
                        );
                        if open_settings_window(
                            &core,
                            &slot,
                            placement,
                            next_gen(),
                            request_started,
                        )
                        .is_some()
                        {
                            current.r.close();
                        } else {
                            log_event(
                                "WARN",
                                "settings: keeping the existing window; open on the requested display failed",
                            );
                        }
                    }
                    _ => {}
                }
            }
            None => {
                if open_settings_window(&core, &slot, placement, next_gen(), request_started)
                    .is_none()
                {
                    log_event("WARN", "settings: open window failed");
                }
            }
        }
    });
}

fn open_settings_window(
    core: &Rc<Core>,
    slot: &Rc<RefCell<Option<SettingsWindow>>>,
    placement: Placement,
    gen: u64,
    request_started: Instant,
) -> Option<WindowRef> {
    let mut attrs = WindowAttributes::default();
    attrs.backdrop = Some(if theme::material_available() {
        Backdrop::Window
    } else {
        Backdrop::None
    });
    attrs.min_size = Some(Some(size(px(480.0), px(420.0))));
    // Close is intercepted so pending prefix edits are saved first; Escape
    // never closes Settings (it only saves on blur).
    attrs.close_on_press = Some(false);
    attrs.close_on_escape = Some(false);

    let form_title = core.form;
    let core_close = Rc::clone(core);
    let slot_close = Rc::clone(slot);
    let core_open = Rc::clone(core);
    let slot_open = Rc::clone(slot);
    let core_content = Rc::clone(core);

    let mut builder = window()
        .id(format!("settings-{gen}"))
        .kind(WindowKind::Normal)
        .title(move || t(form_title.lang.get(), "settings.title").to_string())
        .default_size(size(px(placement.width), px(placement.height)))
        .default_position(WindowPosition::At(placement.origin))
        .attributes(attrs)
        .on_close_press(move |_reason: CloseReason| {
            core_close.save();
            let current = slot_close.borrow().as_ref().map(|w| w.r.clone());
            if let Some(current) = current {
                current.close();
            }
        })
        .on_open_change(move |change: &OpenChange| {
            if !change.open {
                log_event(
                    "INFO",
                    &format!("settings: window closed ({:?})", change.reason),
                );
                let _ = &core_open;
                let mut guard = slot_open.borrow_mut();
                if guard.as_ref().is_some_and(|w| w.gen == gen) {
                    *guard = None;
                }
            }
        })
        .content(move || crate::settings_view::settings_view(&core_content));
    if let Some(display) = placement.display {
        builder = builder.display(display);
    }
    let opened = open_window(builder)?;
    log_event(
        "INFO",
        &format!(
            "settings: open_window returned at {}ms",
            request_started.elapsed().as_millis()
        ),
    );
    let focus_core = Rc::clone(core);
    opened.on_focus_change(move |focused| {
        if !focused {
            focus_core.save();
        }
    });
    *slot.borrow_mut() = Some(SettingsWindow {
        r: opened.clone(),
        display: placement.display,
        gen,
    });
    opened.focus();
    #[cfg(windows)]
    spawn_hide_caption_icon(opened.clone());
    Some(opened)
}

// The NSH runner window class carries the app's caption icon; drop it once
// the native window exists, matching the system Settings title bar.
#[cfg(windows)]
fn spawn_hide_caption_icon(win: WindowRef) {
    spawn(async move {
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut removed = false;
        while Instant::now() < deadline {
            if win.state().is_some() {
                removed = run_on_main_thread(platform::hide_settings_caption_icon)
                    .await
                    .unwrap_or(false);
                if removed {
                    break;
                }
            }
            timer(Duration::from_millis(30)).await;
        }
        if removed {
            log_event("INFO", "settings: caption icon removed");
        } else {
            log_event("WARN", "settings: caption icon not removed");
        }
    });
}
