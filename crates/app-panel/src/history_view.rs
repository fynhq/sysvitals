//! History popup UI: data loading, chart, legend, CSV copy.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nsh_base::plot::{
    grid, line, plot, plot_appear_scope, plot_axis, AppearKey, AxisPlacement, PlotMotion,
    TickFormat, TooltipPlacement,
};
use nsh_base::{button, tooltip};
use nsh_core::element::{RowAccessor, Rows};
use nsh_core::prelude::*;
use nsh_core::GlassEffect;
use sysvitals_core::config_watch::ConfigWatcher;
use sysvitals_core::format::format_percent;
use sysvitals_core::i18n::{t, Language};
use sysvitals_core::store::{floor_to_grid, Bucket, Store};
use sysvitals_support::{log_event, log_sanitize_issues, poll_config, ConfigEvent};

use crate::chart::{
    axis_labels, build_csv, data_runs, fit_axis_labels, fmt_date_time, format_ts_full,
    local_offset_at, points, query_buckets, trim_leading_gap, TimeRange, VisibleQuery,
    AXIS_LABEL_GAP, AXIS_LABEL_SIZE, REFRESH_INTERVAL, X_TICK_COUNT, Y_AXIS_MAX, Y_AXIS_MIN,
    Y_TICK_COUNT,
};
use crate::icons;
use crate::theme::{self, fg, text_secondary as dim, text_tertiary as faint, CONTROL_RADIUS};
use crate::widget::{choice, divider, layout_direction, segmented_track, FocusRing};

const POPUP_RADIUS: f32 = 12.0;
const POPUP_PADDING: f32 = 16.0;
const PLOT_LEFT_INSET: f32 = 32.0;
const PLOT_RIGHT_INSET: f32 = 4.0;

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

struct HistoryInner {
    lang: Signal<Language>,
    range: Signal<TimeRange>,
    buckets: RefCell<Vec<Bucket>>,
    loading: Cell<bool>,
    error: Cell<bool>,
    query: RefCell<Option<VisibleQuery>>,
    loaded_query: RefCell<Option<VisibleQuery>>,
    load_seq: Cell<u64>,
    retry_at: RefCell<Option<Instant>>,
    retry_attempts: Cell<u32>,
    data_error_logged: Cell<bool>,
    first_data_logged: Cell<bool>,
    config_watcher: RefCell<ConfigWatcher>,
    plot_width: f32,
    rev: Signal<u64>,
    copied: Signal<bool>,
    copy_failed: Signal<bool>,
    copy_seq: Cell<u64>,
}

impl HistoryInner {
    fn bump(&self) {
        self.rev.set(self.rev.get_untracked().wrapping_add(1));
    }

    fn visible_query(&self, now: i64) -> VisibleQuery {
        let range = self.range.get();
        let step = range.label_step_secs();
        let start = now - range.seconds();
        let offset = local_offset_at(start);
        VisibleQuery {
            from: floor_to_grid(start, step, offset),
            to: now,
            bucket: range.bucket_secs(),
        }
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
        let query = *self.loaded_query.borrow();
        query.map_or_else(Vec::new, |query| points(query, &self.buckets.borrow()))
    }

    fn axis_labels(&self) -> Vec<(f32, String)> {
        let query = *self.loaded_query.borrow();
        query.map_or_else(Vec::new, |query| {
            axis_labels(
                self.range.get(),
                query,
                &self.buckets.borrow(),
                X_TICK_COUNT,
            )
        })
    }

    fn copy_available(&self) -> bool {
        !self.loading.get()
            && !self.error.get()
            && self.loaded_query.borrow().is_some()
            && !self.buckets.borrow().is_empty()
    }

