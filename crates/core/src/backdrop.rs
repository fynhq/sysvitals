//! Backdrop-material eligibility for the panels.

pub const MICA_MIN_BUILD: u32 = 22621;

// Only Windows 11 22H2+ with transparency enabled gets the Mica backdrop; older builds stay opaque.
pub fn mica_available(build: Option<u32>, transparency_enabled: bool) -> bool {
    transparency_enabled && build.is_some_and(|b| b >= MICA_MIN_BUILD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_off_stays_opaque_on_modern_builds() {
        assert!(!mica_available(Some(26100), false));
    }

    #[test]
    fn mica_from_22h2_onward() {
        assert!(mica_available(Some(MICA_MIN_BUILD), true));
        assert!(mica_available(Some(26100), true));
    }

    #[test]
    fn older_builds_and_probe_failure_stay_opaque() {
        assert!(!mica_available(Some(MICA_MIN_BUILD - 1), true));
        assert!(!mica_available(Some(19041), true));
        assert!(!mica_available(None, true));
    }
}
