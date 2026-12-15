//! Settings window UI: native-looking grouped cards over the system backdrop.

use std::rc::Rc;

use nsh_base::{button, input, select, SelectEntry, SelectItem, SelectValue};
use nsh_core::prelude::*;
#[cfg(windows)]
use sysvitals_core::config::ALLOWED_LEFT_MARGIN_PX;
use sysvitals_core::config::{ALLOWED_INTERVAL_MS, MAX_PREFIX_CHARS};
use sysvitals_core::{t, Language};
use sysvitals_support::{log_event, SV_BUILD_ID};

use crate::icons;
use crate::settings::Core;
use crate::settings_config::ConfigLoadNotice;
use crate::theme::{self, CONTROL_RADIUS};
#[cfg(not(target_os = "macos"))]
use crate::widget::icon_choice;
use crate::widget::{card, choice, divider, toggle};

const REPO_URL: &str = env!("CARGO_PKG_REPOSITORY");

fn fg() -> AdaptiveColor {
    nsh_base::theme().foreground
}

fn dim() -> AdaptiveColor {
    nsh_base::theme().foreground.opacity(0.6)
}

fn faint() -> AdaptiveColor {
    nsh_base::theme().foreground.opacity(0.55)
}

fn lang_code(lang: Language) -> &'static str {
    match lang {
        Language::En => "en",
        Language::Zh => "zh",
        Language::Ru => "ru",
        Language::Es => "es",
        Language::Ja => "ja",
        Language::Ko => "ko",
        Language::Fr => "fr",
        Language::Pt => "pt",
        Language::De => "de",
    }
}

fn lang_from_code(code: &str) -> Option<Language> {
    Language::ALL
        .iter()
        .copied()
        .find(|lang| lang_code(*lang) == code)
}

fn lang_items() -> Vec<SelectItem> {
    Language::ALL
        .iter()
        .map(|lang| SelectItem::new(lang_code(*lang), lang.label()))
        .collect()
}

#[cfg(windows)]
fn margin_items() -> Vec<SelectItem> {
    ALLOWED_LEFT_MARGIN_PX
        .iter()
        .map(|px_value| SelectItem::new(px_value.to_string(), format!("{px_value} px")))
        .collect()
}

fn section_title(icon: Svg, label: impl IntoReactive<SharedString>) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(icon.text_color(dim))
        .child(
            text(label)
                .role(AccessibilityRole::Header)
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(dim),
        )
}

fn section(
    icon: Svg,
    label: impl IntoReactive<SharedString>,
    body: impl IntoElement,
) -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .gap(px(4.0))
        .child(section_title(icon, label))
        .child(body)
}

fn row(
    icon: Svg,
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
    spaced: bool,
) -> impl IntoElement {
    let mut row = view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .py(px(8.0));
    if spaced {
        row = row.gap(px(16.0));
    }
    row.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(icon.text_color(dim))
            .child(text(label).text_size(px(13.5)).text_color(fg)),
    )
    .child(control)
}

// A read-only row explaining why an option is unavailable.
#[cfg(windows)]
fn disabled_row(
    icon: Svg,
    title: impl IntoReactive<SharedString>,
    note: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .py(px(8.0))
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(icon.text_color(faint))
                .child(text(title).text_size(px(13.5)).text_color(fg)),
        )
        .child(text(note).text_size(px(12.0)).text_color(faint))
}

fn select_trigger(label: impl IntoReactive<SharedString>) -> impl IntoElement {
    view()
        .w(px(140.0))
        .h(px(28.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .rounded(px(CONTROL_RADIUS))
        .bg(theme::control_bg())
        .border_1()
        .border_color(theme::control_border())
        .child(
            text(label)
                .text_size(px(13.0))
                .text_color(fg)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail),
        )
        .child(
            icons::chevron_down()
                .w(px(14.0))
                .h(px(14.0))
                .text_color(dim),
        )
}

fn select_popup_class() -> &'static str {
    "rounded-md border border-border bg-popover p-1 shadow-lg"
}

fn select_item_class() -> &'static str {
    "px-2 py-1.5 rounded-sm focus:bg-accent"
}

