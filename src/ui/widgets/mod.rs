//! Reusable macOS-style controls shared by every page.

pub mod log_view;

use nsh_base::{SelectItem, button, tab, tabs};
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::prelude::*;

use crate::core::config;
use crate::core::types::WaveStats;
use crate::ui::icons::{IconName, icon};
use crate::ui::theme::{self, CONTROL_HEIGHT, RADIUS, RADIUS_LG, RADIUS_SM, ROW_HEIGHT};

pub const MONO_FAMILY: &str = "SF Mono, Menlo, PingFang SC, monospace";

pub fn reactive_color(dark: Memo<bool>, select: fn(theme::Palette) -> u32) -> Memo<u32> {
    let dark = dark.clone();
    computed(move || select(theme::palette(dark.get())))
}

pub fn divider(dark: Memo<bool>) -> View {
    let border = reactive_color(dark, |palette| palette.border);
    view().h(px(1.0)).w_full().bg(move || rgb(border.get()))
}

pub fn page_header(
    title: &'static str,
    subtitle: impl IntoReactive<SharedString>,
    dark: Memo<bool>,
    actions: impl IntoElement,
) -> impl IntoElement {
    let muted = reactive_color(dark, |palette| palette.muted);
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(
                    text(title)
                        .text_2xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(px(28.0)),
                )
                .child(
                    text(subtitle)
                        .text_sm()
                        .text_color(move || rgb(muted.get())),
                ),
        )
        .child(actions)
}

/// A small uppercase-free group label above a settings-style block.
pub fn group_label(title: &'static str, dark: Memo<bool>) -> impl IntoElement {
    let muted = reactive_color(dark, |palette| palette.muted);
    view().pt_2().child(
        text(title)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || rgb(muted.get())),
    )
}

pub fn toolbar_button(
    label: &'static str,
    glyph: Option<IconName>,
    primary: bool,
    on_press: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let accent_hover = reactive_color(dark.clone(), |palette| palette.accent_hover);
    let on_accent = reactive_color(dark, |palette| palette.on_accent);
    button()
        .on_press(move || on_press())
        .cursor_pointer()
        .h(px(CONTROL_HEIGHT))
        .px_3()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(move || {
            if primary {
                rgb(accent.get())
            } else {
                rgb(border.get())
            }
        })
        .bg(move || {
            if primary {
                rgb(accent.get())
            } else {
                rgb(content.get())
            }
        })
        .hover(move |style: StyleRefinement| {
            style.bg(move || {
                if primary {
                    rgb(accent_hover.get())
                } else {
                    rgb(hover.get())
                }
            })
        })
        .active(|style: StyleRefinement| style.opacity(0.82))
        .focus_visible(|style: StyleRefinement| {
            style
                .outline(px(2.0))
                .outline_color(move || rgb(accent.get()))
        })
        .child(glyph.map(|glyph| {
            icon(glyph, 14.0).text_color(move || {
                if primary {
                    rgb(on_accent.get())
                } else {
                    rgb(muted.get())
                }
            })
        }))
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if primary {
                        rgb(on_accent.get())
                    } else {
                        rgb(foreground.get())
                    }
                }),
        )
}

/// A toolbar action that can swap to a destructive treatment (stop).
pub fn action_button(
    label: impl Fn() -> &'static str + 'static,
    glyph: impl Fn() -> IconName + 'static,
    destructive: impl Fn() -> bool + 'static,
    on_press: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let destructive = std::rc::Rc::new(destructive);
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let danger = reactive_color(dark.clone(), |palette| palette.danger);
    let danger_soft = reactive_color(dark.clone(), |palette| palette.danger_soft);
    let accent = reactive_color(dark, |palette| palette.accent);
    button()
        .on_press(move || on_press())
        .cursor_pointer()
        .h(px(CONTROL_HEIGHT))
        .px_3()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(RADIUS))
        .border_1()
        .border_color({
            let destructive = destructive.clone();
            let border = border.clone();
            let danger = danger.clone();
            move || {
                if destructive() {
                    rgb(danger.get())
                } else {
                    rgb(border.get())
                }
            }
        })
        .bg({
            let destructive = destructive.clone();
            let danger_soft = danger_soft.clone();
            let content = content.clone();
            move || {
                if destructive() {
                    rgb(danger_soft.get())
                } else {
                    rgb(content.get())
                }
            }
        })
        .hover({
            let destructive = destructive.clone();
            let danger_soft = danger_soft.clone();
            let hover = hover.clone();
            move |style: StyleRefinement| {
                let destructive = destructive.clone();
                let danger_soft = danger_soft.clone();
                let hover = hover.clone();
                style.bg(move || {
                    if destructive() {
                        rgb(danger_soft.get())
                    } else {
                        rgb(hover.get())
                    }
                })
            }
        })
        .active(|style: StyleRefinement| style.opacity(0.8))
        .focus_visible(|style: StyleRefinement| {
            style
                .outline(px(2.0))
                .outline_color(move || rgb(accent.get()))
        })
        .child(icon(glyph(), 14.0).text_color({
            let destructive = destructive.clone();
            let danger = danger.clone();
            let muted = muted.clone();
            move || {
                if destructive() {
                    rgb(danger.get())
                } else {
                    rgb(muted.get())
                }
            }
        }))
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color({
                    let destructive = destructive.clone();
                    let danger = danger.clone();
                    let foreground = foreground.clone();
                    move || {
                        if destructive() {
                            rgb(danger.get())
                        } else {
                            rgb(foreground.get())
                        }
                    }
                }),
        )
}

