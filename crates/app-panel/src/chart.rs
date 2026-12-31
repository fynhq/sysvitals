//! History chart constants, sliding-window clock, transition timing and label collision fitting.

use std::time::Instant;

pub(crate) use sysvitals_core::chart::{
    axis_labels, build_csv, fit_axis_labels, fmt_date_time, format_ts_full, local_offset_at,
    points, query_buckets, sample_at, smoothed_runs, trim_leading_gap, ChartPoint, TimeRange,
    VisibleQuery,
};

pub(crate) const SLIDE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

pub(crate) const DATA_RELOAD_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

pub(crate) const UPDATE_DURATION_MS: f32 = 300.0;

pub(crate) const CHART_FPS: f32 = 60.0;

pub(crate) const RANGE_HOLD_MS: u64 = 500;

const RANGE_TRANSITION_BASE_MS: f64 = 250.0;
const RANGE_TRANSITION_STEP_MS: f64 = 30.0;
const RANGE_TRANSITION_MAX_MS: f64 = 420.0;

const LAG_BUCKETS: i64 = 2;
const LAG_SLACK_MS: i64 = 250;

pub(crate) fn live_lag_ms(bucket_secs: i64) -> i64 {
    LAG_BUCKETS * bucket_secs.max(1) * 1000 + LAG_SLACK_MS
}

// Live windows end behind the clock so the newest bucket is plotted before the sliding edge reaches it.
pub(crate) fn live_domain_ending(range: TimeRange, end_ms: f64) -> [f64; 2] {
    let to = end_ms / 1000.0;
    [to - range.seconds() as f64, to]
}

pub(crate) fn live_domain(range: TimeRange, now_ms: i64) -> [f64; 2] {
    live_domain_ending(range, (now_ms - live_lag_ms(range.bucket_secs())) as f64)
}

pub(crate) fn live_label(range: TimeRange, domain: [f64; 2]) -> VisibleQuery {
    VisibleQuery {
        from: domain[0].ceil() as i64,
        to: domain[1].floor() as i64,
        bucket: range.bucket_secs(),
    }
}

// Source-time clock: wall time at receipt anchors a 1x clock capped at the latest sample, so a stalled
// writer freezes the window with the newest reading still on the edge instead of sliding into blank.
#[derive(Clone, Copy)]
pub(crate) struct LiveClock {
    source_ms: f64,
    anchor: Instant,
    latest_ms: Option<i64>,
    interval_ms: Option<i64>,
}

impl LiveClock {
    pub(crate) fn new() -> Self {
        Self {
            source_ms: 0.0,
            anchor: Instant::now(),
            latest_ms: None,
            interval_ms: None,
        }
    }

    pub(crate) fn accept(&mut self, latest_ms: i64, bucket_secs: i64, wall_ms: i64, now: Instant) {
        self.source_ms = wall_ms as f64;
        self.anchor = now;
        self.latest_ms = Some(latest_ms);
        self.interval_ms = Some(bucket_secs.max(1) * 1000);
    }

    pub(crate) fn interval_ms(&self) -> Option<i64> {
        self.interval_ms
    }

    pub(crate) fn end_ms(&self, now: Instant) -> Option<f64> {
        let latest = self.latest_ms?;
        let interval = self.interval_ms?;
        let raw =
            self.source_ms + now.saturating_duration_since(self.anchor).as_secs_f64() * 1000.0;
        let lag = live_lag_ms(interval / 1000) as f64;
        Some(raw.min(latest as f64 + lag) - lag)
    }
}

pub(crate) fn range_transition_ms(from: [f64; 2], to: [f64; 2]) -> f32 {
    let was = (from[1] - from[0]).max(1.0);
    let will = (to[1] - to[0]).max(1.0);
    let doublings = (will / was).max(was / will).log2();
    let extra = (doublings * RANGE_TRANSITION_STEP_MS)
        .clamp(0.0, RANGE_TRANSITION_MAX_MS - RANGE_TRANSITION_BASE_MS);
    (RANGE_TRANSITION_BASE_MS + extra).clamp(RANGE_TRANSITION_BASE_MS, RANGE_TRANSITION_MAX_MS)
        as f32
}

