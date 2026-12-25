//! History popup lifecycle: resident hot host on Windows, one-shot popup on macOS, request loop, placement and the Windows foreground watchdog.

#[cfg(windows)]
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_core::desktop::{
    Backdrop, QuitMode, WindowAttributes, WindowCloseCause, WindowKind, WindowPosition,
};
use nsh_core::element::desktop::{
    displays, on_app_quit, open_window, quit, set_quit_mode, window, OpenChange, WindowRef,
};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use sysvitals_core::config::config_path;
use sysvitals_core::i18n::{t, Language};
use sysvitals_core::Config;
#[cfg(windows)]
use sysvitals_support::parent_pid_arg;
use sysvitals_support::{
    anchor_arg, install_panic_hook, log_event, log_sanitize_issues, prewarm_arg, ready_file_arg,
    resolve_panel_target, take_panel_request, unix_ms, PanelTarget, PANEL_HISTORY,
    PANEL_REQUEST_MAX_AGE_MS, PANEL_REQUEST_POLL_MS,
};

use crate::history_view::history_view;
use crate::host::{self, next_gen, PanelSlot};
use crate::placement::{self, Placement};
use crate::platform;
use crate::theme;

#[cfg(windows)]
const INSTANCE_LOCK_NAME: &str = "Local\\SysVitalsHistory_SingleInstance";
#[cfg(not(windows))]
const INSTANCE_LOCK_NAME: &str = "history.lock";

struct Host {
    lang: Signal<Language>,
    slot: Rc<RefCell<Option<PanelSlot>>>,
    ready_file: Option<std::path::PathBuf>,
    resident: bool,
}

fn load_lang_for_open() -> Language {
    let Ok(path) = config_path() else {
        log_event("WARN", "history: config path unavailable; using defaults");
        return Language::default();
    };
    match Config::load(&path) {
        Ok((cfg, issues)) => {
            log_sanitize_issues("history: config repair", &issues);
            cfg.display.language
        }
        Err(e) => {
            log_event(
                "WARN",
                &format!("history: config load failed: {e}; using defaults"),
            );
            Language::default()
        }
    }
}

pub(crate) fn start() {
    install_panic_hook();
    crate::mark_started();
    if !host::hold_instance(INSTANCE_LOCK_NAME, "history") {
        return;
    }
    platform::set_per_monitor_dpi_aware();
    platform::watch_parent("history");

    #[cfg(windows)]
    let resident = parent_pid_arg().is_some();
    #[cfg(not(windows))]
    let resident = false;
    let prewarm = prewarm_arg();
    let ready_file = ready_file_arg();
    let anchor = anchor_arg();
    let lang = signal(load_lang_for_open());
    let host = Rc::new(Host {
        lang,
        slot: Rc::new(RefCell::new(None)),
        ready_file: ready_file.clone(),
        resident,
    });

    log_event(
        "INFO",
        &format!(
            "history: application built at {}ms (resident={resident}, prewarm={prewarm})",
            crate::elapsed_ms()
        ),
    );
    set_quit_mode(if resident {
        QuitMode::Explicit
    } else {
        QuitMode::LastWindowClosed
    });

    let host_open = Rc::clone(&host);
    spawn(async move {
        log_event(
            "INFO",
            &format!("history: app run entered at {}ms", crate::elapsed_ms()),
        );
        #[cfg(windows)]
        {
            let installed = run_on_main_thread(platform::install_close_shortcut_hook)
                .await
                .unwrap_or(false);
            if installed {
                log_event("INFO", "history: Ctrl+Q close hook armed");
            } else {
                log_event("WARN", "history: Ctrl+Q close hook unavailable");
            }
        }
        if prewarm {
            log_event("INFO", "history: prewarmed without a window");
            return;
        }
        let displays_now = displays();
        let placement = placement::history_placement(anchor.as_ref(), &displays_now);
        log_event(
            "INFO",
            &format!(
                "history: popup starting (version={}, anchor={:?}, displays={})",
                env!("CARGO_PKG_VERSION"),
                anchor.as_ref().map(|a| (a.left, a.top, a.right, a.bottom)),
                displays_now.len()
            ),
        );
        let request_started = Instant::now();
        if open_history_window(&host_open, placement, request_started).is_none() {
            log_event(
                "WARN",
                "history: initial window failed to open; exiting so the next click can retry",
            );
            quit();
        }
    });

    start_request_loop(Rc::clone(&host));

    let ready_quit = if resident { None } else { ready_file };
    on_app_quit(move || {
        if let Some(path) = &ready_quit {
            let _ = std::fs::remove_file(path);
        }
        async {}
    });
}