/// An icon-only 28pt toolbar control.
pub fn icon_button(
    glyph: IconName,
    accessibility_label: &'static str,
    on_press: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let accent = reactive_color(dark, |palette| palette.accent);
    button()
        .on_press(move || on_press())
        .cursor_pointer()
        .accessibility_label(accessibility_label)
        .size(px(CONTROL_HEIGHT))
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(move || rgb(border.get()))
        .bg(move || rgb(content.get()))
        .hover(move |style: StyleRefinement| style.bg(move || rgb(hover.get())))
        .active(|style: StyleRefinement| style.opacity(0.8))
        .focus_visible(|style: StyleRefinement| {
            style
                .outline(px(2.0))
                .outline_color(move || rgb(accent.get()))
        })
        .child(icon(glyph, 14.0).text_color(move || rgb(foreground.get())))
}

pub fn status_badge(
    label: impl Fn() -> &'static str + 'static,
    tone: impl Fn() -> StatusTone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let danger = reactive_color(dark.clone(), |palette| palette.danger);
    let subtle = reactive_color(dark, |palette| palette.subtle);
    view()
        .h(px(22.0))
        .px_2()
        .flex_row()
        .items_center()
        .gap_1p5()
        .rounded(px(RADIUS_SM))
        .bg(move || rgb(content.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .size(px(6.0))
                .rounded_full()
                .bg(move || match tone() {
                    StatusTone::Success => rgb(success.get()),
                    StatusTone::Warning => rgb(warning.get()),
                    StatusTone::Danger => rgb(danger.get()),
                    StatusTone::Neutral => rgb(subtle.get()),
                }),
        )
        .child(text(label).text_xs().text_color(move || rgb(muted.get())))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Success,
    Warning,
    #[allow(dead_code)]
    Danger,
    Neutral,
}

/// A table header row: muted 11pt labels over a hairline.
pub fn table_header(cells: Vec<(&'static str, f32)>, dark: Memo<bool>) -> impl IntoElement {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let border = reactive_color(dark, |palette| palette.border);
    view()
        .h(px(28.0))
        .px_4()
        .flex_row()
        .items_center()
        .gap_4()
        .border_b_1()
        .border_color(move || rgb(border.get()))
        .children(cells.into_iter().map(move |(label, width)| {
            let muted = muted.clone();
            view()
                .w(px(width))
                .flex_shrink_0()
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || rgb(muted.get())),
                )
                .into_element()
        }))
}

pub fn key_value_row(
    label: &'static str,
    value: impl IntoReactive<SharedString>,
    dark: Memo<bool>,
) -> View {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let border = reactive_color(dark, |palette| palette.border);
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_6()
        .h(px(ROW_HEIGHT))
        .px_4()
        .border_b_1()
        .border_color(move || rgb(border.get()))
        .child(text(label).text_sm().text_color(move || rgb(muted.get())))
        .child(
            text(value)
                .text_sm()
                .text_color(move || rgb(muted.get()))
                .text_right(),
        )
}

