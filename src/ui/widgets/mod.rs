//! Reusable themed UI primitives shared by the pages.

pub mod log_view;

use nsh_base::{SelectItem, button, tab, tabs};
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::prelude::*;

use crate::core::config;
use crate::core::types::WaveStats;
use crate::ui::icons::{IconName, icon};
use crate::ui::theme;

pub fn reactive_color(dark: Memo<bool>, select: fn(theme::Palette) -> u32) -> Memo<u32> {
    let dark = dark.clone();
    computed(move || select(theme::palette(dark.get())))
}

pub fn card_surface(dark: Memo<bool>) -> View {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    view()
        .p_5()
        .rounded(px(16.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
}

pub fn icon_tile(name: IconName, dark: Memo<bool>) -> View {
    let soft = reactive_color(dark.clone(), |palette| palette.accent_soft);
    let glyph_color = reactive_color(dark.clone(), |palette| palette.accent_soft_text);
    view()
        .size(px(48.0))
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .bg(move || rgb(soft.get()))
        .child(icon(name, 22.0).text_color(move || rgb(glyph_color.get())))
}

pub fn divider(dark: Memo<bool>) -> View {
    let border = reactive_color(dark, |palette| palette.card_border);
    view().h(px(1.0)).w_full().bg(move || rgb(border.get()))
}

/// A compact, app-owned segmented control built on `nsh/base` tabs.
pub fn segmented_tabs<T>(
    items: [(&'static str, T); 3],
    selected: Signal<T>,
    dark: Memo<bool>,
) -> impl IntoElement
where
    T: Copy + PartialEq + 'static,
{
    let track = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let indicator = reactive_color(dark.clone(), |palette| palette.card);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    let hover = reactive_color(dark.clone(), |palette| palette.secondary_button_hover);
    let foreground = reactive_color(dark, |palette| palette.foreground);
    tabs()
        .accessibility_label("波形类型")
        .orientation(Some(nsh_core::geometry::Axis::Horizontal))
        .flex_row()
        .w_full()
        .p_1()
        .rounded(px(10.0))
        .bg(move || rgb(track.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .indicator_style(move |style: StyleRefinement| {
            style
                .top(px(4.0))
                .bottom(px(4.0))
                .rounded(px(7.0))
                .bg(move || rgb(indicator.get()))
        })
        .children(items.into_iter().map({
            let selected = selected.clone();
            let hover = hover.clone();
            let foreground = foreground.clone();
            move |item| {
                let (label, value) = item;
                let chosen = move || selected.get() == value;
                let on_press = {
                    let selected = selected.clone();
                    move || selected.set(value)
                };
                let hover = hover.clone();
                let foreground = foreground.clone();
                tab()
                    .selected(chosen)
                    .on_press(move |_: &()| on_press())
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .px_4()
                    .py_2()
                    .rounded(px(7.0))
                    .transition_colors()
                    .duration(150.0)
                    .hover({
                        let hover = hover.clone();
                        move |style: StyleRefinement| {
                            style.bg(move || rgb(hover.get()))
                        }
                    })
                    .active(|style: StyleRefinement| style.opacity(0.7))
                    .focus_visible(|style: StyleRefinement| style.opacity(0.85))
                    .child(
                        text(label)
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || rgb(foreground.get())),
                    )
            }
        }))
}

pub fn baud_select(
    baud: Signal<u32>,
    card: Memo<u32>,
    card_border: Memo<u32>,
    muted: Memo<u32>,
    accent: Memo<u32>,
    on_change: impl Fn(u32) + Clone + 'static,
) -> impl IntoElement {
    let items: Vec<SelectItem> = config::BAUD_RATES
        .into_iter()
        .map(|rate| SelectItem::new(rate.to_string(), format!("{rate} bps")))
        .collect();
    let value = {
        let baud = baud.clone();
        move || Some(SharedString::from(baud.get().to_string()))
    };
    let trigger_bg = card.clone();
    let trigger_border = card_border.clone();
    let popup_bg = card.clone();
    let popup_border = card_border.clone();
    let row_text = muted.clone();
    nsh_base::select()
        .items(items)
        .value(value)
        .cover(false)
        .accessibility_label("波特率")
        .trigger(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_2()
                .rounded(px(10.0))
                .bg(move || rgb(trigger_bg.get()))
                .border_1()
                .border_color(move || rgb(trigger_border.get()))
                .child(
                    text(move || format!("{} bps", baud.get()))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(icon(IconName::ChevronDown, 14.0).text_color(move || rgb(muted.get()))),
        )
        .popup_style(move |style: StyleRefinement| {
            style
                .bg(move || rgb(popup_bg.get()))
                .border_1()
                .border_color(move || rgb(popup_border.get()))
                .rounded(px(12.0))
                .p_1()
        })
        .list_style(|style: StyleRefinement| style.max_h(px(240.0)))
        .item_style(move |style: StyleRefinement| {
            style
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .text_sm()
                .text_color(move || rgb(row_text.get()))
                .selected(|style| style.text_color(move || rgb(accent.get())))
        })
        .on_change(move |selected: &Option<SharedString>| {
            if let Some(rate) = selected
                .as_ref()
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|rate| config::BAUD_RATES.contains(rate))
            {
                on_change(rate);
            }
        })
        .w(px(180.0))
}

fn kv_row(label: &'static str, value: impl IntoReactive<SharedString>, dark: Memo<bool>) -> View {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .py_2()
        .child(text(label).text_sm().text_color(move || rgb(muted.get())))
        .child(text(value).text_sm().font_weight(FontWeight::MEDIUM))
}

pub fn value_slider(
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    dark: Memo<bool>,
    on_change: impl Fn(f64) + 'static,
) -> impl IntoElement {
    let rail = reactive_color(dark.clone(), |palette| palette.secondary_button_hover);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let thumb_border = reactive_color(dark, |palette| palette.card);
    nsh_base::slider()
        .value(move || Some(nsh_base::SliderValue::Single(value())))
        .min(min)
        .max(max)
        .step(step)
        .track_style(|style| style.h(px(28.0)).justify_center())
        .indicator_style({
            let rail = rail.clone();
            move |style| {
                let rail = rail.clone();
                style.h(px(6.0)).rounded_full().bg(move || rgb(rail.get()))
            }
        })
        .range_style({
            let accent = accent.clone();
            move |style| {
                let accent = accent.clone();
                style.h_full().rounded_full().bg(move || rgb(accent.get()))
            }
        })
        .thumb_style({
            let accent = accent.clone();
            let thumb_border = thumb_border.clone();
            move |style| {
                let accent = accent.clone();
                let thumb_border = thumb_border.clone();
                style
                    .size(px(18.0))
                    .rounded_full()
                    .bg(move || rgb(accent.get()))
                    .border_2()
                    .border_color(move || rgb(thumb_border.get()))
            }
        })
        .on_change(move |value: &nsh_base::SliderValue| on_change(value.start()))
}

pub fn info_card(
    title: &'static str,
    rows: Vec<(&'static str, String)>,
    dark: Memo<bool>,
) -> AnyElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    view()
        .flex_col()
        .gap_1()
        .p_5()
        .rounded(px(16.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(card_border.get()))
        .child(text(title).text_base().font_weight(FontWeight::SEMIBOLD))
        .child(view().h(px(6.0)))
        .children(
            rows.into_iter()
                .map(|(label, value)| kv_row(label, value, dark.clone())),
        )
        .into_element()
}

pub fn small_badge(
    label: impl Fn() -> &'static str + 'static,
    ok: impl Fn() -> bool + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .rounded_full()
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .child(view().size(px(6.0)).rounded_full().bg(move || {
            if ok() {
                rgb(success.get())
            } else {
                rgb(subtle.get())
            }
        }))
        .child(text(label).text_xs().text_color(move || rgb(muted.get())))
}

pub fn small_action(
    label: &'static str,
    on_press: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let button_bg = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let button_text = reactive_color(dark.clone(), |palette| palette.secondary_button_text);
    button()
        .on_press(move || on_press())
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .bg(move || rgb(button_bg.get()))
        .active(|style| style.opacity(0.7))
        .child(
            text(label)
                .text_sm()
                .text_color(move || rgb(button_text.get())),
        )
}

pub fn legend(
    label: &'static str,
    color: u32,
    dark: Memo<bool>,
    stats: WaveStats,
) -> impl IntoElement {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let canvas = reactive_color(dark.clone(), |palette| palette.canvas);
    let border = reactive_color(dark, |palette| palette.card_border);
    view()
        .flex_1()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded(px(10.0))
        .bg(move || rgb(canvas.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().size(px(8.0)).rounded_full().bg(rgb(color)))
                .child(text(label).text_xs().text_color(move || rgb(muted.get()))),
        )
        .child(
            text(if stats.count == 0 {
                "--".to_owned()
            } else {
                format!("{:.2}", stats.mean)
            })
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(if stats.count == 0 {
                "暂无采样".to_owned()
            } else {
                format!("范围 {:.2} ~ {:.2}", stats.min, stats.max)
            })
            .text_xs()
            .text_color(move || rgb(subtle.get())),
        )
}

pub fn status_card(
    title: &'static str,
    value: impl Fn() -> &'static str + 'static,
    active: Signal<bool>,
    dark: Memo<bool>,
) -> impl IntoElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    view()
        .flex_1()
        .p_4()
        .rounded(px(14.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(card_border.get()))
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().size(px(7.0)).rounded_full().bg(move || {
                    if active.get() {
                        rgb(success.get())
                    } else {
                        rgb(subtle.get())
                    }
                }))
                .child(text(title).text_sm().text_color(move || rgb(muted.get()))),
        )
        .child(
            text(value)
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || {
                    if active.get() {
                        rgb(success.get())
                    } else {
                        rgb(muted.get())
                    }
                }),
        )
}
