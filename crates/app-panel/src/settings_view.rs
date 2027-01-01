//! Settings window UI: native-style settings rows over the system backdrop (WinUI SettingsCards on Windows, grouped boxes on macOS).

use std::rc::Rc;

use nsh_base::{
    button, input, select, title_bar, SelectEntry, SelectEvent, SelectItem, SelectValue,
};
use nsh_core::element::desktop::current_window;
use nsh_core::prelude::*;
use nsh_core::GlassEffect;
#[cfg(not(target_os = "macos"))]
use sysvitals_core::config::ALLOWED_LEFT_MARGIN_PX;
use sysvitals_core::config::{ALLOWED_INTERVAL_MS, MAX_PREFIX_CHARS};
use sysvitals_core::{t, Language};
use sysvitals_support::{log_event, SV_BUILD_ID};

use crate::host::is_quit_shortcut;
use crate::icons;
use crate::settings::Core;
use crate::settings_config::ConfigLoadNotice;
use crate::theme::{self, fg, text_secondary as dim, text_tertiary as faint, CONTROL_RADIUS};
#[cfg(not(target_os = "macos"))]
use crate::widget::disabled_card;
#[cfg(not(target_os = "macos"))]
use crate::widget::icon_choice;
use crate::widget::{
    card, card_group, center_input_text, choice, end_offset, layout_direction, segmented_track,
    setting_card, toggle_card, toggle_card_hint, FocusRing,
};

const REPO_URL: &str = env!("CARGO_PKG_REPOSITORY");

fn lang_items() -> Vec<SelectItem> {
    Language::ALL
        .iter()
        .map(|lang| SelectItem::new(lang.code(), lang.label()))
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn margin_items() -> Vec<SelectItem> {
    ALLOWED_LEFT_MARGIN_PX
        .iter()
        .map(|px_value| SelectItem::new(px_value.to_string(), format!("{px_value} px")))
        .collect()
}

fn section_title(icon: Svg, label: impl IntoReactive<SharedString>) -> impl IntoElement {
    let mut row = view().w_full().flex_row().items_center().gap(px(8.0));
    if theme::IS_MACOS {
        row = row.ps(px(theme::ROW_PADDING_X));
    } else {
        row = row.child(icon.text_color(dim));
    }
    row.child(
        text(label)
            .role(AccessibilityRole::Header)
            .text_size(px(theme::BODY_SIZE))
            .text_color(if theme::IS_MACOS { dim() } else { fg() }),
    )
}

fn section(
    icon: Svg,
    label: impl IntoReactive<SharedString>,
    cards: impl IntoElement,
) -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .gap(px(8.0))
        .child(section_title(icon, label))
        .child(cards)
}

fn select_trigger(label: impl IntoReactive<SharedString>, open: Signal<bool>) -> impl IntoElement {
    let glass = theme::IS_MACOS && theme::glass_available();
    let open_bg = move || {
        if glass {
            theme::glass_pressed_wash()
        } else {
            theme::control_fill_tertiary()
        }
    };
    let base_bg = move || {
        if open.get() {
            open_bg()
        } else if glass {
            AdaptiveColor::TRANSPARENT
        } else {
            theme::control_fill_default()
        }
    };
    let hover_bg = move || {
        if open.get() {
            open_bg()
        } else if glass {
            theme::glass_hover_wash()
        } else {
            theme::control_fill_secondary()
        }
    };
    let border_color = move || {
        if glass {
            AdaptiveColor::TRANSPARENT
        } else {
            theme::control_stroke_default()
        }
    };
    FocusRing::new()
        .apply(
            view()
                .w(px(theme::CONTROL_WIDTH))
                .h(px(theme::CONTROL_HEIGHT))
                .ps(px(12.0))
                .pe(px(14.0))
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .rounded(px(CONTROL_RADIUS))
                .when(theme::IS_MACOS, |v| v.border_curve(BorderCurve::Continuous))
                .bg(base_bg)
                .border(px(theme::hairline()))
                .border_color(border_color)
                .transition_colors()
                .duration(150.0)
                .ease_out()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(open_bg))
                .when(glass, |v| {
                    v.glass_effect(GlassEffect::Regular.interactive())
                        .glass_tint_color(theme::glass_tint())
                }),
        )
        .child(
            text(label)
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .text_size(px(theme::BODY_SIZE))
                .text_color(fg)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail),
        )
        .child(
            icons::chevron_down()
                .w(px(12.0))
                .h(px(12.0))
                .flex_shrink_0()
                .text_color(dim),
        )
}

