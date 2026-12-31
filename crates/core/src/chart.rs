//! Pure history-chart ranges, buckets, and axis logic.

use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

use crate::i18n::{t, Language};
use crate::store::{floor_to_grid, Bucket, Store};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeRange {
    Min5,
    Hour1,
    Day1,
    Month1,
}

impl TimeRange {
    pub const ALL: [TimeRange; 4] = [
        TimeRange::Min5,
        TimeRange::Hour1,
        TimeRange::Day1,
        TimeRange::Month1,
    ];

    pub fn seconds(self) -> i64 {
        match self {
            TimeRange::Min5 => 300,
            TimeRange::Hour1 => 3600,
            TimeRange::Day1 => 86_400,
            TimeRange::Month1 => 2_592_000,
        }
    }

    pub fn bucket_secs(self) -> i64 {
        match self {
            TimeRange::Min5 => 2,
            TimeRange::Hour1 => 10,
            TimeRange::Day1 => 120,
            TimeRange::Month1 => 3600,
        }
    }

    // Axis labels use a clean wall-clock step at local time; the curve keeps the finer bucket step.
    pub fn label_step_secs(self) -> i64 {
        match self {
            TimeRange::Min5 => 60,
            TimeRange::Hour1 => 600,
            TimeRange::Day1 => 7_200,
            TimeRange::Month1 => 432_000,
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            TimeRange::Min5 => t(lang, "chart.range.5m"),
            TimeRange::Hour1 => t(lang, "chart.range.1h"),
            TimeRange::Day1 => t(lang, "chart.range.1d"),
            TimeRange::Month1 => t(lang, "chart.range.1mo"),
        }
    }

    pub fn auto_refresh(self) -> bool {
        matches!(self, TimeRange::Min5 | TimeRange::Hour1)
    }
}

