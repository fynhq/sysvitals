//! History child launch, readiness markers, and teardown.

use super::*;
use std::time::{Duration, Instant};

use sysvitals_core::cli::AnchorRect;
use sysvitals_support::{
    clear_panel_request, write_panel_request, PanelAction, PANEL_HISTORY, PANEL_SETTINGS,
};

// The history child writes a PID ready marker when its window exists; an unreported child gets a 3 s grace.
const HISTORY_LAUNCH_GRACE: Duration = Duration::from_secs(3);

// A child that stays alive without reporting readiness must be reclaimed so the next click can retry.
const PANEL_LAUNCH_TIMEOUT: Duration = Duration::from_secs(10);

const HISTORY_READY_FILE: &str = "history-window.ready";
const SETTINGS_READY_FILE: &str = "settings-window.ready";

const SETTINGS_LABEL: &str = "settings window";
const HISTORY_LABEL: &str = "history popup";

thread_local! {
    static HISTORY_LAUNCHED_AT: std::cell::Cell<Option<Instant>> =
        const { std::cell::Cell::new(None) };
    static SETTINGS_LAUNCHED_AT: std::cell::Cell<Option<Instant>> =
        const { std::cell::Cell::new(None) };
}

fn launch_timed_out(elapsed: Option<Duration>, ready: bool) -> bool {
    !ready && elapsed.is_some_and(|elapsed| elapsed >= PANEL_LAUNCH_TIMEOUT)
}

fn history_starting(elapsed: Option<Duration>) -> bool {
    elapsed.is_some_and(|elapsed| elapsed < HISTORY_LAUNCH_GRACE)
}

fn history_ready_path() -> Option<std::path::PathBuf> {
    ready_path(HISTORY_READY_FILE)
}

fn settings_ready_path() -> Option<std::path::PathBuf> {
    ready_path(SETTINGS_READY_FILE)
}

fn ready_path(name: &str) -> Option<std::path::PathBuf> {
    sysvitals_core::config::data_dir()
        .ok()
        .map(|dir| dir.join(name))
}

fn clear_ready(path: Option<std::path::PathBuf>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}

fn clear_history_ready() {
    clear_ready(history_ready_path());
}

fn clear_settings_ready() {
    clear_ready(settings_ready_path());
}

fn parse_ready_pid(text: &str) -> Option<u32> {
    text.trim().parse().ok()
}

fn ready_pid(path: Option<std::path::PathBuf>) -> Option<u32> {
    let path = path?;
    let text = std::fs::read_to_string(path).ok()?;
    parse_ready_pid(&text)
}

fn history_ready_pid() -> Option<u32> {
    ready_pid(history_ready_path())
}

fn settings_ready_pid() -> Option<u32> {
    ready_pid(settings_ready_path())
}

pub(crate) fn exe_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|p| p.to_path_buf())
}

pub(crate) fn relaunch_target() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe
        .ancestors()
        .find(|p| p.extension() == Some(std::ffi::OsStr::new("app")))?;
    Some(bundle.to_path_buf())
}

fn log_child_exit(label: &str, status: std::process::ExitStatus) {
    log_event("WARN", &format!("{label} exited: {status}"));
}

fn live_child_pid(slot: &RefCell<Option<Child>>, label: &str) -> Option<u32> {
    let mut borrow = slot.borrow_mut();
    match borrow.as_mut() {
        Some(child) => match child.try_wait() {
            Ok(Some(status)) => {
                *borrow = None;
                log_child_exit(label, status);
                None
            }
            Ok(None) => Some(child.id()),
            Err(e) => {
                log_event("WARN", &format!("child wait failed: {e}"));
                *borrow = None;
                None
            }
        },
        None => None,
    }
}

pub(crate) fn child_alive(slot: &RefCell<Option<Child>>, label: &str) -> bool {
    live_child_pid(slot, label).is_some()
}

pub(crate) fn reap_children() {
    SETTINGS_CHILD.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if let Some(child) = borrow.as_mut() {
            let exited = child.try_wait();
            if let Ok(Some(status)) = exited {
                *borrow = None;
                forget_settings_launch();
                log_child_exit(SETTINGS_LABEL, status);
            }
        }
    });
    HISTORY_CHILD.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if let Some(child) = borrow.as_mut() {
            let exited = child.try_wait();
            if let Ok(Some(status)) = exited {
                *borrow = None;
                forget_history_launch();
                log_child_exit(HISTORY_LABEL, status);
            }
        }
    });
}

fn forget_history_launch() {
    HISTORY_LAUNCHED_AT.with(|launched| launched.set(None));
    clear_history_ready();
}

