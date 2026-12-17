//! Panel child launch, readiness markers, and teardown; decisions come from support::child_policy.

use super::*;
use std::time::{Duration, Instant};

use sysvitals_core::cli::AnchorRect;
use sysvitals_support::{
    clear_panel_request, resolve_child_next, resolve_wait_cursor, write_panel_request, ChildNext,
    PanelAction, WaitCursorNext, PANEL_HISTORY, PANEL_SETTINGS,
};

// An unreported child ignores repeat clicks for this long; after the timeout it is reclaimed.
const LAUNCH_GRACE_MS: u64 = 3_000;
const LAUNCH_TIMEOUT_MS: u64 = 10_000;

struct PanelSpec {
    label: &'static str,
    panel: &'static str,
    ready_file: &'static str,
    flag: &'static str,
}

const HISTORY: PanelSpec = PanelSpec {
    label: "history popup",
    panel: PANEL_HISTORY,
    ready_file: "history-window.ready",
    flag: "--history",
};

const SETTINGS: PanelSpec = PanelSpec {
    label: "settings window",
    panel: PANEL_SETTINGS,
    ready_file: "settings-window.ready",
    flag: "--settings",
};

// One panel's child process plus the launch instant its ready-file watchdog measures from.
pub(crate) struct PanelState {
    pub(crate) child: Option<Child>,
    pub(crate) launched_at: Option<Instant>,
}

impl PanelState {
    pub(crate) const fn new() -> Self {
        Self {
            child: None,
            launched_at: None,
        }
    }
}

enum ChildProbe {
    Alive(u32),
    Exited(std::process::ExitStatus),
    Failed(std::io::Error),
    Absent,
}

fn ready_path(spec: &PanelSpec) -> Option<std::path::PathBuf> {
    sysvitals_core::config::data_dir()
        .ok()
        .map(|dir| dir.join(spec.ready_file))
}

fn clear_ready(spec: &PanelSpec) {
    if let Some(path) = ready_path(spec) {
        let _ = std::fs::remove_file(path);
    }
}

fn ready_pid(spec: &PanelSpec) -> Option<u32> {
    let text = std::fs::read_to_string(ready_path(spec)?).ok()?;
    text.trim().parse().ok()
}

fn log_child_exit(spec: &PanelSpec, status: std::process::ExitStatus) {
    if status.success() {
        log_event("INFO", &format!("{} exited: {status}", spec.label));
    } else {
        log_event(
            "WARN",
            &format!("{} exited unexpectedly: {status}", spec.label),
        );
    }
}

fn forget_launch(slot: &'static std::thread::LocalKey<RefCell<PanelState>>, spec: &PanelSpec) {
    slot.with(|cell| cell.borrow_mut().launched_at = None);
    clear_ready(spec);
}

fn live_child_pid(
    slot: &'static std::thread::LocalKey<RefCell<PanelState>>,
    spec: &PanelSpec,
) -> Option<u32> {
    let probe = slot.with(|cell| {
        let mut state = cell.borrow_mut();
        let Some(child) = state.child.as_mut() else {
            return ChildProbe::Absent;
        };
        match child.try_wait() {
            Ok(Some(status)) => ChildProbe::Exited(status),
            Ok(None) => ChildProbe::Alive(child.id()),
            Err(error) => ChildProbe::Failed(error),
        }
    });
    match probe {
        ChildProbe::Alive(pid) => Some(pid),
        ChildProbe::Absent => None,
        ChildProbe::Exited(status) => {
            slot.with(|cell| cell.borrow_mut().child = None);
            forget_launch(slot, spec);
            log_child_exit(spec, status);
            None
        }
        ChildProbe::Failed(error) => {
            slot.with(|cell| cell.borrow_mut().child = None);
            forget_launch(slot, spec);
            log_event("WARN", &format!("child wait failed: {error}"));
            None
        }
    }
}