fn select_popup_macos() -> MacOsViewProps {
    let mut backdrop = MacOsBackdrop::default();
    backdrop.material = MacOsBackdropMaterial::Menu;
    backdrop.blending = MacOsBackdropBlending::BehindWindow;
    MacOsViewProps::default().backdrop(backdrop)
}

fn select_popup_class() -> &'static str {
    if theme::IS_MACOS {
        "rounded-[12px] border-[0.5px] border-border bg-transparent p-1 shadow-lg corner-squircle transition-[opacity,transform] duration-150 ease-out"
    } else {
        "rounded-[8px] border border-border bg-popover p-1 shadow-lg transition-[opacity,transform] duration-150 ease-out"
    }
}

fn select_popup_starting_class() -> &'static str {
    if theme::IS_MACOS {
        "opacity-0"
    } else {
        "opacity-0 -translate-y-1"
    }
}

fn select_popup_ending_class() -> &'static str {
    "opacity-0 duration-100"
}

fn select_item_class() -> &'static str {
    if theme::IS_MACOS {
        "group flex items-center min-h-[28px] px-[10px] py-1 rounded-[8px] focus:bg-primary"
    } else {
        "flex items-center min-h-[32px] px-3 py-1.5 rounded-[3px] focus:bg-accent selected:bg-accent transition-colors duration-100 ease-out"
    }
}

fn select_item_renderer<C>(
    lang: Signal<Language>,
    current: C,
) -> impl Fn(&SelectEntry) -> AnyElement + 'static
where
    C: Fn() -> String + Clone + 'static,
{
    move |entry: &SelectEntry| {
        let mac = theme::IS_MACOS;
        let title = entry.title.clone();
        let check_value = entry.value.clone();
        let check_current = current.clone();
        let checked = move || check_value.as_ref() == check_current().as_str();
        let pill_value = entry.value.clone();
        let pill_current = current.clone();
        let pill_selected = move || pill_value.as_ref() == pill_current().as_str();
        view()
            .w_full()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                view()
                    .w(px(14.0))
                    .flex_shrink_0()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .when(mac, |slot| {
                        slot.child(when(checked, || {
                            icons::check()
                                .w(px(12.0))
                                .h(px(12.0))
                                .app_class("text-popover-foreground group-focus:text-white")
                        }))
                    })
                    .when(!mac, |slot| {
                        slot.child(when(pill_selected, || {
                            view()
                                .w(px(3.0))
                                .h(px(16.0))
                                .rounded(px(1.5))
                                .bg(move || nsh_base::theme().primary)
                        }))
                    }),
            )
            .child(
                text(title)
                    .flex_1()
                    .min_w(px(0.0))
                    .direction(move || layout_direction(lang.get()))
                    .text_size(px(theme::BODY_SIZE))
                    .when(mac, |t| {
                        t.app_class("text-popover-foreground group-focus:text-white")
                    })
                    .when(!mac, |t| {
                        t.text_color(move || nsh_base::theme().popover_foreground)
                    }),
            )
            .into_element()
    }
}

fn error_banner(title: String, hint: String) -> impl IntoElement {
    let border = theme::card_border().unwrap_or_else(theme::control_stroke_default);
    view()
        .w_full()
        .flex_shrink_0()
        .px(px(theme::PAGE_PADDING))
        .pt(px(theme::PAGE_PADDING))
        .child(
            view()
                .w_full()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(theme::CARD_RADIUS))
                .bg(theme::critical_bg())
                .border(px(theme::hairline()))
                .border_color(border)
                .role(AccessibilityRole::Alert)
                .label(title.clone())
                .accessibility_description(hint.clone())
                .child(
                    icons::circle_alert()
                        .w(px(20.0))
                        .h(px(20.0))
                        .text_color(theme::critical_color()),
                )
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .gap(px(2.0))
                        .child(text(title).text_size(px(theme::BODY_SIZE)).text_color(fg))
                        .child(
                            text(hint)
                                .text_size(px(theme::CAPTION_SIZE))
                                .text_color(dim),
                        ),
                ),
        )
}

