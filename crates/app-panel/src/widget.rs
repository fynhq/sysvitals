//! Shared native-style controls for the panel windows: WinUI 3 metrics on Windows, macOS HIG metrics on macOS.

use nsh_base::button;
use nsh_core::prelude::*;
use nsh_core::{Checked, GlassEffect, TransformOrigin};

use sysvitals_core::Language;

use crate::theme::{self, CONTROL_RADIUS};

// Lights on keyboard focus arrival only; NSH's focus-visible also lights on any key typed while pointer-focused.
#[derive(Clone, Copy)]
pub(crate) struct FocusRing {
    shown: Signal<bool>,
}

impl FocusRing {
    pub(crate) fn new() -> Self {
        Self {
            shown: signal(false),
        }
    }

    pub(crate) fn apply<E: Interactive>(self, el: E) -> E {
        let shown = self.shown;
        ring_style(
            el.on_focus(move || mark_keyboard_focus(shown))
                .on_blur(move || shown.set(false)),
            self.shown,
        )
    }

    pub(crate) fn apply_button<C: ComponentBuilder>(self, el: C) -> C {
        let shown = self.shown;
        let focus: Listener<EventPayload> = IntoListener::into_listener(move |_: &EventPayload| {
            mark_keyboard_focus(shown);
        });
        let blur: Listener<EventPayload> = IntoListener::into_listener(move |_: &EventPayload| {
            shown.set(false);
        });
        ring_style(
            el.__listen(EventKind::Focus, focus)
                .__listen(EventKind::Blur, blur),
            self.shown,
        )
    }
}

fn mark_keyboard_focus(shown: Signal<bool>) {
    shown.set(input_modality() != Some(nsh_core::platform::InputModality::Pointer));
}

fn ring_style<E: Styled>(el: E, shown: Signal<bool>) -> E {
    let mac = theme::IS_MACOS;
    let (width, offset) = if mac { (3.0, 1.0) } else { (2.0, 2.0) };
    el.outline(px(width))
        .outline_offset(px(offset))
        .outline_color(move || {
            if !shown.get() {
                AdaptiveColor::TRANSPARENT
            } else if mac {
                nsh_base::theme().primary.opacity(0.55)
            } else {
                theme::focus_outer()
            }
        })
}

fn static_card() -> View {
    if theme::IS_MACOS {
        view()
            .w_full()
            .rounded(px(theme::CARD_RADIUS))
            .border_curve(BorderCurve::Continuous)
            .bg(theme::card_bg())
    } else {
        let mut card = view()
            .w_full()
            .rounded(px(theme::CARD_RADIUS))
            .bg(theme::card_bg())
            .p(px(theme::CARD_PADDING))
            .min_h(px(theme::CARD_MIN_HEIGHT));
        if let Some(border) = theme::card_border() {
            card = card.border_1().border_color(border);
        }
        card
    }
}

pub(crate) fn card() -> View {
    let card = static_card();
    if theme::IS_MACOS {
        card
    } else {
        card.transition_colors()
            .duration(150.0)
            .ease_out()
            .hover(|s| s.bg(theme::control_fill_secondary()))
            .active(|s| s.bg(theme::control_fill_tertiary()))
    }
}

pub(crate) fn tooltip_card_class() -> &'static str {
    if theme::IS_MACOS {
        "rounded-[6px] border-[0.5px] border-border bg-popover px-2 py-1 shadow-lg corner-squircle"
    } else {
        "rounded-[4px] border border-border bg-popover px-2 py-1 shadow-lg"
    }
}

pub(crate) fn center_input_text() -> nsh_core::element::Style {
    nsh_core::element::Style::default().with(
        nsh_core::StyleKey::TextAlignVertical,
        nsh_core::PropertyValue::AlignVertical(Some(percentage(0.5))),
    )
}

pub(crate) fn end_offset(points: f32) -> nsh_core::element::Style {
    nsh_core::element::Style::default().with(
        nsh_core::StyleKey::End,
        nsh_core::PropertyValue::OptLpa(Some(Length::from(px(points)).into())),
    )
}

pub(crate) fn layout_direction(lang: Language) -> LayoutDirection {
    if lang.is_rtl() {
        LayoutDirection::Rtl
    } else {
        LayoutDirection::Ltr
    }
}

pub(crate) fn divider() -> View {
    view()
        .h(px(theme::hairline()))
        .w_full()
        .bg(theme::divider_color())
}

