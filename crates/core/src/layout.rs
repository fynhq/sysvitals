//! Pure panel placement math.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(self) -> f32 {
        self.right - self.left
    }

    pub fn height(self) -> f32 {
        self.bottom - self.top
    }
}

pub fn fit_size(
    requested_w: f32,
    requested_h: f32,
    work: Rect,
    margin: f32,
    min_size: f32,
) -> (f32, f32) {
    let max_w = (work.width() - 2.0 * margin).max(min_size);
    let max_h = (work.height() - 2.0 * margin).max(min_size);
    (requested_w.min(max_w), requested_h.min(max_h))
}

// Popup origin follows the work-area edge (indicator is outside it), with the tray gap; clamp defensively.
pub fn anchor_origin(anchor: Rect, size_w: f32, size_h: f32, work: Rect, gap: f32) -> (f32, f32) {
    let clamp_x = |x: f32| {
        let min = work.left + gap;
        let max = (work.right - size_w - gap).max(min);
        x.max(min).min(max)
    };
    let clamp_y = |y: f32| y.max(work.top).min((work.bottom - size_h).max(work.top));
    let center_x = (anchor.left + anchor.right) * 0.5;
    let center_y = (anchor.top + anchor.bottom) * 0.5;

    let bar_below = anchor.top >= work.bottom - 1.0 && anchor.bottom > work.bottom;
    let bar_above = anchor.bottom <= work.top + 1.0 && anchor.top < work.top;
    let bar_left = anchor.right <= work.left + 1.0;
    let bar_right = anchor.left >= work.right - 1.0;

    if bar_below {
        return (
            clamp_x(center_x - size_w * 0.5),
            (work.bottom - gap - size_h).max(work.top),
        );
    }
    if bar_above {
        return (
            clamp_x(center_x - size_w * 0.5),
            (work.top + gap).min((work.bottom - size_h).max(work.top)),
        );
    }
    if bar_left {
        return (
            (work.left + gap).min((work.right - size_w).max(work.left)),
            clamp_y(center_y - size_h * 0.5),
        );
    }
    if bar_right {
        return (
            (work.right - gap - size_w).max(work.left),
            clamp_y(center_y - size_h * 0.5),
        );
    }

    let below = anchor.bottom + gap;
    let above = anchor.top - gap - size_h;
    let y = if below + size_h <= work.bottom {
        below
    } else if above >= work.top {
        above
    } else {
        (work.bottom - size_h).max(work.top)
    };
    (clamp_x(center_x - size_w * 0.5), y)
}

// A physical monitor as the OS reports it, plus its DPI scale (pixels per screen point).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub scale: f32,
    pub primary: bool,
}

// A display rectangle in screen points: the coordinate space panel placement works in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayBounds {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy)]
enum Side {
    Right,
    Left,
    Below,
    Above,
}

fn scale_of(monitor: &Monitor) -> f32 {
    if monitor.scale.is_finite() && monitor.scale > 0.0 {
        monitor.scale
    } else {
        1.0
    }
}

fn adjacent(
    parent: &Monitor,
    parent_bounds: &DisplayBounds,
    child: &Monitor,
    child_size: (f32, f32),
) -> Option<((f32, f32), Side)> {
    let scale = scale_of(parent);
    let y = parent_bounds.top + (child.top - parent.top) as f32 / scale;
    let x = parent_bounds.left + (child.left - parent.left) as f32 / scale;
    let vertical_overlap = parent.top.max(child.top) <= parent.bottom.min(child.bottom);
    let horizontal_overlap = parent.left.max(child.left) <= parent.right.min(child.right);
    if vertical_overlap {
        if child.left == parent.right {
            return Some(((parent_bounds.left + parent_bounds.width, y), Side::Right));
        }
        if child.right == parent.left {
            return Some(((parent_bounds.left - child_size.0, y), Side::Left));
        }
    }
    if horizontal_overlap {
        if child.top == parent.bottom {
            return Some(((x, parent_bounds.top + parent_bounds.height), Side::Below));
        }
        if child.bottom == parent.top {
            return Some(((x, parent_bounds.top - child_size.1), Side::Above));
        }
    }
    None
}

