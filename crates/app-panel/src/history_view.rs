//! History popup UI: data loading, chart, legend, CSV copy.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nsh_base::plot::{
    grid, line, plot, plot_axis, AppearKey, AxisLabelStyle, AxisPlacement, Curve, PlotMotion,
    Scale, TickFormat,
};
use nsh_base::{button, tooltip};
use nsh_core::canvas::{CanvasTextAlign, CanvasTextBaseline};
use nsh_core::element::desktop::current_window;
use nsh_core::element::{RowAccessor, Rows};
use nsh_core::geometry::{Bounds, Points};
use nsh_core::prelude::*;
use nsh_core::{GlassEffect, SvgPaint};
use sysvitals_core::config_watch::ConfigWatcher;
use sysvitals_core::format::format_percent;
use sysvitals_core::i18n::{t, Language};
use sysvitals_core::store::{floor_to_grid, Bucket, Store};
use sysvitals_support::{log_event, log_sanitize_issues, poll_config, ConfigEvent};

use crate::chart::{
    axis_labels, build_csv, fit_axis_labels, fmt_date_time, format_ts_full, live_domain,
    live_domain_ending, live_label, local_offset_at, points, query_buckets, range_fade_in,
    range_transition_ms, sample_at, smoothed_runs, trim_leading_gap, ChartPoint, LiveClock,
    TimeRange, VisibleQuery, AXIS_LABEL_GAP, AXIS_LABEL_SIZE, CHART_FPS, DATA_RELOAD_INTERVAL,
    RANGE_HOLD_MS, SLIDE_INTERVAL, UPDATE_DURATION_MS, X_TICK_COUNT, Y_AXIS_MAX, Y_AXIS_MIN,
    Y_TICK_COUNT,
};
use crate::host::is_quit_shortcut;
use crate::icons;
use crate::theme::{self, fg, text_secondary as dim, text_tertiary as faint, CONTROL_RADIUS};
use crate::widget::{
    choice_sized, divider, layout_direction, segmented_track, tooltip_card_class, FocusRing,
};

const POPUP_RADIUS: f32 = 12.0;
const POPUP_PADDING: f32 = 16.0;
const PLOT_LEFT_INSET: f32 = 32.0;
const PLOT_RIGHT_INSET: f32 = 4.0;
const AXIS_HEIGHT: f32 = 24.0;
const AXIS_LABEL_TOP: f32 = 6.0;
const HOVER_TIP_INTERVAL: Duration = Duration::from_millis(100);

fn open_store_for_read(path: &std::path::Path) -> Result<Store, String> {
    let has_db = path
        .metadata()
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false);
    if has_db {
        Store::open_read_only(path).map_err(|e| e.to_string())
    } else {
        Store::open(path).map_err(|e| e.to_string())
    }
}

fn static_retry_delay(attempts: u32) -> Duration {
    const STEPS_MS: [u64; 4] = [3_000, 6_000, 12_000, 30_000];
    Duration::from_millis(STEPS_MS[(attempts as usize).min(STEPS_MS.len() - 1)])
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Copy)]
struct ChartWindow {
    range: TimeRange,
    fetch: VisibleQuery,
    label: VisibleQuery,
    domain: [f64; 2],
}

#[derive(Clone)]
struct ChartSnapshot {
    buckets: Vec<Bucket>,
    window: ChartWindow,
}

struct PendingSwitch {
    id: u64,
    target: TimeRange,
}