fn forget_settings_launch() {
    SETTINGS_LAUNCHED_AT.with(|launched| launched.set(None));
    clear_settings_ready();
}

pub(crate) fn terminate_child(slot: &RefCell<Option<Child>>, label: &str) -> bool {
    let mut borrow = slot.borrow_mut();
    let Some(child) = borrow.as_mut() else {
        return false;
    };
    match child.try_wait() {
        Ok(Some(status)) => {
            *borrow = None;
            log_child_exit(label, status);
            false
        }
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            *borrow = None;
            log_event("INFO", &format!("{label} process closed by indicator"));
            true
        }
    }
}

pub(crate) fn close_settings() -> bool {
    let closed = SETTINGS_CHILD.with(|slot| terminate_child(slot, SETTINGS_LABEL));
    forget_settings_launch();
    closed
}

pub(crate) fn close_children() {
    let _ = close_history();
    let _ = close_settings();
}

fn append_anchor_args(cmd: &mut std::process::Command) {
    let Some((l, t, r, b, display)) = anchor_rect() else {
        return;
    };
    let l = l.to_string();
    let t = t.to_string();
    let r = r.to_string();
    let b = b.to_string();
    cmd.args(["--anchor", l.as_str(), t.as_str(), r.as_str(), b.as_str()]);
    if display != 0 {
        let display = display.to_string();
        cmd.args(["--anchor-monitor", display.as_str()]);
    }
}

fn launch_panel(
    exe_name: &str,
    label: &str,
    prepare: impl FnOnce(&mut std::process::Command),
    record: impl FnOnce(Child),
) {
    let Some(dir) = exe_dir() else {
        log_event("WARN", &format!("{label}: cannot determine exe directory"));
        return;
    };
    let path = dir.join(exe_name);
    if !path.exists() {
        log_event("WARN", &format!("{label}: not found: {}", path.display()));
        return;
    }
    let parent_pid = std::process::id().to_string();
    let mut cmd = std::process::Command::new(path);
    cmd.args(["--parent-pid", parent_pid.as_str()]);
    append_anchor_args(&mut cmd);
    prepare(&mut cmd);
    match cmd.spawn() {
        Ok(child) => record(child),
        Err(e) => {
            log_event("WARN", &format!("{label}: spawn failed: {e}"));
        }
    }
}

fn panel_request(panel: &str, action: PanelAction) -> Result<(), String> {
    let rect = anchor_rect();
    let anchor = rect.map(|(left, top, right, bottom, _)| AnchorRect {
        left: left as f32,
        top: top as f32,
        right: right as f32,
        bottom: bottom as f32,
    });
    let monitor = rect.and_then(|(_, _, _, _, display)| (display != 0).then_some(display));
    write_panel_request(panel, action, anchor, monitor)
}

pub(crate) fn launch_settings() {
    if SETTINGS_CHILD.with(|slot| child_alive(slot, SETTINGS_LABEL)) {
        if let Err(error) = panel_request(PANEL_SETTINGS, PanelAction::Open) {
            log_event("WARN", &format!("settings: request failed: {error}"));
        }
        return;
    }
    clear_panel_request(PANEL_SETTINGS);
    clear_settings_ready();
    let ready_path = settings_ready_path();
    let watchdog = ready_path.is_some();
    launch_panel(
        "SysVitalsPanel",
        "launch_settings",
        |cmd| {
            cmd.arg("--settings");
            if let Some(path) = ready_path.as_ref() {
                cmd.arg("--ready-file").arg(path);
            }
        },
        |child| {
            if watchdog {
                SETTINGS_LAUNCHED_AT.with(|launched| launched.set(Some(Instant::now())));
            }
            SETTINGS_CHILD.with(|slot| *slot.borrow_mut() = Some(child));
        },
    );
}

pub(crate) fn launch_history() {
    if HISTORY_CHILD.with(|slot| child_alive(slot, HISTORY_LABEL)) {
        return;
    }
    clear_panel_request(PANEL_HISTORY);
    clear_history_ready();
    let ready_path = history_ready_path();
    let watchdog = ready_path.is_some();
    launch_panel(
        "SysVitalsPanel",
        "launch_history",
        |cmd| {
            cmd.arg("--history");
            if let Some(path) = ready_path.as_ref() {
                cmd.arg("--ready-file").arg(path);
            }
        },
        |child| {
            if watchdog {
                HISTORY_LAUNCHED_AT.with(|launched| launched.set(Some(Instant::now())));
            }
            HISTORY_CHILD.with(|slot| *slot.borrow_mut() = Some(child));
        },
    );
}

pub(crate) fn close_history() -> bool {
    let closed = HISTORY_CHILD.with(|slot| terminate_child(slot, HISTORY_LABEL));
    forget_history_launch();
    closed
}

