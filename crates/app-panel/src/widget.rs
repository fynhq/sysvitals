//! Shared native-looking controls for the panel windows.

use nsh_base::button;
use nsh_core::prelude::*;
use nsh_core::Checked;

use crate::theme::{self, CONTROL_RADIUS};

pub(crate) fn card() -> View {
    let mut card = view()
        .w_full()
        .flex_col()
        .rounded(px(theme::CARD_RADIUS))
        .bg(theme::card_bg())
        .p(px(12.0));
    if let Some(border) = theme::card_border() {
        card = card.border_1().border_color(border);
    }
    card
}

pub(crate) fn divider() -> View {
    view().h(px(1.0)).w_full().bg(theme::divider_color())
}

// A small segmented/text button that reflects the `selected` state and keeps
// a 1 px outline in both states so switching never shifts the row.
pub(crate) fn choice<S, L, F>(selected: S, label: L, on_press: F) -> impl IntoElement
where
    S: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    F: Fn() + 'static,
{
    let sel_bg = selected.clone();
    let sel_border = selected.clone();
    let sel_text = selected.clone();
    button()
        .selected(selected)
        .on_press(on_press)
        .h(px(28.0))
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .rounded(px(CONTROL_RADIUS))
        .border_1()
        .bg(move || {
            if sel_bg() {
                nsh_base::theme().primary
            } else {
                theme::control_bg()
            }
        })
        .border_color(move || {
            if sel_border() {
                nsh_base::theme().primary
            } else {
                theme::control_border()
            }
        })
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.7))
        .child(text(label).text_size(px(13.0)).text_color(move || {
            if sel_text() {
                nsh_base::theme().primary_foreground
            } else {
                nsh_base::theme().foreground
            }
        }))
}

// An icon-only segmented button (theme picker): its name is the tooltip.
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
    let tip = label.clone();
    let a11y = label.clone();
    button()
        .selected(selected)
        .accessibility_label(move || SharedString::from(a11y()))
        .tooltip(text(tip).text_size(px(12.0)))
        .on_press(on_press)
        .h(px(28.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .rounded(px(CONTROL_RADIUS))
        .border_1()
        .bg(move || {
            if sel_bg() {
                nsh_base::theme().primary
            } else {
                theme::control_bg()
            }
        })
        .border_color(move || {
            if sel_border() {
                nsh_base::theme().primary
            } else {
                theme::control_border()
            }
        })
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.7))
        .child(icon().text_color(move || {
            if sel_icon() {
                nsh_base::theme().primary_foreground
            } else {
                nsh_base::theme().foreground
            }
        }))
}

// An on/off switch with the platform-native role, state and keyboard
// activation (Space/Return on the focused pressable view).
pub(crate) fn toggle<C, D, L, F>(
    checked: C,
    disabled: D,
    label: L,
    on_change: F,
) -> impl IntoElement
where
    C: Fn() -> bool + Clone + 'static,
    D: Fn() -> bool + Clone + 'static,
    L: Fn() -> String + Clone + 'static,
    F: Fn(bool) + 'static,
{
    let c_state = checked.clone();
    let d_state = disabled.clone();
    let c_press = checked.clone();
    let d_press = disabled.clone();
    let d_style = disabled.clone();
    let c_track = checked.clone();
    let c_thumb = checked;
    view()
        .role(AccessibilityRole::Switch)
        .label(label)
        .accessibility_state(move || AccessibilityState {
            checked: Some(if c_state() {
                Checked::True
            } else {
                Checked::False
            }),
            disabled: d_state(),
            ..AccessibilityState::default()
        })
        .disabled(disabled)
        .on_press(move |_: &()| {
            if !d_press() {
                on_change(!c_press());
            }
        })
        .w(px(36.0))
        .h(px(20.0))
        .p(px(2.0))
        .flex_row()
        .items_center()
        .rounded_full()
        .bg(move || {
            if c_track() {
                color(nsh_base::theme().primary)
            } else if dark() {
                hsla(0.0, 0.0, 1.0, 0.28)
            } else {
                hsla(0.0, 0.0, 0.0, 0.20)
            }
        })
        .opacity(move || if d_style() { 0.45_f32 } else { 1.0_f32 })
        .child(
            view()
                .w(px(16.0))
                .h(px(16.0))
                .rounded_full()
                .bg(hsla(0.0, 0.0, 1.0, 1.0))
                .style_with(move |s| s.ml(px(if c_thumb() { 16.0_f32 } else { 0.0_f32 }))),
        )
}
