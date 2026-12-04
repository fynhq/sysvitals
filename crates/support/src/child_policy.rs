//! Pure child-process and panel targeting decisions.

use crate::panel_request::PanelAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTarget {
    Focus,
    Close,
    Open,
    Move,
}

// A toggle with a window always closes it; rebuilding on another display belongs to Open only.
pub fn resolve_panel_target(
    action: PanelAction,
    same_monitor: bool,
    has_window: bool,
) -> PanelTarget {
    match (action, has_window) {
        (_, false) => PanelTarget::Open,
        (PanelAction::Toggle, true) => PanelTarget::Close,
        (PanelAction::Open, true) if same_monitor => PanelTarget::Focus,
        (PanelAction::Open, true) => PanelTarget::Move,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitCursorNext {
    Wait,
    Arrow,
    Timeout,
    Terminate,
}

pub fn resolve_wait_cursor(
    target_is_set: bool,
    target_visible: bool,
    elapsed_ms: u64,
    timeout_ms: u64,
    child_alive: bool,
) -> WaitCursorNext {
    if !target_is_set || target_visible {
        return WaitCursorNext::Arrow;
    }
    if elapsed_ms < timeout_ms {
        return WaitCursorNext::Wait;
    }
    if child_alive {
        WaitCursorNext::Terminate
    } else {
        WaitCursorNext::Timeout
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildNext {
    Spawn,
    Request,
    Ignore,
    Watch,
}

pub fn resolve_child_next(
    alive: bool,
    launching: bool,
    prewarm: bool,
    window_visible: bool,
    elapsed_ms: Option<u64>,
    grace_ms: u64,
) -> ChildNext {
    if launching {
        return if prewarm {
            ChildNext::Request
        } else {
            ChildNext::Watch
        };
    }
    if !alive {
        return ChildNext::Spawn;
    }
    let in_grace = !window_visible && !prewarm && elapsed_ms.is_some_and(|ms| ms < grace_ms);
    if in_grace {
        ChildNext::Ignore
    } else {
        ChildNext::Request
    }
}

pub const RESPAWN_DELAYS_MS: [u64; 3] = [5_000, 30_000, 120_000];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RespawnPolicy {
    attempts: u32,
}

impl RespawnPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
    }

    pub fn next_delay_ms(&mut self) -> Option<u64> {
        let delay = RESPAWN_DELAYS_MS.get(self.attempts as usize).copied();
        if delay.is_some() {
            self.attempts += 1;
        }
        delay
    }
}