    fn copy_hint_key(&self) -> &'static str {
        if self.copied.get() {
            "chart.copied"
        } else if self.copy_failed.get() {
            "chart.copy_failed"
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
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let query = self.visible_query(now);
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
                Ok(buckets) => {
                    let empty = buckets.is_empty();
                    *inner.buckets.borrow_mut() = buckets;
                    *inner.loaded_query.borrow_mut() = Some(query);
                    if let Some(loaded) = inner.loaded_query.borrow_mut().as_mut() {
                        let buckets = inner.buckets.borrow();
                        trim_leading_gap(loaded, &buckets);
                    }
                    inner.error.set(false);
                    inner.data_error_logged.set(false);
                    if !inner.first_data_logged.get() {
                        inner.first_data_logged.set(true);
                        let count = inner.points().len();
                        log_event(
                            "INFO",
                            &format!(
                                "history: first data loaded at {}ms ({count} points)",
                                crate::elapsed_ms()
                            ),
                        );
                    }
                    if empty && !inner.range.get().auto_refresh() {
                        inner.arm_static_retry();
                    } else {
                        *inner.retry_at.borrow_mut() = None;
                        inner.retry_attempts.set(0);
                    }
                }
                Err(e) => {
                    inner.error.set(true);
                    inner.log_data_error(format!("history: query failed: {e}"));
                    if !inner.range.get().auto_refresh() {
                        inner.arm_static_retry();
                    }
                }
            }
            inner.bump();
        });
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
        let buckets = self.buckets.borrow().clone();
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

fn tooltip_card_class() -> &'static str {
    if theme::IS_MACOS {
        "rounded-[6px] border border-border bg-popover px-2 py-1 shadow-lg"
    } else {
        "rounded-[4px] border border-border bg-popover px-2 py-1 shadow-lg"
    }
}

