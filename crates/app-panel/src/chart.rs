//! History chart constants and label collision fitting.

pub(crate) use sysvitals_core::chart::{
    axis_labels, build_csv, data_runs, fmt_date_time, format_ts_full, local_offset_at, points,
    query_buckets, trim_leading_gap, ChartPoint, TimeRange, VisibleQuery,
};

pub(crate) const REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3);

pub(crate) const X_TICK_COUNT: usize = 6;

pub(crate) const AXIS_LABEL_SIZE: f32 = 12.0;

pub(crate) const AXIS_LABEL_GAP: f32 = 6.0;

pub(crate) const Y_AXIS_MIN: f64 = 0.0;
pub(crate) const Y_AXIS_MAX: f64 = 100.0;
pub(crate) const Y_TICK_COUNT: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AxisAlign {
    Left,
    Center,
    Right,
}

// Alignment the axis gives a label: the first pins to the plot edge, the last
// to its right edge, the rest are centred.
pub(crate) fn axis_label_align(index: usize, count: usize) -> AxisAlign {
    if index == 0 {
        AxisAlign::Left
    } else if index + 1 == count {
        AxisAlign::Right
    } else {
        AxisAlign::Center
    }
}

// The horizontal span a label covers when drawn at `anchor`.
pub(crate) fn axis_label_box(anchor: f32, width: f32, align: AxisAlign) -> (f32, f32) {
    match align {
        AxisAlign::Right => (anchor - width, anchor),
        AxisAlign::Center => (anchor - width / 2.0, anchor + width / 2.0),
        AxisAlign::Left => (anchor, anchor + width),
    }
}

// Keeps the labels that fit side by side: one is dropped when its box would
// come closer than `gap` to the previously kept box.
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
    fn labels_are_dropped_instead_of_overlapping() {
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
        assert_eq!(axis_label_align(0, 4), AxisAlign::Left);
        assert_eq!(axis_label_align(1, 4), AxisAlign::Center);
        assert_eq!(axis_label_align(2, 4), AxisAlign::Center);
        assert_eq!(axis_label_align(3, 4), AxisAlign::Right);
        assert_eq!(axis_label_align(0, 1), AxisAlign::Left);
    }
}
