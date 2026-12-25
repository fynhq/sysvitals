//! Shared panel-host scaffolding: single-instance lock, window generation ids, ready markers, the open-window slot, and the close-shortcut key check.

use std::sync::atomic::{AtomicU64, Ordering};

use nsh_core::desktop::DisplayId;
use nsh_core::element::desktop::{quit, WindowRef};
use nsh_core::element::KeyEvent;
use sysvitals_support::{acquire_instance_lock, log_event, InstanceLock};

static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

pub(crate) fn is_quit_shortcut(event: &KeyEvent) -> bool {
    let m = event.modifiers;
    let primary = if cfg!(target_os = "macos") {
        m.cmd && !m.ctrl
    } else {
        m.ctrl && !m.cmd
    };
    primary
        && !m.alt
        && !m.shift
        && !event.repeat
        && !event.is_composing
        && (event.code.as_str() == "KeyQ" || event.key.as_str().eq_ignore_ascii_case("q"))
}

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

#[cfg(test)]
mod tests {
    use super::is_quit_shortcut;
    use nsh_core::element::{KeyEvent, SharedString};
    use nsh_core::keymap::Modifiers;

    #[allow(
        clippy::field_reassign_with_default,
        reason = "KeyEvent is non_exhaustive"
    )]
    fn event(key: &'static str, code: &'static str, modifiers: Modifiers) -> KeyEvent {
        let mut event = KeyEvent::default();
        event.key = SharedString::new_static(key);
        event.code = SharedString::new_static(code);
        event.modifiers = modifiers;
        event
    }

    const fn primary() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers {
                ctrl: false,
                alt: false,
                shift: false,
                cmd: true,
                alt_graph: false,
            }
        } else {
            Modifiers {
                ctrl: true,
                alt: false,
                shift: false,
                cmd: false,
                alt_graph: false,
            }
        }
    }

    #[test]
    fn only_the_platform_primary_modifier_matches() {
        assert!(is_quit_shortcut(&event("q", "KeyQ", primary())));
        assert!(is_quit_shortcut(&event("Q", "", primary())));
        assert!(!is_quit_shortcut(&event("q", "KeyQ", Modifiers::default())));
        assert!(!is_quit_shortcut(&event(
            "q",
            "KeyQ",
            Modifiers {
                shift: true,
                ..primary()
            }
        )));
        assert!(!is_quit_shortcut(&event(
            "q",
            "KeyQ",
            Modifiers {
                alt: true,
                ..primary()
            }
        )));
        let other = if cfg!(target_os = "macos") {
            Modifiers {
                ctrl: true,
                ..Modifiers::default()
            }
        } else {
            Modifiers {
                cmd: true,
                ..Modifiers::default()
            }
        };
        assert!(!is_quit_shortcut(&event("q", "KeyQ", other)));
    }

    #[test]
    fn physical_key_wins_over_layout_character() {
        assert!(is_quit_shortcut(&event("й", "KeyQ", primary())));
        assert!(!is_quit_shortcut(&event("w", "KeyW", primary())));
    }

    #[test]
    fn repeats_and_composition_do_not_match() {
        let mut repeat = event("q", "KeyQ", primary());
        repeat.repeat = true;
        assert!(!is_quit_shortcut(&repeat));
        let mut composing = event("q", "KeyQ", primary());
        composing.is_composing = true;
        assert!(!is_quit_shortcut(&composing));
    }
}
