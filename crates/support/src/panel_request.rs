//! Panel request file protocol and lifecycle requests.

pub const PANEL_SETTINGS: &str = "settings";
pub const PANEL_HISTORY: &str = "history";
pub const PANEL_REQUEST_POLL_MS: u64 = 50;
pub const PANEL_REQUEST_MAX_AGE_MS: u64 = 10_000;
const PANEL_REQUEST_FUTURE_TOLERANCE_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelAction {
    Open,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelRequest {
    pub action: PanelAction,
    pub anchor: Option<sysvitals_core::cli::AnchorRect>,
    pub monitor: Option<u64>,
    pub requested_at_ms: u64,
}

impl PanelRequest {
    pub fn encode(self) -> String {
        let action = match self.action {
            PanelAction::Open => "open",
            PanelAction::Toggle => "toggle",
        };
        let anchor = self
            .anchor
            .map(|a| format!("{} {} {} {}", a.left, a.top, a.right, a.bottom))
            .unwrap_or_else(|| "- - - -".to_string());
        format!(
            "{action} {anchor} {} {}\n",
            self.monitor.unwrap_or(0),
            self.requested_at_ms
        )
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.split_whitespace();
        let action = match parts.next()? {
            "open" => PanelAction::Open,
            "toggle" => PanelAction::Toggle,
            _ => return None,
        };
        let left = parts.next()?;
        let (anchor, monitor, requested_at_ms) = if left == "-" {
            for _ in 0..3 {
                if parts.next()? != "-" {
                    return None;
                }
            }
            let monitor = parse_monitor(parts.next()?)?;
            (None, monitor, parts.next()?.parse::<u64>().ok()?)
        } else {
            let left = parse_coord(left)?;
            let top = parse_coord(parts.next()?)?;
            let right = parse_coord(parts.next()?)?;
            let bottom = parse_coord(parts.next()?)?;
            if right <= left || bottom <= top {
                return None;
            }
            let monitor = parse_monitor(parts.next()?)?;
            (
                Some(sysvitals_core::cli::AnchorRect {
                    left,
                    top,
                    right,
                    bottom,
                }),
                monitor,
                parts.next()?.parse::<u64>().ok()?,
            )
        };
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            action,
            anchor,
            monitor,
            requested_at_ms,
        })
    }

    pub fn is_stale(self, max_age_ms: u64) -> bool {
        self.is_stale_at(unix_ms(), max_age_ms)
    }

    pub(crate) fn is_stale_at(self, now_ms: u64, max_age_ms: u64) -> bool {
        self.requested_at_ms > now_ms.saturating_add(PANEL_REQUEST_FUTURE_TOLERANCE_MS)
            || now_ms.saturating_sub(self.requested_at_ms) > max_age_ms
    }
}

fn parse_coord(value: &str) -> Option<f32> {
    let value = value.parse::<f32>().ok()?;
    value.is_finite().then_some(value)
}

fn parse_monitor(value: &str) -> Option<Option<u64>> {
    let monitor = value.parse::<u64>().ok()?;
    Some((monitor != 0).then_some(monitor))
}

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn panels_dir() -> Result<std::path::PathBuf, String> {
    sysvitals_core::config::data_dir()
        .map(|dir| dir.join("panels"))
        .map_err(|error| format!("data directory unavailable: {error}"))
}

pub fn write_panel_request(
    panel: &str,
    action: PanelAction,
    anchor: Option<sysvitals_core::cli::AnchorRect>,
    monitor: Option<u64>,
) -> Result<(), String> {
    let dir = panels_dir()?;
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    write_panel_request_in(
        &dir,
        panel,
        PanelRequest {
            action,
            anchor,
            monitor,
            requested_at_ms: unix_ms(),
        },
    )
}

pub(crate) fn write_panel_request_in(
    dir: &std::path::Path,
    panel: &str,
    request: PanelRequest,
) -> Result<(), String> {
    let path = dir.join(format!("{panel}.request"));
    let temp = dir.join(format!("{panel}.request.tmp-{}", std::process::id()));
    std::fs::write(&temp, request.encode())
        .map_err(|error| format!("cannot write {}: {error}", temp.display()))?;
    if let Err(first_error) = std::fs::rename(&temp, &path) {
        let _ = std::fs::remove_file(&path);
        if let Err(error) = std::fs::rename(&temp, &path) {
            let _ = std::fs::remove_file(&temp);
            return Err(format!(
                "cannot replace {} (first attempt: {first_error}): {error}",
                path.display()
            ));
        }
    }
    Ok(())
}

pub fn take_panel_request(panel: &str) -> Result<Option<PanelRequest>, String> {
    let dir = panels_dir()?;
    take_panel_request_in(&dir, panel)
}

// The rename claims the request before it is read, so a click written between the read and the
// delete can no longer be destroyed unread.
pub(crate) fn take_panel_request_in(
    dir: &std::path::Path,
    panel: &str,
) -> Result<Option<PanelRequest>, String> {
    let path = dir.join(format!("{panel}.request"));
    let claimed = dir.join(format!("{panel}.request.claimed-{}", std::process::id()));
    match std::fs::rename(&path, &claimed) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(first_error) => {
            // A stale claim from a previous run can block the rename; remove it once and retry.
            let _ = std::fs::remove_file(&claimed);
            match std::fs::rename(&path, &claimed) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => {
                    return Err(format!(
                        "cannot claim {} (first attempt: {first_error}): {error}",
                        path.display()
                    ));
                }
            }
        }
    }
    let text = match std::fs::read_to_string(&claimed) {
        Ok(text) => text,
        Err(error) => {
            let _ = std::fs::remove_file(&claimed);
            return Err(format!("cannot read {}: {error}", claimed.display()));
        }
    };
    let _ = std::fs::remove_file(&claimed);
    match PanelRequest::decode(&text) {
        Some(request) => Ok(Some(request)),
        None => Err(format!(
            "panel request {} is not decodable: {:?}",
            path.display(),
            text.trim_end()
        )),
    }
}

pub fn clear_panel_request(panel: &str) {
    let Ok(dir) = panels_dir() else {
        return;
    };
    let _ = std::fs::remove_file(dir.join(format!("{panel}.request")));
}

pub fn sweep_panel_temp_files() {
    let Ok(dir) = panels_dir() else {
        return;
    };
    sweep_panel_temp_files_in(&dir);
}

pub(crate) fn sweep_panel_temp_files_in(dir: &std::path::Path) -> usize {
    const ORPHAN_AGE_SECS: u64 = 300;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let cutoff =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(ORPHAN_AGE_SECS));
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.contains(".request.tmp-") && !name.contains(".request.claimed-") {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .zip(cutoff)
            .is_some_and(|(modified, cutoff)| modified <= cutoff);
        if stale && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}