fn start_request_loop(host: Rc<Host>) {
    #[cfg(windows)]
    let idle = host
        .resident
        .then(|| (Cell::new(None::<Instant>), Cell::new(false)));
    set_interval(Duration::from_millis(PANEL_REQUEST_POLL_MS), move || {
        #[cfg(windows)]
        if let Some((idle_since, idle_handled)) = &idle {
            trim_idle_working_set(&host, idle_since, idle_handled);
        }
        handle_panel_request(&host);
    });
}

// A resident host with no visible window trims its working set once per idle stretch.
#[cfg(windows)]
fn trim_idle_working_set(
    host: &Host,
    idle_since: &Cell<Option<Instant>>,
    idle_handled: &Cell<bool>,
) {
    let empty = !host
        .slot
        .borrow()
        .as_ref()
        .is_some_and(|w| w.r.state().is_some());
    if !empty {
        idle_since.set(None);
        idle_handled.set(false);
        return;
    }
    let since = idle_since.get().unwrap_or_else(|| {
        let now = Instant::now();
        idle_since.set(Some(now));
        now
    });
    if !idle_handled.get() && since.elapsed() >= Duration::from_secs(2) {
        platform::trim_working_set();
        idle_handled.set(true);
        log_event("INFO", "history: resident host trimmed its working set");
    }
}

fn handle_panel_request(host: &Rc<Host>) {
    let request = match take_panel_request(PANEL_HISTORY) {
        Ok(Some(request)) => request,
        Ok(None) => return,
        Err(error) => {
            log_event("WARN", &format!("history: {error}"));
            return;
        }
    };
    let age_ms = unix_ms().saturating_sub(request.requested_at_ms);
    log_event(
        "INFO",
        &format!("history: panel request reached the host {age_ms}ms after the click"),
    );
    if request.is_stale(PANEL_REQUEST_MAX_AGE_MS) {
        log_event("INFO", "history: stale panel request ignored");
        return;
    }
    let request_started = Instant::now();
    let displays_now = displays();
    let placement = placement::history_placement(request.anchor.as_ref(), &displays_now);
    let current = host.slot.borrow().clone();
    match current {
        Some(existing) => {
            let same_monitor = placement.display.is_none() || existing.display == placement.display;
            match resolve_panel_target(request.action, same_monitor, true) {
                PanelTarget::Close => {
                    existing.r.close();
                    log_event("INFO", "history: window closed by indicator");
                }
                PanelTarget::Focus => {
                    existing.r.focus();
                }
                target => {
                    log_event(
                        "INFO",
                        &format!("history: moving the popup to the requested display ({target:?})"),
                    );
                    if open_history_window(host, placement, request_started).is_some() {
                        existing.r.close();
                    } else {
                        log_event(
                            "WARN",
                            "history: keeping the existing popup; open on the requested display failed",
                        );
                    }
                }
            }
        }
        None => {
            let ok = open_history_window(host, placement, request_started).is_some();
            if !ok {
                log_event(
                    "WARN",
                    "history: panel request failed: open_history_window returned no window",
                );
                if !host.resident {
                    quit();
                }
            }
        }
    }
}

