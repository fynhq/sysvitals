//! Theme tokens, system accent color and native material selection. The panels follow the system appearance through NSH's adaptive colors (`AdaptiveColor`); this module supplies the WinUI 3 Fluent tokens (`Common_themeresources_any.xaml`) on Windows and macOS HIG-aligned tokens on macOS, and keeps the accent tokens in step with the system accent color.

use std::sync::OnceLock;
use std::time::Duration;

use nsh_base::{set_scrollbar_theme, ScrollbarLook, ScrollbarMode, ScrollbarTheme};
use nsh_core::prelude::*;
use sysvitals_support::log_event;

const THEME_JSON: &str = include_str!("../theme.json");
const LIGHT_ACCENT_DEFAULT: &str = "#005a9e";
const DARK_ACCENT_DEFAULT: &str = "#4cc2ff";
#[cfg(windows)]
const WINDOWS_ACCENT_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent";

// Compile-time platform switch so both style branches type-check on every host.
pub const IS_MACOS: bool = cfg!(target_os = "macos");

#[cfg(windows)]
pub const CONTROL_RADIUS: f32 = 4.0;
#[cfg(not(windows))]
pub const CONTROL_RADIUS: f32 = 8.0;

#[cfg(windows)]
pub const CARD_RADIUS: f32 = 4.0;
#[cfg(not(windows))]
pub const CARD_RADIUS: f32 = 12.0;

pub const BODY_SIZE: f32 = if IS_MACOS { 13.0 } else { 14.0 };
pub const CAPTION_SIZE: f32 = if IS_MACOS { 11.0 } else { 12.0 };
pub const CONTROL_HEIGHT: f32 = if IS_MACOS { 28.0 } else { 32.0 };
pub const CONTROL_WIDTH: f32 = 160.0;
pub const CARD_MIN_HEIGHT: f32 = 68.0;
pub const CARD_PADDING: f32 = 16.0;
pub const ROW_MIN_HEIGHT: f32 = if IS_MACOS { 44.0 } else { 68.0 };
pub const ROW_PADDING_X: f32 = if IS_MACOS { 12.0 } else { 16.0 };
pub const ROW_PADDING_Y: f32 = if IS_MACOS { 8.0 } else { 16.0 };
pub const ROW_GAP: f32 = if IS_MACOS { 12.0 } else { 16.0 };
pub const PAGE_PADDING: f32 = if IS_MACOS { 20.0 } else { 16.0 };
pub const SECTION_GAP: f32 = 16.0;

pub fn hairline() -> f32 {
    if IS_MACOS {
        1.0 / pixel_ratio().max(1.0)
    } else {
        1.0
    }
}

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
    sysvitals_core::backdrop::mica_available(sysvitals_support::os_build_number(), transparency)
}

#[cfg(target_os = "macos")]
fn detect_material() -> bool {
    true
}

#[cfg(not(any(windows, target_os = "macos")))]
fn detect_material() -> bool {
    false
}

pub fn glass_available() -> bool {
    static GLASS: OnceLock<bool> = OnceLock::new();
    *GLASS.get_or_init(detect_glass)
}

#[cfg(target_os = "macos")]
fn detect_glass() -> bool {
    objc2::runtime::AnyClass::get(c"NSGlassEffectView").is_some()
}

#[cfg(not(target_os = "macos"))]
fn detect_glass() -> bool {
    false
}

pub fn fg() -> AdaptiveColor {
    nsh_base::theme().foreground
}

pub fn card_bg() -> AdaptiveColor {
    nsh_base::theme().card
}

pub fn card_border() -> Option<AdaptiveColor> {
    #[cfg(target_os = "macos")]
    {
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 15.0 / 255.0),
            hsla(0.0, 0.0, 0.0, 25.0 / 255.0),
        ))
    }
}

pub fn text_secondary() -> AdaptiveColor {
    nsh_base::theme().muted_foreground
}

pub fn text_tertiary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.26), hsla(0.0, 0.0, 1.0, 0.25))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 114.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 135.0 / 255.0),
        )
    }
}

pub fn text_disabled() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.25), hsla(0.0, 0.0, 1.0, 0.25))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 92.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 93.0 / 255.0),
        )
    }
}

pub fn control_fill_default() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.86), hsla(0.0, 0.0, 1.0, 0.10))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 1.0, 179.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 15.0 / 255.0),
        )
    }
}