fn terminate_child(
    slot: &'static std::thread::LocalKey<RefCell<PanelState>>,
    spec: &PanelSpec,
) -> bool {
    let taken = slot.with(|cell| cell.borrow_mut().child.take());
    let Some(mut child) = taken else {
        return false;
    };
    match child.try_wait() {
        Ok(Some(status)) => {
            log_child_exit(spec, status);
            false
        }
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            log_event(
                "INFO",
                &format!("{} process closed by indicator", spec.label),
            );
            true
        }
    }
}

fn close_history() -> bool {
    let closed = terminate_child(&HISTORY_CHILD, &HISTORY);
    forget_launch(&HISTORY_CHILD, &HISTORY);
    closed
}

fn close_settings() -> bool {
    let closed = terminate_child(&SETTINGS_CHILD, &SETTINGS);
    forget_launch(&SETTINGS_CHILD, &SETTINGS);
    closed
}

pub(crate) fn close_children() {
    let _ = close_history();
    let _ = close_settings();
}

pub(crate) fn exe_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|p| p.to_path_buf())
}

fn relaunch_target() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe
        .ancestors()
        .find(|p| p.extension() == Some(std::ffi::OsStr::new("app")))?;
    Some(bundle.to_path_buf())
}

fn append_anchor_args(cmd: &mut std::process::Command) {
    let Some((l, t, r, b)) = anchor_rect() else {
        return;
    };
    let l = l.to_string();
    let t = t.to_string();
    let r = r.to_string();
    let b = b.to_string();
    cmd.args(["--anchor", l.as_str(), t.as_str(), r.as_str(), b.as_str()]);
}

fn panel_request(panel: &str, action: PanelAction) -> Result<(), String> {
    let anchor = anchor_rect().map(|(left, top, right, bottom)| AnchorRect {
        left: left as f32,
        top: top as f32,
        right: right as f32,
        bottom: bottom as f32,
    });
    write_panel_request(panel, action, anchor)
}

fn launch_panel(slot: &'static std::thread::LocalKey<RefCell<PanelState>>, spec: &PanelSpec) {
    let Some(dir) = exe_dir() else {
        log_event(
            "WARN",
            &format!("{}: cannot determine exe directory", spec.label),
        );
        return;
    };
    let path = dir.join("SysVitalsPanel");
    if !path.exists() {
        log_event(
            "WARN",
            &format!("{}: not found: {}", spec.label, path.display()),
        );
        return;
    }
    let parent_pid = std::process::id().to_string();
    let mut cmd = std::process::Command::new(path);
    cmd.args([spec.flag, "--parent-pid", parent_pid.as_str()]);
    append_anchor_args(&mut cmd);
    let ready = ready_path(spec);
    let watchdog = ready.is_some();
    if let Some(path) = ready.as_ref() {
        cmd.arg("--ready-file").arg(path);
    }
    match cmd.spawn() {
        Ok(child) => {
            slot.with(|cell| {
                let mut state = cell.borrow_mut();
                state.child = Some(child);
                state.launched_at = watchdog.then(Instant::now);
            });
        }
        Err(error) => log_event("WARN", &format!("{}: spawn failed: {error}", spec.label)),
    }
}

fn launch_child(slot: &'static std::thread::LocalKey<RefCell<PanelState>>, spec: &PanelSpec) {
    clear_panel_request(spec.panel);
    forget_launch(slot, spec);
    launch_panel(slot, spec);
}

fn request_child(
    slot: &'static std::thread::LocalKey<RefCell<PanelState>>,
    spec: &PanelSpec,
    action: PanelAction,
) {
    let alive_pid = live_child_pid(slot, spec);
    let ready = alive_pid.is_some() && ready_pid(spec) == alive_pid;
    let elapsed_ms = slot
        .with(|cell| cell.borrow().launched_at)
        .map(|at| at.elapsed().as_millis() as u64);
    match resolve_child_next(
        alive_pid.is_some(),
        false,
        false,
        ready,
        elapsed_ms,
        LAUNCH_GRACE_MS,
    ) {
        ChildNext::Spawn => launch_child(slot, spec),
        ChildNext::Request => {
            if let Err(error) = panel_request(spec.panel, action) {
                log_event("WARN", &format!("{}: request failed: {error}", spec.label));
            }
        }
        ChildNext::Ignore => log_event(
            "INFO",
            &format!(
                "{}: window not created yet; ignoring the click until it reports ready",
                spec.label
            ),
        ),
        ChildNext::Watch => {}
    }
}