fn chart_motion() -> PlotMotion {
    PlotMotion {
        pointer: Some(Spring {
            stiffness: 420.0,
            damping: 34.0,
            mass: 1.0,
            ..Spring::default()
        }),
        enter: Some(Timing::new(110.0, Easing::EaseOut)),
        exit: Some(Timing::new(90.0, Easing::EaseIn)),
        appear: Some(Timing::new(320.0, Easing::Bezier(0.16, 1.0, 0.3, 1.0))),
        update: None,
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

fn chart_ticks(
    labels: &[(f32, String)],
    max_index: f64,
    plot_width: f32,
) -> (Vec<f64>, Rc<Vec<(f64, String)>>) {
    let css = format!("{AXIS_LABEL_SIZE}px {}", theme::font_family_css());
    let widths: Vec<f32> = labels
        .iter()
        .map(|(_, text)| measure_text(&css, text).0)
        .collect();
    let anchors: Vec<f32> = labels.iter().map(|(frac, _)| frac * plot_width).collect();
    let kept = fit_axis_labels(&anchors, &widths, AXIS_LABEL_GAP);
    let mut ticks = Vec::new();
    let mut texts = Vec::new();
    for (keep, (frac, text)) in kept.into_iter().zip(labels.iter()) {
        if !keep {
            continue;
        }
        let value = (frac * max_index as f32) as f64;
        ticks.push(value);
        texts.push((value, text.clone()));
    }
    (ticks, Rc::new(texts))
}

fn history_body(inner: Rc<HistoryInner>, hover: Signal<Option<u32>>) -> AnyElement {
    let _ = inner.rev.get();
    let lang_sig = inner.lang;
    let lang = lang_sig.get();
    let range = inner.range.get();
    let loading = inner.loading.get();
    let data_error = inner.error.get();
    let buckets = inner.buckets.borrow().clone();
    let loaded_query = *inner.loaded_query.borrow();
    let live = range.auto_refresh();
    let latest = buckets.last().copied();
    let cpu_value = latest
        .map(|bucket| format_percent(bucket.cpu))
        .unwrap_or_else(|| "--%".to_string());
    let mem_value = latest
        .map(|bucket| format_percent(bucket.mem))
        .unwrap_or_else(|| "--%".to_string());
    let empty = buckets.is_empty();
    let latest_note = if live {
        None
    } else {
        latest.map(|bucket| format!("{} {}", t(lang, "chart.latest"), fmt_date_time(bucket.ts)))
    };

    let pts = loaded_query.map_or_else(Vec::new, |q| points(q, &buckets));

    let mut legend = view()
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
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .label(format!("{}: {cpu_value}", t(lang, "chart.cpu")))
                        .child(
                            view()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(theme::cpu_color()),
                        )
                        .child(
                            text(t(lang, "chart.cpu").to_string())
                                .text_size(px(theme::CAPTION_SIZE))
                                .text_color(dim),
                        )
                        .child(
                            text(cpu_value.clone())
                                .text_size(px(theme::CAPTION_SIZE))
                                .text_color(fg),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .label(format!("{}: {mem_value}", t(lang, "chart.mem")))
                        .child(
                            view()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(theme::mem_color()),
                        )
                        .child(
                            text(t(lang, "chart.mem").to_string())
                                .text_size(px(theme::CAPTION_SIZE))
                                .text_color(dim),
                        )
                        .child(
                            text(mem_value.clone())
                                .text_size(px(theme::CAPTION_SIZE))
                                .text_color(fg),
                        ),
                ),
        );
    if let Some(note) = latest_note {
        let note_lang = lang_sig;
        legend = legend.child(
            text(note)
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(faint)
                .label(move || SharedString::from(t(note_lang.get(), "chart.latest"))),
        );
    }

    let chart_label = t(lang, "chart.a11y.chart").to_string();
    let range_label = range.label(lang).to_string();
    let chart_description = match latest {
        Some(_) => format!(
            "{} {} · {} {} {} / {} {}",
            t(lang, "chart.a11y.range"),
            range_label,
            t(lang, "chart.latest"),
            t(lang, "chart.cpu"),
            cpu_value,
            t(lang, "chart.mem"),
            mem_value
        ),
        None => format!("{} {}", t(lang, "chart.a11y.range"), range_label),
    };

    let mut chart_area = view()
        .flex_1()
        .w_full()
        .relative()
        .flex_col()
        .pl(px(PLOT_LEFT_INSET))
        .pr(px(PLOT_RIGHT_INSET))
        .pb(px(24.0));
    if loaded_query.is_some() && !pts.is_empty() {
        let n = pts.len();
        let max_index = n.saturating_sub(1).max(1) as f64;
        let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let cpus: Vec<f64> = pts.iter().map(|p| p.cpu).collect();
        let mems: Vec<f64> = pts.iter().map(|p| p.mem).collect();
        let all_rows = Rows::from_columns(
            n,
            [("x".into(), xs), ("cpu".into(), cpus), ("mem".into(), mems)],
        );
        let y_ticks: Vec<f64> = (0..Y_TICK_COUNT)
            .map(|k| Y_AXIS_MAX - (Y_AXIS_MAX - Y_AXIS_MIN) * k as f64 / (Y_TICK_COUNT - 1) as f64)
            .collect();
        let labels = inner.axis_labels();
        let (x_ticks, x_texts) = chart_ticks(&labels, max_index, inner.plot_width);
        let x_texts_fmt = Rc::clone(&x_texts);
        let hover_pts = Rc::new(pts.clone());
        let hover_pts_line = Rc::clone(&hover_pts);
        let hover_tooltip = view()
            .app_class(tooltip_card_class())
            .flex_col()
            .child(
                text(move || {
                    hover
                        .get()
                        .and_then(|idx| hover_pts.get(idx as usize).cloned())
                        .map(|p| format_ts_full(p.ts))
                        .unwrap_or_default()
                })
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(move || nsh_base::theme().popover_foreground),
            )
            .child(
                text(move || {
                    let lang = lang_sig.get();
                    hover
                        .get()
                        .and_then(|idx| hover_pts_line.get(idx as usize).cloned())
                        .map(|p| {
                            let cpu = if p.has_data {
                                format!("{:.1}%", p.cpu)
                            } else {
                                "--".to_string()
                            };
                            let mem = if p.has_data {
                                format!("{:.1}%", p.mem)
                            } else {
                                "--".to_string()
                            };
                            format!(
                                "{} {cpu}  {} {mem}",
                                t(lang, "chart.cpu"),
                                t(lang, "chart.mem")
                            )
                        })
                        .unwrap_or_default()
                })
                .text_size(px(theme::CAPTION_SIZE))
                .text_color(move || nsh_base::theme().popover_foreground),
            );

        let mut plot_el = plot()
            .data(all_rows)
            .x_scale(nsh_base::plot::Scale::Linear {
                domain: Some([0.0, max_index]),
                reverse: false,
            })
            .y_scale(nsh_base::plot::Scale::Linear {
                domain: Some([Y_AXIS_MIN, Y_AXIS_MAX]),
                reverse: false,
            })
            .motion(chart_motion())
            .appear_generation(AppearKey::Number(range.seconds() as f64))
            .accessibility_label(chart_label.clone())
            .accessibility_value(Some(nsh_base::plot::PlotAccessibilityValue {
                min: None,
                max: None,
                now: None,
                text: Some(SharedString::from(chart_description.clone())),
            }))
            .on_hover_change(move |index: &Option<u32>| hover.set(*index))
            .tooltip_placement(TooltipPlacement::Pointer)
            .tooltip_offset(px(12.0))
            .tooltip_content(hover_tooltip)
            .cross_line_class("w-px h-full bg-border")
            .text_size(px(12.0))
            .text_color(dim)
            .flex_1()
            .w_full()
            .child(
                grid()
                    .y(y_ticks.clone())
                    .stroke_color(move || color(nsh_base::theme().foreground.opacity(0.12))),
            );

        for run in data_runs(&pts) {
            if run.len() < 2 {
                continue;
            }
            let run_x: Vec<f64> = run.clone().map(|i| i as f64).collect();
            let run_cpu: Vec<f64> = run.clone().map(|i| pts[i].cpu).collect();
            let run_mem: Vec<f64> = run.clone().map(|i| pts[i].mem).collect();
            let len = run.len();
            let cpu_rows =
                Rows::from_columns(len, [("x".into(), run_x.clone()), ("cpu".into(), run_cpu)]);
            let mem_rows = Rows::from_columns(len, [("x".into(), run_x), ("mem".into(), run_mem)]);
            plot_el = plot_el
                .child(
                    line()
                        .data(cpu_rows)
                        .x(RowAccessor::key("x"))
                        .y(RowAccessor::key("cpu"))
                        .stroke_color(theme::cpu_color)
                        .stroke_width(px(1.0)),
                )
                .child(
                    line()
                        .data(mem_rows)
                        .x(RowAccessor::key("x"))
                        .y(RowAccessor::key("mem"))
                        .stroke_color(theme::mem_color)
                        .stroke_width(px(1.0)),
                );
        }

        plot_el = plot_el.child(
            plot_axis()
                .placement(AxisPlacement::Left)
                .tick_values(y_ticks)
                .format(TickFormat::from_fn(|v: f64, _| {
                    SharedString::from(format!("{v:.0}"))
                }))
                .label_class("text-xs pr-1.5"),
        );
        if !x_ticks.is_empty() {
            let texts = Rc::clone(&x_texts_fmt);
            plot_el = plot_el.child(
                plot_axis()
                    .placement(AxisPlacement::Bottom)
                    .tick_values(x_ticks)
                    .format(TickFormat::from_fn(move |v: f64, _| {
                        let best = texts
                            .iter()
                            .min_by(|a, b| {
                                (a.0 - v)
                                    .abs()
                                    .partial_cmp(&(b.0 - v).abs())
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .map(|(_, text)| text.clone())
                            .unwrap_or_default();
                        SharedString::from(best)
                    }))
                    .label_class("text-xs pt-1.5"),
            );
        }
        chart_area = chart_area.child(
            plot_appear_scope()
                .id(AppearKey::Number(range.seconds() as f64))
                .flex_1()
                .w_full()
                .child(plot_el),
        );
    }

    let status: Option<(String, Option<String>, bool)> = if loading {
        Some((t(lang, "chart.loading").to_string(), None, false))
    } else if data_error {
        Some((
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
        ))
    } else if empty {
        Some((
            t(lang, "chart.no_data").to_string(),
            Some(t(lang, "chart.no_data_hint").to_string()),
            false,
        ))
    } else {
        None
    };
    if let Some((title, hint, is_error)) = status {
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
        chart_area = chart_area.child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .items_center()
                .justify_center()
                .child(message),
        );
    }

    view()
        .flex_1()
        .w_full()
        .flex_col()
        .gap(px(4.0))
        .child(legend)
        .child(chart_area)
        .into_element()
}

pub(crate) fn history_view(lang: Signal<Language>, popup_width: f32) -> impl IntoElement {
    let inner = Rc::new(HistoryInner {
        lang,
        range: signal(TimeRange::Min5),
        buckets: RefCell::new(Vec::new()),
        loading: Cell::new(true),
        error: Cell::new(false),
        query: RefCell::new(None),
        loaded_query: RefCell::new(None),
        load_seq: Cell::new(0),
        retry_at: RefCell::new(None),
        retry_attempts: Cell::new(0),
        data_error_logged: Cell::new(false),
        first_data_logged: Cell::new(false),
        config_watcher: RefCell::new(ConfigWatcher::new().without_retry()),
        plot_width: (popup_width - 2.0 * POPUP_PADDING - PLOT_LEFT_INSET - PLOT_RIGHT_INSET)
            .max(1.0),
        rev: signal(0u64),
        copied: signal(false),
        copy_failed: signal(false),
        copy_seq: Cell::new(0),
    });
    let hover = signal(Option::<u32>::None);

    let loop_inner = Rc::clone(&inner);
    spawn(async move {
        timer(Duration::from_millis(16)).await;
        loop_inner.reload_config();
        loop_inner.load_data();
        log_event(
            "INFO",
            &format!("history: window created at {}ms", crate::elapsed_ms()),
        );
        loop {
            timer(REFRESH_INTERVAL).await;
            let config_changed = loop_inner.reload_config();
            let live = loop_inner.range.get().auto_refresh();
            let retry_due = !live
                && loop_inner
                    .retry_at
                    .borrow()
                    .is_some_and(|at| Instant::now() >= at);
            if live || retry_due {
                loop_inner.load_data();
            }
            if live || config_changed {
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

    let mut range_buttons =
        segmented_track().label(move || SharedString::from(t(lang_sig.get(), "chart.a11y.range")));
    for r in TimeRange::ALL {
        let press_inner = Rc::clone(&inner);
        range_buttons = range_buttons.child(choice(
            move || range_sig.get() == r,
            move || r.label(lang_sig.get()).to_string(),
            move || {
                press_inner.range.set(r);
                press_inner.buckets.borrow_mut().clear();
                *press_inner.query.borrow_mut() = None;
                *press_inner.loaded_query.borrow_mut() = None;
                press_inner.error.set(false);
                press_inner.data_error_logged.set(false);
                *press_inner.retry_at.borrow_mut() = None;
                press_inner.retry_attempts.set(0);
                press_inner.load_data();
            },
        ));
    }

    let copy_inner = Rc::clone(&inner);
    let tip_inner = Rc::clone(&inner);
    let hint_inner = Rc::clone(&inner);
    let disabled_inner = Rc::clone(&inner);
    let icon_inner = Rc::clone(&inner);
    let glass = theme::glass_available();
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
                .bg(if glass {
                    theme::glass_button_bg()
                } else {
                    theme::control_fill_default()
                })
                .border_1()
                .border_color(theme::control_stroke_default())
                .transition_colors()
                .duration(150.0)
                .ease_out()
                .hover(move |s| {
                    s.bg(if glass {
                        theme::glass_button_hover()
                    } else {
                        theme::control_fill_secondary()
                    })
                })
                .active(move |s| {
                    s.bg(if glass {
                        theme::glass_button_active()
                    } else {
                        theme::control_fill_tertiary()
                    })
                })
                .when(glass, |v| {
                    v.glass_effect(GlassEffect::Regular.interactive())
                }),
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

    let body_inner = Rc::clone(&inner);
    let body = dynamic(move || history_body(Rc::clone(&body_inner), hover));

    let mut popup_backdrop = MacOsBackdrop::default();
    popup_backdrop.blending = MacOsBackdropBlending::BehindWindow;
    popup_backdrop.state = MacOsBackdropState::Active;

    view()
        .size_full()
        .flex_col()
        .direction(move || layout_direction(lang_sig.get()))
        .p(px(POPUP_PADDING))
        .gap(px(8.0))
        .when(theme::IS_MACOS, |v| {
            v.rounded(px(POPUP_RADIUS))
                .overflow_hidden()
                .macos_backdrop(Some(popup_backdrop))
        })
        .bg(move || {
            if theme::material_available() {
                AdaptiveColor::TRANSPARENT
            } else {
                nsh_base::theme().background
            }
        })
        .child(header)
        .child(divider())
        .child(body)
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