pub(crate) fn toggle_history() {
    if let Some(pid) = HISTORY_CHILD.with(|slot| live_child_pid(slot, HISTORY_LABEL)) {
        let ready = history_ready_pid() == Some(pid);
        let elapsed = HISTORY_LAUNCHED_AT.with(|launched| launched.get().map(|at| at.elapsed()));
        if !ready && history_starting(elapsed) {
            log_event(
                "INFO",
                "history: popup window not created yet; ignoring toggle until it reports ready",
            );
            return;
        }
        if let Err(error) = panel_request(PANEL_HISTORY, PanelAction::Toggle) {
            log_event("WARN", &format!("history: request failed: {error}"));
        }
        return;
    }
    launch_history();
}

pub(crate) fn watch_children() {
    if settings_ready_path().is_some() {
        let settings_pid = SETTINGS_CHILD.with(|slot| live_child_pid(slot, SETTINGS_LABEL));
        if let Some(pid) = settings_pid {
            let ready = settings_ready_pid() == Some(pid);
            let elapsed =
                SETTINGS_LAUNCHED_AT.with(|launched| launched.get().map(|at| at.elapsed()));
            if launch_timed_out(elapsed, ready) {
                log_event(
                    "WARN",
                    &format!(
                        "settings: child {pid} did not report a window within {}s; terminating it so the next click retries",
                        PANEL_LAUNCH_TIMEOUT.as_secs()
                    ),
                );
                let _ = SETTINGS_CHILD.with(|slot| terminate_child(slot, SETTINGS_LABEL));
                forget_settings_launch();
            }
        }
    }

    if history_ready_path().is_some() {
        let history_pid = HISTORY_CHILD.with(|slot| live_child_pid(slot, HISTORY_LABEL));
        if let Some(pid) = history_pid {
            let ready = history_ready_pid() == Some(pid);
            let elapsed =
                HISTORY_LAUNCHED_AT.with(|launched| launched.get().map(|at| at.elapsed()));
            if launch_timed_out(elapsed, ready) {
                log_event(
                    "WARN",
                    &format!(
                        "history: child {pid} did not report a window within {}s; terminating it so the next click retries",
                        PANEL_LAUNCH_TIMEOUT.as_secs()
                    ),
                );
                let _ = HISTORY_CHILD.with(|slot| terminate_child(slot, HISTORY_LABEL));
                forget_history_launch();
            }
        }
    }
}

pub(crate) fn open_activity_monitor() {
    match std::process::Command::new("open")
        .args(["-b", "com.apple.ActivityMonitor"])
        .spawn()
    {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("sysvitals-open-activity".to_string())
                .spawn(move || {
                    let _ = child.wait();
                });
        }
        Err(e) => {
            log_event("WARN", &format!("open Activity Monitor failed: {e}"));
        }
    }
}

pub(crate) fn restart_self() {
    let Some(target) = relaunch_target().or_else(|| std::env::current_exe().ok()) else {
        return;
    };
    let _ = std::process::Command::new("/bin/sh")
        .args(["-c", "sleep 2; open \"$1\"", "sh"])
        .arg(target)
        .spawn();
    close_children();
    let mtm = mtm();
    let app = NSApplication::sharedApplication(mtm);
    app.terminate(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_must_report_ready_before_the_launch_deadline() {
        assert!(!launch_timed_out(None, false));
        assert!(!launch_timed_out(Some(PANEL_LAUNCH_TIMEOUT), true));
        assert!(!launch_timed_out(
            Some(PANEL_LAUNCH_TIMEOUT - Duration::from_millis(1)),
            false
        ));
        assert!(launch_timed_out(Some(PANEL_LAUNCH_TIMEOUT), false));
    }

    #[test]
    fn only_a_fresh_child_is_treated_as_starting() {
        assert!(!history_starting(None));
        assert!(history_starting(Some(Duration::ZERO)));
        assert!(history_starting(Some(
            HISTORY_LAUNCH_GRACE - Duration::from_millis(1)
        )));
        assert!(!history_starting(Some(HISTORY_LAUNCH_GRACE)));
        assert!(!history_starting(Some(
            HISTORY_LAUNCH_GRACE + Duration::from_secs(1)
        )));
    }

    #[test]
    fn ready_marker_parses_a_trimmed_pid() {
        assert_eq!(parse_ready_pid("4242"), Some(4242));
        assert_eq!(parse_ready_pid("4242\n"), Some(4242));
        assert_eq!(parse_ready_pid(" 4242 \r\n"), Some(4242));
        assert_eq!(parse_ready_pid("4242 1"), None);
        assert_eq!(parse_ready_pid(""), None);
    }
}