fn open_history_window(
    host: &Rc<Host>,
    placement: Placement,
    request_started: Instant,
) -> Option<WindowRef> {
    let lang_now = load_lang_for_open();
    if host.lang.get_untracked() != lang_now {
        host.lang.set(lang_now);
    }
    let anchored = placement.anchored;
    let mut attrs = WindowAttributes::default();
    attrs.close_on_escape = Some(true);
    attrs.close_on_blur = Some(true);
    if theme::IS_MACOS {
        // The popup draws its own rounded backdrop on the root view; the window
        // stays clear so the corners outside it are transparent.
        attrs.backdrop = Some(Backdrop::None);
        attrs.transparent = Some(true);
    } else if theme::material_available() {
        // Windows draws Popover as Acrylic, which reads gray next to Mica; use Mica for the popup there too.
        #[cfg(windows)]
        {
            attrs.backdrop = Some(Backdrop::Window);
        }
        #[cfg(not(windows))]
        {
            attrs.backdrop = Some(if anchored {
                Backdrop::Popover
            } else {
                Backdrop::Window
            });
        }
    } else {
        attrs.backdrop = Some(Backdrop::None);
    }

    let gen = next_gen();
    let title_lang = host.lang;
    let slot_open = Rc::clone(&host.slot);
    let lang_for_content = host.lang;
    // The chart's axis labels are fitted against the plot width, derived from the popup width.
    let width_for_content = placement.width;
    let mut builder = window()
        .id(format!("history-{gen}"))
        .kind(if anchored {
            WindowKind::Popup
        } else {
            WindowKind::Normal
        })
        .title(move || format!("SysVitals {}", t(title_lang.get(), "chart.title")))
        .default_size(size(px(placement.width), px(placement.height)))
        .default_position(if anchored {
            WindowPosition::At(placement.origin)
        } else {
            WindowPosition::Center
        })
        .attributes(attrs)
        .on_open_change(move |change: &OpenChange| {
            if !change.open {
                if change.reason != WindowCloseCause::Close {
                    log_event(
                        "INFO",
                        &format!("history: popup closed ({:?})", change.reason),
                    );
                }
                let mut guard = slot_open.borrow_mut();
                if guard.as_ref().is_some_and(|w| w.gen == gen) {
                    *guard = None;
                }
            }
        })
        .content(move || history_view(lang_for_content, width_for_content));
    if let Some(display) = placement.display {
        builder = builder.display(display);
    }
    let opened = open_window(builder)?;
    log_event(
        "INFO",
        &format!(
            "history: open_window returned at {}ms",
            request_started.elapsed().as_millis()
        ),
    );
    *host.slot.borrow_mut() = Some(PanelSlot {
        r: opened.clone(),
        display: placement.display,
        gen,
    });
    host::write_ready_marker(host.ready_file.as_deref(), "history");
    #[cfg(windows)]
    spawn_history_activation(opened.clone());
    #[cfg(not(windows))]
    {
        // closeOnBlur only fires after a key window resigns, and an accessory app's
        // freshly shown popup is not made key reliably without an explicit focus.
        opened.focus();
    }
    Some(opened)
}

// A resident host must borrow foreground input state and watch the real system foreground.
#[cfg(windows)]
fn spawn_history_activation(win: WindowRef) {
    use crate::platform;

    spawn(async move {
        const BLUR_CLOSE_DELAY: Duration = Duration::from_millis(100);
        let mut hwnd: Option<isize> = None;
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut polls = 0u32;
        let mut took_foreground = false;
        // NSH creates the window on a later frame: win.state() is None right after open_window returns.
        let mut seen_open = false;
        while Instant::now() < deadline {
            polls += 1;
            if win.state().is_some() {
                seen_open = true;
            } else if seen_open {
                return;
            }
            // Resolve the handle only once this window exists, so a popup being replaced is never
            // mistaken for its predecessor.
            if seen_open && hwnd.is_none() {
                hwnd = run_on_main_thread(platform::history_hwnd)
                    .await
                    .ok()
                    .flatten()
                    .filter(|h| *h != 0);
            }
            if let Some(h) = hwnd {
                platform::round_window(h);
                let took = run_on_main_thread(move || platform::take_window_foreground(h))
                    .await
                    .unwrap_or(false);
                if took && !took_foreground {
                    took_foreground = true;
                    log_event("INFO", "history: popup took the system foreground");
                }
                if platform::window_has_foreground(h) {
                    platform::round_window(h);
                    log_event("INFO", &format!("history: window shown (polls {polls})"));
                    break;
                }
            }
            timer(Duration::from_millis(30)).await;
        }
        let Some(hwnd) = hwnd else {
            log_event("WARN", "history: popup has no native window handle");
            return;
        };
        if !platform::window_has_foreground(hwnd) {
            log_event(
                "WARN",
                if took_foreground {
                    "history: popup never reported activation; Esc and click-away may not be armed"
                } else {
                    "history: the system denied the popup the foreground; Esc and click-away may not be armed"
                },
            );
        }
        let mut ever_active = platform::window_has_foreground(hwnd);
        let mut away_since: Option<Instant> = None;
        while win.state().is_some() {
            timer(Duration::from_millis(50)).await;
            if win.state().is_none() {
                return;
            }
            let foreground = platform::window_has_foreground(hwnd);
            if foreground {
                ever_active = true;
                if away_since.take().is_some() {
                    log_event(
                        "INFO",
                        "history: popup kept open; the foreground returned during the close grace",
                    );
                }
                continue;
            }
            if !ever_active {
                continue;
            }
            let away = away_since.get_or_insert_with(Instant::now).elapsed();
            if away < BLUR_CLOSE_DELAY {
                continue;
            }
            log_event(
                "INFO",
                &format!(
                    "history: popup closed after {}ms without the foreground (foreground: {})",
                    away.as_millis(),
                    platform::foreground_window_description()
                ),
            );
            win.close();
            return;
        }
    });
}