pub(crate) fn inset_divider() -> impl IntoElement {
    view().w_full().px(px(theme::ROW_PADDING_X)).child(
        view()
            .h(px(theme::hairline()))
            .w_full()
            .bg(theme::divider_color()),
    )
}

pub(crate) fn row_frame() -> View {
    if theme::IS_MACOS {
        view()
            .w_full()
            .min_h(px(theme::ROW_MIN_HEIGHT))
            .px(px(theme::ROW_PADDING_X))
            .py(px(theme::ROW_PADDING_Y))
    } else {
        card()
    }
}

pub(crate) fn card_group(rows: Vec<AnyElement>) -> AnyElement {
    if theme::IS_MACOS {
        let mut group = card();
        for (index, row) in rows.into_iter().enumerate() {
            if index > 0 {
                group = group.child(inset_divider());
            }
            group = group.child(row);
        }
        group.into_element()
    } else {
        view()
            .w_full()
            .flex_col()
            .gap(px(4.0))
            .children(rows)
            .into_element()
    }
}

pub(crate) fn segmented_track() -> View {
    if theme::IS_MACOS {
        view()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(px(CONTROL_RADIUS + 2.0))
            .border_curve(BorderCurve::Continuous)
            .bg(theme::segment_track())
    } else {
        view().flex_row().items_center().gap(px(4.0))
    }
}

fn card_head(icon: Svg, label: impl IntoReactive<SharedString>) -> impl IntoElement {
    let icon_size = if theme::IS_MACOS { 18.0 } else { 20.0 };
    let gap = if theme::IS_MACOS { 10.0 } else { 20.0 };
    view()
        .flex_row()
        .items_center()
        .gap(px(gap))
        .flex_shrink(1.0)
        .child(
            icon.w(px(icon_size))
                .h(px(icon_size))
                .flex_shrink_0()
                .text_color(if theme::IS_MACOS {
                    theme::text_secondary()
                } else {
                    theme::fg()
                }),
        )
        .child(
            text(label)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .text_size(px(theme::BODY_SIZE))
                .text_color(theme::fg()),
        )
}

pub(crate) fn setting_card(
    icon: Svg,
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> impl IntoElement {
    row_frame()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::ROW_GAP))
        .child(card_head(icon, label))
        .child(view().flex_shrink_0().child(control))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn disabled_card<T, N>(icon: Svg, title: T, note: N) -> impl IntoElement
where
    T: Fn() -> String + Clone + 'static,
    N: Fn() -> String + Clone + 'static,
{
    let title_text = title.clone();
    let title_a11y = title;
    let note_text = note.clone();
    let note_a11y = note;
    static_card()
        .role(AccessibilityRole::Group)
        .label(move || SharedString::from(title_a11y()))
        .accessibility_description(move || SharedString::from(note_a11y()))
        .accessibility_state(|| AccessibilityState {
            disabled: true,
            ..AccessibilityState::default()
        })
        .disabled(true)
        .disabled_style(|s| {
            s.bg(theme::control_fill_disabled())
                .border_color(theme::control_stroke_default())
        })
        .flex_row()
        .items_center()
        .gap(px(theme::ROW_GAP))
        .child(
            icon.w(px(20.0))
                .h(px(20.0))
                .flex_shrink_0()
                .text_color(theme::text_disabled()),
        )
        .child(
            view()
                .flex_col()
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .child(
                    text(title_text)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(theme::text_disabled()),
                )
                .child(
                    view().pt(px(2.0)).child(
                        text(note_text)
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                            .text_size(px(theme::CAPTION_SIZE))
                            .text_color(theme::text_disabled()),
                    ),
                ),
        )
}

pub(crate) fn toggle_card<C, D, L, F>(
    icon: Svg,
    label: L,
    checked: C,
    disabled: D,
    on_change: F,
) -> impl IntoElement
where
    C: Fn() -> bool + Clone + 'static,
    D: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    F: Fn(bool) + 'static,
{
    toggle_card_inner(
        icon,
        label,
        checked,
        disabled,
        on_change,
        None::<fn() -> Option<String>>,
    )
}