pub fn control_fill_secondary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.95), hsla(0.0, 0.0, 1.0, 0.16))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 249.0 / 255.0, 128.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 21.0 / 255.0),
        )
    }
}

pub fn control_fill_tertiary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.72), hsla(0.0, 0.0, 1.0, 0.06))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 249.0 / 255.0, 77.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 8.0 / 255.0),
        )
    }
}

pub fn control_fill_disabled() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.45), hsla(0.0, 0.0, 1.0, 0.05))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 249.0 / 255.0, 77.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 11.0 / 255.0),
        )
    }
}

pub fn control_fill_input_active() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 1.0), hsla(0.0, 0.0, 0.12, 1.0))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 1.0, 1.0),
            hsla(0.0, 0.0, 30.0 / 255.0, 179.0 / 255.0),
        )
    }
}

pub fn control_stroke_default() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.14), hsla(0.0, 0.0, 1.0, 0.18))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 15.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 18.0 / 255.0),
        )
    }
}

pub fn control_stroke_strong() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.35), hsla(0.0, 0.0, 1.0, 0.45))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 114.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 139.0 / 255.0),
        )
    }
}

pub fn control_alt_fill_secondary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.10), hsla(0.0, 0.0, 1.0, 0.16))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 6.0 / 255.0),
            hsla(0.0, 0.0, 0.0, 25.0 / 255.0),
        )
    }
}

pub fn control_alt_fill_tertiary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.14), hsla(0.0, 0.0, 1.0, 0.20))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 15.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 11.0 / 255.0),
        )
    }
}

pub fn control_alt_fill_quarternary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.18), hsla(0.0, 0.0, 1.0, 0.24))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 24.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 18.0 / 255.0),
        )
    }
}

pub fn subtle_fill_secondary() -> AdaptiveColor {
    nsh_base::theme().accent
}

pub fn subtle_fill_tertiary() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.04), hsla(0.0, 0.0, 1.0, 0.05))
    } else {
        AdaptiveColor::new(
            hsla(0.0, 0.0, 0.0, 6.0 / 255.0),
            hsla(0.0, 0.0, 1.0, 10.0 / 255.0),
        )
    }
}

pub fn glass_tint() -> Option<AdaptiveColor> {
    Some(AdaptiveColor::new(
        hsla(0.0, 0.0, 1.0, 0.22),
        hsla(0.0, 0.0, 1.0, 0.06),
    ))
}

pub fn glass_popover_wash() -> AdaptiveColor {
    AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.55), hsla(0.0, 0.0, 0.16, 0.55))
}

pub fn glass_hover_wash() -> AdaptiveColor {
    AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.05), hsla(0.0, 0.0, 1.0, 0.08))
}

pub fn glass_pressed_wash() -> AdaptiveColor {
    AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.09), hsla(0.0, 0.0, 1.0, 0.12))
}

pub fn segment_track() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.10), hsla(0.0, 0.0, 1.0, 0.12))
    } else {
        AdaptiveColor::TRANSPARENT
    }
}

pub fn segment_selected() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 1.0), hsla(0.0, 0.0, 1.0, 0.26))
    } else {
        nsh_base::theme().primary
    }
}

pub fn segment_selected_stroke() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.08), hsla(0.0, 0.0, 1.0, 0.14))
    } else {
        AdaptiveColor::TRANSPARENT
    }
}

pub fn switch_off_track_disabled() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 0.05), hsla(0.0, 0.0, 1.0, 0.08))
    } else {
        AdaptiveColor::TRANSPARENT
    }
}

pub fn focus_outer() -> AdaptiveColor {
    AdaptiveColor::new(hsla(0.0, 0.0, 0.0, 228.0 / 255.0), hsla(0.0, 0.0, 1.0, 1.0))
}

pub fn focus_indicator() -> AdaptiveColor {
    if IS_MACOS {
        nsh_base::theme().ring
    } else {
        nsh_base::theme().primary
    }
}

pub fn success_color() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(
            hsla(135.0 / 360.0, 0.59, 0.49, 1.0),
            hsla(135.0 / 360.0, 0.63, 0.50, 1.0),
        )
    } else {
        AdaptiveColor::new(
            hsla(120.0 / 360.0, 0.78, 0.27, 1.0),
            hsla(113.0 / 360.0, 0.51, 0.58, 1.0),
        )
    }
}

pub fn critical_color() -> AdaptiveColor {
    nsh_base::theme().destructive
}