struct RangeTransition {
    id: u64,
    outgoing: Rc<ChartSnapshot>,
    from: [f64; 2],
    to: [f64; 2],
    duration_ms: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct HoverPoint {
    x: f32,
    cpu: Option<f64>,
    mem: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
struct HoverTip {
    ts: i64,
    cpu: Option<f64>,
    mem: Option<f64>,
}

struct HistoryInner {
    lang: Signal<Language>,
    range: Signal<TimeRange>,
    buckets: RefCell<Vec<Bucket>>,
    loading: Cell<bool>,
    error: Cell<bool>,
    query: RefCell<Option<VisibleQuery>>,
    window: RefCell<Option<ChartWindow>>,
    live_clock: Cell<LiveClock>,
    pending: RefCell<Option<PendingSwitch>>,
    transition: RefCell<Option<RangeTransition>>,
    switch_seq: Cell<u64>,
    load_seq: Cell<u64>,
    retry_at: RefCell<Option<Instant>>,
    retry_attempts: Cell<u32>,
    data_error_logged: Cell<bool>,
    first_data_logged: Cell<bool>,
    config_watcher: RefCell<ConfigWatcher>,
    plot_width: f32,
    axis_shown: AnimatedValue,
    axis_layout: AnimatedValue,
    axis_rate: AnimatedValue,
    axis_offset: AnimatedNode,
    axis_epoch: Cell<Option<f64>>,
    zoom_progress: AnimatedValue,
    zoom_ease: AnimatedNode,
    new_alpha: AnimatedNode,
    old_alpha: AnimatedNode,
    anim_zero: AnimatedValue,
    transition_rev: Signal<u64>,
    zoom_armed: Signal<bool>,
    pointer_x: Signal<Option<f32>>,
    pointer_y: Signal<Option<f32>>,
    hover_point: Signal<Option<HoverPoint>>,
    hover_tip: Signal<Option<HoverTip>>,
    keyboard_ts: Signal<Option<i64>>,
    hover_loop: Cell<bool>,
    plot_height: Cell<f32>,
    y_inset: Cell<f32>,
    rev: Signal<u64>,
    // Bumped only when the loaded buckets or their window change, so the chart's data props stay still across unrelated UI refreshes.
    chart_rev: Signal<u64>,
    copied: Signal<bool>,
    copy_failed: Signal<bool>,
    copy_seq: Cell<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChartStatus {
    Ready,
    Loading,
    Error,
    NoData,
}

impl HistoryInner {
    fn bump(&self) {
        self.rev.set(self.rev.get_untracked().wrapping_add(1));
    }

    fn bump_chart(&self) {
        self.chart_rev
            .set(self.chart_rev.get_untracked().wrapping_add(1));
    }

    fn switching(&self) -> bool {
        self.pending.borrow().is_some() || self.transition.borrow().is_some()
    }

    fn has_chart(&self) -> bool {
        self.window
            .borrow()
            .is_some_and(|window| window.domain[1] >= window.domain[0])
            && (!self.buckets.borrow().is_empty() || self.switching())
    }

    fn displayed_range(&self) -> TimeRange {
        self.window
            .borrow()
            .map_or(self.range.get_untracked(), |window| window.range)
    }

    fn chart_domain(&self) -> [f64; 2] {
        match *self.window.borrow() {
            Some(window) if window.domain[1] >= window.domain[0] => window.domain,
            _ => [0.0, 0.0],
        }
    }

    fn label_domain(&self) -> (f64, f64) {
        self.window.borrow().map_or((0.0, 0.0), |window| {
            (window.label.from as f64, window.label.to as f64)
        })
    }

    fn chart_status(&self) -> ChartStatus {
        if self.transition.borrow().is_some() {
            return ChartStatus::Ready;
        }
        if self.pending.borrow().is_some() && !self.error.get() {
            return ChartStatus::Ready;
        }
        if self.loading.get() {
            ChartStatus::Loading
        } else if self.error.get() {
            ChartStatus::Error
        } else if self.buckets.borrow().is_empty() {
            ChartStatus::NoData
        } else {
            ChartStatus::Ready
        }
    }

    fn live_domain_now(&self, range: TimeRange, now_ms: i64) -> [f64; 2] {
        let clock = self.live_clock.get();
        let end_ms = clock
            .interval_ms()
            .filter(|interval| *interval == range.bucket_secs().max(1) * 1000)
            .and_then(|_| clock.end_ms(Instant::now()))
            .unwrap_or_else(|| live_domain(range, now_ms)[1] * 1000.0);
        live_domain_ending(range, end_ms)
    }

    fn visible_query(&self, now_ms: i64) -> VisibleQuery {
        let range = self.range.get();
        let bucket = range.bucket_secs();
        let now = now_ms.div_euclid(1000);
        // Fetch from the bucket slot at the displayed start so the line can be clipped onto a sliding edge.
        let start = if range.auto_refresh() {
            self.live_domain_now(range, now_ms)[0].floor() as i64
        } else {
            now - range.seconds()
        };
        let offset = local_offset_at(start);
        VisibleQuery {
            from: floor_to_grid(start, bucket, offset),
            to: now,
            bucket,
        }
    }

    fn reset_axis_clock(&self) {
        self.axis_epoch.set(None);
        self.axis_shown.set(0.0);
        self.axis_layout.set(0.0);
    }

    // Mirrors the plot's linear domain tween so the canvas x labels stay on the grid lines:
    // the canvas records target positions and translates by the shown-to-target difference.
    fn sync_axis_clock(&self, domain: [f64; 2]) {
        let span = domain[1] - domain[0];
        self.axis_rate.set(if span > 0.0 {
            self.plot_width / span as f32
        } else {
            1.0
        });
        if !self.range.get().auto_refresh() {
            return;
        }
        let Some(epoch) = self.axis_epoch.get() else {
            self.axis_epoch.set(Some(domain[0]));
            self.axis_shown.set(0.0);
            self.axis_layout.set(0.0);
            return;
        };
        let target = (domain[0] - epoch) as f32;
        self.axis_layout.set(target);
        if reduce_motion() {
            self.axis_shown.set(target);
        } else {
            let _ = self.axis_shown.timing_with(
                target,
                Timing::new(UPDATE_DURATION_MS, Easing::Linear).frame_rate(CHART_FPS),
            );
        }
    }

    fn set_live_window(&self, range: TimeRange, query: VisibleQuery, now_ms: i64) {
        let domain = self.live_domain_now(range, now_ms);
        let fetch = VisibleQuery {
            from: query.from,
            to: query.to.min(domain[1].ceil() as i64 + 5).max(query.from),
            bucket: query.bucket.max(1),
        };
        *self.window.borrow_mut() = Some(ChartWindow {
            range,
            fetch,
            label: live_label(range, domain),
            domain,
        });
        self.sync_axis_clock(domain);
    }

    fn set_static_window(&self, range: TimeRange, mut fetch: VisibleQuery) {
        trim_leading_gap(&mut fetch, &self.buckets.borrow());
        let domain = [fetch.from as f64, fetch.to as f64];
        *self.window.borrow_mut() = Some(ChartWindow {
            range,
            fetch,
            label: fetch,
            domain,
        });
        self.reset_axis_clock();
        self.sync_axis_clock(domain);
    }

    fn advance_window(&self, now_ms: i64) {
        if !self.range.get().auto_refresh() || self.error.get() || self.switching() {
            return;
        }
        let range = self.range.get();
        let Some(window) = *self.window.borrow() else {
            return;
        };
        if window.range != range || self.buckets.borrow().is_empty() {
            return;
        }
        let domain = self.live_domain_now(range, now_ms);
        if (domain[0] - window.domain[0]).abs() < 1e-9
            && (domain[1] - window.domain[1]).abs() < 1e-9
        {
            return;
        }
        *self.window.borrow_mut() = Some(ChartWindow {
            range,
            fetch: window.fetch,
            label: live_label(range, domain),
            domain,
        });
        self.sync_axis_clock(domain);
        self.bump_chart();
    }

    fn current_snapshot(&self) -> Option<ChartSnapshot> {
        let window = (*self.window.borrow())?;
        Some(ChartSnapshot {
            buckets: self.buckets.borrow().clone(),
            window,
        })
    }

    fn log_data_error(&self, message: String) {
        if !self.data_error_logged.get() {
            log_event("WARN", &message);
            self.data_error_logged.set(true);
        }
    }

    fn arm_static_retry(&self) {
        let delay = static_retry_delay(self.retry_attempts.get());
        self.retry_attempts
            .set(self.retry_attempts.get().saturating_add(1));
        *self.retry_at.borrow_mut() = Some(Instant::now() + delay);
    }

    fn reload_config(&self) -> bool {
        let event = {
            let mut watcher = self.config_watcher.borrow_mut();
            poll_config(&mut watcher, "history: config reload")
        };
        match event {
            ConfigEvent::Unchanged | ConfigEvent::Failed => false,
            ConfigEvent::Loaded { config, issues, .. } => {
                log_sanitize_issues("history: config repair", &issues);
                let changed = self.lang.get_untracked() != config.display.language;
                self.lang.set(config.display.language);
                changed
            }
        }
    }

    fn points(&self) -> Vec<crate::chart::ChartPoint> {
        let Some(window) = *self.window.borrow() else {
            return Vec::new();
        };
        points(window.fetch, &self.buckets.borrow())
    }

    fn display_points(&self) -> Vec<crate::chart::ChartPoint> {
        let Some(window) = *self.window.borrow() else {
            return Vec::new();
        };
        let (from, to) = (window.domain[0], window.domain[1]);
        let mut started = false;
        points(window.fetch, &self.buckets.borrow())
            .into_iter()
            .filter(|point| {
                started |= point.has_data;
                started && point.ts as f64 >= from && point.ts as f64 <= to
            })
            .collect()
    }

    fn axis_labels(&self) -> Vec<(f32, String)> {
        let Some(window) = *self.window.borrow() else {
            return Vec::new();
        };
        axis_labels(
            window.range,
            window.label,
            &self.buckets.borrow(),
            X_TICK_COUNT,
        )
    }

    fn has_visible_buckets(&self) -> bool {
        let Some(window) = *self.window.borrow() else {
            return false;
        };
        let (from, to) = (window.domain[0], window.domain[1]);
        self.buckets.borrow().iter().any(|bucket| {
            let ts = bucket.ts as f64;
            ts >= from && ts <= to
        })
    }

    fn copy_available(&self) -> bool {
        !self.switching() && !self.loading.get() && !self.error.get() && self.has_visible_buckets()
    }

    fn copy_hint_key(&self) -> &'static str {
        if self.copied.get() {
            "chart.copied"
        } else if self.copy_failed.get() {
            "chart.copy_failed"
        } else if self.switching() {
            "chart.loading"
        } else if !self.copy_available() {
            if self.loading.get() {
                "chart.loading"
            } else if self.error.get() {
                "chart.error"
            } else {
                "chart.no_data"
            }
        } else {
            "chart.copy_csv"
        }
    }

    fn load_data(self: &Rc<Self>) {
        let range_changed = self.query.borrow().is_none();
        if range_changed {
            *self.retry_at.borrow_mut() = None;
            self.retry_attempts.set(0);
        }
        let background_retry = !range_changed && self.retry_at.borrow_mut().take().is_some();
        let range = self.range.get();
        let live = range.auto_refresh();
        let query = self.visible_query(now_ms());
        *self.query.borrow_mut() = Some(query);
        let seq = self.load_seq.get().wrapping_add(1);
        self.load_seq.set(seq);
        if self.buckets.borrow().is_empty() && !background_retry {
            self.loading.set(true);
        }
        self.bump();
        let inner = Rc::clone(self);
        spawn(async move {
            let loaded: Result<Vec<Bucket>, String> = blocking(move || {
                let path = sysvitals_core::config::history_path().map_err(|e| e.to_string())?;
                let store = open_store_for_read(&path).map_err(|e| e.to_string())?;
                query_buckets(&store, query)
            })
            .await
            .unwrap_or_else(|e| Err(format!("query task failed: {e}")));
            if inner.load_seq.get() != seq {
                return;
            }
            inner.loading.set(false);
            match loaded {
                Ok(buckets) => inner.apply_loaded(range, live, query, buckets, now_ms()),
                Err(e) => {
                    inner.pending.borrow_mut().take();
                    inner.error.set(true);
                    inner.log_data_error(format!("history: query failed: {e}"));
                    if !live {
                        inner.arm_static_retry();
                    }
                }
            }
            inner.bump();
        });
    }

    fn apply_loaded(
        self: &Rc<Self>,
        range: TimeRange,
        live: bool,
        query: VisibleQuery,
        buckets: Vec<Bucket>,
        now_ms: i64,
    ) {
        let old = self.current_snapshot();
        self.pending.borrow_mut().take();
        let late_transition = self.transition.borrow().is_some();
        if late_transition {
            self.finish_transition_inner();
        }
        let switched = late_transition
            || old
                .as_ref()
                .is_none_or(|snapshot| snapshot.window.range != range);
        if switched {
            self.reset_axis_clock();
            self.live_clock.set(LiveClock::new());
        }
        if live {
            if let Some(last) = buckets.last() {
                let mut clock = self.live_clock.get();
                clock.accept(
                    last.ts.saturating_mul(1000),
                    range.bucket_secs(),
                    now_ms,
                    Instant::now(),
                );
                self.live_clock.set(clock);
            }
        }
        let empty = buckets.is_empty();
        *self.buckets.borrow_mut() = buckets;
        if live {
            self.set_live_window(range, query, now_ms);
        } else {
            self.set_static_window(range, query);
        }
        self.error.set(false);
        self.data_error_logged.set(false);
        if !self.first_data_logged.get() {
            self.first_data_logged.set(true);
            let count = self.points().len();
            log_event(
                "INFO",
                &format!(
                    "history: first data loaded at {}ms ({count} points)",
                    crate::elapsed_ms()
                ),
            );
        }
        if empty && !live {
            self.arm_static_retry();
        } else {
            *self.retry_at.borrow_mut() = None;
            self.retry_attempts.set(0);
        }
        let zoom_from = old.filter(|snapshot| {
            !late_transition && !snapshot.buckets.is_empty() && snapshot.window.range != range
        });
        if let Some(outgoing) = zoom_from.filter(|_| !reduce_motion()) {
            let to = self.chart_domain();
            self.start_transition(outgoing, to);
        }
        self.bump_chart();
    }

    fn select_range(self: &Rc<Self>, range: TimeRange) {
        if self.range.get_untracked() == range && !self.switching() {
            return;
        }
        self.pointer_x.set(None);
        self.pointer_y.set(None);
        self.keyboard_ts.set(None);
        self.clear_hover();
        self.cancel_transition_for_switch();
        self.pending.borrow_mut().take();
        self.range.set(range);
        self.live_clock.set(LiveClock::new());
        *self.query.borrow_mut() = None;
        self.error.set(false);
        self.data_error_logged.set(false);
        *self.retry_at.borrow_mut() = None;
        self.retry_attempts.set(0);
        if self.has_chart() {
            let id = self.switch_seq.get().wrapping_add(1);
            self.switch_seq.set(id);
            *self.pending.borrow_mut() = Some(PendingSwitch { id, target: range });
            let inner = Rc::clone(self);
            spawn(async move {
                timer(Duration::from_millis(RANGE_HOLD_MS)).await;
                inner.release_pending(id);
            });
        }
        self.bump();
        self.load_data();
    }

    fn release_pending(self: &Rc<Self>, id: u64) {
        let target = match self.pending.borrow().as_ref() {
            Some(pending) if pending.id == id => pending.target,
            _ => return,
        };
        self.pending.borrow_mut().take();
        if self.transition.borrow().is_some() {
            return;
        }
        let Some(old) = self
            .current_snapshot()
            .filter(|snapshot| !snapshot.buckets.is_empty())
        else {
            return;
        };
        let now = now_ms();
        let query = self.visible_query(now);
        let window = if target.auto_refresh() {
            let domain = self.live_domain_now(target, now);
            ChartWindow {
                range: target,
                fetch: query,
                label: live_label(target, domain),
                domain,
            }
        } else {
            ChartWindow {
                range: target,
                fetch: query,
                label: query,
                domain: [query.from as f64, query.to as f64],
            }
        };
        self.buckets.borrow_mut().clear();
        *self.window.borrow_mut() = Some(window);
        self.loading.set(true);
        self.reset_axis_clock();
        if !reduce_motion() {
            let to = window.domain;
            self.start_transition(old, to);
        }
        self.bump();
        self.bump_chart();
    }

    fn start_transition(self: &Rc<Self>, outgoing: ChartSnapshot, to: [f64; 2]) {
        let from = outgoing.window.domain;
        let duration_ms = range_transition_ms(from, to);
        let id = self.switch_seq.get().wrapping_add(1);
        self.switch_seq.set(id);
        *self.transition.borrow_mut() = Some(RangeTransition {
            id,
            outgoing: Rc::new(outgoing),
            from,
            to,
            duration_ms,
        });
        self.zoom_armed.set(false);
        self.zoom_progress.set(0.0);
        self.transition_rev
            .set(self.transition_rev.get_untracked().wrapping_add(1));
        let end = self.zoom_progress.timing_with(
            1.0,
            Timing::new(duration_ms, Easing::Linear).frame_rate(CHART_FPS),
        );
        let inner = Rc::clone(self);
        spawn(async move {
            if end.await {
                inner.finish_transition(id);
            }
        });
        let inner = Rc::clone(self);
        spawn(async move {
            let _ = next_frame().await;
            inner.arm_transition(id);
        });
    }

    fn arm_transition(&self, id: u64) {
        if self
            .transition
            .borrow()
            .as_ref()
            .is_some_and(|transition| transition.id == id)
        {
            self.zoom_armed.set(true);
        }
    }

    fn finish_transition(self: &Rc<Self>, id: u64) {
        if !self
            .transition
            .borrow()
            .as_ref()
            .is_some_and(|transition| transition.id == id)
        {
            return;
        }
        self.finish_transition_inner();
        self.bump();
    }

    fn finish_transition_inner(&self) {
        self.transition.borrow_mut().take();
        self.zoom_armed.set(false);
        self.zoom_progress.set(1.0);
        self.reset_axis_clock();
        if let Some(window) = *self.window.borrow() {
            self.sync_axis_clock(window.domain);
        }
        self.transition_rev
            .set(self.transition_rev.get_untracked().wrapping_add(1));
        self.bump_chart();
    }

    fn cancel_transition_for_switch(&self) {
        let transition = {
            let Some(transition) = self.transition.borrow_mut().take() else {
                return;
            };
            transition
        };
        if self.buckets.borrow().is_empty() && !transition.outgoing.buckets.is_empty() {
            *self.buckets.borrow_mut() = transition.outgoing.buckets.clone();
            *self.window.borrow_mut() = Some(transition.outgoing.window);
        }
        self.zoom_armed.set(false);
        self.zoom_progress.set(1.0);
        self.reset_axis_clock();
        if let Some(window) = *self.window.borrow() {
            self.sync_axis_clock(window.domain);
        }
        self.transition_rev
            .set(self.transition_rev.get_untracked().wrapping_add(1));
        self.bump_chart();
    }

    fn clear_hover(&self) {
        self.hover_point.set(None);
        self.hover_tip.set(None);
    }

    fn hover_inset(&self) -> f32 {
        let known = self.y_inset.get();
        if known > 0.0 {
            return known;
        }
        let css = format!("{AXIS_LABEL_SIZE}px {}", theme::font_family_css());
        let inset = text_metrics(&css, "100").height.0 / 2.0;
        self.y_inset.set(inset);
        inset
    }

    fn hover_allowed(&self) -> bool {
        !self.switching() && self.has_chart()
    }

    fn hover_should_run(&self) -> bool {
        self.hover_allowed()
            && (self.pointer_x.get_untracked().is_some()
                || self.keyboard_ts.get_untracked().is_some())
            && self
                .window
                .borrow()
                .is_some_and(|window| window.range.auto_refresh())
    }

    fn hover_values(
        &self,
        window: ChartWindow,
        shown_left: f64,
        span: f64,
        at: f64,
    ) -> (Option<f64>, Option<f64>) {
        let pts = points(window.fetch, &self.buckets.borrow());
        match sample_at(&pts, shown_left, shown_left + span, at) {
            Some((cpu, mem)) => (Some(cpu), Some(mem)),
            None => (None, None),
        }
    }

    fn hover_changed(self: &Rc<Self>) {
        if self.hover_should_run() {
            self.ensure_hover_loop();
        } else if self.hover_allowed()
            && (self.pointer_x.get_untracked().is_some()
                || self.keyboard_ts.get_untracked().is_some())
        {
            self.update_hover_static();
        } else {
            self.clear_hover();
        }
    }

    fn update_hover_static(&self) {
        if !self.hover_allowed() {
            self.clear_hover();
            return;
        }
        let Some(window) = *self.window.borrow() else {
            self.clear_hover();
            return;
        };
        let span = window.domain[1] - window.domain[0];
        if !span.is_finite() || span <= 0.0 {
            self.clear_hover();
            return;
        }
        let shown_left = window.domain[0];
        let pointer = self.pointer_x.get_untracked();
        let keyboard = self.keyboard_ts.get_untracked();
        let (x, at) = if let Some(px) = pointer {
            (
                px,
                shown_left + (px / self.plot_width).clamp(0.0, 1.0) as f64 * span,
            )
        } else if let Some(ts) = keyboard {
            let at = ts as f64;
            let x = ((at - shown_left) / span * f64::from(self.plot_width)) as f32;
            if !(0.0..=self.plot_width).contains(&x) {
                self.clear_hover();
                return;
            }
            (x, at)
        } else {
            self.clear_hover();
            return;
        };
        let (cpu, mem) = self.hover_values(window, shown_left, span, at);
        self.hover_point.set(Some(HoverPoint { x, cpu, mem }));
        let tip = HoverTip {
            ts: at.round() as i64,
            cpu,
            mem,
        };
        if self.hover_tip.get_untracked() != Some(tip) {
            self.hover_tip.set(Some(tip));
        }
    }

    fn ensure_hover_loop(self: &Rc<Self>) {
        if self.hover_loop.get() || !self.hover_should_run() {
            return;
        }
        self.hover_loop.set(true);
        let inner = Rc::clone(self);
        spawn(async move {
            Rc::clone(&inner).hover_loop_task().await;
            inner.hover_loop.set(false);
            if inner.hover_should_run() {
                inner.ensure_hover_loop();
            }
        });
    }

    async fn hover_loop_task(self: Rc<Self>) {
        let mut last_tip: Option<(Instant, Option<f32>, Option<i64>)> = None;
        loop {
            if !self.hover_should_run() {
                self.clear_hover();
                break;
            }
            let _ = next_frame().await;
            if !self.hover_should_run() {
                self.clear_hover();
                break;
            }
            let Some(window) = *self.window.borrow() else {
                self.clear_hover();
                break;
            };
            let span = window.domain[1] - window.domain[0];
            if !span.is_finite() || span <= 0.0 {
                self.clear_hover();
                continue;
            }
            let shown_left = if window.range.auto_refresh() {
                if let Some(epoch) = self.axis_epoch.get() {
                    let shown = self.axis_shown.value().await;
                    epoch + f64::from(shown)
                } else {
                    window.domain[0]
                }
            } else {
                window.domain[0]
            };
            if !self.hover_should_run() {
                self.clear_hover();
                break;
            }
            let pointer = self.pointer_x.get_untracked();
            let keyboard = self.keyboard_ts.get_untracked();
            let (x, at) = if let Some(px) = pointer {
                (
                    px,
                    shown_left + (px / self.plot_width).clamp(0.0, 1.0) as f64 * span,
                )
            } else if let Some(ts) = keyboard {
                let at = ts as f64;
                let x = ((at - shown_left) / span * f64::from(self.plot_width)) as f32;
                if !(0.0..=self.plot_width).contains(&x) {
                    self.clear_hover();
                    continue;
                }
                (x, at)
            } else {
                self.clear_hover();
                break;
            };
            let (cpu, mem) = self.hover_values(window, shown_left, span, at);
            self.hover_point.set(Some(HoverPoint { x, cpu, mem }));
            let now = Instant::now();
            let due = match last_tip {
                None => true,
                Some((read_at, prev_pointer, prev_keyboard)) => {
                    prev_pointer != pointer
                        || prev_keyboard != keyboard
                        || now.saturating_duration_since(read_at) >= HOVER_TIP_INTERVAL
                }
            };
            if due {
                let tip = HoverTip {
                    ts: at.round() as i64,
                    cpu,
                    mem,
                };
                if self.hover_tip.get_untracked() != Some(tip) {
                    self.hover_tip.set(Some(tip));
                }
                last_tip = Some((now, pointer, keyboard));
            }
        }
    }

    fn copy_from_shortcut(self: &Rc<Self>) {
        if self.copy_available() {
            self.copy_csv();
        }
    }

    fn copy_csv(self: &Rc<Self>) {
        self.copy_failed.set(false);
        let lang = self.lang.get_untracked();
        if !self.copy_available() {
            log_event(
                "INFO",
                if self.error.get() {
                    "history: copy requested while the last query failed"
                } else {
                    "history: copy requested without loaded data"
                },
            );
            self.copy_failed.set(true);
            self.schedule_copied_reset();
            return;
        }
        let Some(window) = *self.window.borrow() else {
            return;
        };
        let (from, to) = (window.domain[0], window.domain[1]);
        let buckets: Vec<Bucket> = self
            .buckets
            .borrow()
            .iter()
            .copied()
            .filter(|bucket| {
                let ts = bucket.ts as f64;
                ts >= from && ts <= to
            })
            .collect();
        let rows = buckets.len();
        let csv = build_csv(&buckets, lang);
        let inner = Rc::clone(self);
        spawn(async move {
            let written = set_clipboard_text(csv).await;
            match written {
                ClipboardWrite::Failed => {
                    inner.copied.set(false);
                    inner.copy_failed.set(true);
                    log_event("WARN", "history: clipboard write failed");
                }
                _ => {
                    inner.copied.set(true);
                    inner.copy_failed.set(false);
                    log_event("INFO", &format!("history: CSV copied ({rows} rows)"));
                }
            }
            inner.schedule_copied_reset();
        });
    }

    fn schedule_copied_reset(self: &Rc<Self>) {
        let seq = self.copy_seq.get().wrapping_add(1);
        self.copy_seq.set(seq);
        let inner = Rc::clone(self);
        spawn(async move {
            timer(Duration::from_millis(1200)).await;
            if inner.copy_seq.get() == seq {
                inner.copied.set(false);
                inner.copy_failed.set(false);
            }
        });
    }
}

fn axis_label_style() -> impl Fn() -> AxisLabelStyle + 'static {
    move || {
        AxisLabelStyle::from(nsh_core::element::Style::default().with(
            nsh_core::StyleKey::FontSize,
            nsh_core::PropertyValue::FontSize(Some(px(theme::CAPTION_SIZE)), None),
        ))
    }
}

fn snapshot_points(snapshot: &ChartSnapshot) -> Vec<ChartPoint> {
    points(snapshot.window.fetch, &snapshot.buckets)
}

fn snapshot_display_points(snapshot: &ChartSnapshot) -> Vec<ChartPoint> {
    let (from, to) = (snapshot.window.domain[0], snapshot.window.domain[1]);
    let mut started = false;
    snapshot_points(snapshot)
        .into_iter()
        .filter(|point| {
            started |= point.has_data;
            started && point.ts as f64 >= from && point.ts as f64 <= to
        })
        .collect()
}

fn snapshot_axis_labels(snapshot: &ChartSnapshot) -> Vec<(f32, String)> {
    axis_labels(
        snapshot.window.range,
        snapshot.window.label,
        &snapshot.buckets,
        X_TICK_COUNT,
    )
}

fn rows_from_points(pts: &[ChartPoint]) -> Rows {
    let n = pts.len();
    let xs: Vec<f64> = pts.iter().map(|p| p.ts as f64).collect();
    let cpus: Vec<f64> = pts.iter().map(|p| p.cpu).collect();
    let mems: Vec<f64> = pts.iter().map(|p| p.mem).collect();
    Rows::from_columns(
        n,
        [("x".into(), xs), ("cpu".into(), cpus), ("mem".into(), mems)],
    )
}

fn y_tick_values() -> Vec<f64> {
    (0..Y_TICK_COUNT)
        .map(|k| Y_AXIS_MAX - (Y_AXIS_MAX - Y_AXIS_MIN) * k as f64 / (Y_TICK_COUNT - 1) as f64)
        .collect()
}

fn line_elements(pts: &[ChartPoint], domain: [f64; 2]) -> Vec<AnyElement> {
    let mut elements = Vec::new();
    for run in smoothed_runs(pts, domain[0], domain[1]) {
        let len = run.len();
        let run_x: Vec<f64> = run.iter().map(|point| point.ts).collect();
        let run_cpu: Vec<f64> = run.iter().map(|point| point.cpu).collect();
        let run_mem: Vec<f64> = run.iter().map(|point| point.mem).collect();
        let cpu_rows =
            Rows::from_columns(len, [("x".into(), run_x.clone()), ("cpu".into(), run_cpu)]);
        let mem_rows = Rows::from_columns(len, [("x".into(), run_x), ("mem".into(), run_mem)]);
        elements.push(
            line()
                .data(cpu_rows)
                .x(RowAccessor::key("x"))
                .y(RowAccessor::key("cpu"))
                .curve(|| Curve::Linear)
                .stroke_color(theme::cpu_color)
                .stroke_width(px(1.0))
                .into_element(),
        );
        elements.push(
            line()
                .data(mem_rows)
                .x(RowAccessor::key("x"))
                .y(RowAccessor::key("mem"))
                .curve(|| Curve::Linear)
                .stroke_color(theme::mem_color)
                .stroke_width(px(1.0))
                .into_element(),
        );
    }
    elements
}

fn plot_motion(inner: &HistoryInner) -> PlotMotion {
    let _ = inner.transition_rev.get();
    let duration = inner
        .transition
        .borrow()
        .as_ref()
        .map(|transition| transition.duration_ms);
    let update = match duration {
        Some(duration_ms) => Timing::new(duration_ms, Easing::EaseInOut).frame_rate(CHART_FPS),
        None => Timing::new(UPDATE_DURATION_MS, Easing::Linear).frame_rate(CHART_FPS),
    };
    PlotMotion {
        pointer: Some(Spring {
            stiffness: 420.0,
            damping: 34.0,
            mass: 1.0,
            ..Spring::default()
        }),
        enter: Some(Timing::new(110.0, Easing::EaseOut)),
        exit: Some(Timing::new(90.0, Easing::EaseIn)),
        appear: Some(Timing::new(320.0, Easing::Bezier(0.16, 1.0, 0.3, 1.0)).frame_rate(CHART_FPS)),
        update: Some(update),
    }
}

fn copy_feedback() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(180.0).easing(Easing::EaseOut))
        .track(
            MotionChannel::Opacity,
            [Keyframe::at(0.0, 0.0), Keyframe::at(1.0, 1.0)],
        )
        .track(
            MotionChannel::Scale,
            [Keyframe::at(0.0, 0.8), Keyframe::at(1.0, 1.0)],
        )
}

