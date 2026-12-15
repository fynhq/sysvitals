//! Panel placement: work-area clamping around an anchor and the centred settings window, computed in logical points against NSH's display list.

use nsh_core::desktop::{Display, DisplayId};
use nsh_core::geometry::{point, px, Bounds, Point, Points};
use sysvitals_core::cli::AnchorRect;
use sysvitals_core::layout::{anchor_origin, fit_size, Rect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub(crate) display: Option<DisplayId>,
    pub(crate) origin: Point<Points>,
    pub(crate) width: f32,
    pub(crate) height: f32,
    // The history popup is anchored beside an indicator (frameless popup)
    // rather than a normal centred window.
    pub(crate) anchored: bool,
}

fn rect_of(bounds: &Bounds<Points>) -> Rect {
    Rect::new(
        bounds.origin.x.0,
        bounds.origin.y.0,
        bounds.origin.x.0 + bounds.size.width.0,
        bounds.origin.y.0 + bounds.size.height.0,
    )
}

// The display for `anchor`: the one whose bounds contain the anchor centre,
// else whose visible area does, else the primary display.
pub(crate) fn display_for_anchor<'a>(
    anchor: Option<&AnchorRect>,
    displays: &'a [Display],
) -> Option<&'a Display> {
    if let Some(anchor) = anchor {
        let cx = (anchor.left + anchor.right) * 0.5;
        let cy = (anchor.top + anchor.bottom) * 0.5;
        let probe = point(px(cx), px(cy));
        if let Some(d) = displays
            .iter()
            .find(|d| d.bounds.contains(&probe))
            .or_else(|| displays.iter().find(|d| d.visible_bounds.contains(&probe)))
        {
            return Some(d);
        }
    }
    displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| displays.first())
}

// Centres the settings window (520x680, wide enough for single-row
// SettingsCards) on the work area beside the anchor.
pub(crate) fn settings_placement(anchor: Option<&AnchorRect>, displays: &[Display]) -> Placement {
    const SETTINGS_WIDTH: f32 = 520.0;
    const SETTINGS_HEIGHT: f32 = 680.0;
    let display = display_for_anchor(anchor, displays);
    let Some(display) = display else {
        return Placement {
            display: None,
            origin: point(px(0.0), px(0.0)),
            width: SETTINGS_WIDTH,
            height: SETTINGS_HEIGHT,
            anchored: false,
        };
    };
    let work = rect_of(&display.visible_bounds);
    let (width, height) = fit_size(SETTINGS_WIDTH, SETTINGS_HEIGHT, work, 16.0, 200.0);
    let x = work.left + (work.right - work.left - width) * 0.5;
    let y = work.top + (work.bottom - work.top - height) * 0.5;
    Placement {
        display: Some(display.id),
        origin: point(px(x), px(y)),
        width,
        height,
        anchored: false,
    }
}

// Places the history popup (680x390) beside the anchor: 8 px above or below
// the indicator, kept inside the display's work area.
pub(crate) fn history_placement(anchor: Option<&AnchorRect>, displays: &[Display]) -> Placement {
    const POPUP_GAP: f32 = 8.0;
    const POPUP_WIDTH: f32 = 680.0;
    const POPUP_HEIGHT: f32 = 390.0;
    let display = display_for_anchor(anchor, displays);
    let Some(display) = display else {
        return Placement {
            display: None,
            origin: point(px(0.0), px(0.0)),
            width: POPUP_WIDTH,
            height: POPUP_HEIGHT,
            anchored: anchor.is_some(),
        };
    };
    let work = display.visible_bounds;
    let display_id = Some(display.id);
    let Some(anchor) = anchor else {
        let (width, height) = fit_size(POPUP_WIDTH, POPUP_HEIGHT, rect_of(&work), 0.0, 1.0);
        let x = work.origin.x.0 + (work.size.width.0 - width) * 0.5;
        let y = work.origin.y.0 + (work.size.height.0 - height) * 0.5;
        return Placement {
            display: display_id,
            origin: point(px(x), px(y)),
            width,
            height,
            anchored: false,
        };
    };
    let work_w = work.size.width.0;
    let work_h = work.size.height.0;
    let width = POPUP_WIDTH.min((work_w - 2.0 * POPUP_GAP).max(1.0));
    let height = POPUP_HEIGHT.min((work_h - 2.0 * POPUP_GAP).max(200.0));
    let anchor_rect = Rect::new(anchor.left, anchor.top, anchor.right, anchor.bottom);
    let (x, y) = anchor_origin(anchor_rect, width, height, rect_of(&work), POPUP_GAP);
    Placement {
        display: display_id,
        origin: point(px(x), px(y)),
        width,
        height,
        anchored: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::geometry::{size, Size};

    fn display(x: f32, y: f32, w: f32, h: f32) -> Display {
        let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        // Visible area loses a 40 pt taskbar at the bottom.
        let visible = Bounds::new(point(px(x), px(y)), Size::new(px(w), px(h - 40.0)));
        Display::new(DisplayId(1), bounds, visible, true)
    }

    fn indicator(left: f32, top: f32) -> AnchorRect {
        AnchorRect {
            left,
            top,
            right: left + 100.0,
            bottom: top + 40.0,
        }
    }

    #[test]
    fn a_bottom_taskbar_anchor_places_the_popup_above_the_work_area() {
        let displays = [display(0.0, 0.0, 1920.0, 1080.0)];
        let placement = history_placement(Some(&indicator(900.0, 1040.0)), &displays);
        assert_eq!(placement.width, 680.0);
        assert_eq!(placement.height, 390.0);
        assert_eq!((placement.origin.x.0, placement.origin.y.0), (610.0, 642.0));
    }

    #[test]
    fn the_settings_window_is_centred_inside_a_short_work_area() {
        let displays = [display(0.0, 0.0, 1280.0, 640.0)];
        let placement = settings_placement(None, &displays);
        assert_eq!(placement.width, 520.0);
        assert_eq!(placement.height, 568.0);
        assert_eq!(placement.origin.x.0, 380.0);
        assert_eq!(placement.origin.y.0, 16.0);
    }

    #[test]
    fn an_anchor_on_a_secondary_display_selects_that_display() {
        let primary = Display::new(
            DisplayId(1),
            Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0))),
            Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1040.0))),
            true,
        );
        let secondary = Display::new(
            DisplayId(2),
            Bounds::new(point(px(1920.0), px(0.0)), size(px(1920.0), px(1080.0))),
            Bounds::new(point(px(1920.0), px(0.0)), size(px(1920.0), px(1040.0))),
            false,
        );
        let displays = [primary, secondary];
        let placement = history_placement(Some(&indicator(2820.0, 1040.0)), &displays);
        assert_eq!(placement.display, Some(DisplayId(2)));
        assert_eq!(
            (placement.origin.x.0, placement.origin.y.0),
            (2530.0, 642.0)
        );
    }
}