pub fn critical_bg() -> AdaptiveColor {
    if IS_MACOS {
        AdaptiveColor::new(
            hsla(4.0 / 360.0, 1.0, 0.95, 1.0),
            hsla(4.0 / 360.0, 0.50, 0.20, 1.0),
        )
    } else {
        AdaptiveColor::new(
            hsla(354.0 / 360.0, 0.84, 0.95, 1.0),
            hsla(2.0 / 360.0, 0.28, 0.21, 1.0),
        )
    }
}

pub fn accent_hover() -> AdaptiveColor {
    nsh_base::theme().primary.opacity(0.9)
}

pub fn accent_pressed() -> AdaptiveColor {
    nsh_base::theme().primary.opacity(0.8)
}

pub fn accent_disabled() -> AdaptiveColor {
    AdaptiveColor::new(
        hsla(0.0, 0.0, 0.0, 55.0 / 255.0),
        hsla(0.0, 0.0, 1.0, 40.0 / 255.0),
    )
}

pub fn accent_foreground_disabled() -> AdaptiveColor {
    AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 1.0), hsla(0.0, 0.0, 1.0, 135.0 / 255.0))
}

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

pub fn cpu_color() -> Hsla {
    if dark() {
        hsla(210.0 / 360.0, 0.8, 0.55, 1.0)
    } else {
        hsla(210.0 / 360.0, 0.8, 0.45, 1.0)
    }
}

pub fn mem_color() -> Hsla {
    if dark() {
        hsla(150.0 / 360.0, 0.7, 0.45, 1.0)
    } else {
        hsla(150.0 / 360.0, 0.7, 0.32, 1.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AccentPalette {
    light: u32,
    on_light: u32,
    dark: u32,
    on_dark: u32,
    focus: u32,
}

fn hex(color: u32) -> String {
    format!("#{:06x}", color & 0x00ff_ffff)
}

fn contrast_on(color: u32) -> u32 {
    let channel = |shift: u32| -> f32 {
        let c = ((color >> shift) & 0xff) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0);
    if luminance > 0.179 {
        0x000000
    } else {
        0xffffff
    }
}

// AccentPalette: 8 RGBX entries (Light3, Light2, Light1, Base, Dark1, Dark2, Dark3, complement).
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_accent_palette(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 32 {
        return None;
    }
    let entry = |index: usize| -> u32 {
        let offset = index * 4;
        (bytes[offset] as u32) << 16 | (bytes[offset + 1] as u32) << 8 | bytes[offset + 2] as u32
    };
    Some((entry(4), entry(1)))
}

#[cfg(windows)]
fn read_accent_palette() -> Option<(u32, u32)> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_BINARY, REG_VALUE_TYPE,
    };
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    let key = wide(WINDOWS_ACCENT_KEY);
    let value = wide("AccentPalette");
    let mut hkey = HKEY::default();
    // SAFETY: plain registry queries with live buffers.
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            None,
            KEY_READ,
            &mut hkey,
        )
    }
    .is_err()
    {
        return None;
    }
    let mut data = [0u8; 32];
    let mut size = data.len() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    // SAFETY: `data` holds 32 bytes and `size` is its length.
    let queried = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value.as_ptr()),
            None,
            Some(&mut kind),
            Some(data.as_mut_ptr()),
            Some(&mut size),
        )
    };
    // SAFETY: closes the key opened above.
    let _ = unsafe { RegCloseKey(hkey) };
    if queried.is_err() || kind != REG_BINARY || size < 32 {
        return None;
    }
    parse_accent_palette(&data)
}