struct AxisTick {
    anchor: f32,
    width: f32,
    text: String,
}

fn chart_ticks(
    labels: &[(f32, String)],
    label_domain: (f64, f64),
    domain: (f64, f64),
    plot_width: f32,
) -> Vec<AxisTick> {
    let css = format!("{AXIS_LABEL_SIZE}px {}", theme::font_family_css());
    let widths: Vec<f32> = labels
        .iter()
        .map(|(_, text)| measure_text(&css, text).0)
        .collect();
    let (label_from, label_to) = label_domain;
    let span = domain.1 - domain.0;
    let anchors: Vec<f32> = labels
        .iter()
        .map(|(frac, _)| {
            let value = label_from + f64::from(*frac) * (label_to - label_from);
            if span > 0.0 {
                (((value - domain.0) / span) as f32 * plot_width).clamp(0.0, plot_width)
            } else {
                0.0
            }
        })
        .collect();
    let kept = fit_axis_labels(&anchors, &widths, AXIS_LABEL_GAP);
    kept.into_iter()
        .zip(anchors)
        .zip(widths)
        .zip(labels.iter())
        .filter(|(((keep, _), _), _)| *keep)
        .map(|(((_, anchor), width), (_, text))| AxisTick {
            anchor,
            width,
            text: text.clone(),
        })
        .collect()
}

