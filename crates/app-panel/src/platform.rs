//! Platform-specific window and system probes for the panels.

#[cfg(any(windows, target_os = "macos"))]
use nsh_core::element::desktop::quit;
#[cfg_attr(not(any(windows, target_os = "macos")), allow(unused_imports))]
use nsh_core::prelude::*;
#[cfg(any(windows, target_os = "macos"))]
use std::time::Duration;

// Enables per-monitor DPI awareness for the process (Windows).
#[cfg(windows)]
pub fn set_per_monitor_dpi_aware() {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // SAFETY: plain call with a constant context; ignored when NSH set it already.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

#[cfg(not(windows))]
pub fn set_per_monitor_dpi_aware() {}

// Whether the taskbar is on the left or right edge (Windows).
#[cfg(windows)]
pub fn taskbar_is_vertical() -> bool {
    use windows::Win32::UI::Shell::{
        SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABM_GETTASKBARPOS, APPBARDATA,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    // SAFETY: a local APPBARDATA with its cbSize set.
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) } == 0 {
        return false;
    }
    // SAFETY: plain metric queries.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if abd.rc.bottom <= vy || abd.rc.top >= vy + vh || abd.rc.right <= vx || abd.rc.left >= vx + vw
    {
        return false;
    }
    abd.uEdge == ABE_LEFT || abd.uEdge == ABE_RIGHT
}

#[cfg(not(windows))]
pub fn taskbar_is_vertical() -> bool {
    false
}

// Whether the Windows 11 centered taskbar makes the anchor choice available.
#[cfg(windows)]
pub fn layout_available() -> bool {
    sysvitals_support::taskbar_al() == Some(1)
}

#[cfg(not(windows))]
pub fn layout_available() -> bool {
    false
}

// Releases the process working set after the resident history host has been
// windowless for a moment (Windows).
#[cfg(windows)]
pub fn trim_working_set() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: the pseudo-handle refers to this process; -1 sizes request a trim.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

// The History popup's own top-level window in this process (title starts
// with "SysVitals "), found before NSH's presenting window, which can still
// name the hidden host right after the popup opens.
#[cfg(windows)]
fn history_window() -> Option<isize> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Search {
        pid: u32,
        found: isize,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the live `Search` the call below passes.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut pid = 0u32;
        // SAFETY: plain queries on a window the system enumerated.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid != search.pid || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        let mut title = [0u16; 64];
        let len = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
        let prefix: Vec<u16> = "SysVitals ".encode_utf16().collect();
        if len >= prefix.len() && title[..prefix.len()] == prefix[..] {
            search.found = hwnd.0 as isize;
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut search = Search {
        pid: std::process::id(),
        found: 0,
    };
    // SAFETY: `visit` runs only during the call while `search` is alive.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize));
    }
    (search.found != 0).then_some(search.found)
}

// The History popup's top-level window, from a main-thread task while the
// window exists (NSH opens it on a later frame than `open_window` returns).
#[cfg(windows)]
pub fn history_hwnd() -> Option<isize> {
    history_window()
}

// The Settings window's own top-level window in this process: the only
// visible NSH window whose caption icon has not been removed yet.
#[cfg(windows)]
fn settings_window() -> Option<isize> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible,
        GWL_EXSTYLE, WS_EX_DLGMODALFRAME,
    };

    struct Search {
        pid: u32,
        found: isize,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the live `Search` the call below passes.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut pid = 0u32;
        // SAFETY: plain queries on a window the system enumerated.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid != search.pid || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        let mut class = [0u16; 16];
        let len = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
        let expected: Vec<u16> = "NshWindow".encode_utf16().collect();
        if len != expected.len() || class[..len] != expected[..] {
            return BOOL(1);
        }
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        if (style & WS_EX_DLGMODALFRAME.0 as isize) != 0 {
            return BOOL(1);
        }
        search.found = hwnd.0 as isize;
        BOOL(0)
    }

    let mut search = Search {
        pid: std::process::id(),
        found: 0,
    };
    // SAFETY: `visit` runs only during the call while `search` is alive.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize));
    }
    (search.found != 0).then_some(search.found)
}

// Removes the caption icon from the Settings window: the NSH runner's window
// class carries the app icon, while the system Settings window shows none.
#[cfg(windows)]
pub fn hide_settings_caption_icon() -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetClassLongPtrW, SetWindowLongPtrW, SetWindowPos, GCLP_HICON,
        GCLP_HICONSM, GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, WS_EX_DLGMODALFRAME,
    };
    let Some(raw) = settings_window() else {
        return false;
    };
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // SAFETY: `hwnd` is a live window of this process; only its frame style
    // and class icons change.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_DLGMODALFRAME.0 as isize);
        let _ = SetClassLongPtrW(hwnd, GCLP_HICON, 0);
        let _ = SetClassLongPtrW(hwnd, GCLP_HICONSM, 0);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
    true
}

