//! Render pass for the history popup.

use super::*;

use gpui_kit::base::plot::label::{measure_text_width, PlotLabel, Text as PlotText};
use gpui_kit::base::{Sequence, Transition};
use sysvitals_core::format::format_percent;

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn legend_entry(
    id: &'static str,
    color: Hsla,
    name: String,
    value: String,
    fg: Hsla,
) -> impl IntoElement {
    let a11y_label = format!("{name}: {value}");
    h_flex()
        .id(id)
        .role(Role::Group)
        .aria_label(a11y_label)
        .gap_1()
        .items_center()
        .child(div().w(px(8.)).h(px(8.)).rounded(px(4.)).bg(color))
        .child(div().text_xs().text_color(fg.opacity(0.7)).child(name))
        .child(div().text_xs().text_color(fg.opacity(0.9)).child(value))
}

fn natural_path(points: &[(f32, f32)]) -> Option<Path> {
    let (first, _) = points.split_first()?;
    let mut path = PathBuilder::stroke(px(1.));
    path.move_to(point(px(first.0), px(first.1)));
    let last = points.len() - 1;
    for i in 0..last {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = points[(i + 2).min(last)];
        let c1 = point(
            px(p1.0 + (p2.0 - p0.0) / 6.0),
            px(p1.1 + (p2.1 - p0.1) / 6.0),
        );
        let c2 = point(
            px(p2.0 - (p3.0 - p1.0) / 6.0),
            px(p2.1 - (p3.1 - p1.1) / 6.0),
        );
        path.cubic_bezier_to(point(px(p2.0), px(p2.1)), c1, c2);
    }
    path.build().ok()
}