fn x_axis_view(inner: Rc<HistoryInner>) -> impl IntoElement {
    let plot_width = inner.plot_width;
    let css = format!("{AXIS_LABEL_SIZE}px {}", theme::font_family_css());
    let offset = inner.axis_offset;
    let draw_inner = Rc::clone(&inner);
    let canvas = canvas(move || {
        let _ = draw_inner.chart_rev.get();
        let labels = draw_inner.axis_labels();
        let label_domain = draw_inner.label_domain();
        let domain = draw_inner.chart_domain();
        let ticks = chart_ticks(&labels, label_domain, (domain[0], domain[1]), plot_width);
        let tick_width = theme::hairline();
        let tick_color = color(nsh_base::theme().foreground.opacity(0.3));
        let mut painter = Painter::new()
            .fill_style(tick_color)
            .font(&css)
            .text_baseline(CanvasTextBaseline::Top);
        for tick in &ticks {
            painter = painter.fill_rect(
                px(tick.anchor - tick_width * 0.5),
                px(0.0),
                px(tick_width),
                px(4.0),
            );
        }
        painter = painter
            .fill_style_from_view(SvgPaint::CurrentColor)
            .font(&css)
            .text_baseline(CanvasTextBaseline::Top);
        for tick in &ticks {
            let half = tick.width * 0.5;
            let (align, x) = if tick.anchor - half < 0.0 {
                (CanvasTextAlign::Left, 0.0)
            } else if tick.anchor + half > plot_width {
                (CanvasTextAlign::Right, plot_width)
            } else {
                (CanvasTextAlign::Center, tick.anchor)
            };
            painter = painter
                .text_align(align)
                .fill_text(&tick.text, px(x), px(AXIS_LABEL_TOP));
        }
        painter
    })
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .w(px(plot_width + 2.0))
    .h(px(AXIS_HEIGHT))
    .text_color(dim)
    .pointer_events(PointerEvents::None);
    view()
        .w(px(plot_width))
        .h(px(AXIS_HEIGHT))
        .relative()
        .flex_none()
        .text_color(dim)
        .bind_translate_x(&offset)
        .child(canvas)
}

