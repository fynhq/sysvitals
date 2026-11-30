//! History chart constants, palette, and display tuning.

use std::time::Duration;

use gpui_kit::{hsla, Hsla, TextAlign};

pub(crate) use sysvitals_core::chart::{
    axis_labels, build_csv, data_runs, fmt_date_time, format_ts_full, local_offset_at, points,
    query_buckets, should_animate_live_refresh, trim_leading_gap, ChartPoint, TimeRange,
    VisibleQuery,
};

pub(crate) const REFRESH_INTERVAL: Duration = Duration::from_secs(3);

pub(crate) const SERIES_DRAW: Duration = Duration::from_millis(360);

pub(crate) const SERIES_REFRESH: Duration = Duration::from_millis(280);

pub(crate) const X_TICK_COUNT: usize = 6;

pub(crate) const AXIS_LABEL_SIZE: f32 = 12.0;

pub(crate) const AXIS_LABEL_GAP: f32 = 6.0;

pub(crate) const X_AXIS_STRIP_H: f32 = 18.0;

pub(crate) const X_AXIS_GUTTER: f32 = 32.0;

pub(crate) const Y_AXIS_MIN: f64 = 0.0;
pub(crate) const Y_AXIS_MAX: f64 = 100.0;
pub(crate) const Y_TICK_COUNT: usize = 6;

pub(crate) const CPU_HUE: f32 = 210.0;
pub(crate) const MEM_HUE: f32 = 150.0;

// Light-mode strokes keep >=3:1 non-text contrast; dark mode keeps the brighter values.
pub(crate) fn cpu_color(dark: bool) -> Hsla {
    hsla(CPU_HUE / 360.0, 0.8, if dark { 0.55 } else { 0.45 }, 1.0)
}

pub(crate) fn mem_color(dark: bool) -> Hsla {
    hsla(MEM_HUE / 360.0, 0.7, if dark { 0.45 } else { 0.32 }, 1.0)
}

pub(crate) fn transparent_color() -> Hsla {
    hsla(0.0, 0.0, 0.0, 0.0)
}

/// Alignment the painter gives an axis label: the first pins to the plot edge,
/// the last to its right edge, the rest are centred.
pub(crate) fn axis_label_align(index: usize, count: usize) -> TextAlign {
    if index == 0 {
        TextAlign::Left
    } else if index + 1 == count {
        TextAlign::Right
    } else {
        TextAlign::Center
    }
}

/// The horizontal span a label covers when the painter draws it at `anchor`.
pub(crate) fn axis_label_box(anchor: f32, width: f32, align: TextAlign) -> (f32, f32) {
    match align {
        TextAlign::Right => (anchor - width, anchor),
        TextAlign::Center => (anchor - width / 2.0, anchor + width / 2.0),
        _ => (anchor, anchor + width),
    }
}

/// Keeps the labels that fit side by side: one is dropped when its box would
/// come closer than `gap` to the previously kept box. Flooring can place two
/// ticks almost on top of each other (a start trimmed off the label grid), so
/// neighbours must be checked against their measured widths. Labels are dropped
/// rather than nudged because each one names one specific time.
pub(crate) fn fit_axis_labels(anchors: &[f32], widths: &[f32], gap: f32) -> Vec<bool> {
    debug_assert_eq!(anchors.len(), widths.len(), "one width per label");
    let mut kept = Vec::with_capacity(anchors.len());
    let mut last_right = f32::NEG_INFINITY;
    for (index, (&anchor, &width)) in anchors.iter().zip(widths).enumerate() {
        let (left, right) = axis_label_box(anchor, width, axis_label_align(index, anchors.len()));
        let fits = left >= last_right + gap;
        kept.push(fits);
        if fits {
            last_right = right;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_mode_strokes_are_darker_than_dark_mode() {
        assert!(cpu_color(false).l < cpu_color(true).l);
        assert!(mem_color(false).l < mem_color(true).l);
    }

    #[test]
    fn labels_are_dropped_instead_of_overlapping() {
        // A 5-minute window whose trimmed start sits off the label grid: the
        // second tick floors back to a tenth of the axis, where its centred
        // box (61..97) runs into the date-stamped first label pinned left.
        let anchors = [0.0, 79.0, 237.0, 395.0, 553.0, 711.0];
        let widths = [78.0, 36.0, 36.0, 36.0, 36.0, 36.0];
        assert_eq!(
            fit_axis_labels(&anchors, &widths, AXIS_LABEL_GAP),
            [true, false, true, true, true, true]
        );
    }

    #[test]
    fn a_floored_last_label_is_dropped_when_it_reaches_back() {
        let anchors = [0.0, 300.0, 600.0, 900.0, 930.0];
        let widths = [78.0, 36.0, 36.0, 36.0, 36.0];
        // The right-aligned last label starts at 894, inside the previous box.
        assert_eq!(
            fit_axis_labels(&anchors, &widths, AXIS_LABEL_GAP),
            [true, true, true, true, false]
        );
    }

    #[test]
    fn a_measured_gap_is_not_a_collision() {
        let anchors = [0.0, 78.0, 200.0];
        let widths = [40.0, 40.0, 40.0];
        assert_eq!(fit_axis_labels(&anchors, &widths, 18.0), [true, true, true]);
        assert!(!fit_axis_labels(&anchors, &widths, 18.1)[1]);
    }

    #[test]
    fn label_alignment_pins_the_edges() {
        assert_eq!(axis_label_align(0, 4), TextAlign::Left);
        assert_eq!(axis_label_align(1, 4), TextAlign::Center);
        assert_eq!(axis_label_align(2, 4), TextAlign::Center);
        assert_eq!(axis_label_align(3, 4), TextAlign::Right);
        assert_eq!(axis_label_align(0, 1), TextAlign::Left);
    }
}