// Mirrors the panel engine's Windows layout: the primary display sits at the origin in points,
// and every other display is placed next to one it touches, at its own scale, without overlap.
fn layout_monitors(monitors: &[Monitor]) -> Vec<(Monitor, DisplayBounds)> {
    let mut sorted: Vec<Monitor> = monitors.to_vec();
    sorted.sort_by_key(|m| (!m.primary, m.left, m.top, m.right, m.bottom));
    let Some(primary_scale) = sorted.first().map(scale_of) else {
        return Vec::new();
    };
    let mut bounds: Vec<DisplayBounds> = sorted
        .iter()
        .map(|m| {
            let scale = scale_of(m);
            DisplayBounds {
                left: m.left as f32 / primary_scale,
                top: m.top as f32 / primary_scale,
                width: (m.right - m.left) as f32 / scale,
                height: (m.bottom - m.top) as f32 / scale,
            }
        })
        .collect();
    let mut placed = vec![false; sorted.len()];
    if let Some(first) = placed.first_mut() {
        *first = true;
    }
    loop {
        let mut changed = false;
        for child in 1..sorted.len() {
            if placed[child] {
                continue;
            }
            let size = (bounds[child].width, bounds[child].height);
            let mut best: Option<(f32, (f32, f32))> = None;
            for parent in 0..sorted.len() {
                if !placed[parent] {
                    continue;
                }
                let Some((start, side)) =
                    adjacent(&sorted[parent], &bounds[parent], &sorted[child], size)
                else {
                    continue;
                };
                let mut origin = start;
                for _ in 0..sorted.len() {
                    let overlap = bounds.iter().enumerate().find_map(|(other, area)| {
                        let ox = (origin.0 + size.0).min(area.left + area.width)
                            - origin.0.max(area.left);
                        let oy = (origin.1 + size.1).min(area.top + area.height)
                            - origin.1.max(area.top);
                        (placed[other] && ox > 0.0 && oy > 0.0).then_some(*area)
                    });
                    let Some(area) = overlap else {
                        break;
                    };
                    match side {
                        Side::Right => origin.0 = area.left + area.width,
                        Side::Left => origin.0 = area.left - size.0,
                        Side::Below => origin.1 = area.top + area.height,
                        Side::Above => origin.1 = area.top - size.1,
                    }
                }
                let moved = (origin.0 - start.0).abs() + (origin.1 - start.1).abs();
                if best.is_none_or(|(least, _)| moved < least) {
                    best = Some((moved, origin));
                }
            }
            if let Some((_, origin)) = best {
                bounds[child].left = origin.0;
                bounds[child].top = origin.1;
                placed[child] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    sorted.into_iter().zip(bounds).collect()
}

pub fn logical_displays(monitors: &[Monitor]) -> Vec<DisplayBounds> {
    layout_monitors(monitors)
        .into_iter()
        .map(|(_, bounds)| bounds)
        .collect()
}

// Converts a physical-pixel window rectangle into screen points on the monitor holding most of it.
pub fn to_logical_rect(monitors: &[Monitor], rect: [f32; 4]) -> Option<[f32; 4]> {
    let laid = layout_monitors(monitors);
    let score = |m: &Monitor, b: &DisplayBounds| -> (f32, f32, bool) {
        let ox = (rect[2].min(b.left + b.width) - rect[0].max(b.left)).max(0.0);
        let oy = (rect[3].min(b.top + b.height) - rect[1].max(b.top)).max(0.0);
        let dx = (b.left - rect[0])
            .max(0.0)
            .max(rect[0] - (b.left + b.width));
        let dy = (b.top - rect[1]).max(0.0).max(rect[1] - (b.top + b.height));
        (ox * oy, -(dx * dx + dy * dy), m.primary)
    };
    let mut best: Option<(f32, f32, bool, usize)> = None;
    for (index, (monitor, bounds)) in laid.iter().enumerate() {
        let (area, near, primary) = score(monitor, bounds);
        let better = match best {
            None => true,
            Some((best_area, best_near, best_primary, _)) => area
                .total_cmp(&best_area)
                .then(near.total_cmp(&best_near))
                .then(primary.cmp(&best_primary))
                .is_gt(),
        };
        if better {
            best = Some((area, near, primary, index));
        }
    }
    let (monitor, bounds) = &laid[best?.3];
    let scale = scale_of(monitor);
    Some([
        bounds.left + (rect[0] - monitor.left as f32) / scale,
        bounds.top + (rect[1] - monitor.top as f32) / scale,
        bounds.left + (rect[2] - monitor.left as f32) / scale,
        bounds.top + (rect[3] - monitor.top as f32) / scale,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f32 = 8.0;
    const W: f32 = 680.0;
    const H: f32 = 390.0;

    fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect::new(left, top, right, bottom)
    }

    #[test]
    fn rect_reports_width_and_height() {
        let r = rect(-10.0, 20.0, 90.0, 220.0);
        assert_eq!(r.width(), 100.0);
        assert_eq!(r.height(), 200.0);
    }

    #[test]
    fn anchor_below_the_work_area_uses_the_bottom_edge() {
        let work = rect(0.0, 0.0, 1920.0, 1040.0);
        let anchor = rect(900.0, 1040.0, 1000.0, 1080.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (610.0, 642.0));
    }

    #[test]
    fn anchor_above_the_work_area_uses_the_top_edge() {
        let work = rect(0.0, 40.0, 1920.0, 1080.0);
        let anchor = rect(900.0, 0.0, 1000.0, 40.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (610.0, 48.0));
    }

    #[test]
    fn anchor_left_of_the_work_area_uses_the_left_edge() {
        let work = rect(40.0, 0.0, 1920.0, 1080.0);
        let anchor = rect(0.0, 500.0, 40.0, 600.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (48.0, 355.0));
    }

    #[test]
    fn anchor_right_of_the_work_area_uses_the_right_edge() {
        let work = rect(0.0, 0.0, 1880.0, 1080.0);
        let anchor = rect(1880.0, 500.0, 1920.0, 600.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (1192.0, 355.0));
    }

    #[test]
    fn narrow_work_area_clamps_to_the_available_edges() {
        let work = rect(0.0, 0.0, 500.0, 400.0);
        let anchor = rect(200.0, 400.0, 300.0, 440.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (8.0, 2.0));
    }

    #[test]
    fn negative_coordinates_are_clamped_in_the_same_space() {
        let work = rect(-1920.0, 0.0, 0.0, 1040.0);
        let anchor = rect(-960.0, 1040.0, -860.0, 1080.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (-1250.0, 642.0));
    }

    #[test]
    fn floating_anchor_prefers_below_then_above() {
        let work = rect(0.0, 0.0, 1920.0, 1080.0);
        let below = rect(500.0, 500.0, 600.0, 550.0);
        assert_eq!(anchor_origin(below, W, H, work, GAP), (210.0, 558.0));

        let above = rect(500.0, 900.0, 600.0, 950.0);
        assert_eq!(anchor_origin(above, W, H, work, GAP), (210.0, 502.0));
    }

    #[test]
    fn no_room_clamps_the_popup_to_the_work_area() {
        let work = rect(0.0, 0.0, 1920.0, 300.0);
        let anchor = rect(500.0, 100.0, 600.0, 150.0);
        assert_eq!(anchor_origin(anchor, W, H, work, GAP), (210.0, 0.0));
    }

    #[test]
    fn a_popup_wider_than_the_work_area_stays_inside_it() {
        let work = rect(0.0, 0.0, 100.0, 400.0);
        let anchor = rect(-40.0, 100.0, 0.0, 200.0);
        let (x, y) = anchor_origin(anchor, 680.0, 100.0, work, GAP);
        assert!(
            x >= work.left,
            "the left-edge branch must not push the popup off-screen: {x}"
        );
        assert_eq!((x, y), (0.0, 100.0));
    }

    #[test]
    fn fit_size_keeps_a_margin_and_minimum() {
        let work = rect(0.0, 0.0, 1280.0, 720.0);
        assert_eq!(fit_size(400.0, 720.0, work, 16.0, 200.0), (400.0, 688.0));
        assert_eq!(fit_size(400.0, 100.0, work, 16.0, 200.0), (400.0, 100.0));

        let tiny = rect(0.0, 0.0, 100.0, 100.0);
        assert_eq!(fit_size(400.0, 720.0, tiny, 16.0, 200.0), (200.0, 200.0));
    }

    fn monitor(left: i32, top: i32, right: i32, bottom: i32, scale: f32, primary: bool) -> Monitor {
        Monitor {
            left,
            top,
            right,
            bottom,
            scale,
            primary,
        }
    }

    #[test]
    fn a_denser_secondary_display_keeps_the_panel_engine_origin() {
        let monitors = [
            monitor(0, 0, 1920, 1080, 1.0, true),
            monitor(1920, 0, 5760, 2160, 2.0, false),
        ];
        let displays = logical_displays(&monitors);
        assert_eq!(displays.len(), 2);
        assert_eq!(
            displays[0],
            DisplayBounds {
                left: 0.0,
                top: 0.0,
                width: 1920.0,
                height: 1080.0
            }
        );
        assert_eq!(
            displays[1],
            DisplayBounds {
                left: 1920.0,
                top: 0.0,
                width: 1920.0,
                height: 1080.0
            }
        );
        let logical = to_logical_rect(&monitors, [2200.0, 120.0, 3200.0, 920.0]).unwrap();
        assert_eq!(logical, [2060.0, 60.0, 2560.0, 460.0]);
    }

    #[test]
    fn mixed_scales_on_every_side_compute_the_right_display_origin() {
        let primary = monitor(0, 0, 2880, 1620, 1.5, true);
        for (native, expected) in [
            (
                monitor(2880, 0, 4800, 1080, 1.0, false),
                DisplayBounds {
                    left: 1920.0,
                    top: 0.0,
                    width: 1920.0,
                    height: 1080.0,
                },
            ),
            (
                monitor(-2560, 0, 0, 1440, 2.0, false),
                DisplayBounds {
                    left: -1280.0,
                    top: 0.0,
                    width: 1280.0,
                    height: 720.0,
                },
            ),
            (
                monitor(0, 1620, 2880, 2700, 1.5, false),
                DisplayBounds {
                    left: 0.0,
                    top: 1080.0,
                    width: 1920.0,
                    height: 720.0,
                },
            ),
            (
                monitor(0, -1080, 1920, 0, 1.0, false),
                DisplayBounds {
                    left: 0.0,
                    top: -1080.0,
                    width: 1920.0,
                    height: 1080.0,
                },
            ),
        ] {
            let displays = logical_displays(&[primary, native]);
            assert_eq!(displays[1], expected, "{native:?}");
        }
    }

    #[test]
    fn a_rect_on_a_secondary_display_maps_onto_that_display() {
        let monitors = [
            monitor(0, 0, 1920, 1080, 1.0, true),
            monitor(1920, 0, 3200, 1080, 1.5, false),
        ];
        let displays = logical_displays(&monitors);
        let anchor = to_logical_rect(&monitors, [2400.0, 1040.0, 2500.0, 1080.0]).unwrap();
        let centre = ((anchor[0] + anchor[2]) * 0.5, (anchor[1] + anchor[3]) * 0.5);
        let target = displays[1];
        assert!(
            centre.0 >= target.left
                && centre.0 < target.left + target.width
                && centre.1 >= target.top
                && centre.1 < target.top + target.height,
            "the secondary anchor must land on the secondary display: {anchor:?}"
        );
        assert_eq!(anchor, [2240.0, 693.3333, 2306.6667, 720.0]);
    }

    #[test]
    fn displays_never_overlap_when_scales_differ() {
        let monitors = [
            monitor(0, 0, 1920, 1080, 1.0, true),
            monitor(1920, 0, 3840, 2160, 1.5, false),
            monitor(0, 1080, 1920, 2160, 2.0, false),
        ];
        let displays = logical_displays(&monitors);
        for (index, a) in displays.iter().enumerate() {
            for b in &displays[index + 1..] {
                let ox = (a.left + a.width).min(b.left + b.width) - a.left.max(b.left);
                let oy = (a.top + a.height).min(b.top + b.height) - a.top.max(b.top);
                assert!(!(ox > 0.0 && oy > 0.0), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn a_single_display_starts_at_the_origin() {
        let monitors = [monitor(0, 0, 2880, 1620, 1.5, true)];
        assert_eq!(
            logical_displays(&monitors),
            vec![DisplayBounds {
                left: 0.0,
                top: 0.0,
                width: 1920.0,
                height: 1080.0
            }]
        );
        assert_eq!(
            to_logical_rect(&monitors, [288.0, 162.0, 576.0, 324.0]),
            Some([192.0, 108.0, 384.0, 216.0])
        );
        assert_eq!(to_logical_rect(&[], [0.0, 0.0, 10.0, 10.0]), None);
    }
}