fn zoom_axis_canvas(
    inner: &Rc<HistoryInner>,
    ticks: Vec<AxisTick>,
    layer_domain: [f64; 2],
    from: [f64; 2],
    to: [f64; 2],
    css: &str,
    plot_width: f32,
) -> impl IntoElement {
    let span_from = from[1] - from[0];
    let span_to = to[1] - to[0];
    let layer_span = (layer_domain[1] - layer_domain[0]) as f32;
    let layer_from = (layer_domain[0] - from[0]) as f32;
    let shown_from = inner.zoom_ease.mul((to[0] - from[0]) as f32);
    let shown_span = inner
        .zoom_ease
        .mul((span_to - span_from) as f32)
        .add(span_from as f32);
    let scale = inner.anim_zero.add(layer_span).div(&shown_span);
    let offset = inner
        .anim_zero
        .add(layer_from)
        .sub(&shown_from)
        .mul(plot_width)
        .div(&shown_span);
    let x_nodes: Vec<AnimatedNode> = ticks
        .iter()
        .map(|tick| scale.mul(tick.anchor).add(&offset))
        .collect();
    let tick_width = theme::hairline();
    let tick_half = tick_width * 0.5;
    let tick_nodes: Vec<AnimatedNode> = ticks
        .iter()
        .map(|tick| scale.mul(tick.anchor).add(&offset).sub(tick_half))
        .collect();
    let left_edge = offset;
    let right_edge = scale.mul(plot_width).add(&offset);
    let css = css.to_owned();
    let canvas = canvas(move || {
        let tick_color = color(nsh_base::theme().foreground.opacity(0.3));
        let mut painter = Painter::new()
            .fill_style(tick_color)
            .font(&css)
            .text_baseline(CanvasTextBaseline::Top);
        for x in tick_nodes.iter() {
            painter = painter.fill_rect(x, px(0.0), px(tick_width), px(4.0));
        }
        painter = painter
            .fill_style_from_view(SvgPaint::CurrentColor)
            .font(&css)
            .text_baseline(CanvasTextBaseline::Top);
        for (tick, x) in ticks.iter().zip(x_nodes.iter()) {
            let half = tick.width * 0.5;
            let (align, x) = if tick.anchor - half < 0.0 {
                (CanvasTextAlign::Left, left_edge)
            } else if tick.anchor + half > plot_width {
                (CanvasTextAlign::Right, right_edge)
            } else {
                (CanvasTextAlign::Center, *x)
            };
            painter = painter
                .text_align(align)
                .fill_text(&tick.text, &x, px(AXIS_LABEL_TOP));
        }
        painter
    })
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .w(px(plot_width + 2.0))
    .h(px(AXIS_HEIGHT))
    .text_color(dim)
    .pointer_events(PointerEvents::None);
    canvas
}

fn transition_axes(
    inner: Rc<HistoryInner>,
    outgoing: Rc<ChartSnapshot>,
    from: [f64; 2],
    to: [f64; 2],
) -> impl IntoElement {
    let plot_width = inner.plot_width;
    let css = format!("{AXIS_LABEL_SIZE}px {}", theme::font_family_css());
    let old_domain = outgoing.window.domain;
    let old_labels = snapshot_axis_labels(&outgoing);
    let old_label_domain = (
        outgoing.window.label.from as f64,
        outgoing.window.label.to as f64,
    );
    let old_ticks = chart_ticks(
        &old_labels,
        old_label_domain,
        (old_domain[0], old_domain[1]),
        plot_width,
    );
    let new_domain = inner.chart_domain();
    let new_labels = inner.axis_labels();
    let new_label_domain = inner.label_domain();
    let new_ticks = chart_ticks(
        &new_labels,
        new_label_domain,
        (new_domain[0], new_domain[1]),
        plot_width,
    );
    let old_canvas = zoom_axis_canvas(&inner, old_ticks, old_domain, from, to, &css, plot_width);
    let new_canvas = zoom_axis_canvas(&inner, new_ticks, new_domain, from, to, &css, plot_width);
    view()
        .w(px(plot_width))
        .h(px(AXIS_HEIGHT))
        .relative()
        .overflow_hidden()
        .flex_none()
        .text_color(dim)
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(plot_width + 2.0))
                .h(px(AXIS_HEIGHT))
                .pointer_events(PointerEvents::None)
                .bind_opacity(&inner.old_alpha)
                .child(old_canvas),
        )
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(plot_width + 2.0))
                .h(px(AXIS_HEIGHT))
                .pointer_events(PointerEvents::None)
                .bind_opacity(&inner.new_alpha)
                .child(new_canvas),
        )
}

fn axis_content(inner: Rc<HistoryInner>) -> AnyElement {
    let _ = inner.transition_rev.get();
    let transition = {
        let borrow = inner.transition.borrow();
        borrow.as_ref().map(|transition| {
            (
                Rc::clone(&transition.outgoing),
                transition.from,
                transition.to,
            )
        })
    };
    if let Some((outgoing, from, to)) = transition {
        transition_axes(inner, outgoing, from, to).into_element()
    } else {
        x_axis_view(inner).into_element()
    }
}

fn hover_value_line(lang: Language, cpu: Option<f64>, mem: Option<f64>) -> String {
    let value = |v: Option<f64>| v.map_or_else(|| "--".to_string(), |v| format!("{v:.1}%"));
    format!(
        "{} {}  {} {}",
        t(lang, "chart.cpu"),
        value(cpu),
        t(lang, "chart.mem"),
        value(mem)
    )
}

fn hover_line(inner: Rc<HistoryInner>) -> impl IntoElement {
    let point = inner.hover_point;
    let width = inner.plot_width;
    let line_width = theme::hairline();
    view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .w(px(line_width))
        .left(move || {
            px(point
                .get()
                .map_or(0.0, |p| p.x.clamp(0.0, (width - line_width).max(0.0))))
        })
        .opacity(move || {
            if point.get().is_some() {
                1.0_f32
            } else {
                0.0_f32
            }
        })
        .bg(move || nsh_base::theme().foreground.opacity(0.3))
        .pointer_events(PointerEvents::None)
}

fn hover_dot(
    inner: Rc<HistoryInner>,
    metric: fn(&HoverPoint) -> Option<f64>,
    color: fn() -> Hsla,
) -> impl IntoElement {
    let point = inner.hover_point;
    let style_inner = Rc::clone(&inner);
    let ring_width = if theme::IS_MACOS {
        theme::hairline()
    } else {
        2.0
    };
    view()
        .absolute()
        .w(px(0.0))
        .h(px(0.0))
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .style_with(move |s| {
            let Some(p) = point.get() else {
                return s.hidden();
            };
            let Some(value) = metric(&p) else {
                return s.hidden();
            };
            let height = style_inner.plot_height.get().max(1.0);
            let inset = style_inner.hover_inset();
            let room = (height - 2.0 * inset).max(0.0);
            let fraction =
                ((Y_AXIS_MAX - value) / (Y_AXIS_MAX - Y_AXIS_MIN)).clamp(0.0, 1.0) as f32;
            let y = inset + fraction * room;
            s.left(px(p.x)).top(px(y))
        })
        .child(
            view()
                .flex_none()
                .app_class(Some(SharedString::from(format!(
                    "w-2.5 h-2.5 rounded-full border-[{ring_width}px] border-popover"
                ))))
                .bg(color),
        )
}