// Crossfade: fades in between 10% and 85% of the transition, smoothly.
pub(crate) fn range_fade_in(t: f32) -> f32 {
    let t = ((t - 0.1) / 0.75).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// Maps a pixel `u` laid out in `layer`'s window to the screen during a linear-domain zoom:
// `screen = u * scale + offset * width`. `ease` is the eased transition progress (0..=1).
#[cfg(test)]
fn zoom_axis_affine(layer: [f64; 2], from: [f64; 2], to: [f64; 2], ease: f32) -> (f32, f32) {
    let e = f64::from(ease);
    let span_from = from[1] - from[0];
    let span_to = to[1] - to[0];
    let shown_from = from[0] + (to[0] - from[0]) * e;
    let shown_span = span_from + (span_to - span_from) * e;
    let layer_span = layer[1] - layer[0];
    let scale = (layer_span / shown_span) as f32;
    let offset = ((layer[0] - shown_from) / shown_span) as f32;
    (scale, offset)
}

pub(crate) const X_TICK_COUNT: usize = 6;

pub(crate) const AXIS_LABEL_SIZE: f32 = crate::theme::CAPTION_SIZE;

pub(crate) const AXIS_LABEL_GAP: f32 = 6.0;

pub(crate) const Y_AXIS_MIN: f64 = 0.0;
pub(crate) const Y_AXIS_MAX: f64 = 100.0;
pub(crate) const Y_TICK_COUNT: usize = 6;

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{
        live_domain, live_label, range_fade_in, range_transition_ms, zoom_axis_affine, LiveClock,
        TimeRange,
    };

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

    #[test]
    fn live_clock_waits_for_data_then_advances_one_for_one_and_freezes_at_latest() {
        let t0 = Instant::now();
        let mut clock = LiveClock::new();
        assert!(clock.end_ms(t0).is_none());
        clock.accept(100_000, 2, 101_000, t0);
        assert_eq!(clock.end_ms(t0), Some(96_750.0));
        assert_eq!(clock.end_ms(t0 + Duration::from_secs(1)), Some(97_750.0));
        assert_eq!(
            clock.end_ms(t0 + Duration::from_millis(3_250)),
            Some(100_000.0)
        );
        assert_eq!(clock.end_ms(t0 + Duration::from_secs(30)), Some(100_000.0));
    }

    #[test]
    fn live_clock_accepts_a_new_bucket_without_a_jump() {
        let t0 = Instant::now();
        let mut clock = LiveClock::new();
        clock.accept(98_000, 2, 100_000, t0);
        let before = clock.end_ms(t0 + Duration::from_secs(2)).expect("end");
        clock.accept(100_000, 2, 102_000, t0 + Duration::from_secs(2));
        let after = clock.end_ms(t0 + Duration::from_secs(2)).expect("end");
        assert!((after - before).abs() < 0.001);
    }

    #[test]
    fn range_transitions_grow_by_thirty_ms_per_doubling_and_cap() {
        assert_eq!(range_transition_ms([0.0, 300.0], [0.0, 300.0]), 250.0);
        let hour = range_transition_ms([0.0, 300.0], [0.0, 3600.0]);
        assert!((hour - (250.0 + 30.0 * 12.0_f64.log2()) as f32).abs() < 0.01);
        assert_eq!(range_transition_ms([0.0, 300.0], [0.0, 2_592_000.0]), 420.0);
    }

    #[test]
    fn range_fade_in_runs_between_ten_and_eighty_five_percent() {
        assert_eq!(range_fade_in(0.0), 0.0);
        assert_eq!(range_fade_in(0.1), 0.0);
        assert!((range_fade_in(0.475) - 0.5).abs() < 0.001);
        assert_eq!(range_fade_in(0.85), 1.0);
        assert_eq!(range_fade_in(1.0), 1.0);
    }

    #[test]
    fn zoom_affine_is_identity_at_both_ends_and_agrees_across_layers() {
        let from = [100.0, 400.0];
        let to = [100.0, 3_700.0];
        let width = 612.0_f32;
        let (scale, offset) = zoom_axis_affine(from, from, to, 0.0);
        assert!((scale - 1.0).abs() < 1e-6 && offset.abs() < 1e-6);
        let (scale, offset) = zoom_axis_affine(to, from, to, 1.0);
        assert!((scale - 1.0).abs() < 1e-6 && offset.abs() < 1e-6);

        for ease in [0.25_f32, 0.5, 0.8] {
            let ts = 250.0_f64;
            let u_from = ((ts - from[0]) / (from[1] - from[0]) * f64::from(width)) as f32;
            let u_to = ((ts - to[0]) / (to[1] - to[0]) * f64::from(width)) as f32;
            let (scale_from, offset_from) = zoom_axis_affine(from, from, to, ease);
            let (scale_to, offset_to) = zoom_axis_affine(to, from, to, ease);
            let old_x = u_from * scale_from + offset_from * width;
            let new_x = u_to * scale_to + offset_to * width;
            assert!(
                (old_x - new_x).abs() < 0.01,
                "ease {ease}: {old_x} vs {new_x}"
            );
        }
    }
}
