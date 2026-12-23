//! History chart constants and label collision fitting.

pub(crate) use sysvitals_core::chart::{
    axis_labels, build_csv, data_runs, fit_axis_labels, fmt_date_time, format_ts_full,
    local_offset_at, points, query_buckets, trim_leading_gap, ChartPoint, TimeRange, VisibleQuery,
};

pub(crate) const REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3);

pub(crate) const X_TICK_COUNT: usize = 6;

pub(crate) const AXIS_LABEL_SIZE: f32 = crate::theme::CAPTION_SIZE;

pub(crate) const AXIS_LABEL_GAP: f32 = 6.0;

pub(crate) const Y_AXIS_MIN: f64 = 0.0;
pub(crate) const Y_AXIS_MAX: f64 = 100.0;
pub(crate) const Y_TICK_COUNT: usize = 6;