fn render_select_item(entry: &SelectEntry) -> impl IntoElement {
    text(entry.title.clone())
        .text_size(px(13.0))
        .text_color(move || nsh_base::theme().popover_foreground)
}

fn error_banner(title: String, hint: String) -> impl IntoElement {
    let (fg_c, bg_c, border_c) = if dark() {
        (
            hsla(0.0, 0.65, 0.62, 1.0),
            hsla(0.0, 0.65, 0.5, 0.12),
            hsla(0.0, 0.65, 0.6, 0.30),
        )
    } else {
        (
            hsla(0.0, 0.70, 0.45, 1.0),
            hsla(0.0, 0.70, 0.5, 0.08),
            hsla(0.0, 0.70, 0.5, 0.25),
        )
    };
    view()
        .w_full()
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .p(px(8.0))
        .rounded(px(CONTROL_RADIUS))
        .bg(bg_c)
        .border_1()
        .border_color(border_c)
        .role(AccessibilityRole::Alert)
        .label(title.clone())
        .accessibility_description(hint.clone())
        .child(icons::circle_alert().text_color(fg_c))
        .child(
            view()
                .flex_col()
                .flex_1()
                .gap(px(2.0))
                .child(text(title).text_size(px(13.0)).text_color(fg_c))
                .child(
                    text(hint)
                        .text_size(px(12.0))
                        .text_color(fg_c.opacity(0.85)),
                ),
        )
}

fn prefix_label(
    icon: Svg,
    label: impl IntoReactive<SharedString>,
    count: impl Fn() -> usize + Clone + 'static,
) -> impl IntoElement {
    let c_color = count.clone();
    view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(icon.w(px(14.0)).h(px(14.0)).text_color(dim))
                .child(text(label).text_size(px(12.0)).text_color(dim)),
        )
        .child(
            text(move || format!("{}/{MAX_PREFIX_CHARS}", count()))
                .text_size(px(12.0))
                .text_color(move || {
                    if c_color() > MAX_PREFIX_CHARS {
                        hsla(0.0, 0.70, 0.50, 1.0)
                    } else {
                        color(nsh_base::theme().foreground.opacity(0.55))
                    }
                }),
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
    view()
        .flex_1()
        .flex_col()
        .gap(px(4.0))
        .child(prefix_label(
            icon,
            move || t(form.lang.get(), label_key).to_string(),
            move || count_field.get().chars().count(),
        ))
        .child(
            input()
                .value(move || field.get())
                .on_change(move |value: &str| {
                    field.set(value.to_owned());
                    change_core.schedule_save();
                })
                .on_submit(move |_: &str| {
                    submit_core.commit_prefix(field);
                })
                .placeholder(placeholder)
                .placeholder_color(move || color(nsh_base::theme().foreground.opacity(0.5)))
                .text_size(px(13.0))
                .text_color(move || color(nsh_base::theme().foreground))
                .w_full()
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(CONTROL_RADIUS))
                .bg(theme::control_bg())
                .border_1()
                .border_color(theme::control_border()),
        )
}