// Rounds a borderless panel's corners; DWM leaves frameless windows square
// unless non-client rendering is enabled and rounding is requested.
#[cfg(windows)]
pub fn round_window(raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // DWMNCRP_ENABLED
    let enabled: i32 = 1;
    // DWMWCP_ROUND
    let round: i32 = 2;
    // SAFETY: i32-sized attributes on a live window handle.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            (&raw const enabled).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const round).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

// Windows denies `SetForegroundWindow` to a long-lived host that did not
// receive the last input, so borrow the foreground thread's input state while
// bringing the popup forward.
#[cfg(windows)]
pub fn take_window_foreground(raw: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsHungAppWindow, SetForegroundWindow,
    };
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // SAFETY: every handle comes from the OS in this scope and attach/detach stay paired.
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground == hwnd {
            return true;
        }
        // Attaching to a hung thread would stall this one, so leave the popup unfocused instead.
        if !foreground.is_invalid() && IsHungAppWindow(foreground).as_bool() {
            return false;
        }
        let current = GetCurrentThreadId();
        let owner = GetWindowThreadProcessId(foreground, None);
        if owner == 0 || owner == current || !AttachThreadInput(current, owner, true).as_bool() {
            return SetForegroundWindow(hwnd).as_bool();
        }
        let taken = SetForegroundWindow(hwnd).as_bool();
        let _ = AttachThreadInput(current, owner, false);
        taken
    }
}

// Whether `raw` is the system foreground window (Windows); close rules compare
// against this rather than thread-local activation state.
#[cfg(windows)]
pub fn window_has_foreground(raw: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // SAFETY: GetForegroundWindow returns a borrowed handle that is only compared.
    unsafe { GetForegroundWindow() == hwnd }
}

// The system foreground window, for close diagnostics.
#[cfg(windows)]
pub fn foreground_window_description() -> String {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };
    // SAFETY: both text buffers belong to this call and the returned handles are only inspected.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return "none".to_string();
        }
        let mut class = [0u16; 128];
        let class_len = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let mut title = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title).max(0) as usize;
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        format!(
            "hwnd=0x{:x} pid={pid} class='{}' title='{}'",
            hwnd.0 as isize,
            String::from_utf16_lossy(&class[..class_len]),
            String::from_utf16_lossy(&title[..title_len]),
        )
    }
}

// Watches the indicator process that launched this panel and exits when it
// is gone, so a hard-killed indicator never leaves an orphan panel behind.
pub fn watch_parent(label: &'static str) {
    let Some(pid) = sysvitals_support::parent_pid_arg() else {
        return;
    };
    #[cfg(windows)]
    {
        let parent = match sysvitals_support::ParentProcess::open(pid) {
            Ok(parent) => parent,
            Err(error) => {
                sysvitals_support::log_event(
                    "WARN",
                    &format!("{label}: parent process unavailable: {error}; exiting"),
                );
                quit();
                return;
            }
        };
        sysvitals_support::log_event("INFO", &format!("{label}: watching parent pid {pid}"));
        spawn(async move {
            loop {
                timer(Duration::from_secs(1)).await;
                if parent.exited() {
                    sysvitals_support::log_event(
                        "INFO",
                        &format!("{label}: parent process gone; exiting"),
                    );
                    quit();
                    break;
                }
            }
        });
    }
    #[cfg(target_os = "macos")]
    {
        sysvitals_support::log_event("INFO", &format!("{label}: watching parent pid {pid}"));
        spawn(async move {
            loop {
                timer(Duration::from_secs(1)).await;
                // SAFETY: signal 0 only probes whether the process exists.
                let gone = unsafe { libc::kill(pid as i32, 0) } != 0
                    && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
                if gone {
                    sysvitals_support::log_event(
                        "INFO",
                        &format!("{label}: parent process gone; exiting"),
                    );
                    quit();
                    break;
                }
            }
        });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (pid, label);
}

// Brings the Settings window's process into the Dock on macOS (Regular
// activation policy); History keeps the accessory policy from `nsh.json`.
pub async fn activate_regular_policy() {
    #[cfg(target_os = "macos")]
    {
        let _ = run_on_main_thread(|| {
            use objc2::MainThreadMarker;
            use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
            if let Some(mtm) = MainThreadMarker::new() {
                NSApplication::sharedApplication(mtm)
                    .setActivationPolicy(NSApplicationActivationPolicy::Regular);
            }
        })
        .await;
    }
}