#[derive(Debug, Clone)]
pub struct ChartPoint {
    pub ts: i64,
    pub cpu: f64,
    pub mem: f64,
    pub has_data: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotPoint {
    pub ts: f64,
    pub cpu: f64,
    pub mem: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct VisibleQuery {
    pub from: i64,
    pub to: i64,
    pub bucket: i64,
}

pub fn points(query: VisibleQuery, buckets: &[Bucket]) -> Vec<ChartPoint> {
    let Some(first) = buckets.first().copied() else {
        return Vec::new();
    };
    let bucket = query.bucket.max(1);
    debug_assert!(
        (first.ts - query.from).rem_euclid(bucket) == 0,
        "query.from {} is off the bucket grid of {}",
        query.from,
        first.ts
    );
    let mut last = first;
    let mut points = Vec::new();
    let mut index = 0;
    let mut ts = query.from;
    while ts <= query.to {
        // `buckets` arrives ordered by ts, so a merge cursor replaces the per-call hash map.
        while index < buckets.len() && buckets[index].ts < ts {
            index += 1;
        }
        if index < buckets.len() && buckets[index].ts == ts {
            let mut current = buckets[index];
            index += 1;
            while index < buckets.len() && buckets[index].ts == ts {
                current = buckets[index];
                index += 1;
            }
            last = current;
            points.push(ChartPoint {
                ts,
                cpu: current.cpu,
                mem: current.mem,
                has_data: true,
            });
        } else {
            points.push(ChartPoint {
                ts,
                cpu: last.cpu,
                mem: last.mem,
                has_data: false,
            });
        }
        ts = match ts.checked_add(bucket) {
            Some(next) => next,
            None => break,
        };
    }
    points
}

pub fn data_runs(points: &[ChartPoint]) -> Vec<std::ops::Range<usize>> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (index, point) in points.iter().enumerate() {
        if point.has_data {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(first) = start.take() {
            runs.push(first..index);
        }
    }
    if let Some(first) = start {
        runs.push(first..points.len());
    }
    runs
}

fn hermite(y0: f64, m0: f64, y1: f64, m1: f64, h: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    (2.0 * t3 - 3.0 * t2 + 1.0) * y0
        + (t3 - 2.0 * t2 + t) * h * m0
        + (-2.0 * t3 + 3.0 * t2) * y1
        + (t3 - t2) * h * m1
}

// Fritsch-Carlson monotone cubic tangents (PCHIP): zero at extrema and weighted harmonic
// means where adjacent slopes share a sign, so the curve stays within adjacent point values.
fn monotone_tangents(xs: &[f64], ys: &[f64]) -> Vec<f64> {
    let n = xs.len();
    let mut d = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let h = xs[i + 1] - xs[i];
        d.push(if h > 0.0 {
            (ys[i + 1] - ys[i]) / h
        } else {
            0.0
        });
    }
    if n == 2 {
        return vec![d[0], d[0]];
    }
    let mut m = vec![0.0; n];
    for i in 1..n - 1 {
        let (d0, d1) = (d[i - 1], d[i]);
        if d0 * d1 > 0.0 {
            let h0 = xs[i] - xs[i - 1];
            let h1 = xs[i + 1] - xs[i];
            let w1 = 2.0 * h1 + h0;
            let w2 = h1 + 2.0 * h0;
            m[i] = (w1 + w2) / (w1 / d0 + w2 / d1);
        }
    }
    let endpoint = |h0: f64, h1: f64, d0: f64, d1: f64| -> f64 {
        let m = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
        if m * d0 <= 0.0 {
            0.0
        } else if d0 * d1 < 0.0 && m.abs() > 3.0 * d0.abs() {
            3.0 * d0
        } else {
            m
        }
    };
    m[0] = endpoint(xs[1] - xs[0], xs[2] - xs[1], d[0], d[1]);
    let last = n - 1;
    m[last] = endpoint(
        xs[last] - xs[last - 1],
        xs[last - 1] - xs[last - 2],
        d[n - 2],
        d[n - 3],
    );
    m
}

fn clip_polyline(run: &[PlotPoint], from: f64, to: f64) -> Vec<PlotPoint> {
    let mut clipped = Vec::with_capacity(run.len() + 2);
    let first_inside = run.partition_point(|point| point.ts < from);
    if first_inside > 0 && run[first_inside].ts > from {
        let (a, b) = (&run[first_inside - 1], &run[first_inside]);
        let f = (from - a.ts) / (b.ts - a.ts);
        clipped.push(PlotPoint {
            ts: from,
            cpu: a.cpu + (b.cpu - a.cpu) * f,
            mem: a.mem + (b.mem - a.mem) * f,
        });
    }
    let last_inside = run.partition_point(|point| point.ts <= to);
    for point in &run[first_inside..last_inside] {
        clipped.push(*point);
    }
    if last_inside > 0 && last_inside < run.len() && run[last_inside - 1].ts < to {
        let (a, b) = (&run[last_inside - 1], &run[last_inside]);
        let f = (to - a.ts) / (b.ts - a.ts);
        clipped.push(PlotPoint {
            ts: to,
            cpu: a.cpu + (b.cpu - a.cpu) * f,
            mem: a.mem + (b.mem - a.mem) * f,
        });
    }
    clipped
}

// Real runs joined by monotone cubic Hermite segments, subdivided four times per bucket and
// clamped to 0..100, then clipped to the shown window; gaps stay gaps and short runs drop.
pub fn smoothed_runs(points: &[ChartPoint], from: f64, to: f64) -> Vec<Vec<PlotPoint>> {
    const SUBDIVISIONS: usize = 4;
    if from.is_nan() || to.is_nan() || to < from {
        return Vec::new();
    }
    let mut out = Vec::new();
    for range in data_runs(points) {
        let run = &points[range];
        if run.len() < 2 {
            continue;
        }
        if (run[run.len() - 1].ts as f64) < from || (run[0].ts as f64) > to {
            continue;
        }
        let xs: Vec<f64> = run.iter().map(|point| point.ts as f64).collect();
        let cpu: Vec<f64> = run.iter().map(|point| point.cpu).collect();
        let mem: Vec<f64> = run.iter().map(|point| point.mem).collect();
        let (cpu_m, mem_m) = (monotone_tangents(&xs, &cpu), monotone_tangents(&xs, &mem));
        let mut dense = Vec::with_capacity((run.len() - 1) * SUBDIVISIONS + 1);
        for i in 0..run.len() - 1 {
            let h = xs[i + 1] - xs[i];
            for step in 0..SUBDIVISIONS {
                let t = step as f64 / SUBDIVISIONS as f64;
                dense.push(PlotPoint {
                    ts: xs[i] + t * h,
                    cpu: hermite(cpu[i], cpu_m[i], cpu[i + 1], cpu_m[i + 1], h, t)
                        .clamp(0.0, 100.0),
                    mem: hermite(mem[i], mem_m[i], mem[i + 1], mem_m[i + 1], h, t)
                        .clamp(0.0, 100.0),
                });
            }
        }
        let last = run.len() - 1;
        dense.push(PlotPoint {
            ts: xs[last],
            cpu: cpu[last].clamp(0.0, 100.0),
            mem: mem[last].clamp(0.0, 100.0),
        });
        let clipped = clip_polyline(&dense, from, to);
        if clipped.len() >= 2 {
            out.push(clipped);
        }
    }
    out
}

// The curve value at `t` inside the shown window: the same monotone cubic the lines draw; gaps and
// single-point runs have no curve.
pub fn sample_at(points: &[ChartPoint], from: f64, to: f64, t: f64) -> Option<(f64, f64)> {
    if !t.is_finite() || !from.is_finite() || !to.is_finite() || t < from || t > to {
        return None;
    }
    for range in data_runs(points) {
        let run = &points[range];
        if run.len() < 2 {
            continue;
        }
        let start = run[0].ts as f64;
        let end = run[run.len() - 1].ts as f64;
        if t < start || t > end {
            continue;
        }
        let xs: Vec<f64> = run.iter().map(|point| point.ts as f64).collect();
        let cpu: Vec<f64> = run.iter().map(|point| point.cpu).collect();
        let mem: Vec<f64> = run.iter().map(|point| point.mem).collect();
        let (cpu_m, mem_m) = (monotone_tangents(&xs, &cpu), monotone_tangents(&xs, &mem));
        let index = xs
            .partition_point(|&x| x < t)
            .saturating_sub(1)
            .min(xs.len() - 2);
        let h = xs[index + 1] - xs[index];
        if h <= 0.0 {
            continue;
        }
        let u = ((t - xs[index]) / h).clamp(0.0, 1.0);
        let cpu_value = hermite(
            cpu[index],
            cpu_m[index],
            cpu[index + 1],
            cpu_m[index + 1],
            h,
            u,
        )
        .clamp(0.0, 100.0);
        let mem_value = hermite(
            mem[index],
            mem_m[index],
            mem[index + 1],
            mem_m[index + 1],
            h,
            u,
        )
        .clamp(0.0, 100.0);
        return Some((cpu_value, mem_value));
    }
    None
}

// The curve starts at the first real bucket instead of padding leading empty slots.
pub fn trim_leading_gap(query: &mut VisibleQuery, buckets: &[Bucket]) {
    if let Some(first) = buckets.first() {
        query.from = query.from.max(first.ts);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisAlign {
    Left,
    Center,
    Right,
}

pub fn axis_label_align(index: usize, count: usize) -> AxisAlign {
    if index == 0 {
        AxisAlign::Left
    } else if index + 1 == count {
        AxisAlign::Right
    } else {
        AxisAlign::Center
    }
}

pub fn axis_label_box(anchor: f32, width: f32, align: AxisAlign) -> (f32, f32) {
    match align {
        AxisAlign::Right => (anchor - width, anchor),
        AxisAlign::Center => (anchor - width / 2.0, anchor + width / 2.0),
        AxisAlign::Left => (anchor, anchor + width),
    }
}

// Anchors and widths are in the same unit (pixels across the plot area), sorted by anchor.
pub fn fit_axis_labels(anchors: &[f32], widths: &[f32], gap: f32) -> Vec<bool> {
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

pub fn axis_labels(
    range: TimeRange,
    query: VisibleQuery,
    buckets: &[Bucket],
    tick_count: usize,
) -> Vec<(f32, String)> {
    axis_labels_with_offset(range, query, buckets, tick_count, local_offset_at)
}

fn ceil_to_grid(ts: i64, step: i64, offset: i64) -> i64 {
    let floored = floor_to_grid(ts, step, offset);
    if floored == ts {
        ts
    } else {
        floored.saturating_add(step.max(1))
    }
}

fn grid_timestamps<F>(query: VisibleQuery, step: i64, offset_at: &F) -> Vec<i64>
where
    F: Fn(i64) -> i64,
{
    let step = step.max(1);
    let mut grid = Vec::new();
    let mut ts = ceil_to_grid(query.from, step, offset_at(query.from));
    let mut prev: Option<i64> = None;
    while ts <= query.to {
        let aligned = floor_to_grid(ts, step, offset_at(ts));
        if aligned != ts {
            let after_prev = prev.is_none_or(|previous| aligned > previous);
            ts = if after_prev && aligned >= query.from {
                aligned
            } else {
                aligned.saturating_add(step)
            };
            continue;
        }
        grid.push(ts);
        prev = Some(ts);
        ts = match ts.checked_add(step) {
            Some(next) => next,
            None => break,
        };
    }
    grid
}

// Enumerate the real grid timestamps inside the window; a label floored outside the window must never borrow the window start's position.
fn axis_labels_with_offset<F>(
    range: TimeRange,
    query: VisibleQuery,
    buckets: &[Bucket],
    tick_count: usize,
    offset_at: F,
) -> Vec<(f32, String)>
where
    F: Fn(i64) -> i64,
{
    if buckets.is_empty() || query.to <= query.from || tick_count == 0 {
        return Vec::new();
    }
    let grid = grid_timestamps(query, range.label_step_secs(), &offset_at);
    if grid.is_empty() {
        return Vec::new();
    }
    let last = grid.len() - 1;
    let selected: Vec<i64> = if tick_count == 1 {
        vec![grid[grid.len() / 2]]
    } else if grid.len() <= tick_count {
        grid
    } else {
        let span_ticks = (tick_count - 1) as i64;
        let half = span_ticks / 2;
        (0..tick_count)
            .map(|k| grid[((k as i64 * last as i64 + half) / span_ticks) as usize])
            .collect()
    };
    let month_view = range == TimeRange::Month1;
    let span = (query.to - query.from) as f64;
    let mut labels = Vec::new();
    let mut prev_day: Option<String> = None;
    let mut last_shown: Option<String> = None;
    for ts in selected {
        let offset = offset_at(ts);
        let day = day_of_at(ts, offset);
        let crosses = prev_day.as_ref().is_some_and(|previous| *previous != day);
        let text = if month_view {
            fmt_date_at(ts, offset)
        } else if crosses {
            fmt_date_time_at(ts, offset)
        } else {
            fmt_time_at(ts, offset)
        };
        prev_day = Some(day);
        if last_shown.as_deref() == Some(text.as_str()) {
            continue;
        }
        last_shown = Some(text.clone());
        let position = (((ts - query.from) as f64 / span) as f32).clamp(0.0, 1.0);
        labels.push((position, text));
    }
    labels
}

pub fn build_csv(buckets: &[Bucket], lang: Language) -> String {
    build_csv_with_offset(buckets, lang, local_offset_at)
}

fn build_csv_with_offset<F>(buckets: &[Bucket], lang: Language, offset_at: F) -> String
where
    F: Fn(i64) -> i64,
{
    let mut csv = String::from("\u{FEFF}");
    let header = format!(
        "{}\t{}\t{}",
        t(lang, "csv.header.timestamp"),
        t(lang, "csv.header.cpu"),
        t(lang, "csv.header.mem")
    );
    csv.push_str(&header);
    csv.push('\n');
    for bucket in buckets {
        let ts_str = format_ts_full_at(bucket.ts, offset_at(bucket.ts));
        csv.push_str(&format!("{ts_str}\t{:.1}\t{:.1}\n", bucket.cpu, bucket.mem));
    }
    csv
}

pub fn local_offset_at(ts: i64) -> i64 {
    Timestamp::from_second(ts)
        .map(|ts| i64::from(TimeZone::system().to_offset(ts).seconds()))
        .unwrap_or(0)
}

pub fn fmt_date_time(ts: i64) -> String {
    fmt_date_time_at(ts, local_offset_at(ts))
}

pub fn format_ts_full(ts: i64) -> String {
    format_ts_full_at(ts, local_offset_at(ts))
}

pub fn query_buckets(store: &Store, query: VisibleQuery) -> Result<Vec<Bucket>, String> {
    store
        .buckets_offset(
            query.from,
            query.to,
            query.bucket,
            local_offset_at(query.from),
        )
        .map_err(|e| e.to_string())
}

fn fixed_datetime(ts: i64, offset_secs: i64) -> Option<ZonedDateTime> {
    let offset = Offset::from_seconds(offset_secs as i32).ok()?;
    Timestamp::from_second(ts)
        .ok()
        .map(|ts| ts.to_zoned_datetime(offset.to_time_zone()))
}

fn fmt_time_at(ts: i64, offset: i64) -> String {
    fixed_datetime(ts, offset)
        .map(|dt| dt.strftime("%H:%M").to_string())
        .unwrap_or_default()
}

fn fmt_date_at(ts: i64, offset: i64) -> String {
    fixed_datetime(ts, offset)
        .map(|dt| dt.strftime("%m-%d").to_string())
        .unwrap_or_default()
}

fn fmt_date_time_at(ts: i64, offset: i64) -> String {
    fixed_datetime(ts, offset)
        .map(|dt| dt.strftime("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn day_of_at(ts: i64, offset: i64) -> String {
    fixed_datetime(ts, offset)
        .map(|dt| dt.strftime("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn format_ts_full_at(ts: i64, offset: i64) -> String {
    fixed_datetime(ts, offset)
        .map(|dt| dt.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket(ts: i64, cpu: f64, mem: f64) -> Bucket {
        Bucket { ts, cpu, mem }
    }

    #[test]
    fn time_ranges_match_their_grids() {
        for (range, seconds, bucket_secs, label_step) in [
            (TimeRange::Min5, 300, 2, 60),
            (TimeRange::Hour1, 3600, 10, 600),
            (TimeRange::Day1, 86_400, 120, 7_200),
            (TimeRange::Month1, 2_592_000, 3600, 432_000),
        ] {
            assert_eq!(range.seconds(), seconds);
            assert_eq!(range.bucket_secs(), bucket_secs);
            assert_eq!(range.label_step_secs(), label_step);
        }
        assert_eq!(TimeRange::ALL.len(), 4);
        assert!(TimeRange::Min5.auto_refresh());
        assert!(TimeRange::Hour1.auto_refresh());
        assert!(!TimeRange::Day1.auto_refresh());
        assert!(!TimeRange::Month1.auto_refresh());
        assert_eq!(TimeRange::Hour1.label(Language::En), "1 hour");
    }

    #[test]
    fn points_fill_missing_slots_with_the_previous_real_value() {
        let buckets = vec![
            bucket(0, 10.0, 20.0),
            bucket(20, 30.0, 40.0),
            bucket(40, 50.0, 60.0),
        ];
        let query = VisibleQuery {
            from: 0,
            to: 40,
            bucket: 10,
        };
        let points = points(query, &buckets);
        assert_eq!(points.len(), 5);
        assert_eq!(points[0].ts, 0);
        assert!(points[0].has_data);
        assert_eq!(points[0].cpu, 10.0);
        assert_eq!(points[1].ts, 10);
        assert!(!points[1].has_data);
        assert_eq!(points[1].cpu, 10.0);
        assert_eq!(points[1].mem, 20.0);
        assert_eq!(points[2].ts, 20);
        assert!(points[2].has_data);
        assert_eq!(points[2].cpu, 30.0);
        assert_eq!(points[3].ts, 30);
        assert!(!points[3].has_data);
        assert_eq!(points[3].cpu, 30.0);
        assert_eq!(points[4].ts, 40);
        assert!(points[4].has_data);
        assert_eq!(points[4].cpu, 50.0);
    }

    #[test]
    fn points_are_empty_without_data() {
        let query = VisibleQuery {
            from: 0,
            to: 40,
            bucket: 10,
        };
        assert!(points(query, &[]).is_empty());
    }

    #[test]
    fn data_runs_split_at_padded_slots() {
        let query = VisibleQuery {
            from: 0,
            to: 40,
            bucket: 10,
        };
        let points = points(query, &[bucket(10, 10.0, 20.0), bucket(30, 30.0, 40.0)]);
        assert_eq!(data_runs(&points), vec![1..2, 3..4]);
        assert!(data_runs(&[]).is_empty());
        assert!(data_runs(&points[..1]).is_empty());
    }

    #[test]
    fn smoothed_runs_interpolate_monotonically_and_keep_gaps() {
        let query = VisibleQuery {
            from: 0,
            to: 60,
            bucket: 10,
        };
        let buckets = vec![
            bucket(0, 0.0, 10.0),
            bucket(10, 10.0, 20.0),
            bucket(20, 20.0, 30.0),
            bucket(40, 40.0, 50.0),
            bucket(50, 50.0, 60.0),
        ];
        let points = points(query, &buckets);
        let runs = smoothed_runs(&points, 5.0, 45.0);
        assert_eq!(runs.len(), 2);
        let first = &runs[0];
        assert!((first[0].ts - 5.0).abs() < 1e-9);
        assert!((first[0].cpu - 5.0).abs() < 1e-6);
        assert!((first[0].mem - 15.0).abs() < 1e-6);
        assert!((first.last().unwrap().ts - 20.0).abs() < 1e-9);
        assert!((first.last().unwrap().cpu - 20.0).abs() < 1e-6);
        assert!(first.iter().any(|point| point.ts > 10.0 && point.ts < 20.0));
        assert!(first.windows(2).all(|pair| pair[0].ts < pair[1].ts));
        let second = &runs[1];
        assert!((second[0].ts - 40.0).abs() < 1e-9);
        assert!((second.last().unwrap().ts - 45.0).abs() < 1e-9);
        assert!((second.last().unwrap().cpu - 45.0).abs() < 1e-6);
        assert!((second.last().unwrap().mem - 55.0).abs() < 1e-6);
        assert!(runs
            .iter()
            .flatten()
            .all(|point| point.ts < 21.0 || point.ts > 39.0));
    }

    #[test]
    fn sample_at_interpolates_inside_runs_and_returns_none_in_gaps() {
        let query = VisibleQuery {
            from: 0,
            to: 60,
            bucket: 10,
        };
        let buckets = vec![
            bucket(0, 0.0, 10.0),
            bucket(10, 10.0, 20.0),
            bucket(20, 20.0, 30.0),
            bucket(40, 40.0, 50.0),
            bucket(50, 50.0, 60.0),
        ];
        let points = points(query, &buckets);
        let at_knot = sample_at(&points, 5.0, 45.0, 10.0).expect("knot");
        assert!((at_knot.0 - 10.0).abs() < 1e-6);
        assert!((at_knot.1 - 20.0).abs() < 1e-6);
        let middle = sample_at(&points, 5.0, 45.0, 15.0).expect("between");
        assert!(middle.0 > 10.0 && middle.0 < 20.0);
        assert!(middle.1 > 20.0 && middle.1 < 30.0);
        assert!(sample_at(&points, 5.0, 45.0, 30.0).is_none());
        assert!(sample_at(&points, 5.0, 45.0, 4.0).is_none());
        assert!(sample_at(&points, 5.0, 45.0, 46.0).is_none());
        assert!(sample_at(&points[..1], 0.0, 10.0, 5.0).is_none());
    }

    #[test]
    fn smoothed_runs_round_curves_without_overshooting() {
        let query = VisibleQuery {
            from: 0,
            to: 30,
            bucket: 10,
        };
        let buckets = vec![
            bucket(0, 10.0, 10.0),
            bucket(10, 90.0, 90.0),
            bucket(20, 20.0, 20.0),
            bucket(30, 50.0, 50.0),
        ];
        let samples = points(query, &buckets);
        let runs = smoothed_runs(&samples, 0.0, 30.0);
        assert_eq!(runs.len(), 1);
        let run = &runs[0];
        assert!(run.iter().all(|point| {
            point.cpu >= 10.0 && point.cpu <= 90.0 && (point.cpu - point.mem).abs() < 1e-12
        }));
        let levels: [f64; 4] = [10.0, 90.0, 20.0, 50.0];
        for point in run {
            let segment = ((point.ts / 10.0).floor() as usize).min(2);
            let (low, high) = (
                levels[segment].min(levels[segment + 1]),
                levels[segment].max(levels[segment + 1]),
            );
            assert!(
                point.cpu >= low - 1e-6 && point.cpu <= high + 1e-6,
                "{} at {}",
                point.cpu,
                point.ts
            );
        }
        let mid = run
            .iter()
            .find(|point| (point.ts - 5.0).abs() < 1e-9)
            .unwrap();
        assert!(mid.cpu > 50.0 && mid.cpu < 90.0, "{}", mid.cpu);
        assert!(run
            .iter()
            .any(|point| (point.ts - 12.5).abs() < 1e-9 && point.cpu < 90.0));
        let clamped = smoothed_runs(
            &points(
                VisibleQuery {
                    from: 0,
                    to: 20,
                    bucket: 10,
                },
                &[
                    bucket(0, 150.0, -5.0),
                    bucket(10, 120.0, 10.0),
                    bucket(20, 180.0, 20.0),
                ],
            ),
            0.0,
            20.0,
        );
        assert!(clamped[0].iter().all(|point| {
            point.cpu >= 0.0 && point.cpu <= 100.0 && point.mem >= 0.0 && point.mem <= 100.0
        }));
    }

    #[test]
    fn smoothed_runs_keep_exact_edges_and_drop_short_runs() {
        let query = VisibleQuery {
            from: 0,
            to: 20,
            bucket: 10,
        };
        let samples = points(
            query,
            &[
                bucket(0, 0.0, 0.0),
                bucket(10, 10.0, 10.0),
                bucket(20, 20.0, 20.0),
            ],
        );
        let runs = smoothed_runs(&samples, 10.0, 20.0);
        assert_eq!(runs.len(), 1);
        assert!((runs[0][0].ts - 10.0).abs() < 1e-9);
        assert!((runs[0][0].cpu - 10.0).abs() < 1e-6);
        let last = runs[0].last().unwrap();
        assert!((last.ts - 20.0).abs() < 1e-9);
        assert!((last.cpu - 20.0).abs() < 1e-6);
        let partial = smoothed_runs(&samples, 5.0, 15.0);
        assert_eq!(partial.len(), 1);
        assert!((partial[0][0].ts - 5.0).abs() < 1e-9);
        assert!((partial[0][0].cpu - 5.0).abs() < 1e-6);
        let last = partial[0].last().unwrap();
        assert!((last.ts - 15.0).abs() < 1e-9);
        assert!((last.cpu - 15.0).abs() < 1e-6);
        assert!(partial[0].len() > 2);
        assert!(smoothed_runs(&samples, 0.0, 0.0).is_empty());
        assert!(smoothed_runs(&samples, 30.0, 40.0).is_empty());
        assert!(smoothed_runs(&samples, 10.0, 5.0).is_empty());
        let single = points(
            VisibleQuery {
                from: 0,
                to: 20,
                bucket: 10,
            },
            &[bucket(10, 50.0, 50.0)],
        );
        assert!(smoothed_runs(&single, 0.0, 20.0).is_empty());
    }

    #[test]
    fn trim_leading_gap_starts_at_the_first_real_bucket() {
        let buckets = vec![bucket(20, 30.0, 40.0), bucket(40, 50.0, 60.0)];
        let mut query = VisibleQuery {
            from: 0,
            to: 40,
            bucket: 10,
        };
        trim_leading_gap(&mut query, &buckets);
        assert_eq!(query.from, 20);
        let points = points(query, &buckets);
        assert_eq!(points.len(), 3);
        assert_eq!(points[0].ts, 20);
        assert!(points[0].has_data);
        assert_eq!(points[1].ts, 30);
        assert!(!points[1].has_data);
        assert_eq!(points[2].ts, 40);
        assert!(points[2].has_data);
    }

    #[test]
    fn axis_labels_are_spread_and_read_clean_local_times() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 0,
            to: 3600,
            bucket: 10,
        };
        let labels = axis_labels_with_offset(TimeRange::Hour1, query, &buckets, 6, |_| 0);
        let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(
            texts,
            ["00:00", "00:10", "00:20", "00:40", "00:50", "01:00"]
        );
        assert_positions(
            &labels,
            &[0.0, 1.0 / 6.0, 2.0 / 6.0, 4.0 / 6.0, 5.0 / 6.0, 1.0],
        );
    }

    #[test]
    fn axis_labels_keep_only_real_grid_points_in_a_short_window() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 0,
            to: 300,
            bucket: 60,
        };
        let labels = axis_labels_with_offset(TimeRange::Month1, query, &buckets, 6, |_| 0);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].1, "01-01");
        assert_eq!(labels[0].0, 0.0);

        let no_grid_point = VisibleQuery {
            from: 1,
            to: 59,
            bucket: 2,
        };
        assert!(
            axis_labels_with_offset(TimeRange::Min5, no_grid_point, &buckets, 6, |_| 0).is_empty()
        );
    }

    #[test]
    fn axis_labels_use_the_grid_inside_an_unaligned_window() {
        let buckets = vec![bucket(26, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 26,
            to: 326,
            bucket: 2,
        };
        let labels = axis_labels_with_offset(TimeRange::Min5, query, &buckets, 6, |_| 0);
        let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["00:01", "00:02", "00:03", "00:04", "00:05"]);
        assert_positions(
            &labels,
            &[
                34.0 / 300.0,
                94.0 / 300.0,
                154.0 / 300.0,
                214.0 / 300.0,
                274.0 / 300.0,
            ],
        );
    }

    #[test]
    fn axis_labels_date_only_the_tick_that_crosses_midnight() {
        let buckets = vec![bucket(86_310, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 86_310,
            to: 86_610,
            bucket: 2,
        };
        let labels = axis_labels_with_offset(TimeRange::Min5, query, &buckets, 6, |_| 0);
        let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["23:59", "01-02 00:00", "00:01", "00:02", "00:03"]);
    }

    #[test]
    fn axis_labels_keep_one_tick_in_the_middle_and_none_for_zero() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 0,
            to: 3600,
            bucket: 10,
        };
        assert!(axis_labels_with_offset(TimeRange::Hour1, query, &buckets, 0, |_| 0).is_empty());
        let labels = axis_labels_with_offset(TimeRange::Hour1, query, &buckets, 1, |_| 0);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].1, "00:30");
        assert_positions(&labels, &[0.5]);
    }

    #[test]
    fn axis_labels_realign_after_a_wall_clock_offset_change() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 0,
            to: 21_600,
            bucket: 120,
        };
        let labels = axis_labels_with_offset(TimeRange::Day1, query, &buckets, 6, |ts| {
            if ts >= 3_600 {
                3_600
            } else {
                0
            }
        });
        let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["00:00", "02:00", "04:00", "06:00"]);
        assert_positions(&labels, &[0.0, 1.0 / 6.0, 0.5, 5.0 / 6.0]);
    }

    #[test]
    fn labels_are_dropped_instead_of_overlapping() {
        let anchors = [0.0, 79.0, 237.0, 395.0, 553.0, 711.0];
        let widths = [78.0, 36.0, 36.0, 36.0, 36.0, 36.0];
        assert_eq!(
            fit_axis_labels(&anchors, &widths, 6.0),
            [true, false, true, true, true, true]
        );
    }

    #[test]
    fn a_floored_last_label_is_dropped_when_it_reaches_back() {
        let anchors = [0.0, 300.0, 600.0, 900.0, 930.0];
        let widths = [78.0, 36.0, 36.0, 36.0, 36.0];
        assert_eq!(
            fit_axis_labels(&anchors, &widths, 6.0),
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
    fn a_narrow_plot_drops_the_neighbour_of_a_wide_first_label() {
        let anchors = [0.0, 60.0, 120.0, 180.0, 240.0, 300.0];
        let widths = [78.0, 36.0, 36.0, 36.0, 36.0, 36.0];
        assert_eq!(
            fit_axis_labels(&anchors, &widths, 6.0),
            [true, false, true, true, true, true]
        );
    }

    #[test]
    fn label_alignment_pins_the_edges() {
        assert_eq!(axis_label_align(0, 4), AxisAlign::Left);
        assert_eq!(axis_label_align(1, 4), AxisAlign::Center);
        assert_eq!(axis_label_align(2, 4), AxisAlign::Center);
        assert_eq!(axis_label_align(3, 4), AxisAlign::Right);
        assert_eq!(axis_label_align(0, 1), AxisAlign::Left);
    }

    #[test]
    fn axis_labels_are_empty_without_data_or_a_window() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 0,
            to: 3600,
            bucket: 10,
        };
        assert!(axis_labels_with_offset(TimeRange::Hour1, query, &[], 6, |_| 0).is_empty());
        let empty_window = VisibleQuery {
            from: 0,
            to: 0,
            bucket: 10,
        };
        assert!(
            axis_labels_with_offset(TimeRange::Hour1, empty_window, &buckets, 6, |_| 0).is_empty()
        );
    }

    #[test]
    fn axis_labels_use_the_offset_at_each_timestamp() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        let query = VisibleQuery {
            from: 0,
            to: 600,
            bucket: 2,
        };
        let labels = axis_labels_with_offset(TimeRange::Min5, query, &buckets, 2, |ts| {
            if ts >= 300 {
                3600
            } else {
                0
            }
        });
        let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["00:00", "01:10"]);
    }

    fn assert_positions(labels: &[(f32, String)], expected: &[f64]) {
        assert_eq!(labels.len(), expected.len(), "label count");
        for (index, want) in expected.iter().enumerate() {
            let got = f64::from(labels[index].0);
            assert!(
                (got - want).abs() < 1e-6,
                "label {index} sits at {got}, expected {want} ({})",
                labels[index].1
            );
        }
    }

    #[test]
    fn axis_label_positions_follow_real_grid_timestamps() {
        let buckets = vec![bucket(0, 0.0, 0.0)];
        for (range, to, expected_texts, expected) in [
            (
                TimeRange::Hour1,
                3_600i64,
                vec!["00:00", "00:10", "00:20", "00:40", "00:50", "01:00"],
                vec![0.0, 1.0 / 6.0, 2.0 / 6.0, 4.0 / 6.0, 5.0 / 6.0, 1.0],
            ),
            (
                TimeRange::Day1,
                86_400,
                vec!["00:00", "04:00", "10:00", "14:00", "20:00", "01-02 00:00"],
                vec![0.0, 1.0 / 6.0, 5.0 / 12.0, 7.0 / 12.0, 5.0 / 6.0, 1.0],
            ),
            (
                TimeRange::Month1,
                2_592_000,
                vec!["01-01", "01-06", "01-11", "01-21", "01-26", "01-31"],
                vec![0.0, 1.0 / 6.0, 1.0 / 3.0, 2.0 / 3.0, 5.0 / 6.0, 1.0],
            ),
        ] {
            let query = VisibleQuery {
                from: 0,
                to,
                bucket: range.bucket_secs(),
            };
            let labels = axis_labels_with_offset(range, query, &buckets, 6, |_| 0);
            let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
            assert_eq!(texts, expected_texts);
            assert_positions(&labels, &expected);
            assert_eq!(labels[0].0, 0.0, "the first grid tick sits at the start");
            assert_eq!(
                labels.last().unwrap().0,
                1.0,
                "the last grid tick sits at the end"
            );
        }
    }

    #[test]
    fn axis_label_positions_stay_on_the_grid_after_a_trimmed_unaligned_start() {
        let buckets = vec![
            bucket(20, 1.0, 2.0),
            bucket(120, 3.0, 4.0),
            bucket(300, 5.0, 6.0),
        ];
        let mut query = VisibleQuery {
            from: 0,
            to: 320,
            bucket: 10,
        };
        trim_leading_gap(&mut query, &buckets);
        assert_eq!(query.from, 20, "the trimmed start is not on the label grid");
        let labels = axis_labels_with_offset(TimeRange::Min5, query, &buckets, 3, |_| 0);
        assert_positions(&labels, &[40.0 / 300.0, 160.0 / 300.0, 280.0 / 300.0]);
        let texts: Vec<&str> = labels.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["00:01", "00:03", "00:05"]);
        assert!(labels[0].0 > 0.0, "no label is pinned to the trimmed start");
        assert!(points(query, &buckets)[0].has_data);
    }

    fn points_by_map(query: VisibleQuery, buckets: &[Bucket]) -> Vec<ChartPoint> {
        let Some(first) = buckets.first().copied() else {
            return Vec::new();
        };
        let mut by_ts: std::collections::HashMap<i64, Bucket> =
            buckets.iter().map(|item| (item.ts, *item)).collect();
        let bucket = query.bucket.max(1);
        let mut last = first;
        let mut out = Vec::new();
        let mut ts = query.from;
        while ts <= query.to {
            if let Some(hit) = by_ts.remove(&ts) {
                last = hit;
                out.push(ChartPoint {
                    ts,
                    cpu: hit.cpu,
                    mem: hit.mem,
                    has_data: true,
                });
            } else {
                out.push(ChartPoint {
                    ts,
                    cpu: last.cpu,
                    mem: last.mem,
                    has_data: false,
                });
            }
            ts = match ts.checked_add(bucket) {
                Some(next) => next,
                None => break,
            };
        }
        out
    }

    fn assert_same_points(left: &[ChartPoint], right: &[ChartPoint]) {
        assert_eq!(left.len(), right.len(), "point count");
        for (a, b) in left.iter().zip(right) {
            assert_eq!(
                (a.ts, a.cpu, a.mem, a.has_data),
                (b.ts, b.cpu, b.mem, b.has_data)
            );
        }
    }

    #[test]
    fn the_merge_cursor_matches_a_hash_map_lookup_for_gappy_buckets() {
        let buckets = vec![
            bucket(0, 2.0, 3.0),
            bucket(0, 9.0, 9.0),
            bucket(40, 4.0, 5.0),
            bucket(50, 6.0, 7.0),
            bucket(80, 8.0, 9.0),
            bucket(200, 10.0, 11.0),
        ];
        for (from, to, step) in [
            (0i64, 100i64, 10i64),
            (0, 100, 20),
            (0, 80, 40),
            (20, 100, 20),
            (0, 200, 100),
        ] {
            let query = VisibleQuery {
                from,
                to,
                bucket: step,
            };
            assert_same_points(&points(query, &buckets), &points_by_map(query, &buckets));
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "off the bucket grid")]
    fn points_reject_a_query_start_off_the_bucket_grid() {
        let buckets = vec![bucket(3, 1.0, 2.0)];
        let query = VisibleQuery {
            from: 0,
            to: 30,
            bucket: 10,
        };
        let _ = points(query, &buckets);
    }

    #[test]
    fn csv_has_bom_tabs_and_only_real_rows() {
        let buckets = vec![bucket(0, 12.34, 56.78), bucket(10, 90.0, 80.0)];
        let csv = build_csv_with_offset(&buckets, Language::En, |_| 0);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "\u{FEFF}timestamp\tcpu_pct\tmem_pct");
        assert_eq!(lines[1], "1970-01-01 00:00:00\t12.3\t56.8");
        assert_eq!(lines[2], "1970-01-01 00:00:10\t90.0\t80.0");
    }

    #[test]
    fn fixed_offsets_handle_negative_utc_offsets() {
        assert_eq!(fmt_time_at(0, -5 * 3600), "19:00");
        assert_eq!(fmt_date_at(0, -5 * 3600), "12-31");
        assert_eq!(fmt_date_time_at(0, -5 * 3600), "12-31 19:00");
        assert_eq!(day_of_at(0, -5 * 3600), "1969-12-31");
        assert_eq!(format_ts_full_at(0, -5 * 3600), "1969-12-31 19:00:00");
    }

    #[test]
    fn local_offset_is_a_plausible_utc_offset() {
        let offset = local_offset_at(1_700_000_000);
        assert!(offset.abs() <= 14 * 3600);
    }
}
