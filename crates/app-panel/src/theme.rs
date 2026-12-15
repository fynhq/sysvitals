//! Theme tokens, system accent color and native material selection. The panels follow the system appearance through NSH's adaptive colors (`AdaptiveColor`); this module supplies the SysVitals palette additions (cards, translucent controls, chart strokes) and keeps the `primary` / `ring` tokens in step with the system accent color.

use std::sync::OnceLock;
use std::time::Duration;

use nsh_core::prelude::*;
#[cfg(any(windows, target_os = "macos"))]
use sysvitals_core::backdrop::Material;
use sysvitals_support::log_event;

// The accent color baked into `theme.json`; every occurrence is replaced with
// the live system accent color when the tokens are applied.
const THEME_JSON: &str = include_str!("../theme.json");
const THEME_ACCENT: &str = "#0067c0";

#[cfg(windows)]
pub const CONTROL_RADIUS: f32 = 4.0;
#[cfg(not(windows))]
pub const CONTROL_RADIUS: f32 = 6.0;

#[cfg(windows)]
pub const CARD_RADIUS: f32 = 8.0;
#[cfg(not(windows))]
pub const CARD_RADIUS: f32 = 10.0;

// Whether NSH can draw a system backdrop behind the panel windows.
pub fn material_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(detect_material)
}

#[cfg(windows)]
fn detect_material() -> bool {
    let transparency =
        sysvitals_support::hkcu_dword(sysvitals_support::PERSONALIZE_KEY, "EnableTransparency")
            .map(|v| v != 0)
            .unwrap_or(true);
    // NSH draws the system backdrop only on Windows 11 22H2 (build 22621) and later.
    sysvitals_core::backdrop::choose_windows_material(
        sysvitals_support::os_build_number(),
        transparency,
    ) == Material::Mica
}

#[cfg(target_os = "macos")]
fn detect_material() -> bool {
    sysvitals_core::backdrop::choose_macos_material(true) != Material::Opaque
}

#[cfg(not(any(windows, target_os = "macos")))]
fn detect_material() -> bool {
    false
}

// The card surface over the window backdrop.
pub fn card_bg() -> AdaptiveColor {
    #[cfg(target_os = "macos")]
    {
        // Blurred window: 82% white over the material in light mode, 10% in dark.
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.82), hsla(0.0, 0.0, 1.0, 0.10))
    }
    #[cfg(not(target_os = "macos"))]
    {
        if material_available() {
            // WinUI CardBackgroundFillColorDefault over Mica/Acrylic.
            AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.70), hsla(0.0, 0.0, 1.0, 0.05))
        } else {
            // Opaque fallback: #FBFBFB light, #2B2B2B dark.
            AdaptiveColor::new(hsla(0.0, 0.0, 0.984, 1.0), hsla(0.0, 0.0, 0.17, 1.0))
        }
    }
}

// The 1 px card outline (none on macOS).
pub fn card_border() -> Option<AdaptiveColor> {
    #[cfg(target_os = "macos")]
    {
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 0.06),
            hsla(0.0, 0.0, 0.0, 0.10),
        ))
    }
}

// The surface of a select trigger or text field.
pub fn control_bg() -> AdaptiveColor {
    #[cfg(windows)]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.72), hsla(0.0, 0.0, 1.0, 0.06))
    }
    #[cfg(target_os = "macos")]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.92), hsla(0.0, 0.0, 1.0, 0.10))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.92), hsla(0.0, 0.0, 1.0, 0.10))
    }
}

// The 1 px outline of a select trigger or text field.
pub fn control_border() -> AdaptiveColor {
    #[cfg(windows)]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.26), hsla(0.0, 0.0, 1.0, 0.30))
    }
    #[cfg(target_os = "macos")]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.18), hsla(0.0, 0.0, 1.0, 0.18))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.18), hsla(0.0, 0.0, 1.0, 0.18))
    }
}

// Card divider hairline.
pub fn divider_color() -> AdaptiveColor {
    #[cfg(windows)]
    {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 0x0F as f32 / 255.0),
            hsla(0.0, 0.0, 1.0, 0x15 as f32 / 255.0),
        )
    }
    #[cfg(not(windows))]
    {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.10), hsla(0.0, 0.0, 1.0, 0.10))
    }
}

