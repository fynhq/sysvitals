//! History popup: warm GPUI host on Windows, one-shot popup on macOS, entered from SysVitalsPanel.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui_kit::component::button::*;
use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::theme::Theme as UiTheme;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use sysvitals_core::cli::AnchorRect;
use sysvitals_core::config::{config_path, history_path, Config};
use sysvitals_core::i18n::{t, Language};
use sysvitals_core::store::{floor_to_grid, Bucket};
#[cfg(windows)]
use sysvitals_panel::parent_pid_arg;
#[cfg(windows)]
use sysvitals_panel::set_per_monitor_dpi_aware;
use sysvitals_panel::{
    acquire_instance_lock, anchor_arg, anchor_monitor_arg, anchor_visible_bounds, backdrop_for,
    detect_material, layout_rect, log_event, log_sanitize_issues, observe_system_appearance,
    prewarm_arg, resolve_panel_target, set_gpu_windowed, spawn_accent_watch, take_panel_request,
    trim_working_set, unix_ms, window_display_id, ConfigEvent, InstanceLock, PanelAction,
    PanelSurface, PanelTarget, CONTROL_RADIUS, PANEL_HISTORY, PANEL_REQUEST_MAX_AGE_MS,
    PANEL_REQUEST_POLL_MS,
};
#[cfg(windows)]
use sysvitals_panel::{
    foreground_window_description, preplace_hidden_window, take_window_foreground,
    window_has_foreground, window_hwnd,
};

static START: OnceLock<Instant> = OnceLock::new();
static OPEN_STARTED: Mutex<Option<Instant>> = Mutex::new(None);

static WINDOW_CREATED_MS: AtomicU64 = AtomicU64::new(0);

#[cfg(not(target_os = "macos"))]
static REOPEN_GEN: AtomicU64 = AtomicU64::new(0);

#[cfg(not(target_os = "macos"))]
fn reopen_is_current(generation: u64, current: u64, has_window: bool) -> bool {
    generation == current && !has_window
}

// A resident host keeps the DirectX device and VSync thread warm; release them only after a long
// windowless spell so ordinary reopen stays fast while idle memory drops.
const GPU_IDLE_RELEASE: Duration = Duration::from_secs(10 * 60);

fn gpu_release_due(idle_for: Duration, release_handled: bool, retry_due: bool) -> bool {
    !release_handled && idle_for >= GPU_IDLE_RELEASE && retry_due
}

fn begin_open() -> Instant {
    let now = Instant::now();
    *OPEN_STARTED
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(now);
    now
}

fn elapsed_ms() -> u128 {
    let open = *OPEN_STARTED
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    open.unwrap_or_else(|| START.get().copied().unwrap_or_else(Instant::now))
        .elapsed()
        .as_millis()
}

fn write_ready_marker(path: Option<&std::path::Path>) {
    let Some(path) = path else {
        return;
    };
    if let Err(e) = std::fs::write(path, std::process::id().to_string()) {
        log_event("WARN", &format!("history: ready marker write failed: {e}"));
    }
}

mod chart;
mod placement;
mod theme;
mod view;
mod window;

pub(crate) use chart::*;
pub(crate) use placement::*;
pub(crate) use theme::*;
pub(crate) use view::*;
pub(crate) use window::*;

#[cfg(windows)]
const INSTANCE_LOCK_NAME: &str = "Local\\SysVitalsHistory_SingleInstance";
#[cfg(not(windows))]
const INSTANCE_LOCK_NAME: &str = "history.lock";