fn hover_tooltip(inner: Rc<HistoryInner>) -> impl IntoElement {
    let tip = inner.hover_tip;
    let style_inner = Rc::clone(&inner);
    let first_inner = Rc::clone(&inner);
    let second_inner = Rc::clone(&inner);
    let css = format!("{AXIS_LABEL_SIZE}px {}", theme::font_family_css());
    view()
        .absolute()
        .app_class(tooltip_card_class())
        .flex_col()
        .pointer_events(PointerEvents::None)
        .style_with(move |s| {
            let Some(hover) = tip.get() else {
                return s.hidden();
            };
            let Some(point) = style_inner.hover_point.get() else {
                return s.hidden();
            };
            let first = format_ts_full(hover.ts);
            let second = hover_value_line(style_inner.lang.get(), hover.cpu, hover.mem);
            let width = measure_text(&css, &first)
                .0
                .max(measure_text(&css, &second).0)
                + 18.0;
            let line_height = text_metrics(&css, "0").height.0;
            let height = line_height * 2.0 + 10.0;
            let plot_width = style_inner.plot_width;
            let plot_height = style_inner.plot_height.get().max(1.0);
            let anchor_y = style_inner.pointer_y.get().unwrap_or(plot_height * 0.5);
            let left = if point.x > plot_width * 0.5 {
                point.x - 12.0 - width
            } else {
                point.x + 12.0
            };
            let top = if anchor_y > plot_height * 0.5 {
                anchor_y - 12.0 - height
            } else {
                anchor_y + 12.0
            };
            let left = left.clamp(0.0, (plot_width - width).max(0.0));
            let top = top.clamp(0.0, (plot_height - height).max(0.0));
            s.left(px(left)).top(px(top))
        })
        .child(
            text(move || {
                first_inner
                    .hover_tip
                    .get()
                    .map(|tip| format_ts_full(tip.ts))
                    .unwrap_or_default()
            })
            .text_size(px(theme::CAPTION_SIZE))
            .text_color(move || nsh_base::theme().popover_foreground),
        )
        .child(
            text(move || {
                second_inner
                    .hover_tip
                    .get()
                    .map(|tip| hover_value_line(second_inner.lang.get(), tip.cpu, tip.mem))
                    .unwrap_or_default()
            })
            .text_size(px(theme::CAPTION_SIZE))
            .text_color(move || nsh_base::theme().popover_foreground),
        )
}

fn legend_entry(
    inner: &Rc<HistoryInner>,
    name_key: &'static str,
    color: fn() -> Hsla,
    metric: fn(&Bucket) -> f64,
) -> impl IntoElement {
    let lang = inner.lang;
    let value_inner = Rc::clone(inner);
    let value = move || {
        let _ = value_inner.rev.get();
        value_inner
            .buckets
            .borrow()
            .last()
            .map(|bucket| format_percent(metric(bucket)))
            .unwrap_or_else(|| "--%".to_string())
    };
    let value_label = value.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .label(move || {
            SharedString::from(format!("{}: {}", t(lang.get(), name_key), value_label()))
        })
        .child(view().w(px(8.0)).h(px(8.0)).rounded_full().bg(color))
        .child(
            text(move || SharedString::from(t(lang.get(), name_key).to_string()))
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(dim),
        )
        .child(
            text(move || SharedString::from(value()))
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(fg),
        )
}

fn history_legend(inner: &Rc<HistoryInner>) -> impl IntoElement {
    let note_cond = Rc::clone(inner);
    let note_then = Rc::clone(inner);
    view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .child(legend_entry(inner, "chart.cpu", theme::cpu_color, |b| {
                    b.cpu
                }))
                .child(legend_entry(inner, "chart.mem", theme::mem_color, |b| {
                    b.mem
                })),
        )
        .child(when(
            move || {
                let _ = note_cond.rev.get();
                !note_cond.displayed_range().auto_refresh()
                    && !note_cond.buckets.borrow().is_empty()
            },
            move || {
                let text_inner = Rc::clone(&note_then);
                let label_inner = Rc::clone(&note_then);
                text(move || {
                    let _ = text_inner.rev.get();
                    let lang = text_inner.lang.get();
                    text_inner
                        .buckets
                        .borrow()
                        .last()
                        .map(|bucket| {
                            format!("{} {}", t(lang, "chart.latest"), fmt_date_time(bucket.ts))
                        })
                        .unwrap_or_default()
                })
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(faint)
                .label(move || {
                    let _ = label_inner.rev.get();
                    SharedString::from(t(label_inner.lang.get(), "chart.latest"))
                })
            },
        ))
}

fn chart_status_view(inner: &Rc<HistoryInner>) -> Option<AnyElement> {
    let _ = inner.rev.get();
    let status = inner.chart_status();
    if status == ChartStatus::Ready {
        return None;
    }
    let lang = inner.lang.get();
    let empty = inner.buckets.borrow().is_empty();
    let (title, hint, is_error) = match status {
        ChartStatus::Loading => (t(lang, "chart.loading").to_string(), None, false),
        ChartStatus::Error => (
            t(lang, "chart.error").to_string(),
            Some(
                t(
                    lang,
                    if empty {
                        "chart.error_hint"
                    } else {
                        "chart.error_stale_hint"
                    },
                )
                .to_string(),
            ),
            true,
        ),
        ChartStatus::NoData => (
            t(lang, "chart.no_data").to_string(),
            Some(t(lang, "chart.no_data_hint").to_string()),
            false,
        ),
        ChartStatus::Ready => return None,
    };
    let mut message = view()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .max_w(px(430.0))
        .role(if is_error {
            AccessibilityRole::Alert
        } else {
            AccessibilityRole::Summary
        })
        .label(title.clone())
        .child(
            text(title)
                .text_size(px(theme::BODY_SIZE))
                .text_color(move || {
                    if is_error {
                        theme::critical_color()
                    } else {
                        dim()
                    }
                }),
        );
    if let Some(hint) = hint {
        message = message.child(
            text(hint)
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(faint),
        );
    }
    Some(
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .justify_center()
            .child(message)
            .into_element(),
    )
}

fn chart_plot(inner: Rc<HistoryInner>) -> impl IntoElement {
    let lang = inner.lang;
    let y_ticks = y_tick_values();

    let data_inner = Rc::clone(&inner);
    let plot_data = move || -> Rows {
        let _ = data_inner.chart_rev.get();
        let pts = data_inner.display_points();
        rows_from_points(&pts)
    };

    let scale_inner = Rc::clone(&inner);
    let x_scale = move || {
        let _ = scale_inner.chart_rev.get();
        Some(Scale::Linear {
            domain: Some(scale_inner.chart_domain()),
            reverse: false,
        })
    };

    let lines_inner = Rc::clone(&inner);
    let lines = dynamic(move || -> Vec<AnyElement> {
        let _ = lines_inner.chart_rev.get();
        let domain = lines_inner.chart_domain();
        let pts = lines_inner.points();
        line_elements(&pts, domain)
    });

    let description_inner = Rc::clone(&inner);
    let chart_description = move || -> String {
        let _ = description_inner.rev.get();
        let lang = description_inner.lang.get();
        let range = description_inner.displayed_range();
        let range_label = range.label(lang);
        let latest = description_inner.buckets.borrow().last().copied();
        match latest {
            Some(bucket) => format!(
                "{} {} · {} {} {} / {} {}",
                t(lang, "chart.a11y.range"),
                range_label,
                t(lang, "chart.latest"),
                t(lang, "chart.cpu"),
                format_percent(bucket.cpu),
                t(lang, "chart.mem"),
                format_percent(bucket.mem)
            ),
            None => format!("{} {}", t(lang, "chart.a11y.range"), range_label),
        }
    };

    let hover_index_inner = Rc::clone(&inner);
    let interactive_inner = Rc::clone(&inner);
    let motion_inner = Rc::clone(&inner);
    let plot = plot()
        .data(plot_data)
        .x(RowAccessor::key("x"))
        .x_scale(x_scale)
        .y_scale(Some(Scale::Linear {
            domain: Some([Y_AXIS_MIN, Y_AXIS_MAX]),
            reverse: false,
        }))
        .motion(move || Some(plot_motion(&motion_inner)))
        .interactive(move || {
            let _ = interactive_inner.rev.get();
            !interactive_inner.switching()
        })
        .appear_generation(Some(AppearKey::Number(1.0)))
        .accessibility_label(move || {
            SharedString::from(t(lang.get(), "chart.a11y.chart").to_string())
        })
        .accessibility_value(move || {
            Some(nsh_base::plot::PlotAccessibilityValue {
                min: None,
                max: None,
                now: None,
                text: Some(SharedString::from(chart_description())),
            })
        })
        .on_hover_change(move |index: &Option<u32>| {
            let ts = index.and_then(|idx| {
                hover_index_inner
                    .display_points()
                    .get(idx as usize)
                    .map(|point| point.ts)
            });
            hover_index_inner.keyboard_ts.set(ts);
            hover_index_inner.hover_changed();
        })
        .text_size(px(theme::CAPTION_SIZE))
        .text_color(dim)
        .flex_1()
        .w_full()
        .child(
            grid()
                .y(y_ticks.clone())
                .stroke_color(move || color(nsh_base::theme().foreground.opacity(0.12)))
                .stroke_width(px(theme::hairline())),
        )
        .child(lines)
        .child(
            plot_axis()
                .placement(AxisPlacement::Left)
                .tick_values(y_ticks)
                .format(TickFormat::from_fn(|v: f64, _| {
                    SharedString::from(format!("{v:.0}"))
                }))
                .label_class("pr-1.5")
                .label_style(axis_label_style())
                .tick_class(SharedString::from(format!(
                    "w-1 h-[{}px] bg-foreground/30",
                    theme::hairline()
                ))),
        );
    view()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .bind_opacity(&inner.new_alpha)
        .child(plot)
}