// CPU usage curve (blue, 210 deg), darker in light mode for contrast.
pub fn cpu_color() -> Hsla {
    if dark() {
        hsla(210.0 / 360.0, 0.8, 0.55, 1.0)
    } else {
        hsla(210.0 / 360.0, 0.8, 0.45, 1.0)
    }
}

// Memory usage curve (green, 150 deg).
pub fn mem_color() -> Hsla {
    if dark() {
        hsla(150.0 / 360.0, 0.7, 0.45, 1.0)
    } else {
        hsla(150.0 / 360.0, 0.7, 0.32, 1.0)
    }
}

// The system accent color as `0xRRGGBB`, when the platform exposes one.
#[cfg(windows)]
pub fn system_accent_hex() -> Option<u32> {
    const ACCENT_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent";
    if let Some(abgr) = sysvitals_support::hkcu_dword(ACCENT_KEY, "AccentColorMenu") {
        return Some(sysvitals_core::color::abgr_to_rgb(abgr));
    }
    use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
    let mut argb = 0u32;
    // SAFETY: plain call with local out-parameters.
    if unsafe { DwmGetColorizationColor(&mut argb, &mut Default::default()) }.is_err() {
        return None;
    }
    Some(argb & 0x00FF_FFFF)
}

#[cfg(target_os = "macos")]
pub fn system_accent_hex() -> Option<u32> {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSColor, NSColorSpace};
    let color = NSColor::controlAccentColor();
    let srgb = NSColorSpace::sRGBColorSpace();
    let converted: Retained<NSColor> = color.colorUsingColorSpace(&srgb)?;
    let (mut r, mut g, mut b, mut a) = (0f64, 0f64, 0f64, 0f64);
    // SAFETY: four valid out-pointers for the sRGB components.
    unsafe { converted.getRed_green_blue_alpha(&mut r, &mut g, &mut b, &mut a) };
    let to8 = |x: f64| ((x.clamp(0.0, 1.0) * 255.0).round() as u32) & 0xFF;
    Some((to8(r) << 16) | (to8(g) << 8) | to8(b))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn system_accent_hex() -> Option<u32> {
    None
}

// Reads the accent color where the platform expects UI calls on the main thread.
pub async fn accent_on_main() -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        run_on_main_thread(system_accent_hex).await.ok().flatten()
    }
    #[cfg(not(target_os = "macos"))]
    {
        system_accent_hex()
    }
}

// Windows draws Latin text in classic Segoe UI (crisp at 12-13 px through
// DirectWrite; the variable font reads thin there) with YaHei UI for CJK.
#[cfg(windows)]
const WINDOWS_FONT_STACK: &str = "Segoe UI, Microsoft YaHei UI, sans-serif";

// The CSS family list panel text renders with, for measuring labels the same way.
pub(crate) fn font_family_css() -> &'static str {
    #[cfg(windows)]
    {
        WINDOWS_FONT_STACK
    }
    #[cfg(not(windows))]
    {
        "system-ui"
    }
}

// Applies the app theme tokens, with `accent` (if any) in place of the
// theme's default primary color.
pub fn apply_tokens(accent: Option<u32>) {
    let json = match accent {
        Some(hex) => THEME_JSON.replace(THEME_ACCENT, &format!("#{hex:06x}")),
        None => THEME_JSON.to_owned(),
    };
    match nsh_base::tokens_of(Some(&json)) {
        Ok(tokens) => {
            #[cfg(windows)]
            let tokens = {
                let mut tokens = tokens;
                tokens.set_font(nsh_core::element::FONT_SANS, WINDOWS_FONT_STACK);
                tokens
            };
            set_tokens(tokens);
        }
        Err(error) => log_event("WARN", &format!("panel: theme tokens rejected: {error}")),
    }
}

// Applies the tokens once at startup and re-applies them when the system
// accent color changes (appearance changes are handled by adaptive colors).
pub fn start_accent_watch() {
    spawn(async move {
        let mut current = accent_on_main().await;
        apply_tokens(current);
        loop {
            timer(Duration::from_millis(500)).await;
            let next = accent_on_main().await;
            if next != current {
                current = next;
                apply_tokens(current);
                log_event("INFO", "panel: system accent changed; theme tokens updated");
            }
        }
    });
}