pub(crate) fn toggle_card_hint<C, D, L, H, F>(
    icon: Svg,
    label: L,
    checked: C,
    disabled: D,
    on_change: F,
    hint: H,
) -> impl IntoElement
where
    C: Fn() -> bool + Clone + 'static,
    D: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    H: Fn() -> Option<String> + Clone + 'static,
    F: Fn(bool) + 'static,
{
    toggle_card_inner(icon, label, checked, disabled, on_change, Some(hint))
}

fn toggle_card_inner<C, D, L, H, F>(
    icon: Svg,
    label: L,
    checked: C,
    disabled: D,
    on_change: F,
    hint: Option<H>,
) -> impl IntoElement
where
    C: Fn() -> bool + Clone + 'static,
    D: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    H: Fn() -> Option<String> + Clone + 'static,
    F: Fn(bool) + 'static,
{
    let state_checked = checked.clone();
    let state_disabled = disabled.clone();
    let label_a11y = label.clone();
    let press_checked = checked.clone();
    let press_disabled = disabled.clone();
    let switch_disabled = disabled.clone();
    let text_color = disabled.clone();
    let icon_color = disabled;
    let icon_size = if theme::IS_MACOS { 18.0 } else { 20.0 };
    let head_gap = if theme::IS_MACOS { 10.0 } else { 20.0 };
    let caption = hint.clone().map(|hint| {
        dynamic(move || -> AnyElement {
            match hint() {
                Some(line) => view()
                    .pt(px(2.0))
                    .child(
                        text(line)
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                            .text_size(px(theme::CAPTION_SIZE))
                            .text_color(theme::text_disabled()),
                    )
                    .into_element(),
                None => view().into_element(),
            }
        })
    });
    let description = hint;
    FocusRing::new()
        .apply(
            row_frame()
                .role(AccessibilityRole::Switch)
                .label(move || SharedString::from(label_a11y()))
                .accessibility_state(move || AccessibilityState {
                    checked: Some(if state_checked() {
                        Checked::True
                    } else {
                        Checked::False
                    }),
                    disabled: state_disabled(),
                    ..AccessibilityState::default()
                })
                .when_some(description, |frame, hint| {
                    frame.accessibility_description(move || {
                        SharedString::from(hint().unwrap_or_default())
                    })
                })
                .disabled(press_disabled.clone())
                .when(!theme::IS_MACOS, |frame| {
                    frame.disabled_style(|s| {
                        s.bg(theme::control_fill_disabled())
                            .border_color(theme::control_stroke_default())
                    })
                })
                .on_press(move |_: &()| {
                    if !press_disabled() {
                        on_change(!press_checked());
                    }
                }),
        )
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::ROW_GAP))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(head_gap))
                .flex_shrink(1.0)
                .child(
                    icon.w(px(icon_size))
                        .h(px(icon_size))
                        .flex_shrink_0()
                        .text_color(move || {
                            if icon_color() {
                                theme::text_disabled()
                            } else if theme::IS_MACOS {
                                theme::text_secondary()
                            } else {
                                nsh_base::theme().foreground
                            }
                        }),
                )
                .child(
                    view()
                        .flex_col()
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .child(
                            text(label)
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(move || {
                                    if text_color() {
                                        theme::text_disabled()
                                    } else {
                                        nsh_base::theme().foreground
                                    }
                                }),
                        )
                        .when_some(caption, |column, caption| column.child(caption)),
                ),
        )
        .child(switch(checked, switch_disabled))
}

pub(crate) fn choice<S, L, F>(selected: S, label: L, on_press: F) -> impl IntoElement
where
    S: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    F: Fn() + 'static,
{
    choice_inner(selected, label, on_press, None::<fn() -> Length>, true)
}

pub(crate) fn choice_sized<S, L, W, F>(
    selected: S,
    label: L,
    width: W,
    on_press: F,
) -> impl IntoElement
where
    S: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    W: Fn() -> f32 + 'static,
    F: Fn() + 'static,
{
    choice_inner(
        selected,
        label,
        on_press,
        Some(move || Length::from(px(width()))),
        false,
    )
}