fn outgoing_plot(inner: Rc<HistoryInner>, snapshot: Rc<ChartSnapshot>) -> AnyElement {
    let y_ticks = y_tick_values();
    let data_snapshot = Rc::clone(&snapshot);
    let plot_data = move || -> Rows {
        let pts = snapshot_display_points(&data_snapshot);
        rows_from_points(&pts)
    };
    let from = snapshot.window.domain;
    let scale_inner = Rc::clone(&inner);
    let x_scale = move || {
        let armed = scale_inner.zoom_armed.get();
        let domain = if armed {
            scale_inner
                .transition
                .borrow()
                .as_ref()
                .map_or(from, |transition| transition.to)
        } else {
            from
        };
        Some(Scale::Linear {
            domain: Some(domain),
            reverse: false,
        })
    };
    let lines_snapshot = Rc::clone(&snapshot);
    let lines = dynamic(move || -> Vec<AnyElement> {
        let pts = snapshot_points(&lines_snapshot);
        line_elements(&pts, lines_snapshot.window.domain)
    });
    let motion_inner = Rc::clone(&inner);
    let label_inner = Rc::clone(&inner);
    let plot = plot()
        .data(plot_data)
        .x(RowAccessor::key("x"))
        .x_scale(x_scale)
        .y_scale(Some(Scale::Linear {
            domain: Some([Y_AXIS_MIN, Y_AXIS_MAX]),
            reverse: false,
        }))
        .motion(move || Some(plot_motion(&motion_inner)))
        .appear_generation(Option::<AppearKey>::None)
        .interactive(false)
        .accessibility_label(move || {
            SharedString::from(t(label_inner.lang.get(), "chart.a11y.chart").to_string())
        })
        .text_size(px(theme::CAPTION_SIZE))
        .text_color(dim)
        .flex_1()
        .w_full()
        .child(
            grid()
                .y(y_ticks.clone())
                .stroke_color(move || color(nsh_base::theme().foreground.opacity(0.12)))
                .stroke_width(px(theme::hairline())),
        )
        .child(lines)
        .child(
            plot_axis()
                .placement(AxisPlacement::Left)
                .tick_values(y_ticks)
                .format(TickFormat::from_fn(|v: f64, _| {
                    SharedString::from(format!("{v:.0}"))
                }))
                .label_class("pr-1.5")
                .label_style(axis_label_style())
                .tick_class(SharedString::from(format!(
                    "w-1 h-[{}px] bg-foreground/30",
                    theme::hairline()
                ))),
        );
    view()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .bind_opacity(&inner.old_alpha)
        .child(plot)
        .into_element()
}

fn history_body(inner: Rc<HistoryInner>) -> impl IntoElement {
    let chart_cond = Rc::clone(&inner);
    let chart_then = Rc::clone(&inner);
    let chart = when(
        move || {
            let _ = chart_cond.rev.get();
            chart_cond.has_chart()
        },
        move || {
            let overlay_inner = Rc::clone(&chart_then);
            let overlay = dynamic(move || -> Option<AnyElement> {
                let _ = overlay_inner.transition_rev.get();
                let outgoing = overlay_inner
                    .transition
                    .borrow()
                    .as_ref()
                    .map(|transition| Rc::clone(&transition.outgoing));
                outgoing.map(|snapshot| outgoing_plot(Rc::clone(&overlay_inner), snapshot))
            });
            view()
                .flex_1()
                .w_full()
                .relative()
                .flex_col()
                .child(overlay)
                .child(chart_plot(Rc::clone(&chart_then)))
        },
    );
    let status_inner = Rc::clone(&inner);
    let status = dynamic(move || chart_status_view(&status_inner));
    let axis_inner = Rc::clone(&inner);
    let axis = dynamic(move || axis_content(Rc::clone(&axis_inner)));
    let move_inner = Rc::clone(&inner);
    let leave_inner = Rc::clone(&inner);
    let layout_inner = Rc::clone(&inner);
    let line_inner = Rc::clone(&inner);
    let cpu_inner = Rc::clone(&inner);
    let mem_inner = Rc::clone(&inner);
    let tip_inner = Rc::clone(&inner);
    view()
        .flex_1()
        .w_full()
        .flex_col()
        .gap(px(4.0))
        .child(history_legend(&inner))
        .child(
            view()
                .flex_1()
                .w_full()
                .flex_col()
                .child(
                    view()
                        .flex_1()
                        .w_full()
                        .flex_col()
                        .pl(px(PLOT_LEFT_INSET))
                        .pr(px(PLOT_RIGHT_INSET))
                        .child(
                            view()
                                .flex_1()
                                .w_full()
                                .relative()
                                .flex_col()
                                .on_layout(move |bounds: &Bounds<Points>| {
                                    layout_inner.plot_height.set(bounds.size.height.0);
                                })
                                .on_mouse_move(move |event: &MouseEvent| {
                                    if move_inner.switching() {
                                        move_inner.pointer_x.set(None);
                                        move_inner.pointer_y.set(None);
                                        move_inner.clear_hover();
                                        return;
                                    }
                                    let x = event.position.x.0;
                                    let y = event.position.y.0;
                                    if x.is_finite()
                                        && y.is_finite()
                                        && (0.0..=move_inner.plot_width).contains(&x)
                                    {
                                        move_inner.pointer_x.set(Some(x));
                                        move_inner.pointer_y.set(Some(y.max(0.0)));
                                        move_inner.hover_changed();
                                    } else {
                                        move_inner.pointer_x.set(None);
                                        move_inner.pointer_y.set(None);
                                        move_inner.clear_hover();
                                    }
                                })
                                .on_mouse_leave(move |_: &MouseEvent| {
                                    leave_inner.pointer_x.set(None);
                                    leave_inner.pointer_y.set(None);
                                    leave_inner.hover_point.set(None);
                                    leave_inner.hover_tip.set(None);
                                })
                                .child(chart)
                                .child(hover_line(line_inner))
                                .child(hover_dot(cpu_inner, |p| p.cpu, theme::cpu_color))
                                .child(hover_dot(mem_inner, |p| p.mem, theme::mem_color))
                                .child(hover_tooltip(tip_inner))
                                .child(status),
                        ),
                )
                .child(
                    view()
                        .w_full()
                        .h(px(AXIS_HEIGHT))
                        .pl(px(PLOT_LEFT_INSET))
                        .pr(px(PLOT_RIGHT_INSET))
                        .child(axis),
                ),
        )
}