#[cfg(windows)]
pub fn system_accent_hex() -> Option<u32> {
    if let Some(abgr) = sysvitals_support::hkcu_dword(WINDOWS_ACCENT_KEY, "AccentColorMenu") {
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
fn ns_color_hex(color: &objc2_app_kit::NSColor) -> Option<u32> {
    use objc2::rc::Retained;
    use objc2_app_kit::NSColorSpace;
    let srgb = NSColorSpace::sRGBColorSpace();
    let converted: Retained<objc2_app_kit::NSColor> = color.colorUsingColorSpace(&srgb)?;
    let (mut r, mut g, mut b, mut a) = (0f64, 0f64, 0f64, 0f64);
    // SAFETY: four valid out-pointers for the sRGB components.
    unsafe { converted.getRed_green_blue_alpha(&mut r, &mut g, &mut b, &mut a) };
    let to8 = |x: f64| ((x.clamp(0.0, 1.0) * 255.0).round() as u32) & 0xFF;
    Some((to8(r) << 16) | (to8(g) << 8) | to8(b))
}

#[cfg(target_os = "macos")]
pub fn system_accent_hex() -> Option<u32> {
    ns_color_hex(&objc2_app_kit::NSColor::controlAccentColor())
}

#[cfg(target_os = "macos")]
fn system_focus_hex() -> Option<u32> {
    ns_color_hex(&objc2_app_kit::NSColor::keyboardFocusIndicatorColor())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn system_accent_hex() -> Option<u32> {
    None
}

async fn system_colors_on_main() -> (Option<u32>, Option<u32>) {
    #[cfg(target_os = "macos")]
    {
        run_on_main_thread(|| (system_accent_hex(), system_focus_hex()))
            .await
            .ok()
            .unwrap_or((None, None))
    }
    #[cfg(not(target_os = "macos"))]
    {
        (system_accent_hex(), None)
    }
}

async fn current_palette() -> AccentPalette {
    #[cfg(windows)]
    {
        const ON_LIGHT: u32 = 0xffffff;
        const ON_DARK: u32 = 0x000000;
        if let Some((dark1, light2)) = read_accent_palette() {
            return AccentPalette {
                light: dark1,
                on_light: ON_LIGHT,
                dark: light2,
                on_dark: ON_DARK,
                focus: dark1,
            };
        }
    }
    let (accent, focus) = system_colors_on_main().await;
    let base = accent.unwrap_or(0x0067c0);
    let focus = focus.unwrap_or(base);
    let on = contrast_on(base);
    AccentPalette {
        light: base,
        on_light: on,
        dark: base,
        on_dark: on,
        focus,
    }
}

fn theme_json(palette: &AccentPalette) -> String {
    let (light, dark) = THEME_JSON
        .split_once("\"dark\":")
        .unwrap_or((THEME_JSON, ""));
    let mut light = light
        .replace(LIGHT_ACCENT_DEFAULT, &hex(palette.light))
        .replace(
            "\"primary-foreground\": \"#ffffff\"",
            &format!("\"primary-foreground\": \"{}\"", hex(palette.on_light)),
        );
    let mut dark = dark
        .replace(DARK_ACCENT_DEFAULT, &hex(palette.dark))
        .replace(
            "\"primary-foreground\": \"#000000\"",
            &format!("\"primary-foreground\": \"{}\"", hex(palette.on_dark)),
        );
    if IS_MACOS {
        light = light
            .replace("\"background\": \"#f3f3f3\"", "\"background\": \"#ececec\"")
            .replace(
                "\"foreground\": \"rgba(0, 0, 0, 0.894)\"",
                "\"foreground\": \"rgba(0, 0, 0, 0.85)\"",
            )
            .replace(
                "\"card-foreground\": \"rgba(0, 0, 0, 0.894)\"",
                "\"card-foreground\": \"rgba(0, 0, 0, 0.85)\"",
            )
            .replace("\"popover\": \"#f9f9f9\"", "\"popover\": \"#f6f6f6\"")
            .replace(
                "\"popover-foreground\": \"rgba(0, 0, 0, 0.894)\"",
                "\"popover-foreground\": \"rgba(0, 0, 0, 0.85)\"",
            )
            .replace(
                "\"accent-foreground\": \"rgba(0, 0, 0, 0.894)\"",
                "\"accent-foreground\": \"rgba(0, 0, 0, 0.85)\"",
            )
            .replace(
                "\"accent\": \"rgba(0, 0, 0, 0.035)\"",
                "\"accent\": \"rgba(0, 0, 0, 0.06)\"",
            )
            .replace(
                "\"card\": \"rgba(255, 255, 255, 0.702)\"",
                "\"card\": \"#ffffff\"",
            )
            .replace(
                "\"muted-foreground\": \"rgba(0, 0, 0, 0.62)\"",
                "\"muted-foreground\": \"rgba(0, 0, 0, 0.5)\"",
            )
            .replace(
                "\"destructive\": \"#c42b1c\"",
                "\"destructive\": \"#ff3b30\"",
            )
            .replace(
                "\"ring\": \"rgba(0, 0, 0, 0.894)\"",
                &format!("\"ring\": \"{}\"", hex(palette.focus)),
            );
        dark = dark
            .replace("\"background\": \"#202020\"", "\"background\": \"#1e1e1e\"")
            .replace(
                "\"foreground\": \"#ffffff\"",
                "\"foreground\": \"rgba(255, 255, 255, 0.85)\"",
            )
            .replace(
                "\"card-foreground\": \"#ffffff\"",
                "\"card-foreground\": \"rgba(255, 255, 255, 0.85)\"",
            )
            .replace("\"popover\": \"#2c2c2c\"", "\"popover\": \"#2a2a2a\"")
            .replace(
                "\"popover-foreground\": \"#ffffff\"",
                "\"popover-foreground\": \"rgba(255, 255, 255, 0.85)\"",
            )
            .replace(
                "\"accent-foreground\": \"#ffffff\"",
                "\"accent-foreground\": \"rgba(255, 255, 255, 0.85)\"",
            )
            .replace(
                "\"accent\": \"rgba(255, 255, 255, 0.059)\"",
                "\"accent\": \"rgba(255, 255, 255, 0.08)\"",
            )
            .replace(
                "\"card\": \"rgba(255, 255, 255, 0.051)\"",
                "\"card\": \"rgba(255, 255, 255, 0.10)\"",
            )
            .replace(
                "\"muted-foreground\": \"rgba(255, 255, 255, 0.773)\"",
                "\"muted-foreground\": \"rgba(255, 255, 255, 0.55)\"",
            )
            .replace(
                "\"destructive\": \"#ff99a4\"",
                "\"destructive\": \"#ff453a\"",
            )
            .replace(
                "\"ring\": \"#ffffff\"",
                &format!("\"ring\": \"{}\"", hex(palette.focus)),
            );
    }
    if dark.is_empty() {
        light
    } else {
        format!("{light}\"dark\":{dark}")
    }
}

#[cfg(windows)]
const WINDOWS_FONT_STACK: &str = "Segoe UI Variable, Segoe UI, Microsoft YaHei UI, sans-serif";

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

pub fn install_scrollbar_theme() {
    if !cfg!(windows) {
        return;
    }
    let mut vertical = ScrollbarLook::default();
    vertical.class = Some(SharedString::from(
        "absolute inset-y-0 right-0 w-[12px] py-[2px] pr-[2px] items-end",
    ));
    vertical.thumb_class = Some(SharedString::from(
        "w-[2px] rounded-full bg-foreground/40 transition-all hover:w-[6px]",
    ));
    let mut horizontal = ScrollbarLook::default();
    horizontal.class = Some(SharedString::from(
        "absolute inset-x-0 bottom-0 h-[12px] px-[2px] pb-[2px] justify-end",
    ));
    horizontal.thumb_class = Some(SharedString::from(
        "h-[2px] rounded-full bg-foreground/40 transition-all hover:h-[6px]",
    ));
    let mut theme = ScrollbarTheme::default();
    theme.mode = ScrollbarMode::Hover;
    theme.min_thumb_length = px(32.0);
    theme.vertical = Some(vertical);
    theme.horizontal = Some(horizontal);
    set_scrollbar_theme(Some(theme));
}

pub fn apply_tokens(palette: &AccentPalette) {
    let json = theme_json(palette);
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

pub fn start_accent_watch() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    spawn(async move {
        let mut current = current_palette().await;
        apply_tokens(&current);
        loop {
            timer(Duration::from_millis(500)).await;
            let next = current_palette().await;
            if next != current {
                current = next;
                apply_tokens(&current);
                log_event("INFO", "panel: system accent changed; theme tokens updated");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{contrast_on, parse_accent_palette};
    #[cfg(not(target_os = "macos"))]
    use nsh_core::Hsla;

    #[test]
    fn accent_palette_entries_are_rgb_quadruples() {
        let bytes: [u8; 32] = [
            0xb3, 0xdc, 0xff, 0x00, 0x80, 0xc5, 0xff, 0x00, 0x59, 0xb4, 0xff, 0x00, 0x29, 0x82,
            0xcc, 0x00, 0x00, 0x54, 0x99, 0x00, 0x00, 0x3f, 0x73, 0x00, 0x00, 0x2a, 0x4d, 0x00,
            0x88, 0x17, 0x98, 0x00,
        ];
        assert_eq!(parse_accent_palette(&bytes), Some((0x005499, 0x80c5ff)));
        assert_eq!(parse_accent_palette(&bytes[..31]), None);
    }

    #[test]
    fn theme_json_swaps_each_accent_section() {
        let palette = super::AccentPalette {
            light: 0x123456,
            on_light: 0xffffff,
            dark: 0xabcdef,
            on_dark: 0x000000,
            focus: 0xfedcba,
        };
        let json = super::theme_json(&palette);
        assert!(json.contains("\"primary\": \"#123456\""));
        assert!(json.contains("\"primary\": \"#abcdef\""));
        assert!(!json.contains(super::LIGHT_ACCENT_DEFAULT));
        assert!(!json.contains(super::DARK_ACCENT_DEFAULT));
    }

    #[test]
    fn macos_theme_overrides_match_theme_json() {
        for needle in [
            "\"background\": \"#f3f3f3\"",
            "\"foreground\": \"rgba(0, 0, 0, 0.894)\"",
            "\"card-foreground\": \"rgba(0, 0, 0, 0.894)\"",
            "\"popover\": \"#f9f9f9\"",
            "\"popover-foreground\": \"rgba(0, 0, 0, 0.894)\"",
            "\"accent-foreground\": \"rgba(0, 0, 0, 0.894)\"",
            "\"accent\": \"rgba(0, 0, 0, 0.035)\"",
            "\"card\": \"rgba(255, 255, 255, 0.702)\"",
            "\"muted-foreground\": \"rgba(0, 0, 0, 0.62)\"",
            "\"destructive\": \"#c42b1c\"",
            "\"background\": \"#202020\"",
            "\"foreground\": \"#ffffff\"",
            "\"card-foreground\": \"#ffffff\"",
            "\"popover\": \"#2c2c2c\"",
            "\"popover-foreground\": \"#ffffff\"",
            "\"accent-foreground\": \"#ffffff\"",
            "\"accent\": \"rgba(255, 255, 255, 0.059)\"",
            "\"card\": \"rgba(255, 255, 255, 0.051)\"",
            "\"muted-foreground\": \"rgba(255, 255, 255, 0.773)\"",
            "\"destructive\": \"#ff99a4\"",
            "\"ring\": \"rgba(0, 0, 0, 0.894)\"",
            "\"ring\": \"#ffffff\"",
        ] {
            assert!(
                super::THEME_JSON.contains(needle),
                "theme.json no longer contains the macOS override source {needle}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_theme_separates_the_page_and_card_tokens() {
        let palette = super::AccentPalette {
            light: 0x007aff,
            on_light: 0xffffff,
            dark: 0x0a84ff,
            on_dark: 0xffffff,
            focus: 0x007aff,
        };
        let json = super::theme_json(&palette);
        assert!(json.contains("\"background\": \"#ececec\""));
        assert!(json.contains("\"card\": \"#ffffff\""));
        assert!(json.contains("\"ring\": \"#007aff\""));
        assert!(json.contains("\"background\": \"#1e1e1e\""));
        assert!(json.contains("\"card\": \"rgba(255, 255, 255, 0.10)\""));
    }

    #[test]
    fn contrast_prefers_black_on_light_accents() {
        assert_eq!(contrast_on(0xffb900), 0x000000);
        assert_eq!(contrast_on(0x0067c0), 0xffffff);
    }

    // WinUI 3 Common_themeresources_any.xaml: ControlStrokeColorDefaultBrush and the
    // ControlAltFill T1..T3 brushes (the tertiary/quarternary names predate the rename).
    #[cfg(not(target_os = "macos"))]
    fn rgba8(color: Hsla) -> [u8; 4] {
        let rgb = color.to_rgb();
        [
            (rgb.r * 255.0).round() as u8,
            (rgb.g * 255.0).round() as u8,
            (rgb.b * 255.0).round() as u8,
            (rgb.a * 255.0).round() as u8,
        ]
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn windows_alt_fill_and_card_stroke_tokens_match_winui() {
        let border = super::card_border().expect("windows cards carry the WinUI stroke");
        assert_eq!(rgba8(border.light), [0, 0, 0, 15]);
        assert_eq!(rgba8(border.dark), [0, 0, 0, 25]);
        let tertiary = super::control_alt_fill_tertiary();
        assert_eq!(rgba8(tertiary.light), [0, 0, 0, 15]);
        assert_eq!(rgba8(tertiary.dark), [255, 255, 255, 11]);
        let quarternary = super::control_alt_fill_quarternary();
        assert_eq!(rgba8(quarternary.light), [0, 0, 0, 24]);
        assert_eq!(rgba8(quarternary.dark), [255, 255, 255, 18]);
    }
}
