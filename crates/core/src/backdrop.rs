//! Backdrop-material fallback rules for the panels.

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Material {
    Opaque,
    Mica,
    Blur,
}

pub const MICA_MIN_BUILD: u32 = 22621;
pub const ACRYLIC_MIN_BUILD: u32 = 19041;

pub fn choose_windows_material(build: Option<u32>, transparency_enabled: bool) -> Material {
    if !transparency_enabled {
        return Material::Opaque;
    }
    match build {
        Some(b) if b >= MICA_MIN_BUILD => Material::Mica,
        Some(b) if b >= ACRYLIC_MIN_BUILD => Material::Blur,
        _ => Material::Opaque,
    }
}

pub fn choose_macos_material(transparency_enabled: bool) -> Material {
    if transparency_enabled {
        Material::Blur
    } else {
        Material::Opaque
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_off_stays_opaque_on_modern_builds() {
        assert_eq!(
            choose_windows_material(Some(26100), false),
            Material::Opaque
        );
    }

    #[test]
    fn mica_from_22h2_onward() {
        assert_eq!(
            choose_windows_material(Some(MICA_MIN_BUILD), true),
            Material::Mica
        );
        assert_eq!(choose_windows_material(Some(26100), true), Material::Mica);
    }

    #[test]
    fn blur_between_19041_and_mica() {
        assert_eq!(
            choose_windows_material(Some(ACRYLIC_MIN_BUILD), true),
            Material::Blur
        );
        assert_eq!(choose_windows_material(Some(22000), true), Material::Blur);
        assert_eq!(
            choose_windows_material(Some(MICA_MIN_BUILD - 1), true),
            Material::Blur
        );
    }

    #[test]
    fn old_builds_and_probe_failure_stay_opaque() {
        assert_eq!(choose_windows_material(Some(18362), true), Material::Opaque);
        assert_eq!(
            choose_windows_material(Some(ACRYLIC_MIN_BUILD - 1), true),
            Material::Opaque
        );
        assert_eq!(choose_windows_material(None, true), Material::Opaque);
    }

    #[test]
    fn macos_honors_transparency_flag() {
        assert_eq!(choose_macos_material(true), Material::Blur);
        assert_eq!(choose_macos_material(false), Material::Opaque);
    }
}
