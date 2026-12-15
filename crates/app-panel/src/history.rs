//! History popup lifecycle: resident hot host on Windows, one-shot popup on macOS, request loop, placement and the Windows foreground watchdog.

#[cfg(windows)]
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nsh_core::desktop::{
    Backdrop, DisplayId, QuitMode, WindowAttributes, WindowCloseCause, WindowKind, WindowPosition,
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
    acquire_instance_lock, anchor_arg, install_panic_hook, log_event, log_sanitize_issues,
    prewarm_arg, ready_file_arg, resolve_panel_target, take_panel_request, unix_ms, InstanceLock,
    PanelTarget, PANEL_HISTORY, PANEL_REQUEST_MAX_AGE_MS, PANEL_REQUEST_POLL_MS,
};

use crate::history_view::history_view;
use crate::placement::{self, Placement};
use crate::platform;
use crate::theme;

#[cfg(windows)]
const INSTANCE_LOCK_NAME: &str = "Local\\SysVitalsHistory_SingleInstance";
#[cfg(not(windows))]
const INSTANCE_LOCK_NAME: &str = "history.lock";

static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

fn next_gen() -> u64 {
    NEXT_GEN.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
struct HistorySlot {
    r: WindowRef,
    display: Option<DisplayId>,
    gen: u64,
}

// Root-owned state shared by every window the host opens.
struct Host {
    lang: Signal<Language>,
    slot: Rc<RefCell<Option<HistorySlot>>>,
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

// Starts the history mode: request loop plus the initial window (unless
// prewarmed on Windows).
pub(crate) fn start() {
    install_panic_hook();
    crate::mark_started();
    let _instance = match acquire_instance_lock(INSTANCE_LOCK_NAME) {
        InstanceLock::Acquired(guard) => Some(Box::leak(Box::new(guard))),
        InstanceLock::Busy => {
            log_event(
                "WARN",
                "history: another history host is already running; exiting",
            );
            quit();
            return;
        }
        InstanceLock::Unavailable(error) => {
            log_event(
                "WARN",
                &format!("history: instance guard unavailable: {error}; continuing"),
            );
            None
        }
    };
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

    // The first window opens after the root has rendered. A prewarmed
    // resident host stays windowless until a panel request arrives.
    let host_open = Rc::clone(&host);
    spawn(async move {
        log_event(
            "INFO",
            &format!("history: app run entered at {}ms", crate::elapsed_ms()),
        );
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

    // Resident host: trim the working set after 2 s without a window. NSH
    // renders on demand (no persistent GPU/VSync device to release).
    #[cfg(windows)]
    if resident {
        let host_idle = Rc::clone(&host);
        let idle_since: Cell<Option<Instant>> = Cell::new(None);
        let idle_handled = Cell::new(false);
        set_interval(Duration::from_millis(PANEL_REQUEST_POLL_MS), move || {
            let empty = !host_idle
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
        });
    }

    // Clear the ready marker when a one-shot host exits.
    let ready_quit = if resident { None } else { ready_file };
    on_app_quit(move || {
        if let Some(path) = &ready_quit {
            let _ = std::fs::remove_file(path);
        }
        async {}
    });
}

fn write_ready_marker(path: Option<&std::path::Path>) {
    let Some(path) = path else {
        return;
    };
    if let Err(e) = std::fs::write(path, std::process::id().to_string()) {
        log_event("WARN", &format!("history: ready marker write failed: {e}"));
    }
}

fn start_request_loop(host: Rc<Host>) {
    set_interval(Duration::from_millis(PANEL_REQUEST_POLL_MS), move || {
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
        let current = {
            let mut guard = host.slot.borrow_mut();
            if guard.as_ref().is_some_and(|w| w.r.state().is_none()) {
                *guard = None;
            }
            guard.clone()
        };
        match current {
            Some(existing) => {
                let same_monitor =
                    placement.display.is_none() || existing.display == placement.display;
                match resolve_panel_target(request.action, same_monitor, true) {
                    PanelTarget::Close => {
                        existing.r.close();
                        log_event("INFO", "history: window closed by indicator");
                    }
                    PanelTarget::Focus => {
                        existing.r.focus();
                    }
                    target => {
                        // Open on another display: open the replacement first so
                        // a one-shot host never runs out of windows, then close
                        // the old popup.
                        log_event(
                            "INFO",
                            &format!(
                                "history: moving the popup to the requested display ({target:?})"
                            ),
                        );
                        if open_history_window(&host, placement, request_started).is_some() {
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
                let ok = open_history_window(&host, placement, request_started).is_some();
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
    });
}

fn open_history_window(
    host: &Rc<Host>,
    placement: Placement,
    request_started: Instant,
) -> Option<WindowRef> {
    // Reload the language before painting the title (config is the source).
    let lang_now = load_lang_for_open();
    if host.lang.get_untracked() != lang_now {
        host.lang.set(lang_now);
    }
    let anchored = placement.anchored;
    let mut attrs = WindowAttributes::default();
    attrs.close_on_escape = Some(true);
    attrs.close_on_blur = Some(true);
    attrs.backdrop = if theme::material_available() {
        // Windows draws Popover as Acrylic, which reads gray next to Mica; use Mica for the popup there too.
        #[cfg(windows)]
        {
            Some(Backdrop::Window)
        }
        #[cfg(not(windows))]
        {
            Some(if anchored {
                Backdrop::Popover
            } else {
                Backdrop::Window
            })
        }
    } else {
        None
    };

    let gen = next_gen();
    let title_lang = host.lang;
    let slot_open = Rc::clone(&host.slot);
    let lang_for_content = host.lang;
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
        .content(move || history_view(lang_for_content));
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
    *host.slot.borrow_mut() = Some(HistorySlot {
        r: opened.clone(),
        display: placement.display,
        gen,
    });
    write_ready_marker(host.ready_file.as_deref());
    #[cfg(windows)]
    spawn_history_activation(opened.clone());
    #[cfg(not(windows))]
    let _ = &opened;
    Some(opened)
}

// A resident Windows host does not get the system foreground from
// `SetForegroundWindow` alone: borrow the foreground thread's input state
// from the window's own UI thread, poll until the popup really is the
// foreground window, then close it when the system foreground leaves for
// more than 100 ms (Windows may not deliver the deactivation edge).
#[cfg(windows)]
fn spawn_history_activation(win: WindowRef) {
    use crate::platform;

    spawn(async move {
        const BLUR_CLOSE_DELAY: Duration = Duration::from_millis(100);
        let mut hwnd: Option<isize> = None;
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut polls = 0u32;
        let mut took_foreground = false;
        // NSH creates the window element on a later frame: `win.state()` is
        // still None right after `open_window` returns, so wait for the window
        // to appear instead of leaving as if it had closed.
        let mut seen_open = false;
        while Instant::now() < deadline {
            polls += 1;
            if win.state().is_some() {
                seen_open = true;
            } else if seen_open {
                return;
            }
            if hwnd.is_none() {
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
