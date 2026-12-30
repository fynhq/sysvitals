//! History chart constants, sliding-window bounds and label collision fitting.

pub(crate) use sysvitals_core::chart::{
    axis_labels, build_csv, fit_axis_labels, fmt_date_time, format_ts_full, local_offset_at,
    points, query_buckets, smoothed_runs, trim_leading_gap, ChartPoint, TimeRange, VisibleQuery,
};

pub(crate) const SLIDE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

pub(crate) const DATA_RELOAD_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

pub(crate) const UPDATE_DURATION_MS: f32 = 300.0;

const LAG_BUCKETS: i64 = 2;
const LAG_SLACK_MS: i64 = 250;

// Live windows end behind the clock so the newest bucket is plotted before the sliding edge reaches it.
pub(crate) fn live_domain(range: TimeRange, now_ms: i64) -> [f64; 2] {
    let lag_ms = LAG_BUCKETS * range.bucket_secs() * 1000 + LAG_SLACK_MS;
    let to = (now_ms - lag_ms) as f64 / 1000.0;
    [to - range.seconds() as f64, to]
}

pub(crate) fn live_label(range: TimeRange, domain: [f64; 2]) -> VisibleQuery {
    VisibleQuery {
        from: domain[0].ceil() as i64,
        to: domain[1].floor() as i64,
        bucket: range.bucket_secs(),
    }
}

pub(crate) const X_TICK_COUNT: usize = 6;

pub(crate) const AXIS_LABEL_SIZE: f32 = crate::theme::CAPTION_SIZE;

pub(crate) const AXIS_LABEL_GAP: f32 = 6.0;

pub(crate) const Y_AXIS_MIN: f64 = 0.0;
pub(crate) const Y_AXIS_MAX: f64 = 100.0;
pub(crate) const Y_TICK_COUNT: usize = 6;

#[cfg(test)]
mod tests {
    use super::{live_domain, live_label, TimeRange};

    #[test]
    fn live_windows_end_two_buckets_and_a_slack_behind_the_clock() {
        let now_ms = 1_700_000_000_750;
        let domain = live_domain(TimeRange::Min5, now_ms);
        assert_eq!(domain, [1_699_999_696.5, 1_699_999_996.5]);
        let label = live_label(TimeRange::Min5, domain);
        assert_eq!(
            (label.from, label.to, label.bucket),
            (1_699_999_697, 1_699_999_996, 2)
        );
        assert_eq!(domain[1] - domain[0], 300.0);

        let hour = live_domain(TimeRange::Hour1, now_ms);
        assert_eq!(hour, [1_699_996_380.5, 1_699_999_980.5]);
        let label = live_label(TimeRange::Hour1, hour);
        assert_eq!(
            (label.from, label.to, label.bucket),
            (1_699_996_381, 1_699_999_980, 10)
        );
    }
}