fn choice_inner<S, L, F, W>(
    selected: S,
    label: L,
    on_press: F,
    width: Option<W>,
    glass: bool,
) -> impl IntoElement
where
    S: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    F: Fn() + 'static,
    W: Fn() -> Length + 'static,
{
    let mac = theme::IS_MACOS;
    let use_glass = mac && glass && theme::glass_available();
    let sel_bg = selected.clone();
    let sel_border = selected.clone();
    let sel_text = selected.clone();
    let sel_glass = selected.clone();
    let hover_bg = {
        let sel = selected.clone();
        move || {
            if mac {
                if sel() {
                    if use_glass {
                        AdaptiveColor::TRANSPARENT
                    } else {
                        theme::segment_selected()
                    }
                } else {
                    theme::subtle_fill_secondary()
                }
            } else if sel() {
                theme::accent_hover()
            } else {
                theme::control_fill_secondary()
            }
        }
    };
    let hover_border = {
        let sel = selected.clone();
        move || {
            if mac {
                if use_glass {
                    AdaptiveColor::TRANSPARENT
                } else if sel() {
                    theme::segment_selected_stroke()
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            } else if sel() {
                theme::accent_hover()
            } else {
                theme::control_stroke_default()
            }
        }
    };
    let active_bg = {
        let sel = selected.clone();
        move || {
            if mac {
                if sel() {
                    if use_glass {
                        AdaptiveColor::TRANSPARENT
                    } else {
                        theme::segment_selected()
                    }
                } else {
                    theme::subtle_fill_tertiary()
                }
            } else if sel() {
                theme::accent_pressed()
            } else {
                theme::control_fill_tertiary()
            }
        }
    };
    let active_border = {
        let sel = selected.clone();
        move || {
            if mac {
                if use_glass {
                    AdaptiveColor::TRANSPARENT
                } else if sel() {
                    theme::segment_selected_stroke()
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            } else if sel() {
                theme::accent_pressed()
            } else {
                theme::control_stroke_default()
            }
        }
    };
    let mut button = FocusRing::new().apply_button(
        button()
            .selected(selected)
            .on_press(on_press)
            .relative()
            .h(px(if mac {
                theme::CONTROL_HEIGHT - 4.0
            } else {
                theme::CONTROL_HEIGHT
            }))
            .px(px(if mac { 10.0 } else { 12.0 }))
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .rounded(px(CONTROL_RADIUS))
            .when(mac, |v| v.border_curve(BorderCurve::Continuous))
            .border(px(theme::hairline()))
            .bg(move || {
                if mac {
                    if use_glass {
                        AdaptiveColor::TRANSPARENT
                    } else if sel_bg() {
                        theme::segment_selected()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                } else if sel_bg() {
                    nsh_base::theme().primary
                } else {
                    theme::control_fill_default()
                }
            })
            .border_color(move || {
                if mac {
                    if use_glass {
                        AdaptiveColor::TRANSPARENT
                    } else if sel_border() {
                        theme::segment_selected_stroke()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                } else if sel_border() {
                    nsh_base::theme().primary
                } else {
                    theme::control_stroke_default()
                }
            })
            .transition_colors()
            .duration(150.0)
            .ease_out()
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .active(move |s| s.bg(active_bg).border_color(active_border))
            .when(mac && !use_glass, |v| v.app_class("selected:shadow-sm")),
    );
    if use_glass {
        button = button.child(when(sel_glass, move || {
            view()
                .absolute()
                .inset_0()
                .rounded(px(CONTROL_RADIUS))
                .border_curve(BorderCurve::Continuous)
                .glass_effect(GlassEffect::Regular.interactive())
                .glass_tint_color(theme::glass_tint())
                .pointer_events(PointerEvents::None)
        }));
    }
    if let Some(width) = width {
        button = button.w(width);
    }
    button.child(
        text(label)
            .text_size(px(theme::BODY_SIZE))
            .text_color(move || {
                if mac {
                    nsh_base::theme().foreground
                } else if sel_text() {
                    nsh_base::theme().primary_foreground
                } else {
                    nsh_base::theme().foreground
                }
            })
            .transition_colors()
            .duration(150.0)
            .ease_out(),
    )
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn icon_choice<S, L, F>(
    selected: S,
    icon: impl Fn() -> Svg + Clone + 'static,
    label: L,
    on_press: F,
) -> impl IntoElement
where
    S: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    F: Fn() + 'static,
{
    let sel_bg = selected.clone();
    let sel_border = selected.clone();
    let sel_icon = selected.clone();
    let hover_bg = {
        let sel = selected.clone();
        move || {
            if sel() {
                theme::accent_hover()
            } else {
                theme::control_fill_secondary()
            }
        }
    };
    let hover_border = {
        let sel = selected.clone();
        move || {
            if sel() {
                theme::accent_hover()
            } else {
                theme::control_stroke_default()
            }
        }
    };
    let active_bg = {
        let sel = selected.clone();
        move || {
            if sel() {
                theme::accent_pressed()
            } else {
                theme::control_fill_tertiary()
            }
        }
    };
    let active_border = {
        let sel = selected.clone();
        move || {
            if sel() {
                theme::accent_pressed()
            } else {
                theme::control_stroke_default()
            }
        }
    };
    let tip = label.clone();
    let a11y = label;
    FocusRing::new()
        .apply_button(
            button()
                .selected(selected)
                .accessibility_label(move || SharedString::from(a11y()))
                .tooltip(
                    nsh_base::tooltip().app_class(tooltip_card_class()).child(
                        text(tip)
                            .text_size(px(theme::CAPTION_SIZE))
                            .text_color(move || nsh_base::theme().popover_foreground),
                    ),
                )
                .on_press(on_press)
                .h(px(theme::CONTROL_HEIGHT))
                .px(px(12.0))
                .flex_row()
                .items_center()
                .justify_center()
                .rounded(px(CONTROL_RADIUS))
                .border_1()
                .bg(move || {
                    if sel_bg() {
                        nsh_base::theme().primary
                    } else {
                        theme::control_fill_default()
                    }
                })
                .border_color(move || {
                    if sel_border() {
                        nsh_base::theme().primary
                    } else {
                        theme::control_stroke_default()
                    }
                })
                .transition_colors()
                .duration(150.0)
                .ease_out()
                .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                .active(move |s| s.bg(active_bg).border_color(active_border)),
        )
        .child(
            icon()
                .text_color(move || {
                    if sel_icon() {
                        nsh_base::theme().primary_foreground
                    } else {
                        nsh_base::theme().foreground
                    }
                })
                .transition_colors()
                .duration(150.0)
                .ease_out(),
        )
}

// Visual knob box inside the track: `(left, width, height)` in points.
// Hover and press grow the knob around its own center and keep it round, so
// it stays a circle on either side of the track.
fn knob_box(
    checked: bool,
    disabled: bool,
    hovered: bool,
    pressed: bool,
    mac: bool,
) -> (f32, f32, f32) {
    if mac {
        if pressed && !disabled {
            (if checked { 16.0 } else { 0.0 }, 20.0, 20.0)
        } else {
            (if checked { 17.0 } else { 1.0 }, 18.0, 18.0)
        }
    } else if disabled {
        (if checked { 23.0 } else { 3.0 }, 12.0, 12.0)
    } else if pressed {
        (if checked { 21.0 } else { 1.0 }, 16.0, 16.0)
    } else if hovered {
        (if checked { 22.0 } else { 2.0 }, 14.0, 14.0)
    } else {
        (if checked { 23.0 } else { 3.0 }, 12.0, 12.0)
    }
}

// Knob offset and scale from its resting layout box, so state changes animate through transitions instead of jumping between layout values.
fn knob_transform(
    checked: bool,
    disabled: bool,
    hovered: bool,
    pressed: bool,
    mac: bool,
) -> (f32, f32, f32) {
    let (left, width, height) = knob_box(checked, disabled, hovered, pressed, mac);
    let (base_left, base_width, base_height) = knob_box(false, false, false, false, mac);
    let center = left + width / 2.0;
    let base_center = base_left + base_width / 2.0;
    (
        center - base_center,
        width / base_width,
        height / base_height,
    )
}

// Scale about the knob's center: growing and shrinking stay symmetric on both sides of the track.
fn knob_origin() -> TransformOrigin {
    TransformOrigin {
        x: DefiniteLength::Fraction(percentage(0.5)),
        y: DefiniteLength::Fraction(percentage(0.5)),
        z: Points::ZERO,
    }
}

// A lightly underdamped spring: the knob slides across with a subtle overshoot and settles in about 0.4s.
const KNOB_SPRING: Spring = Spring {
    stiffness: 620.0,
    damping: 34.0,
    mass: 1.0,
    velocity: None,
    frame_rate: None,
};

pub(crate) fn switch<C, D>(checked: C, disabled: D) -> impl IntoElement
where
    C: Fn() -> bool + Clone + 'static,
    D: Fn() -> bool + Clone + 'static,
{
    let mac = theme::IS_MACOS;
    let track_w = if mac { 38.0 } else { 40.0 };
    let track_h = if mac { 22.0 } else { 20.0 };
    let base_bg = {
        let checked = checked.clone();
        let disabled = disabled.clone();
        move || {
            if mac {
                if disabled() {
                    if checked() {
                        theme::accent_disabled()
                    } else {
                        theme::switch_off_track_disabled()
                    }
                } else if checked() {
                    nsh_base::theme().primary
                } else {
                    theme::control_alt_fill_secondary()
                }
            } else if disabled() {
                if checked() {
                    theme::accent_disabled()
                } else {
                    theme::control_fill_disabled()
                }
            } else if checked() {
                nsh_base::theme().primary
            } else {
                theme::control_alt_fill_secondary()
            }
        }
    };
    let base_border = {
        let checked = checked.clone();
        let disabled = disabled.clone();
        move || {
            if mac || disabled() {
                AdaptiveColor::TRANSPARENT
            } else if checked() {
                nsh_base::theme().primary
            } else {
                theme::control_stroke_strong()
            }
        }
    };
    let hover_bg = {
        let checked = checked.clone();
        let disabled = disabled.clone();
        move || {
            if mac {
                if disabled() {
                    if checked() {
                        theme::accent_disabled()
                    } else {
                        theme::switch_off_track_disabled()
                    }
                } else if checked() {
                    nsh_base::theme().primary
                } else {
                    theme::control_alt_fill_secondary()
                }
            } else if disabled() {
                if checked() {
                    theme::accent_disabled()
                } else {
                    theme::control_fill_disabled()
                }
            } else if checked() {
                theme::accent_hover()
            } else {
                theme::control_alt_fill_tertiary()
            }
        }
    };
    let active_bg = {
        let checked = checked.clone();
        let disabled = disabled.clone();
        move || {
            if mac {
                if disabled() {
                    if checked() {
                        theme::accent_disabled()
                    } else {
                        theme::switch_off_track_disabled()
                    }
                } else if checked() {
                    nsh_base::theme().primary
                } else {
                    theme::control_alt_fill_tertiary()
                }
            } else if disabled() {
                if checked() {
                    theme::accent_disabled()
                } else {
                    theme::control_fill_disabled()
                }
            } else if checked() {
                theme::accent_pressed()
            } else {
                theme::control_alt_fill_quarternary()
            }
        }
    };
    let thumb_bg = {
        let checked = checked.clone();
        let disabled = disabled.clone();
        move || {
            if mac {
                if disabled() {
                    AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 0.55), hsla(0.0, 0.0, 1.0, 0.55))
                } else {
                    AdaptiveColor::new(hsla(0.0, 0.0, 1.0, 1.0), hsla(0.0, 0.0, 1.0, 1.0))
                }
            } else if disabled() {
                if checked() {
                    theme::accent_foreground_disabled()
                } else {
                    theme::text_disabled()
                }
            } else if checked() {
                nsh_base::theme().primary_foreground
            } else {
                theme::text_secondary()
            }
        }
    };
    let (base_left, base_w, base_h) = knob_box(false, false, false, false, mac);
    let knob_fx = {
        let checked = checked.clone();
        let disabled = disabled.clone();
        move |hovered: bool, pressed: bool| {
            knob_transform(checked(), disabled(), hovered, pressed, mac)
        }
    };
    let idle_tx = {
        let fx = knob_fx.clone();
        move || px(fx(false, false).0)
    };
    let idle_sx = {
        let fx = knob_fx.clone();
        move || fx(false, false).1
    };
    let idle_sy = {
        let fx = knob_fx.clone();
        move || fx(false, false).2
    };
    let hover_tx = {
        let fx = knob_fx.clone();
        move || px(fx(true, false).0)
    };
    let hover_sx = {
        let fx = knob_fx.clone();
        move || fx(true, false).1
    };
    let hover_sy = {
        let fx = knob_fx.clone();
        move || fx(true, false).2
    };
    let active_tx = {
        let fx = knob_fx.clone();
        move || px(fx(false, true).0)
    };
    let active_sx = {
        let fx = knob_fx.clone();
        move || fx(false, true).1
    };
    let active_sy = {
        let fx = knob_fx.clone();
        move || fx(false, true).2
    };
    view()
        .group()
        .w(px(track_w))
        .h(px(track_h))
        .flex_row()
        // Knob offsets are physical; keep the track LTR so RTL pages lay it out the same.
        .direction(LayoutDirection::Ltr)
        .items_center()
        .rounded(px(track_h / 2.0))
        .border(px(theme::hairline()))
        .bg(base_bg)
        .border_color(base_border)
        .transition_colors()
        .duration(150.0)
        .ease_out()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .child(
            view()
                .w(px(base_w))
                .h(px(base_h))
                .ml(px(base_left))
                .rounded_full()
                .flex_shrink_0()
                .bg(thumb_bg)
                .transform_origin(knob_origin())
                .translate_x(idle_tx)
                .scale_x(idle_sx)
                .scale_y(idle_sy)
                .transition()
                .ease_spring(KNOB_SPRING)
                .group_hover(move |s| {
                    s.translate_x(hover_tx.clone())
                        .scale_x(hover_sx.clone())
                        .scale_y(hover_sy.clone())
                })
                .group_active(move |s| {
                    s.translate_x(active_tx.clone())
                        .scale_x(active_sx.clone())
                        .scale_y(active_sy.clone())
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::{knob_box, knob_transform};

    fn close(a: (f32, f32, f32), b: (f32, f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4 && (a.2 - b.2).abs() < 1e-4
    }

    fn visual_box(transform: (f32, f32, f32), base: (f32, f32, f32)) -> (f32, f32, f32) {
        let center = base.0 + base.1 / 2.0 + transform.0;
        let width = base.1 * transform.1;
        let height = base.2 * transform.2;
        (center - width / 2.0, width, height)
    }

    #[test]
    fn windows_knob_transform_reproduces_the_layout_box() {
        let base = knob_box(false, false, false, false, false);
        assert_eq!(base, (3.0, 12.0, 12.0));
        let cases = [
            ((false, false, false), (3.0, 12.0, 12.0)),
            ((false, true, false), (2.0, 14.0, 14.0)),
            ((false, false, true), (1.0, 16.0, 16.0)),
            ((true, false, false), (23.0, 12.0, 12.0)),
            ((true, true, false), (22.0, 14.0, 14.0)),
            ((true, false, true), (21.0, 16.0, 16.0)),
        ];
        for ((checked, hovered, pressed), expected) in cases {
            let transform = knob_transform(checked, false, hovered, pressed, false);
            let box_now = visual_box(transform, base);
            assert!(
                close(box_now, expected),
                "checked={checked} hovered={hovered} pressed={pressed}"
            );
            assert!((box_now.1 - box_now.2).abs() < 1e-4, "the knob stays round");
        }
        // Hover and press grow about the knob's center: the visual center does not drift.
        for checked in [false, true] {
            let rest = visual_box(knob_transform(checked, false, false, false, false), base);
            let center = rest.0 + rest.1 / 2.0;
            for (hovered, pressed) in [(true, false), (false, true)] {
                let grown = visual_box(
                    knob_transform(checked, false, hovered, pressed, false),
                    base,
                );
                assert!((grown.0 + grown.1 / 2.0 - center).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn macos_knob_transform_reproduces_the_layout_box() {
        let base = knob_box(false, false, false, false, true);
        assert_eq!(base, (1.0, 18.0, 18.0));
        let cases = [
            ((false, false, false), (1.0, 18.0, 18.0)),
            ((false, false, true), (0.0, 20.0, 20.0)),
            ((true, false, false), (17.0, 18.0, 18.0)),
            ((true, false, true), (16.0, 20.0, 20.0)),
        ];
        for ((checked, hovered, pressed), expected) in cases {
            let transform = knob_transform(checked, false, hovered, pressed, true);
            let box_now = visual_box(transform, base);
            assert!(
                close(box_now, expected),
                "checked={checked} hovered={hovered} pressed={pressed}"
            );
            assert!((box_now.1 - box_now.2).abs() < 1e-4, "the knob stays round");
        }
        let hover = knob_transform(true, false, true, false, true);
        assert_eq!(hover, knob_transform(true, false, false, false, true));
    }

    #[test]
    fn disabled_knob_keeps_its_rest_box() {
        for checked in [false, true] {
            let rest = knob_transform(checked, true, false, false, false);
            let idle = knob_transform(checked, false, false, false, false);
            assert!(close(rest, idle));
            assert!(close(
                knob_transform(checked, true, true, false, false),
                rest
            ));
            assert!(close(
                knob_transform(checked, true, false, true, false),
                rest
            ));
        }
    }
}