fn prefix_cell(
    core: &Rc<Core>,
    label_key: &'static str,
    icon: Svg,
    field: Signal<String>,
    placeholder: &'static str,
) -> impl IntoElement {
    let form = core.form;
    let count_field = field;
    let change_core = Rc::clone(core);
    let submit_core = Rc::clone(core);
    let blur_core = Rc::clone(core);
    let field_glass = theme::IS_MACOS && theme::glass_available();
    view()
        .w_full()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(icon.w(px(16.0)).h(px(16.0)).flex_shrink_0().text_color(dim))
                .child(
                    text(move || t(form.lang.get(), label_key).to_string())
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(theme::CAPTION_SIZE))
                        .text_color(dim),
                ),
        )
        .child(
            view()
                .relative()
                .w_full()
                .h(px(theme::CONTROL_HEIGHT))
                .child(
                    input()
                        // macOS single-line fields keep AppKit's spelling state unless spellCheck is set.
                        .auto_correct(false)
                        .spell_check(false)
                        .value(move || field.get())
                        .on_change(move |value: &str| {
                            field.set(value.to_owned());
                            change_core.schedule_save();
                        })
                        .on_submit(move |_: &str| {
                            submit_core.commit_prefix(field);
                        })
                        .on_blur(move || {
                            blur_core.commit_prefix(field);
                        })
                        .label(move || SharedString::from(t(form.lang.get(), label_key)))
                        .placeholder(placeholder)
                        .placeholder_color(move || color(faint()))
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(fg)
                        .w_full()
                        .h_full()
                        .ps(px(10.0))
                        .pe(px(36.0))
                        .rounded(px(CONTROL_RADIUS))
                        .when(theme::IS_MACOS, |v| v.border_curve(BorderCurve::Continuous))
                        .bg(if field_glass {
                            AdaptiveColor::TRANSPARENT
                        } else {
                            theme::control_fill_default()
                        })
                        // nsh 0.12 crops the rim of non-interactive glass on macOS, so the field keeps its own hairline.
                        .border(px(theme::hairline()))
                        .border_color(theme::control_stroke_default())
                        .transition_colors()
                        .duration(150.0)
                        .ease_out()
                        .hover(move |s| {
                            s.bg(if field_glass {
                                theme::glass_hover_wash()
                            } else {
                                theme::control_fill_secondary()
                            })
                        })
                        .inline_style(center_input_text())
                        .focus(move |s| {
                            s.bg(if field_glass {
                                AdaptiveColor::TRANSPARENT
                            } else {
                                theme::control_fill_input_active()
                            })
                            .border_color(theme::focus_indicator)
                        })
                        .when(field_glass, |v| {
                            v.glass_effect(GlassEffect::Regular)
                                .glass_tint_color(theme::glass_tint())
                        }),
                )
                .child(
                    view()
                        .absolute()
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .inline_style(end_offset(10.0))
                        .flex_row()
                        .items_center()
                        .pointer_events(PointerEvents::None)
                        .child(
                            text(move || {
                                format!("{}/{MAX_PREFIX_CHARS}", count_field.get().chars().count())
                            })
                            .text_size(px(theme::CAPTION_SIZE))
                            .text_color(move || {
                                if count_field.get().chars().count() > MAX_PREFIX_CHARS {
                                    theme::critical_color()
                                } else {
                                    faint()
                                }
                            }),
                        ),
                ),
        )
}

fn prefix_row(left: AnyElement, right: AnyElement) -> impl IntoElement {
    view()
        .w_full()
        .flex_row()
        .items_start()
        .gap(px(16.0))
        .child(view().flex_1().min_w(px(0.0)).child(left))
        .child(view().flex_1().min_w(px(0.0)).child(right))
}