pub(crate) fn settings_view(core: &Rc<Core>) -> impl IntoElement {
    let form = core.form;
    let core = Rc::clone(core);

    let root_bg = move || {
        if theme::material_available() {
            AdaptiveColor::TRANSPARENT
        } else {
            nsh_base::theme().background
        }
    };

    // Error banner: save failure takes precedence over the load notice.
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

    // ---- General: language select ----
    let lang_select_core = Rc::clone(&core);
    let lang_select = select()
        .items(lang_items)
        .value(move || SelectValue::from(Some(SharedString::from(lang_code(form.lang.get())))))
        .on_change(move |value: &Option<SharedString>| {
            let Some(code) = value.as_deref() else {
                return;
            };
            let Some(lang) = lang_from_code(code) else {
                return;
            };
            if lang != form.current_lang() {
                form.lang.set(lang);
                lang_select_core.save();
                log_event("INFO", &format!("settings: language set to {:?}", lang));
            }
        })
        .accessibility_label(move || SharedString::from(t(form.lang.get(), "settings.language")))
        .popup_class(select_popup_class())
        .item_class(select_item_class())
        .render_item(render_select_item)
        .trigger(select_trigger(move || {
            form.current_lang().label().to_string()
        }));

    // ---- General: sample interval segmented buttons ----
    let mut interval_row = view().flex_row().items_center().gap(px(4.0)).flex_wrap();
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

    // ---- General: auto start switch ----
    let auto_start_change = Rc::clone(&core);
    let auto_start = toggle(
        move || form.auto_start.get(),
        move || false,
        move || t(form.lang.get(), "settings.auto_start").to_string(),
        move |checked| auto_start_change.set_auto_start(checked),
    );

    // ---- Display: theme segmented buttons (not on macOS) ----
    #[cfg(not(target_os = "macos"))]
    let theme_row = {
        const KEYS: [&str; 3] = ["theme.auto", "theme.light", "theme.dark"];
        let mut row = view().flex_row().items_center().gap(px(4.0));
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

    // ---- Display: switches ----
    let dual_row_change = Rc::clone(&core);
    let dual_row = toggle(
        move || form.dual_row.get(),
        move || false,
        move || t(form.lang.get(), "settings.dual_row").to_string(),
        move |checked| {
            form.dual_row.set(checked);
            dual_row_change.save();
        },
    );

    let resources_last = move || form.show_resources.get() && !form.show_network.get();
    let network_last = move || form.show_network.get() && !form.show_resources.get();
    let resources_change = Rc::clone(&core);
    let resources_switch = toggle(
        move || form.show_resources.get(),
        resources_last,
        move || {
            let lang = form.lang.get();
            let base = t(lang, "settings.show_resources");
            if resources_last() {
                format!("{base} — {}", t(lang, "settings.keep_one_hint"))
            } else {
                base.to_string()
            }
        },
        move |checked| {
            form.show_resources.set(checked);
            resources_change.save();
        },
    );
    let network_change = Rc::clone(&core);
    let network_last_for_label = network_last;
    let network_switch = toggle(
        move || form.show_network.get(),
        network_last,
        move || {
            let lang = form.lang.get();
            let base = t(lang, "settings.show_network");
            if network_last_for_label() {
                format!("{base} — {}", t(lang, "settings.keep_one_hint"))
            } else {
                base.to_string()
            }
        },
        move |checked| {
            form.show_network.set(checked);
            network_change.save();
        },
    );

    let dual_row_entry = row(
        icons::gallery_vertical_end(),
        move || t(form.lang.get(), "settings.dual_row").to_string(),
        dual_row,
        false,
    );
    #[cfg(not(target_os = "macos"))]
    let display_card = card()
        .child(row(
            icons::palette(),
            move || t(form.lang.get(), "settings.theme").to_string(),
            theme_row,
            true,
        ))
        .child(divider())
        .child(dual_row_entry);
    #[cfg(target_os = "macos")]
    let display_card = card().child(dual_row_entry);
    let display_card = display_card
        .child(divider())
        .child(row(
            icons::cpu(),
            move || t(form.lang.get(), "settings.show_resources").to_string(),
            resources_switch,
            false,
        ))
        .child(divider())
        .child(row(
            icons::network(),
            move || t(form.lang.get(), "settings.show_network").to_string(),
            network_switch,
            false,
        ));

    // ---- General card ----
    let general_card = card()
        .child(row(
            icons::globe(),
            move || t(form.lang.get(), "settings.language").to_string(),
            lang_select,
            true,
        ))
        .child(divider())
        .child(row(
            icons::refresh_cw(),
            move || t(form.lang.get(), "settings.sample_interval").to_string(),
            interval_row,
            true,
        ))
        .child(divider())
        .child(row(
            icons::play(),
            move || t(form.lang.get(), "settings.auto_start").to_string(),
            auto_start,
            false,
        ));

    // ---- Layout card (Windows) ----
    #[cfg(windows)]
    let layout_section = {
        let core_anchor = Rc::clone(&core);
        let core_margin = Rc::clone(&core);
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
            let mut card_body = card();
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
                        .accessibility_label(move || {
                            SharedString::from(t(form.lang.get(), "settings.anchor"))
                        })
                        .popup_class(select_popup_class())
                        .item_class(select_item_class())
                        .render_item(render_select_item)
                        .trigger(select_trigger(move || {
                            t(
                                form.lang.get(),
                                if form.anchor_idx.get() == 1 {
                                    "anchor.left"
                                } else {
                                    "anchor.right"
                                },
                            )
                            .to_string()
                        }));
                    card_body = card_body.child(row(
                        icons::panel_left(),
                        move || t(form.lang.get(), "settings.anchor").to_string(),
                        anchor_select,
                        true,
                    ));
                } else {
                    card_body = card_body.child(disabled_row(
                        icons::panel_left(),
                        move || t(form.lang.get(), "settings.anchor").to_string(),
                        move || t(form.lang.get(), "settings.anchor_requires_centered").to_string(),
                    ));
                }
                if show_margin {
                    card_body = card_body.child(divider());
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
                    .accessibility_label(move || {
                        SharedString::from(t(form.lang.get(), margin_title_key))
                    })
                    .popup_class(select_popup_class())
                    .item_class(select_item_class())
                    .render_item(render_select_item)
                    .trigger(select_trigger(move || {
                        let index = form.margin_idx.get();
                        let value = ALLOWED_LEFT_MARGIN_PX
                            .get(index)
                            .copied()
                            .unwrap_or(ALLOWED_LEFT_MARGIN_PX[0]);
                        format!("{value} px")
                    }));
                card_body = card_body.child(row(
                    margin_icon,
                    move || t(form.lang.get(), margin_title_key).to_string(),
                    margin_select,
                    true,
                ));
            }
            section(
                icons::panel_bottom(),
                move || t(form.lang.get(), "settings.layout").to_string(),
                card_body,
            )
            .into_element()
        })
    };

    // ---- Prefixes card ----
    let prefix_card = card().child(
        view()
            .w_full()
            .flex_col()
            .gap(px(12.0))
            .child(
                view()
                    .w_full()
                    .flex_row()
                    .gap(px(16.0))
                    .child(prefix_cell(
                        &core,
                        "settings.cpu",
                        icons::cpu(),
                        form.prefix_cpu,
                        "CPU",
                    ))
                    .child(prefix_cell(
                        &core,
                        "settings.mem",
                        icons::memory_stick(),
                        form.prefix_mem,
                        "MEM",
                    )),
            )
            .child(
                view()
                    .w_full()
                    .flex_row()
                    .gap(px(16.0))
                    .child(prefix_cell(
                        &core,
                        "settings.upload",
                        icons::arrow_up(),
                        form.prefix_up,
                        "↑",
                    ))
                    .child(prefix_cell(
                        &core,
                        "settings.download",
                        icons::arrow_down(),
                        form.prefix_down,
                        "↓",
                    )),
            ),
    );

    // ---- Footer: version link ----
    let version_label = format!("SysVitals {SV_BUILD_ID}");
    let footer = view()
        .w_full()
        .pt(px(4.0))
        .justify_center()
        .flex_row()
        .child(
            button()
                .role(AccessibilityRole::Link)
                .accessibility_label(version_label.clone())
                .on_press(|| {
                    let _answer = open_url(REPO_URL);
                })
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(CONTROL_RADIUS))
                .hover(|s| s.bg(theme::divider_color()))
                .child(text(version_label).text_size(px(12.0)).text_color(faint)),
        );

    let mut body = view()
        .w_full()
        .flex_col()
        .p(px(16.0))
        .gap(px(12.0))
        .child(section(
            icons::settings(),
            move || t(form.lang.get(), "settings.general").to_string(),
            general_card,
        ))
        .child(section(
            icons::layout_dashboard(),
            move || t(form.lang.get(), "settings.display").to_string(),
            display_card,
        ));
    #[cfg(windows)]
    {
        body = body.child(layout_section);
    }
    body = body
        .child(section(
            icons::case_sensitive(),
            move || t(form.lang.get(), "settings.prefixes").to_string(),
            prefix_card,
        ))
        .child(footer);

    view()
        .size_full()
        .flex_col()
        .bg(root_bg)
        .child(
            view()
                .w_full()
                .flex_shrink_0()
                .px(px(16.0))
                .pt(px(16.0))
                .child(banner),
        )
        .child(scroll().flex_1().w_full().child(body))
}
