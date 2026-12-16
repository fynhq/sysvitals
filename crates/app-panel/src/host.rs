//! Shared panel-host scaffolding: single-instance lock, window generation ids, ready markers, and the open-window slot.

use std::sync::atomic::{AtomicU64, Ordering};

use nsh_core::desktop::DisplayId;
use nsh_core::element::desktop::{quit, WindowRef};
use sysvitals_support::{acquire_instance_lock, log_event, InstanceLock};

static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_gen() -> u64 {
    NEXT_GEN.fetch_add(1, Ordering::Relaxed)
}

// Returns false when another host owns the lock and the caller must stop; the guard lives for the whole process.
pub(crate) fn hold_instance(lock_name: &str, label: &str) -> bool {
    match acquire_instance_lock(lock_name) {
        InstanceLock::Acquired(guard) => {
            let _ = Box::leak(Box::new(guard));
            true
        }
        InstanceLock::Busy => {
            log_event(
                "WARN",
                &format!("{label}: another {label} host is already running; exiting"),
            );
            quit();
            false
        }
        InstanceLock::Unavailable(error) => {
            log_event(
                "WARN",
                &format!("{label}: instance guard unavailable: {error}; continuing"),
            );
            true
        }
    }
}

pub(crate) fn write_ready_marker(path: Option<&std::path::Path>, label: &str) {
    let Some(path) = path else {
        return;
    };
    if let Err(error) = std::fs::write(path, std::process::id().to_string()) {
        log_event(
            "WARN",
            &format!("{label}: ready marker write failed: {error}"),
        );
    }
}

#[derive(Clone)]
pub(crate) struct PanelSlot {
    pub(crate) r: WindowRef,
    pub(crate) display: Option<DisplayId>,
    pub(crate) gen: u64,
}