pub(crate) fn settings_view(core: &Rc<Core>) -> impl IntoElement {
    let form = core.form;
    let core = Rc::clone(core);

    let shortcut_window = current_window();
    let shortcut_core = Rc::clone(&core);
    on_key("mod+w", move |_| {
        log_event("INFO", "settings: window closed by close shortcut");
        shortcut_core.save();
        shortcut_window.close();
    });

    let root_bg = move || {
        if !theme::IS_MACOS && theme::material_available() {
            AdaptiveColor::TRANSPARENT
        } else {
            nsh_base::theme().background
        }
    };

    let core_banner = Rc::clone(&core);
    let banner = dynamic(move || -> Option<AnyElement> {
        let lang = form.lang.get();
        if form.save_failed.get() {
            return Some(
                error_banner(
                    t(lang, "settings.save_failed").to_string(),
                    t(lang, "settings.save_failed_hint").to_string(),
                )
                .into_element(),
            );
        }
        match &core_banner.notice {
            Some(ConfigLoadNotice::ReadFailed) => Some(
                error_banner(
                    t(lang, "settings.load_failed").to_string(),
                    t(lang, "settings.load_failed_hint").to_string(),
                )
                .into_element(),
            ),
            Some(ConfigLoadNotice::ResetAfterBackup { backup }) => Some(
                error_banner(
                    t(lang, "settings.config_reset").to_string(),
                    format!(
                        "{} {}",
                        t(lang, "settings.config_reset_hint"),
                        backup.display()
                    ),
                )
                .into_element(),
            ),
            None => None,
        }
    });

    let lang_open = signal(false);
    let lang_select_core = Rc::clone(&core);
    let lang_select = select()
        .items(lang_items)
        .value(move || SelectValue::from(Some(SharedString::from(form.lang.get().code()))))
        .on_change(move |value: &Option<SharedString>| {
            let Some(code) = value.as_deref() else {
                return;
            };
            let Some(lang) = Language::from_code(code) else {
                return;
            };
            if lang != form.current_lang() {
                form.lang.set(lang);
                lang_select_core.save();
                log_event("INFO", &format!("settings: language set to {:?}", lang));
            }
        })
        .on_open_change(move |event: &SelectEvent| {
            if let SelectEvent::OpenChange(open, _) = event {
                lang_open.set(*open);
            }
        })
        .accessibility_label(move || SharedString::from(t(form.lang.get(), "settings.language")))
        .popup_class(select_popup_class())
        .popup_macos(select_popup_macos())
        .popup_starting_class(select_popup_starting_class())
        .popup_ending_class(select_popup_ending_class())
        .item_class(select_item_class())
        .render_item(select_item_renderer(form.lang, move || {
            form.lang.get().code().to_string()
        }))
        .trigger(select_trigger(
            move || form.lang.get().label().to_string(),
            lang_open,
        ));

    let mut interval_row = segmented_track().flex_wrap();
    for (i, interval_ms) in ALLOWED_INTERVAL_MS.iter().enumerate() {
        let secs = *interval_ms / 1000;
        let press_core = Rc::clone(&core);
        interval_row = interval_row.child(choice(
            move || form.interval_idx.get() == i,
            move || format!("{secs} {}", t(form.lang.get(), "settings.unit_seconds")),
            move || {
                form.interval_idx.set(i);
                press_core.save();
            },
        ));
    }

    let auto_start_change = Rc::clone(&core);

    #[cfg(not(target_os = "macos"))]
    let theme_row = {
        const KEYS: [&str; 3] = ["theme.auto", "theme.light", "theme.dark"];
        let mut row = segmented_track();
        for (i, &key) in KEYS.iter().enumerate() {
            let press_core = Rc::clone(&core);
            row = row.child(icon_choice(
                move || form.theme_idx.get() == i,
                move || match i {
                    1 => icons::sun(),
                    2 => icons::moon(),
                    _ => icons::globe(),
                },
                move || t(form.lang.get(), key).to_string(),
                move || {
                    form.theme_idx.set(i);
                    press_core.save();
                },
            ));
        }
        row
    };

    let resources_last = move || form.show_resources.get() && !form.show_network.get();
    let network_last = move || form.show_network.get() && !form.show_resources.get();
    let resources_change = Rc::clone(&core);
    let network_change = Rc::clone(&core);
    let dual_row_change = Rc::clone(&core);

    let general_rows: Vec<AnyElement> = vec![
        setting_card(
            icons::globe(),
            move || t(form.lang.get(), "settings.language").to_string(),
            lang_select,
        )
        .into_element(),
        setting_card(
            icons::refresh_cw(),
            move || t(form.lang.get(), "settings.sample_interval").to_string(),
            interval_row,
        )
        .into_element(),
        toggle_card(
            icons::play(),
            move || t(form.lang.get(), "settings.auto_start").to_string(),
            move || form.auto_start.get(),
            || false,
            move |checked| auto_start_change.set_auto_start(checked),
        )
        .into_element(),
    ];
    let general_cards = card_group(general_rows);

    #[cfg(not(target_os = "macos"))]
    let theme_card: Option<AnyElement> = Some(
        setting_card(
            icons::palette(),
            move || t(form.lang.get(), "settings.theme").to_string(),
            theme_row,
        )
        .into_element(),
    );
    #[cfg(target_os = "macos")]
    let theme_card: Option<AnyElement> = None;
    let mut display_rows: Vec<AnyElement> = theme_card.into_iter().collect();
    display_rows.push(
        toggle_card(
            icons::gallery_vertical_end(),
            move || t(form.lang.get(), "settings.dual_row").to_string(),
            move || form.dual_row.get(),
            || false,
            move |checked| {
                form.dual_row.set(checked);
                dual_row_change.save();
            },
        )
        .into_element(),
    );
    display_rows.push(
        toggle_card_hint(
            icons::cpu(),
            move || t(form.lang.get(), "settings.show_resources").to_string(),
            move || form.show_resources.get(),
            resources_last,
            move |checked| {
                form.show_resources.set(checked);
                resources_change.save();
            },
            move || {
                resources_last().then(|| t(form.lang.get(), "settings.keep_one_hint").to_string())
            },
        )
        .into_element(),
    );
    display_rows.push(
        toggle_card_hint(
            icons::network(),
            move || t(form.lang.get(), "settings.show_network").to_string(),
            move || form.show_network.get(),
            network_last,
            move |checked| {
                form.show_network.set(checked);
                network_change.save();
            },
            move || {
                network_last().then(|| t(form.lang.get(), "settings.keep_one_hint").to_string())
            },
        )
        .into_element(),
    );
    let display_cards = card_group(display_rows);

    #[cfg(not(target_os = "macos"))]
    let layout_section = {
        let core_anchor = Rc::clone(&core);
        let core_margin = Rc::clone(&core);
        let anchor_open = signal(false);
        let margin_open = signal(false);
        dynamic(move || {
            let vertical = form.vertical_taskbar.get();
            let available = form.layout_available.get();
            let anchor_idx = form.anchor_idx.get();
            let show_margin = (available && anchor_idx == 1 && !vertical) || vertical;
            let margin_title_key = if vertical {
                "settings.top_margin"
            } else {
                "settings.left_margin"
            };
            let margin_icon = if vertical {
                icons::arrow_up()
            } else {
                icons::arrow_left()
            };
            let mut rows: Vec<AnyElement> = Vec::new();
            if !vertical {
                if available {
                    let anchor_select = select()
                        .items(move || {
                            let lang = form.lang.get();
                            vec![
                                SelectItem::new("right", t(lang, "anchor.right")),
                                SelectItem::new("left", t(lang, "anchor.left")),
                            ]
                        })
                        .value(move || {
                            SelectValue::from(Some(SharedString::from(
                                if form.anchor_idx.get() == 1 {
                                    "left"
                                } else {
                                    "right"
                                },
                            )))
                        })
                        .on_change({
                            let core_anchor = Rc::clone(&core_anchor);
                            move |value: &Option<SharedString>| {
                                let Some(value) = value.as_deref() else {
                                    return;
                                };
                                let next = if value == "left" { 1 } else { 0 };
                                if next != form.anchor_idx.get_untracked() {
                                    form.anchor_idx.set(next);
                                    core_anchor.save();
                                }
                            }
                        })
                        .on_open_change(move |event: &SelectEvent| {
                            if let SelectEvent::OpenChange(open, _) = event {
                                anchor_open.set(*open);
                            }
                        })
                        .accessibility_label(move || {
                            SharedString::from(t(form.lang.get(), "settings.anchor"))
                        })
                        .popup_class(select_popup_class())
                        .popup_macos(select_popup_macos())
                        .popup_starting_class(select_popup_starting_class())
                        .popup_ending_class(select_popup_ending_class())
                        .item_class(select_item_class())
                        .render_item(select_item_renderer(form.lang, move || {
                            if form.anchor_idx.get() == 1 {
                                "left".to_string()
                            } else {
                                "right".to_string()
                            }
                        }))
                        .trigger(select_trigger(
                            move || {
                                t(
                                    form.lang.get(),
                                    if form.anchor_idx.get() == 1 {
                                        "anchor.left"
                                    } else {
                                        "anchor.right"
                                    },
                                )
                                .to_string()
                            },
                            anchor_open,
                        ));
                    rows.push(
                        setting_card(
                            icons::panel_left(),
                            move || t(form.lang.get(), "settings.anchor").to_string(),
                            anchor_select,
                        )
                        .into_element(),
                    );
                } else {
                    rows.push(
                        disabled_card(
                            icons::panel_left(),
                            move || t(form.lang.get(), "settings.anchor").to_string(),
                            move || {
                                t(form.lang.get(), "settings.anchor_requires_centered").to_string()
                            },
                        )
                        .into_element(),
                    );
                }
            }
            if show_margin {
                let margin_select = select()
                    .items(margin_items)
                    .value(move || {
                        let index = form.margin_idx.get();
                        let value = ALLOWED_LEFT_MARGIN_PX
                            .get(index)
                            .copied()
                            .unwrap_or(ALLOWED_LEFT_MARGIN_PX[0]);
                        SelectValue::from(Some(SharedString::from(value.to_string())))
                    })
                    .on_change({
                        let core_margin = Rc::clone(&core_margin);
                        move |value: &Option<SharedString>| {
                            let Some(value) = value.as_deref() else {
                                return;
                            };
                            let Ok(px_value) = value.parse::<u32>() else {
                                return;
                            };
                            let Some(index) =
                                ALLOWED_LEFT_MARGIN_PX.iter().position(|v| *v == px_value)
                            else {
                                return;
                            };
                            if index != form.margin_idx.get_untracked() {
                                form.margin_idx.set(index);
                                core_margin.save();
                            }
                        }
                    })
                    .on_open_change(move |event: &SelectEvent| {
                        if let SelectEvent::OpenChange(open, _) = event {
                            margin_open.set(*open);
                        }
                    })
                    .accessibility_label(move || {
                        SharedString::from(t(form.lang.get(), margin_title_key))
                    })
                    .popup_class(select_popup_class())
                    .popup_macos(select_popup_macos())
                    .popup_starting_class(select_popup_starting_class())
                    .popup_ending_class(select_popup_ending_class())
                    .item_class(select_item_class())
                    .render_item(select_item_renderer(form.lang, move || {
                        let index = form.margin_idx.get();
                        ALLOWED_LEFT_MARGIN_PX
                            .get(index)
                            .copied()
                            .unwrap_or(ALLOWED_LEFT_MARGIN_PX[0])
                            .to_string()
                    }))
                    .trigger(select_trigger(
                        move || {
                            let index = form.margin_idx.get();
                            let value = ALLOWED_LEFT_MARGIN_PX
                                .get(index)
                                .copied()
                                .unwrap_or(ALLOWED_LEFT_MARGIN_PX[0]);
                            format!("{value} px")
                        },
                        margin_open,
                    ));
                rows.push(
                    setting_card(
                        margin_icon,
                        move || t(form.lang.get(), margin_title_key).to_string(),
                        margin_select,
                    )
                    .into_element(),
                );
            }
            section(
                icons::panel_bottom(),
                move || t(form.lang.get(), "settings.layout").to_string(),
                card_group(rows),
            )
            .into_element()
        })
    };

    let prefix_grid = view()
        .w_full()
        .flex_col()
        .gap(px(12.0))
        .child(prefix_row(
            prefix_cell(&core, "settings.cpu", icons::cpu(), form.prefix_cpu, "CPU").into_element(),
            prefix_cell(
                &core,
                "settings.mem",
                icons::memory_stick(),
                form.prefix_mem,
                "MEM",
            )
            .into_element(),
        ))
        .child(prefix_row(
            prefix_cell(
                &core,
                "settings.upload",
                icons::arrow_up(),
                form.prefix_up,
                "↑",
            )
            .into_element(),
            prefix_cell(
                &core,
                "settings.download",
                icons::arrow_down(),
                form.prefix_down,
                "↓",
            )
            .into_element(),
        ));
    let prefix_cards = if theme::IS_MACOS {
        card()
            .child(
                view()
                    .w_full()
                    .px(px(theme::ROW_PADDING_X))
                    .py(px(theme::ROW_PADDING_Y))
                    .child(prefix_grid),
            )
            .into_element()
    } else {
        card().child(prefix_grid).into_element()
    };

    let version_label = format!("SysVitals {SV_BUILD_ID}");
    let footer = view()
        .w_full()
        .pt(px(4.0))
        .justify_center()
        .flex_row()
        .child(
            FocusRing::new()
                .apply_button(
                    button()
                        .role(AccessibilityRole::Link)
                        .accessibility_label(version_label.clone())
                        .on_press(|| {
                            spawn(async move {
                                if !open_url(REPO_URL).await {
                                    log_event(
                                        "WARN",
                                        "settings: could not open the repository link",
                                    );
                                }
                            });
                        })
                        .h(px(theme::CONTROL_HEIGHT))
                        .px(px(12.0))
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .rounded(px(CONTROL_RADIUS))
                        .when(theme::IS_MACOS, |v| v.border_curve(BorderCurve::Continuous))
                        .transition_colors()
                        .duration(150.0)
                        .ease_out()
                        .hover(move |s| s.bg(theme::subtle_fill_secondary()))
                        .active(move |s| s.bg(theme::subtle_fill_tertiary())),
                )
                .child(
                    text(version_label)
                        .text_size(px(theme::CAPTION_SIZE))
                        .text_color(theme::text_secondary),
                ),
        );

    let mut body = view()
        .w_full()
        .flex_col()
        .p(px(theme::PAGE_PADDING))
        .gap(px(theme::SECTION_GAP))
        .child(section(
            icons::settings(),
            move || t(form.lang.get(), "settings.general").to_string(),
            general_cards,
        ))
        .child(section(
            icons::layout_dashboard(),
            move || t(form.lang.get(), "settings.display").to_string(),
            display_cards,
        ));
    #[cfg(not(target_os = "macos"))]
    {
        body = body.child(layout_section);
    }
    body = body
        .child(section(
            icons::case_sensitive(),
            move || t(form.lang.get(), "settings.prefixes").to_string(),
            prefix_cards,
        ))
        .child(footer);
    let enter = motion().entering(MotionPreset::FadeInUp);
    let body = body.bind_motion(&enter);

    let title_bar_row = title_bar().h(px(32.0)).relative().child(
        view()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .pointer_events(PointerEvents::None)
            .child(
                text(move || t(form.lang.get(), "settings.title").to_string())
                    .text_size(px(theme::BODY_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg),
            ),
    );

    let mut root = view()
        .size_full()
        .flex_col()
        .direction(move || layout_direction(form.lang.get()))
        .bg(root_bg);
    if theme::IS_MACOS {
        root = root.child(title_bar_row);
    }
    let quit_window = current_window();
    let quit_core = Rc::clone(&core);
    root.child(banner)
        .child(scroll().flex_1().w_full().child(body))
        .on_key_down(move |event: &KeyEvent| {
            if is_quit_shortcut(event) {
                log_event("INFO", "settings: window closed by close shortcut");
                quit_core.save();
                quit_window.close();
            }
        })
}