impl Render for HistoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let title = format!("SysVitals {}", t(lang, "chart.title"));
        if self.last_title.as_deref() != Some(title.as_str()) {
            window.set_window_title(&title);
            self.last_title = Some(title);
        }
        let points = self.points();
        let loading = self.data_loading;
        let empty = self.buckets.is_empty();
        let data_error = self.data_error;
        let live = self.range.auto_refresh();
        let latest = self.buckets.last().copied();
        let cpu_value = latest
            .map(|bucket| format_percent(bucket.cpu))
            .unwrap_or_else(|| "--%".to_string());
        let mem_value = latest
            .map(|bucket| format_percent(bucket.mem))
            .unwrap_or_else(|| "--%".to_string());
        let latest_note = if live {
            None
        } else {
            latest.map(|bucket| format!("{} {}", t(lang, "chart.latest"), fmt_date_time(bucket.ts)))
        };
        let status = if loading {
            Some((t(lang, "chart.loading").to_string(), None))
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
            ))
        } else if empty {
            Some((
                t(lang, "chart.no_data").to_string(),
                Some(t(lang, "chart.no_data_hint").to_string()),
            ))
        } else {
            None
        };
        self.watch_foreground(window, cx);
        self.observe_appearance(window, cx);

        let reduce_motion = cx.reduce_motion();
        self.start_pending_draw(reduce_motion);
        let fx_now = self.series_fx.clone();
        let mut series_progress = 1.0_f32;
        if let Some(fx) = &fx_now {
            let sequence = Sequence::new(format!("series-fx-{}", self.series_gen), 0.0_f32)
                .with_step(1.0, Transition::new(fx.duration()).ease(ease_out_cubic));
            let sample = sequence.sample(window, cx);
            let finished = sample.is_finished();
            series_progress = sample.into_value();
            if finished {
                self.series_fx = None;
            }
        }

        let refresh = match &fx_now {
            Some(SeriesFx::Refresh { prev_len, prev_y }) => {
                Some((*prev_len, prev_y, series_progress))
            }
            _ => None,
        };
        let draw_progress =
            matches!(fx_now.as_ref(), Some(SeriesFx::Draw)).then_some(series_progress);
        let series_segments: Vec<Vec<(f32, f32, f32)>> = if points.len() < 2 {
            Vec::new()
        } else {
            let virtual_len = match refresh {
                Some((prev_len, _, progress)) => {
                    let prev = prev_len as f32;
                    let next = points.len() as f32;
                    prev + (next - prev) * progress
                }
                None => points.len() as f32,
            };
            let denom = (virtual_len - 1.0).max(1.0);
            data_runs(&points)
                .into_iter()
                .map(|run| {
                    run.map(|index| {
                        let point = &points[index];
                        let (mut cpu, mut mem) = (point.cpu, point.mem);
                        if let Some((prev_len, prev_y, progress)) = refresh {
                            if index < prev_len {
                                if let Some((prev_cpu, prev_mem)) = prev_y.get(index).copied() {
                                    cpu = prev_cpu + (cpu - prev_cpu) * progress as f64;
                                    mem = prev_mem + (mem - prev_mem) * progress as f64;
                                }
                            }
                        }
                        let x = index as f32 / denom;
                        let cpu =
                            ((cpu - Y_AXIS_MIN) / (Y_AXIS_MAX - Y_AXIS_MIN)).clamp(0.0, 1.0) as f32;
                        let mem =
                            ((mem - Y_AXIS_MIN) / (Y_AXIS_MAX - Y_AXIS_MIN)).clamp(0.0, 1.0) as f32;
                        (x, 1.0 - cpu, 1.0 - mem)
                    })
                    .collect()
                })
                .collect()
        };
        let axis_labels = self.axis_labels();
        let copied = self.copied;
        let copy_failed = self.copy_failed;
        let current_range = self.range;
        let primary_fill = cx.theme().primary;
        let dark = cx.theme().mode.is_dark();

        let mut range_buttons = h_flex()
            .id("range-group")
            .role(Role::Group)
            .aria_label(t(lang, "chart.a11y.range"))
            .gap_1();
        for r in TimeRange::ALL {
            let is_active = r == current_range;
            let label = r.label(lang).to_string();
            let btn = Button::new(format!("range-{:?}", r))
                .small()
                .rounded(px(CONTROL_RADIUS))
                // Primary drops the default variant's 1px border; keep a fill-colored one so switching never resizes the row.
                .when(is_active, |b| {
                    b.primary().border_1().border_color(primary_fill)
                })
                .toggled(is_active)
                .label(label)
                .on_click(cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                    this.range = r;
                    this.buckets.clear();
                    this.query = None;
                    this.loaded_query = None;
                    this.data_error = false;
                    this.data_error_logged = false;
                    this.begin_series_draw();
                    this.load_data(cx);
                    cx.notify();
                }));
            range_buttons = range_buttons.child(btn);
        }

        let copy_disabled = !self.copy_available();
        let copy_tip = if copied {
            t(lang, "chart.copied").to_string()
        } else if copy_failed {
            t(lang, "chart.copy_failed").to_string()
        } else if copy_disabled && loading {
            t(lang, "chart.loading").to_string()
        } else if copy_disabled && data_error {
            t(lang, "chart.error").to_string()
        } else if copy_disabled && empty {
            t(lang, "chart.no_data").to_string()
        } else {
            t(lang, "chart.copy_csv").to_string()
        };

        let copy_btn = Button::new("copy-csv")
            .small()
            .rounded(px(CONTROL_RADIUS))
            .disabled(copy_disabled)
            .tooltip(copy_tip.clone())
            .accessibility_label(copy_tip)
            .when(copied, |b| {
                b.icon(IconName::CircleCheck)
                    .text_color(hsla(150.0 / 360.0, 0.7, 0.45, 1.0))
            })
            .when(!copied, |b| b.icon(IconName::Copy))
            .when(copy_failed, |b| b.text_color(hsla(0.0, 0.7, 0.5, 1.0)))
            .on_click(cx.listener(|this: &mut Self, _: &ClickEvent, _, cx| {
                this.copy_csv(cx);
            }));

        let header = h_flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .id("chart-heading")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(t(lang, "chart.title"))
                    .text_sm()
                    .font_semibold()
                    .child(t(lang, "chart.title").to_string()),
            )
            .child(h_flex().gap_2().child(range_buttons).child(copy_btn));
        let header_divider = div()
            .h(px(1.))
            .w_full()
            .bg(cx.theme().foreground.opacity(0.12));

        let y_labels: Vec<String> = (0..Y_TICK_COUNT)
            .map(|k| {
                let value =
                    Y_AXIS_MAX - (Y_AXIS_MAX - Y_AXIS_MIN) * k as f64 / (Y_TICK_COUNT - 1) as f64;
                format!("{value:.0}")
            })
            .collect();
        let label_color = cx.theme().muted_foreground;
        let axis_overlay = canvas(
            |_bounds, _window, _cx| {},
            move |bounds, _, window, cx| {
                let plot_left = X_AXIS_GUTTER;
                let plot_h = (f32::from(bounds.size.height) - X_AXIS_STRIP_H).max(0.0);
                let plot_w = (f32::from(bounds.size.width) - plot_left).max(0.0);
                let anchors: Vec<f32> = axis_labels
                    .iter()
                    .map(|(frac, _)| plot_left + plot_w * *frac)
                    .collect();
                let widths: Vec<f32> = axis_labels
                    .iter()
                    .map(|(_, text)| {
                        measure_text_width(
                            &SharedString::from(text.clone()),
                            px(AXIS_LABEL_SIZE),
                            window,
                        )
                    })
                    .collect();
                let fits = fit_axis_labels(&anchors, &widths, AXIS_LABEL_GAP);
                let mut texts = Vec::with_capacity(fits.len() + y_labels.len());
                for (index, ((_, text), anchor)) in axis_labels.iter().zip(&anchors).enumerate() {
                    if !fits[index] {
                        continue;
                    }
                    texts.push(
                        PlotText::new(
                            text.clone(),
                            point(px(*anchor), px(plot_h + 3.0)),
                            label_color,
                        )
                        .font_size(px(AXIS_LABEL_SIZE))
                        .align(axis_label_align(index, axis_labels.len())),
                    );
                }
                let last_tick = (y_labels.len() - 1).max(1) as f32;
                for (k, text) in y_labels.iter().enumerate() {
                    let tick_y = plot_h * k as f32 / last_tick;
                    let top = (tick_y - AXIS_LABEL_SIZE * 0.5)
                        .clamp(0.0, (plot_h - AXIS_LABEL_SIZE).max(0.0));
                    texts.push(
                        PlotText::new(
                            text.clone(),
                            point(px(plot_left - 4.0), px(top)),
                            label_color,
                        )
                        .font_size(px(AXIS_LABEL_SIZE))
                        .align(TextAlign::Right),
                    );
                }
                PlotLabel::new(texts).paint(&bounds, window, cx);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let series_overlay = canvas(
            move |bounds, _window, _cx| {
                let plot_left = X_AXIS_GUTTER;
                let plot_h = (f32::from(bounds.size.height) - X_AXIS_STRIP_H).max(0.0);
                let plot_w = (f32::from(bounds.size.width) - plot_left).max(0.0);
                let origin_x = f32::from(bounds.origin.x);
                let origin_y = f32::from(bounds.origin.y);
                let build = |series: usize| {
                    let mut paths = Vec::new();
                    for segment in &series_segments {
                        if segment.len() < 2 {
                            continue;
                        }
                        let points: Vec<(f32, f32)> = segment
                            .iter()
                            .map(|(x, cpu, mem)| {
                                let y = if series == 0 { *cpu } else { *mem };
                                (origin_x + plot_left + plot_w * x, origin_y + plot_h * y)
                            })
                            .collect();
                        if let Some(path) = natural_path(&points) {
                            paths.push(path);
                        }
                    }
                    paths
                };
                (build(0), build(1))
            },
            move |bounds, (cpu_paths, mem_paths), window, _cx| {
                let pad = 1.0;
                let plot_left = X_AXIS_GUTTER;
                let plot_w = (f32::from(bounds.size.width) - plot_left).max(0.0);
                let plot_h = (f32::from(bounds.size.height) - X_AXIS_STRIP_H).max(0.0);
                let origin_x = f32::from(bounds.origin.x);
                let origin_y = f32::from(bounds.origin.y);
                let reveal = draw_progress.unwrap_or(1.0).clamp(0.0, 1.0);
                let bleed = if reveal >= 1.0 { pad } else { 0.0 };
                let mask = ContentMask {
                    bounds: Bounds::from_corners(
                        point(px(origin_x + plot_left - bleed), px(origin_y - pad)),
                        point(
                            px(origin_x + plot_left + plot_w * reveal + bleed),
                            px(origin_y + plot_h + pad),
                        ),
                    ),
                };
                window.with_content_mask(Some(mask), |window| {
                    for path in cpu_paths {
                        window.paint_path(path, cpu_color(dark));
                    }
                    for path in mem_paths {
                        window.paint_path(path, mem_color(dark));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let range_label = current_range.label(lang).to_string();
        let chart_label = t(lang, "chart.a11y.chart").to_string();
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
        let mut merged_chart = div().flex_1().relative().child(
            div()
                .id("history-chart")
                .role(Role::Image)
                .aria_label(chart_label)
                .aria_description(chart_description)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(axis_overlay)
                .child(
                    AreaChart::new(points)
                        .x(|p: &ChartPoint| p.ts.to_string())
                        .y(|p: &ChartPoint| p.cpu)
                        .stroke(cpu_color(dark))
                        .fill(transparent_color())
                        .name(t(lang, "chart.cpu").to_string())
                        .y(|p: &ChartPoint| p.mem)
                        .stroke(mem_color(dark))
                        .fill(transparent_color())
                        .name(t(lang, "chart.mem").to_string())
                        // Equal min/max makes AreaChart skip its series, so the overlay below is the only curve renderer.
                        .y_domain(0.0, 0.0)
                        .y_padding(0.0, 0.0)
                        .x_axis(true)
                        .x_tick_count(0)
                        .y_axis(true)
                        .y_tick_format(|_| "")
                        .y_tick_count(Y_TICK_COUNT)
                        .grid(true)
                        .appear(false)
                        .tooltip_title(|p: &ChartPoint| format_ts_full(p.ts).into())
                        .tooltip_value(|p: &ChartPoint, _series: usize, v: f64| {
                            if p.has_data {
                                format!("{v:.1}%").into()
                            } else {
                                "--".into()
                            }
                        }),
                )
                .child(series_overlay),
        );
        let status_color = cx.theme().foreground.opacity(0.6);
        let status_is_error = !loading && data_error;
        if let Some((title, hint)) = status {
            let mut message = v_flex()
                .id("chart-status")
                .role(if status_is_error {
                    Role::Alert
                } else {
                    Role::Status
                })
                .aria_label(title.clone())
                .when_some(hint.clone(), |this, hint| this.aria_description(hint))
                .gap_1()
                .items_center()
                .w_full()
                .max_w(px(430.))
                .child(
                    div()
                        .text_sm()
                        .text_color(status_color)
                        .text_center()
                        .child(title),
                );
            if let Some(hint) = hint {
                message = message.child(
                    div()
                        .text_xs()
                        .text_color(status_color.opacity(0.8))
                        .text_center()
                        .child(hint),
                );
            }
            merged_chart = merged_chart.child(
                h_flex()
                    .absolute()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(message),
            );
        }

        let fg = cx.theme().foreground;
        let mut legend = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .child(
                h_flex()
                    .gap_4()
                    .items_center()
                    .child(legend_entry(
                        "legend-cpu",
                        cpu_color(dark),
                        t(lang, "chart.cpu").to_string(),
                        cpu_value,
                        fg,
                    ))
                    .child(legend_entry(
                        "legend-mem",
                        mem_color(dark),
                        t(lang, "chart.mem").to_string(),
                        mem_value,
                        fg,
                    )),
            );
        if let Some(note) = latest_note {
            legend = legend.child(
                div()
                    .id("chart-latest")
                    .role(Role::Label)
                    .aria_value(note.clone())
                    .text_xs()
                    .text_color(fg.opacity(0.55))
                    .child(note),
            );
        }

        v_flex()
            .size_full()
            .p_4()
            .gap_2()
            .child(header)
            .child(header_divider)
            .child(legend)
            .child(merged_chart)
    }
}
