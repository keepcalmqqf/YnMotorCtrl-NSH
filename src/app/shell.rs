//! The app shell: a fixed macOS-style sidebar and a compact page toolbar.

use nsh_base::button;
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::prelude::*;

use crate::core::types::{PAGES, Page};
use crate::ui::icons::{IconName, icon};
use crate::ui::theme::{RADIUS, ROW_HEIGHT, SIDEBAR_WIDTH};
use crate::ui::widgets::{StatusTone, reactive_color, status_badge};

fn page_icon(page: Page) -> IconName {
    match page {
        Page::Device => IconName::Device,
        Page::Control => IconName::Control,
        Page::Monitor => IconName::Monitor,
        Page::Log => IconName::Log,
        Page::Settings => IconName::Settings,
    }
}

fn page_subtitle(page: Page) -> &'static str {
    match page {
        Page::Device => "串口扫描与连接",
        Page::Control => "启停命令与目标转速",
        Page::Monitor => "实时采样与通道统计",
        Page::Log => "下位机 UTF-8 日志",
        Page::Settings => "外观、采样与通信参数",
    }
}

pub fn sidebar(
    page: Signal<Page>,
    connected: Signal<bool>,
    link_online: Signal<bool>,
    port: Signal<String>,
    title_bar_height: f32,
    dark: Memo<bool>,
) -> AnyElement {
    let sidebar_bg = reactive_color(dark.clone(), |palette| palette.sidebar);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let selected = reactive_color(dark.clone(), |palette| palette.selected);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let accent_text = reactive_color(dark.clone(), |palette| palette.accent_text);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let content = reactive_color(dark, |palette| palette.content);

    view()
        .w(px(SIDEBAR_WIDTH))
        .flex_shrink_0()
        .flex_col()
        .bg(move || rgb(sidebar_bg.get()))
        .border_r_1()
        .border_color(move || rgb(border.get()))
        .child(
            // Brand row: a neutral tool tile, then the product name.
            view()
                .px_4()
                .pt(px(title_bar_height.max(0.0) + 8.0))
                .pb_4()
                .flex_row()
                .items_center()
                .gap_2p5()
                .child(
                    view()
                        .size(px(30.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(RADIUS))
                        .bg(move || rgb(content.get()))
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .child(
                            icon(IconName::Motor, 16.0).text_color(move || rgb(foreground.get())),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .overflow_hidden()
                        .child(
                            text("YnMotorCtrl")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate(),
                        )
                        .child(
                            text("电机调试控制台")
                                .text_xs()
                                .text_color(move || rgb(subtle.get()))
                                .truncate(),
                        ),
                ),
        )
        .child(
            view().px_4().pb_1p5().child(
                text("工作区")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || rgb(subtle.get())),
            ),
        )
        .child(
            view()
                .px_2()
                .flex_col()
                .gap_0p5()
                .children(PAGES.into_iter().map({
                    let page = page.clone();
                    let foreground = foreground.clone();
                    let muted = muted.clone();
                    let hover = hover.clone();
                    let selected = selected.clone();
                    let accent = accent.clone();
                    let accent_text = accent_text.clone();
                    move |item| {
                        let page = page.clone();
                        let foreground = foreground.clone();
                        let muted = muted.clone();
                        let hover = hover.clone();
                        let selected = selected.clone();
                        let accent = accent.clone();
                        let accent_text = accent_text.clone();
                        button()
                            .on_press(move || page.set(item))
                            .flex_row()
                            .items_center()
                            .gap_2p5()
                            .px_2p5()
                            .h(px(ROW_HEIGHT))
                            .w_full()
                            .rounded(px(RADIUS))
                            .bg(move || {
                                if page.get() == item {
                                    rgb(selected.get())
                                } else {
                                    rgba(0x00000000)
                                }
                            })
                            .hover(move |style: StyleRefinement| {
                                style.bg(move || {
                                    if page.get() == item {
                                        rgb(selected.get())
                                    } else {
                                        rgb(hover.get())
                                    }
                                })
                            })
                            .active(|style: StyleRefinement| style.opacity(0.8))
                            .focus_visible(|style: StyleRefinement| {
                                style
                                    .outline(px(2.0))
                                    .outline_color(move || rgb(accent.get()))
                            })
                            .child(icon(page_icon(item), 15.0).text_color(move || {
                                if page.get() == item {
                                    rgb(accent.get())
                                } else {
                                    rgb(muted.get())
                                }
                            }))
                            .child(
                                text(item.label())
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || {
                                        if page.get() == item {
                                            rgb(accent_text.get())
                                        } else {
                                            rgb(foreground.get())
                                        }
                                    }),
                            )
                    }
                })),
        )
        .child(view().flex_1())
        .child(
            view()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(move || rgb(border.get()))
                .flex_col()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(view().size(px(6.0)).rounded_full().bg(move || {
                            if connected.get() && link_online.get() {
                                rgb(success.get())
                            } else if connected.get() {
                                rgb(warning.get())
                            } else {
                                rgb(subtle.get())
                            }
                        }))
                        .child(
                            text(move || {
                                if connected.get() && link_online.get() {
                                    "链路在线"
                                } else if connected.get() {
                                    "链路超时"
                                } else {
                                    "链路离线"
                                }
                            })
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || rgb(foreground.get())),
                        ),
                )
                .child(
                    text(move || {
                        let port = port.get();
                        if port.is_empty() {
                            "未连接串口".to_owned()
                        } else {
                            port
                        }
                    })
                    .text_xs()
                    .font_family(crate::ui::widgets::MONO_FAMILY)
                    .text_color(move || rgb(muted.get()))
                    .truncate(),
                )
                .child(
                    text("v1.0.0 · NSH")
                        .text_xs()
                        .text_color(move || rgb(subtle.get())),
                ),
        )
        .into_element()
}

pub fn top_bar(
    page: Signal<Page>,
    connected: Signal<bool>,
    link_online: Signal<bool>,
    message: Signal<String>,
    dark: Memo<bool>,
) -> AnyElement {
    let toolbar = reactive_color(dark.clone(), |palette| palette.toolbar);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    view()
        .h(px(56.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_6()
        .px_6()
        .bg(move || rgb(toolbar.get()))
        .border_b_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .overflow_hidden()
                .child(
                    text(move || page.get().label())
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(px(20.0)),
                )
                .child(
                    text(move || {
                        let message = message.get();
                        if message.is_empty() {
                            page_subtitle(page.get()).to_owned()
                        } else {
                            message
                        }
                    })
                    .text_xs()
                    .text_color(move || rgb(muted.get()))
                    .truncate(),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .flex_shrink_0()
                .child(status_badge(
                    move || {
                        if connected.get() && link_online.get() {
                            "串口已连接"
                        } else if connected.get() {
                            "链路超时"
                        } else {
                            "串口未连接"
                        }
                    },
                    move || {
                        if connected.get() && link_online.get() {
                            StatusTone::Success
                        } else if connected.get() {
                            StatusTone::Warning
                        } else {
                            StatusTone::Neutral
                        }
                    },
                    dark.clone(),
                ))
                .child(status_badge(
                    || "协议 v1.0",
                    {
                        let link_online = link_online.clone();
                        move || {
                            if link_online.get() {
                                StatusTone::Success
                            } else {
                                StatusTone::Neutral
                            }
                        }
                    },
                    dark.clone(),
                )),
        )
        .into_element()
}