pub fn run() {
    sysvitals_panel::install_panic_hook();
    let _ = START.set(Instant::now());
    let started = START.get().copied().unwrap_or_else(Instant::now);

    let _instance = match acquire_instance_lock(INSTANCE_LOCK_NAME) {
        InstanceLock::Acquired(guard) => Some(guard),
        InstanceLock::Busy => {
            log_event(
                "WARN",
                "history: another history host is already running; exiting",
            );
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

    #[cfg(windows)]
    set_per_monitor_dpi_aware();

    #[cfg(windows)]
    let resident = parent_pid_arg().is_some();
    #[cfg(not(windows))]
    let resident = false;
    let prewarm = prewarm_arg();
    let ready_file = sysvitals_panel::ready_file_arg();
    let ready_file_for_exit = ready_file.clone();
    let app = sysvitals_panel::build_panel_app(
        cfg!(target_os = "macos"),
        if resident {
            QuitMode::Explicit
        } else {
            QuitMode::LastWindowClosed
        },
    );

    log_event(
        "INFO",
        &format!("history: application built at {}ms", elapsed_ms()),
    );

    app.run(move |cx| {
        log_event(
            "INFO",
            &format!("history: app run entered at {}ms", elapsed_ms()),
        );
        sysvitals_panel::init_panel(cx, "history", started, apply_theme_and_accent);

        let anchor = anchor_arg();
        let monitor = anchor_monitor_arg().map(DisplayId::new);
        log_event(
            "INFO",
            &format!(
                "history: popup starting (version={}, anchor={:?}, monitor={:?})",
                env!("CARGO_PKG_VERSION"),
                anchor.as_ref().map(|a| (a.left, a.top, a.right, a.bottom)),
                monitor
            ),
        );
        #[cfg(windows)]
        let hosted = resident;
        #[cfg(not(windows))]
        let hosted = true;
        if hosted {
            start_history_host(cx, resident, prewarm, anchor, monitor, ready_file);
            return;
        }
        cx.spawn(async move |cx| {
            if open_history(cx, anchor, monitor, ready_file.as_deref())
                .await
                .is_none()
            {
                cx.update(|app| app.quit());
            }
        })
        .detach();
    });
    if !resident {
        if let Some(path) = ready_file_for_exit {
            let _ = std::fs::remove_file(path);
        }
    }
    log_event("INFO", "history: exited");
}

async fn open_history(
    cx: &mut AsyncApp,
    anchor: Option<AnchorRect>,
    monitor: Option<DisplayId>,
    ready_file: Option<&std::path::Path>,
) -> Option<AnyWindowHandle> {
    let request_started = begin_open();
    let (window_handle, fixed_size) = open_history_window(cx, anchor, monitor).await?;
    write_ready_marker(ready_file);
    #[cfg(not(windows))]
    let _ = fixed_size;
    cx.update(|app| {
        sysvitals_panel::log_first_frames(window_handle, app, "history", request_started);
        #[cfg(windows)]
        spawn_history_activation(app, window_handle, monitor, fixed_size);
    });
    Some(window_handle)
}

#[cfg(windows)]
fn spawn_history_activation(
    cx: &mut App,
    window_handle: AnyWindowHandle,
    monitor: Option<DisplayId>,
    fixed_size: Option<gpui_kit::Size<Pixels>>,
) {
    let hwnd = window_handle
        .update(cx, |_, window, _| window_hwnd(&*window))
        .ok()
        .flatten();
    if hwnd.is_none() {
        log_event("WARN", "history: popup has no native window handle");
    }
    cx.spawn(async move |cx| {
        // Place the hidden window on its target display first, so the cross-DPI rescale
        // and the size correction both happen before the first visible frame.
        if let (Some(hwnd), Some(monitor)) = (hwnd, monitor) {
            if !preplace_hidden_window(hwnd, monitor) {
                log_event(
                    "WARN",
                    &format!(
                        "history: could not pre-place the window on display 0x{:x}",
                        u64::from(monitor)
                    ),
                );
            }
        }
        // GPUI shows the window on activation, so poll instead of sleeping a fixed delay.
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut polls = 0u32;
        let mut took_foreground = false;
        loop {
            polls += 1;
            if polls == 1 || polls.is_multiple_of(4) {
                let state = cx.update(|app| {
                    window_handle
                        .update(app, |_view, window, _cx| {
                            let mut took = false;
                            if let Some(hwnd) = window_hwnd(&*window) {
                                took = take_window_foreground(hwnd);
                            }
                            if let Some(size) = fixed_size {
                                window.resize(size);
                            }
                            window.activate_window();
                            (took, window.is_window_active())
                        })
                        .ok()
                });
                match state {
                    // None: the window closed before activation settled.
                    None => return,
                    Some((took, active)) => {
                        if took && !took_foreground {
                            took_foreground = true;
                            log_event("INFO", "history: popup took the system foreground");
                        }
                        if active {
                            log_event(
                                "INFO",
                                &format!(
                                    "history: window shown after hidden placement (polls {polls})"
                                ),
                            );
                            return;
                        }
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
        }
        log_event(
            "WARN",
            if took_foreground {
                "history: popup never reported activation; Esc and click-away may not be armed"
            } else {
                "history: the system denied the popup the foreground; Esc and click-away may not be armed"
            },
        );
    })
    .detach();
}

fn start_history_host(
    cx: &mut App,
    resident: bool,
    prewarm: bool,
    anchor: Option<AnchorRect>,
    monitor: Option<DisplayId>,
    ready_file: Option<std::path::PathBuf>,
) {
    cx.spawn(async move |cx| {
        if prewarm {
            log_event("INFO", "history: prewarmed without a window");
        } else if open_history(cx, anchor, monitor, ready_file.as_deref())
            .await
            .is_none()
        {
            log_event(
                "WARN",
                "history: initial window failed to open; exiting so the next click can retry",
            );
            cx.update(|app| app.quit());
            return;
        }
        let mut idle_since: Option<Instant> = None;
        let mut idle_handled = false;
        let mut gpu_release_handled = false;
        let mut gpu_retry_at: Option<Instant> = None;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(PANEL_REQUEST_POLL_MS))
                .await;
            if resident {
                let empty = cx.update(|app| app.windows().is_empty());
                if empty {
                    if idle_since.is_none() {
                        idle_since = Some(Instant::now());
                        idle_handled = false;
                        gpu_release_handled = false;
                        gpu_retry_at = None;
                    }
                    let idle_for = idle_since.map_or(Duration::ZERO, |at| at.elapsed());
                    if !idle_handled && idle_for >= Duration::from_secs(2) {
                        trim_working_set();
                        idle_handled = true;
                        log_event("INFO", "history: resident host trimmed its working set");
                    }
                    if gpu_release_due(
                        idle_for,
                        gpu_release_handled,
                        gpu_retry_at.is_none_or(|at| Instant::now() >= at),
                    ) {
                        gpu_release_handled = true;
                        if cx.update(|app| app.graphical_environment().is_some()) {
                            if set_gpu_windowed(cx, false).await {
                                trim_working_set();
                                log_event(
                                    "INFO",
                                    "history: resident host released the DirectX device after 10m without a window",
                                );
                            } else {
                                gpu_release_handled = false;
                                gpu_retry_at = Some(Instant::now() + Duration::from_secs(60));
                            }
                        }
                    }
                } else {
                    idle_since = None;
                    idle_handled = false;
                    gpu_release_handled = false;
                    gpu_retry_at = None;
                }
            }

            let request = match take_panel_request(PANEL_HISTORY) {
                Ok(Some(request)) => request,
                Ok(None) => continue,
                Err(error) => {
                    log_event("WARN", &format!("history: {error}"));
                    continue;
                }
            };
            let age_ms = unix_ms().saturating_sub(request.requested_at_ms);
            log_event(
                "INFO",
                &format!("history: panel request reached the host {age_ms}ms after the click"),
            );
            if request.is_stale(PANEL_REQUEST_MAX_AGE_MS) {
                log_event("INFO", "history: stale panel request ignored");
                continue;
            }
            if resident && cx.update(|app| app.graphical_environment().is_none()) {
                if set_gpu_windowed(cx, true).await {
                    log_event(
                        "INFO",
                        "history: resident host reattached the DirectX device for a panel request",
                    );
                } else {
                    log_event(
                        "WARN",
                        "history: DirectX device unavailable; exiting so the next click can retry",
                    );
                    cx.update(|app| app.quit());
                    return;
                }
            }
            let result = apply_history_request(
                cx,
                request.action,
                request.anchor,
                request.monitor.map(DisplayId::new),
                ready_file.as_deref(),
            )
            .await;
            if let Err(error) = result {
                log_event("WARN", &format!("history: panel request failed: {error}"));
                cx.update(|app| app.quit());
                return;
            }
            idle_since = None;
            idle_handled = false;
            gpu_release_handled = false;
            gpu_retry_at = None;
        }
    })
    .detach();
}

async fn apply_history_request(
    cx: &mut AsyncApp,
    action: PanelAction,
    anchor: Option<AnchorRect>,
    monitor: Option<DisplayId>,
    ready_file: Option<&std::path::Path>,
) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    let generation = REOPEN_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let existing = cx.update(|app| app.windows().first().copied());
    if let Some(handle) = existing {
        let existing_display = cx.update(|app| {
            handle
                .update(app, |_, window, cx| window_display_id(window, cx))
                .ok()
                .flatten()
        });
        let same_monitor = monitor.is_none() || existing_display == monitor;
        if resolve_panel_target(action, same_monitor, true) == PanelTarget::Close {
            let removed = cx.update(|app| {
                handle
                    .update(app, |_, window, _| window.remove_window())
                    .is_ok()
            });
            if removed {
                log_event("INFO", "history: window closed by indicator");
                return Ok(());
            }
            log_event("WARN", "history: remove_window failed");
            return Ok(());
        }
        if resolve_panel_target(action, same_monitor, true) == PanelTarget::Focus {
            cx.update(|app| {
                let _ = handle.update(app, |_, window, _| window.activate_window());
            });
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        {
            // The one-shot macOS host quits with its last window: open the
            // replacement first so a display move never empties the app. The
            // old popup also closes itself when the new window takes focus.
            log_event("INFO", "history: moving the popup to the requested display");
            if open_history(cx, anchor, monitor, None).await.is_some() {
                cx.update(|app| {
                    if app.windows().contains(&handle)
                        && handle
                            .update(app, |_, window, _| window.remove_window())
                            .is_err()
                    {
                        log_event("WARN", "history: old popup did not close after the move");
                    }
                });
            } else {
                log_event(
                    "WARN",
                    "history: keeping the existing popup; open on the requested display failed",
                );
            }
            return Ok(());
        }
        #[cfg(not(target_os = "macos"))]
        {
            let removed = cx.update(|app| {
                handle
                    .update(app, |_, window, _| window.remove_window())
                    .is_ok()
            });
            if !removed {
                log_event("WARN", "history: remove_window failed before the move");
            }
            log_event("INFO", "history: moving the popup to the requested display");
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let proceed = cx.update(|app| {
                    let current = REOPEN_GEN.load(Ordering::SeqCst);
                    reopen_is_current(generation, current, !app.windows().is_empty())
                });
                if proceed && open_history(cx, anchor, monitor, None).await.is_none() {
                    log_event("WARN", "history: reopen on the requested display failed");
                }
            })
            .detach();
            return Ok(());
        }
    }

    open_history(cx, anchor, monitor, ready_file)
        .await
        .map(|_| ())
        .ok_or_else(|| "open_history_window returned no window".to_string())
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_os = "macos"))]
    use super::reopen_is_current;
    use super::{gpu_release_due, GPU_IDLE_RELEASE};
    use std::time::Duration;

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_reopen_is_cancelled_by_a_newer_request_or_an_existing_window() {
        assert!(reopen_is_current(7, 7, false));
        assert!(!reopen_is_current(6, 7, false));
        assert!(!reopen_is_current(7, 7, true));
    }

    #[test]
    fn gpu_release_waits_for_the_full_idle_spell() {
        assert!(!gpu_release_due(
            GPU_IDLE_RELEASE - Duration::from_secs(1),
            false,
            true
        ));
        assert!(gpu_release_due(GPU_IDLE_RELEASE, false, true));
        assert!(!gpu_release_due(GPU_IDLE_RELEASE, true, true));
        assert!(!gpu_release_due(GPU_IDLE_RELEASE, false, false));
    }
}