pub(crate) fn launch_settings() {
    request_child(&SETTINGS_CHILD, &SETTINGS, PanelAction::Open);
}

pub(crate) fn toggle_history() {
    request_child(&HISTORY_CHILD, &HISTORY, PanelAction::Toggle);
}

pub(crate) fn watch_children() {
    watch_panel(&SETTINGS_CHILD, &SETTINGS);
    watch_panel(&HISTORY_CHILD, &HISTORY);
}

fn watch_panel(slot: &'static std::thread::LocalKey<RefCell<PanelState>>, spec: &PanelSpec) {
    if ready_path(spec).is_none() {
        return;
    }
    let Some(pid) = live_child_pid(slot, spec) else {
        return;
    };
    let ready = ready_pid(spec) == Some(pid);
    let elapsed_ms = slot
        .with(|cell| cell.borrow().launched_at)
        .map(|at| at.elapsed().as_millis() as u64)
        .unwrap_or(0);
    if matches!(
        resolve_wait_cursor(true, ready, elapsed_ms, LAUNCH_TIMEOUT_MS, true),
        WaitCursorNext::Terminate
    ) {
        log_event(
            "WARN",
            &format!(
                "{}: child {pid} did not report a window within {}s; terminating it so the next click retries",
                spec.label,
                LAUNCH_TIMEOUT_MS / 1000
            ),
        );
        let _ = terminate_child(slot, spec);
        forget_launch(slot, spec);
    }
}

pub(crate) fn open_activity_monitor() {
    match std::process::Command::new("open")
        .args(["-b", "com.apple.ActivityMonitor"])
        .spawn()
    {
        Ok(mut child) => {
            if let Err(error) = std::thread::Builder::new()
                .name("sysvitals-open-activity".to_string())
                .spawn(move || {
                    let _ = child.wait();
                })
            {
                log_event(
                    "WARN",
                    &format!("open Activity Monitor wait thread failed: {error}"),
                );
            }
        }
        Err(e) => {
            log_event("WARN", &format!("open Activity Monitor failed: {e}"));
        }
    }
}

pub(crate) fn restart_self() {
    let Some(target) = relaunch_target().or_else(|| std::env::current_exe().ok()) else {
        log_event(
            "WARN",
            "restart_self: cannot determine the app to relaunch, keeping the running instance",
        );
        return;
    };
    let spawned = std::process::Command::new("/bin/sh")
        .args(["-c", "sleep 2; open \"$1\"", "sh"])
        .arg(&target)
        .spawn();
    match spawned {
        Ok(_) => {
            close_children();
            let mtm = mtm();
            let app = NSApplication::sharedApplication(mtm);
            app.terminate(None);
        }
        Err(e) => {
            log_event(
                "WARN",
                &format!("restart_self: relaunch failed ({e}), keeping the running instance"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_marker_parses_a_trimmed_pid() {
        let parse = |text: &str| text.trim().parse::<u32>().ok();
        assert_eq!(parse("4242"), Some(4242));
        assert_eq!(parse("4242\n"), Some(4242));
        assert_eq!(parse(" 4242 \r\n"), Some(4242));
        assert_eq!(parse("4242 1"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn the_panel_specs_carry_their_own_flag_file_and_request_name() {
        assert_eq!(HISTORY.flag, "--history");
        assert_eq!(HISTORY.panel, PANEL_HISTORY);
        assert_eq!(SETTINGS.flag, "--settings");
        assert_eq!(SETTINGS.panel, PANEL_SETTINGS);
        assert_ne!(HISTORY.ready_file, SETTINGS.ready_file);
    }
}