/// A bordered read-only table used for configuration summaries.
pub fn info_table(
    title: &'static str,
    rows: Vec<(&'static str, String)>,
    dark: Memo<bool>,
) -> AnyElement {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let content = reactive_color(dark.clone(), |palette| palette.content);
    view()
        .flex_col()
        .rounded(px(RADIUS))
        .overflow_hidden()
        .border_1()
        .border_color(move || rgb(border.get()))
        .bg(move || rgb(content.get()))
        .child(
            view()
                .px_4()
                .h(px(32.0))
                .flex_row()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(move || rgb(border.get()))
                .child(text(title).text_sm().font_weight(FontWeight::SEMIBOLD))
                .child(text("只读").text_xs().text_color(move || rgb(muted.get()))),
        )
        .children(
            rows.into_iter()
                .map(move |(label, value)| key_value_row(label, value, dark.clone())),
        )
        .into_element()
}

pub fn segmented_tabs<T>(
    items: [(&'static str, T); 3],
    selected: Signal<T>,
    dark: Memo<bool>,
) -> impl IntoElement
where
    T: Copy + PartialEq + 'static,
{
    let track = reactive_color(dark.clone(), |palette| palette.app_background);
    let indicator = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    tabs()
        .accessibility_label("波形类型")
        .orientation(Some(nsh_core::geometry::Axis::Horizontal))
        .flex_row()
        .w_full()
        .p_1()
        .rounded(px(RADIUS))
        .bg(move || rgb(track.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .indicator_style(move |style: StyleRefinement| {
            style
                .top(px(4.0))
                .bottom(px(4.0))
                .rounded(px(RADIUS_SM))
                .bg(move || rgb(indicator.get()))
                .shadow_2xs()
        })
        .children(items.into_iter().map({
            let selected = selected.clone();
            let hover = hover.clone();
            let foreground = foreground.clone();
            let muted = muted.clone();
            move |item| {
                let (label, value) = item;
                let chosen = move || selected.get() == value;
                let on_press = {
                    let selected = selected.clone();
                    move || selected.set(value)
                };
                let hover = hover.clone();
                let foreground = foreground.clone();
                let muted = muted.clone();
                tab()
                    .selected(chosen)
                    .on_press(move |_: &()| on_press())
                    .cursor_pointer()
                    .flex_1()
                    .h(px(24.0))
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .px_3()
                    .rounded(px(RADIUS_SM))
                    .transition_colors()
                    .duration(120.0)
                    .hover({
                        let hover = hover.clone();
                        move |style: StyleRefinement| style.bg(move || rgb(hover.get()))
                    })
                    .active(|style: StyleRefinement| style.opacity(0.75))
                    .focus_visible(|style: StyleRefinement| style.opacity(0.9))
                    .child(
                        text(label)
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if chosen() {
                                    rgb(foreground.get())
                                } else {
                                    rgb(muted.get())
                                }
                            }),
                    )
            }
        }))
}

pub fn theme_segmented(
    modes: [(&'static str, config::ThemeMode); 3],
    selected: Signal<config::ThemeMode>,
    dark: Memo<bool>,
    on_select: impl Fn(config::ThemeMode) + Clone + 'static,
) -> impl IntoElement {
    let track = reactive_color(dark.clone(), |palette| palette.app_background);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let indicator = reactive_color(dark.clone(), |palette| palette.content);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let muted = reactive_color(dark, |palette| palette.muted);
    view()
        .flex_row()
        .gap_0p5()
        .p_0p5()
        .rounded(px(RADIUS))
        .bg(move || rgb(track.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .children(modes.into_iter().map({
            let selected = selected.clone();
            let on_select = on_select.clone();
            let indicator = indicator.clone();
            let foreground = foreground.clone();
            let muted = muted.clone();
            move |(label, mode)| {
                let selected = selected.clone();
                let on_select = on_select.clone();
                let indicator = indicator.clone();
                let foreground = foreground.clone();
                let muted = muted.clone();
                button()
                    .on_press(move || on_select(mode))
                    .cursor_pointer()
                    .h(px(24.0))
                    .px_3()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .rounded(px(RADIUS_SM))
                    .bg(move || {
                        if selected.get() == mode {
                            rgb(indicator.get())
                        } else {
                            rgba(0x00000000)
                        }
                    })
                    .when(selected.get() != mode, |this| {
                        this.hover(|style: StyleRefinement| style.opacity(0.75))
                    })
                    .active(|style: StyleRefinement| style.opacity(0.75))
                    .child(
                        text(label)
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if selected.get() == mode {
                                    rgb(foreground.get())
                                } else {
                                    rgb(muted.get())
                                }
                            }),
                    )
            }
        }))
}

pub fn baud_select(
    baud: Signal<u32>,
    dark: Memo<bool>,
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
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let popup_bg = reactive_color(dark.clone(), |palette| palette.content);
    let popup_border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let accent = reactive_color(dark, |palette| palette.accent);
    nsh_base::select()
        .items(items)
        .value(value)
        .cover(false)
        .accessibility_label("波特率")
        .trigger(
            view()
                .cursor_pointer()
                .w(px(148.0))
                .h(px(CONTROL_HEIGHT))
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_2p5()
                .rounded(px(RADIUS))
                .bg(move || rgb(content.get()))
                .border_1()
                .border_color(move || rgb(border.get()))
                .hover(move |style: StyleRefinement| style.bg(move || rgb(hover.get())))
                .child(
                    text(move || format!("{} bps", baud.get()))
                        .text_sm()
                        .text_color(move || rgb(foreground.get())),
                )
                .child(icon(IconName::ChevronDown, 12.0).text_color(move || rgb(muted.get()))),
        )
        .popup_style(move |style: StyleRefinement| {
            style
                .bg(move || rgb(popup_bg.get()))
                .border_1()
                .border_color(move || rgb(popup_border.get()))
                .rounded(px(RADIUS_LG))
                .p_1()
                .shadow_md()
        })
        .list_style(|style: StyleRefinement| style.max_h(px(240.0)))
        .item_style(move |style: StyleRefinement| {
            style
                .cursor_pointer()
                .px_2p5()
                .h(px(26.0))
                .rounded(px(RADIUS_SM))
                .text_sm()
                .text_color(move || rgb(foreground.get()))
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
}

pub fn value_slider(
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    dark: Memo<bool>,
    on_change: impl Fn(f64) + 'static,
) -> impl IntoElement {
    let rail = reactive_color(dark.clone(), |palette| palette.border);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let thumb_border = reactive_color(dark, |palette| palette.content);
    nsh_base::slider()
        .value(move || Some(nsh_base::SliderValue::Single(value())))
        .min(min)
        .max(max)
        .step(step)
        .track_style(|style| style.cursor_pointer().h(px(24.0)).justify_center())
        .indicator_style({
            let rail = rail.clone();
            move |style| {
                let rail = rail.clone();
                style.h(px(3.0)).rounded_full().bg(move || rgb(rail.get()))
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
                    .cursor_pointer()
                    .size(px(14.0))
                    .rounded_full()
                    .bg(move || rgb(thumb_border.get()))
                    .border_2()
                    .border_color(move || rgb(accent.get()))
                    .shadow_sm()
            }
        })
        .on_change(move |value: &nsh_base::SliderValue| on_change(value.start()))
}

/// A native switch with the app's track and thumb styling.
pub fn toggle_switch(
    checked: Signal<bool>,
    accessibility_label: &'static str,
    dark: Memo<bool>,
    on_change: impl Fn(bool) + Clone + 'static,
) -> impl IntoElement {
    let off_track = reactive_color(dark.clone(), |palette| palette.border_strong);
    let on_track = reactive_color(dark.clone(), |palette| palette.accent);
    let thumb = reactive_color(dark, |palette| palette.content);
    nsh_base::switch()
        .checked(move || checked.get())
        .accessibility_label(accessibility_label)
        .on_change(move |value: &bool| on_change(*value))
        .cursor_pointer()
        .w(px(34.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded_full()
        .bg(move || {
            if checked.get() {
                rgb(on_track.get())
            } else {
                rgb(off_track.get())
            }
        })
        .transition_colors()
        .duration(120.0)
        .track_style(|style: StyleRefinement| style.w_full().h_full().rounded_full())
        .thumb_style({
            let thumb = thumb.clone();
            move |style: StyleRefinement| {
                let thumb = thumb.clone();
                style
                    .size(px(16.0))
                    .rounded_full()
                    .bg(move || rgb(thumb.get()))
                    .shadow_2xs()
                    .transition_transform()
                    .duration(120.0)
                    .checked(|style| style.translate_x(px(14.0)))
            }
        })
}

pub fn legend(
    label: &'static str,
    color: u32,
    dark: Memo<bool>,
    stats: WaveStats,
) -> impl IntoElement {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let border = reactive_color(dark, |palette| palette.border);
    view()
        .flex_1()
        .min_w(px(132.0))
        .flex_col()
        .gap_1()
        .px_3()
        .py_2()
        .border_l_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().size(px(7.0)).rounded_full().bg(rgb(color)))
                .child(text(label).text_xs().text_color(move || rgb(muted.get()))),
        )
        .child(
            text(if stats.count == 0 {
                "--".to_owned()
            } else {
                format!("{:.2}", stats.mean)
            })
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .tabular_nums(),
        )
        .child(
            text(if stats.count == 0 {
                "暂无采样".to_owned()
            } else {
                format!("{:.2} ~ {:.2}", stats.min, stats.max)
            })
            .text_xs()
            .text_color(move || rgb(subtle.get()))
            .tabular_nums(),
        )
}