pub(crate) fn history_view(lang: Signal<Language>, popup_width: f32) -> impl IntoElement {
    let axis_shown = animated_value(0.0);
    let axis_layout = animated_value(0.0);
    let axis_rate = animated_value(0.0);
    let axis_offset = axis_layout.sub(&axis_shown).mul(&axis_rate);
    let zoom_progress = animated_value(1.0);
    let anim_zero = animated_value(0.0);
    let mut fade_t = Vec::with_capacity(17);
    let mut fade_a = Vec::with_capacity(17);
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        fade_t.push(t);
        fade_a.push(range_fade_in(t));
    }
    let new_alpha = zoom_progress.interpolate(&fade_t, &fade_a);
    let old_alpha = new_alpha.mul(-1.0).add(1.0);
    let zoom_ease = zoom_progress.interpolate_with(
        &[0.0, 1.0],
        AnimationOutput::Numbers(vec![0.0, 1.0]),
        Interpolation {
            easing: Easing::EaseInOut,
            ..Interpolation::default()
        },
    );
    let inner = Rc::new(HistoryInner {
        lang,
        range: signal(TimeRange::Min5),
        buckets: RefCell::new(Vec::new()),
        loading: Cell::new(true),
        error: Cell::new(false),
        query: RefCell::new(None),
        window: RefCell::new(None),
        live_clock: Cell::new(LiveClock::new()),
        pending: RefCell::new(None),
        transition: RefCell::new(None),
        switch_seq: Cell::new(0),
        load_seq: Cell::new(0),
        retry_at: RefCell::new(None),
        retry_attempts: Cell::new(0),
        data_error_logged: Cell::new(false),
        first_data_logged: Cell::new(false),
        config_watcher: RefCell::new(ConfigWatcher::new().without_retry()),
        plot_width: (popup_width - 2.0 * POPUP_PADDING - PLOT_LEFT_INSET - PLOT_RIGHT_INSET)
            .max(1.0),
        axis_shown,
        axis_layout,
        axis_rate,
        axis_offset,
        axis_epoch: Cell::new(None),
        zoom_progress,
        zoom_ease,
        new_alpha,
        old_alpha,
        anim_zero,
        transition_rev: signal(0u64),
        zoom_armed: signal(false),
        pointer_x: signal(Option::<f32>::None),
        pointer_y: signal(Option::<f32>::None),
        hover_point: signal(Option::<HoverPoint>::None),
        hover_tip: signal(Option::<HoverTip>::None),
        keyboard_ts: signal(Option::<i64>::None),
        hover_loop: Cell::new(false),
        plot_height: Cell::new(0.0),
        y_inset: Cell::new(0.0),
        rev: signal(0u64),
        chart_rev: signal(0u64),
        copied: signal(false),
        copy_failed: signal(false),
        copy_seq: Cell::new(0),
    });

    let loop_inner = Rc::clone(&inner);
    spawn(async move {
        timer(Duration::from_millis(16)).await;
        loop_inner.reload_config();
        loop_inner.load_data();
        log_event(
            "INFO",
            &format!("history: window created at {}ms", crate::elapsed_ms()),
        );
        let mut last_reload = Instant::now();
        loop {
            timer(SLIDE_INTERVAL).await;
            let config_changed = loop_inner.reload_config();
            let live = loop_inner.range.get().auto_refresh();
            let retry_due = !live
                && loop_inner
                    .retry_at
                    .borrow()
                    .is_some_and(|at| Instant::now() >= at);
            if live {
                if last_reload.elapsed() >= DATA_RELOAD_INTERVAL && !loop_inner.switching() {
                    last_reload = Instant::now();
                    loop_inner.load_data();
                }
                loop_inner.advance_window(now_ms());
            } else if retry_due {
                loop_inner.load_data();
            }
            if config_changed {
                loop_inner.bump();
            }
        }
    });

    let lang_sig = inner.lang;
    let range_sig = inner.range;

    let shortcut_inner = Rc::clone(&inner);
    on_key("mod+c", move |_| {
        shortcut_inner.copy_from_shortcut();
    });

    let shortcut_window = current_window();
    let quit_window = shortcut_window.clone();
    on_key("mod+w", move |_| {
        log_event("INFO", "history: window closed by close shortcut");
        shortcut_window.close();
    });

    let range_width = move || {
        let css = format!("{}px {}", theme::BODY_SIZE, theme::font_family_css());
        let widest = TimeRange::ALL
            .iter()
            .map(|r| measure_text(&css, r.label(lang_sig.get())).0)
            .fold(0.0_f32, f32::max);
        let padding = if theme::IS_MACOS { 10.0 } else { 12.0 };
        (widest + 2.0 * padding + 2.0).ceil()
    };
    let mut range_buttons =
        segmented_track().label(move || SharedString::from(t(lang_sig.get(), "chart.a11y.range")));
    for r in TimeRange::ALL {
        let press_inner = Rc::clone(&inner);
        range_buttons = range_buttons.child(choice_sized(
            move || range_sig.get() == r,
            move || r.label(lang_sig.get()).to_string(),
            range_width,
            move || {
                press_inner.select_range(r);
            },
        ));
    }

    let copy_inner = Rc::clone(&inner);
    let tip_inner = Rc::clone(&inner);
    let hint_inner = Rc::clone(&inner);
    let disabled_inner = Rc::clone(&inner);
    let icon_inner = Rc::clone(&inner);
    let feedback = motion();
    let feedback_inner = Rc::clone(&inner);
    let feedback_active = Rc::new(Cell::new(false));
    effect(move || {
        let active = feedback_inner.copied.get() || feedback_inner.copy_failed.get();
        if active {
            if !feedback_active.replace(true) {
                let _ = feedback.play(copy_feedback());
            }
        } else {
            feedback_active.set(false);
        }
    });
    let copy_button = FocusRing::new()
        .apply_button(
            button()
                .disabled(move || {
                    let _ = disabled_inner.rev.get();
                    !disabled_inner.copy_available()
                })
                .disabled_style(|s| {
                    s.bg(theme::control_fill_disabled())
                        .border_color(theme::control_stroke_default())
                })
                .accessibility_label(move || {
                    let _ = tip_inner.rev.get();
                    SharedString::from(t(tip_inner.lang.get(), tip_inner.copy_hint_key()))
                })
                .tooltip(
                    tooltip().app_class(tooltip_card_class()).child(
                        text(move || {
                            let _ = hint_inner.rev.get();
                            SharedString::from(t(hint_inner.lang.get(), hint_inner.copy_hint_key()))
                        })
                        .text_size(px(theme::CAPTION_SIZE))
                        .text_color(move || nsh_base::theme().popover_foreground),
                    ),
                )
                .on_press(move || {
                    copy_inner.copy_csv();
                })
                .h(px(theme::CONTROL_HEIGHT))
                .w(px(theme::CONTROL_HEIGHT))
                .flex_row()
                .items_center()
                .justify_center()
                .rounded(px(CONTROL_RADIUS))
                .when(theme::IS_MACOS, |v| v.border_curve(BorderCurve::Continuous))
                .bg(theme::control_fill_default())
                .border(px(theme::hairline()))
                .border_color(theme::control_stroke_default())
                .transition_colors()
                .duration(150.0)
                .ease_out()
                .hover(move |s| s.bg(theme::control_fill_secondary()))
                .active(move |s| s.bg(theme::control_fill_tertiary())),
        )
        .child(view().bind_motion(&feedback).child(dynamic({
            move || -> AnyElement {
                let _ = icon_inner.rev.get();
                let copied = icon_inner.copied.get();
                let failed = icon_inner.copy_failed.get();
                if copied {
                    icons::circle_check()
                        .text_color(theme::success_color())
                        .into_element()
                } else if failed {
                    icons::circle_alert()
                        .text_color(theme::critical_color())
                        .into_element()
                } else if icon_inner.copy_available() {
                    icons::copy().text_color(dim).into_element()
                } else {
                    icons::copy()
                        .text_color(theme::text_disabled())
                        .into_element()
                }
            }
        })));

    let header = view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            text(move || SharedString::from(t(lang_sig.get(), "chart.title")))
                .role(AccessibilityRole::Header)
                .text_size(px(theme::BODY_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(range_buttons)
                .child(copy_button),
        );

    let body = history_body(Rc::clone(&inner));

    let mut popup_backdrop = MacOsBackdrop::default();
    popup_backdrop.blending = MacOsBackdropBlending::BehindWindow;
    popup_backdrop.state = MacOsBackdropState::Active;
    let glass_popup = theme::glass_available();

    view()
        .size_full()
        .flex_col()
        .direction(move || layout_direction(lang_sig.get()))
        .p(px(POPUP_PADDING))
        .gap(px(8.0))
        .when(theme::IS_MACOS, |v| {
            let v = v
                .rounded(px(POPUP_RADIUS))
                .overflow_hidden()
                .border_curve(BorderCurve::Continuous);
            if glass_popup {
                v.glass_effect(GlassEffect::Regular)
            } else {
                v.macos_backdrop(Some(popup_backdrop))
            }
        })
        .bg(move || {
            if theme::IS_MACOS && glass_popup {
                theme::glass_popover_wash()
            } else if theme::material_available() {
                AdaptiveColor::TRANSPARENT
            } else {
                nsh_base::theme().background
            }
        })
        .child(header)
        .child(divider())
        .child(body)
        .on_key_down(move |event: &KeyEvent| {
            if is_quit_shortcut(event) {
                log_event("INFO", "history: window closed by close shortcut");
                quit_window.close();
            }
        })
}

#[cfg(test)]
mod tests {
    use super::{open_store_for_read, static_retry_delay};
    use std::path::PathBuf;
    use std::time::Duration;
    use sysvitals_core::store::Store;

    fn temp_database(tag: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "sysvitals-history-test-{tag}-{}-{stamp}.db",
            std::process::id()
        ))
    }

    fn remove_database(path: &std::path::Path) {
        let base = path.display().to_string();
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{base}{suffix}"));
        }
    }

    #[test]
    fn static_retry_delay_backs_off_and_caps() {
        assert_eq!(static_retry_delay(0), Duration::from_secs(3));
        assert_eq!(static_retry_delay(1), Duration::from_secs(6));
        assert_eq!(static_retry_delay(2), Duration::from_secs(12));
        assert_eq!(static_retry_delay(3), Duration::from_secs(30));
        assert_eq!(static_retry_delay(99), Duration::from_secs(30));
    }

    #[test]
    fn a_missing_database_is_created_for_a_manual_launch() {
        let path = temp_database("missing");
        let store = open_store_for_read(&path).expect("a missing file opens as a new store");
        drop(store);
        assert!(path.exists(), "the chart needs a database to query");
        remove_database(&path);
    }

    #[test]
    fn an_existing_database_opens_without_a_write_migration() {
        let path = temp_database("existing");
        {
            let store = Store::open(&path).expect("create the database");
            drop(store);
        }
        let store = open_store_for_read(&path).expect("an existing file opens read-only");
        drop(store);
        remove_database(&path);
    }
}
