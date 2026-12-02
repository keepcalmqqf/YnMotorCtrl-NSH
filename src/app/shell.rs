//! The app shell: sidebar, top bar and page navigation.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::core::types::{PAGES, Page};
use crate::ui::icons::{IconName, icon};
use crate::ui::widgets::{divider, reactive_color, small_badge};

fn page_icon(page: Page) -> IconName {
    match page {
        Page::Device => IconName::Device,
        Page::Control => IconName::Control,
        Page::Monitor => IconName::Monitor,
        Page::Log => IconName::Log,
        Page::Settings => IconName::Settings,
    }
}

pub fn sidebar(
    page: Signal<Page>,
    connected: Signal<bool>,
    link_online: Signal<bool>,
    dark: Memo<bool>,
) -> AnyElement {
    let sidebar_bg = reactive_color(dark.clone(), |palette| palette.sidebar);
    let sidebar_muted = reactive_color(dark.clone(), |palette| palette.subtle);
    let nav_text = reactive_color(dark.clone(), |palette| palette.muted);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let on_accent = reactive_color(dark.clone(), |palette| palette.on_accent);
    let accent_soft_text = reactive_color(dark.clone(), |palette| palette.accent_soft_text);
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    view()
        .w(px(216.0))
        .flex_col()
        .p_4()
        .bg(move || rgb(sidebar_bg.get()))
        .border_r_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .mb_6()
                .child(
                    view()
                        .size(px(44.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg(move || rgb(accent.get()))
                        .child(
                            icon(IconName::Motor, 22.0).text_color(move || rgb(on_accent.get())),
                        ),
                )
                .child(
                    view()
                        .child(
                            text("YnMotorCtrl")
                                .text_base()
                                .font_weight(FontWeight::BOLD),
                        )
                        .child(
                            text("电机监控与调试")
                                .text_xs()
                                .text_color(move || rgb(sidebar_muted.get())),
                        ),
                ),
        )
        .child(
            view().mb_2().child(
                text("工作区")
                    .text_xs()
                    .text_color(move || rgb(sidebar_muted.get())),
            ),
        )
        .child(
            view()
                .flex_col()
                .gap_1()
                .flex_1()
                .children(PAGES.into_iter().map({
                    let page = page.clone();
                    let nav_text = nav_text.clone();
                    let accent = accent.clone();
                    let on_accent = on_accent.clone();
                    let accent_soft_text = accent_soft_text.clone();
                    move |item| {
                        let page = page.clone();
                        let nav_text = nav_text.clone();
                        let accent = accent.clone();
                        let on_accent = on_accent.clone();
                        let accent_soft_text = accent_soft_text.clone();
                        button()
                            .on_press(move || page.set(item))
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .rounded(px(10.0))
                            .bg(move || {
                                if page.get() == item {
                                    rgb(accent.get())
                                } else {
                                    rgba(0x00000000)
                                }
                            })
                            .active(|style| style.opacity(0.75))
                            .child(icon(page_icon(item), 16.0).text_color(move || {
                                if page.get() == item {
                                    rgb(on_accent.get())
                                } else {
                                    rgb(accent_soft_text.get())
                                }
                            }))
                            .child(text(item.label()).text_sm().text_color(move || {
                                if page.get() == item {
                                    rgb(on_accent.get())
                                } else {
                                    rgb(nav_text.get())
                                }
                            }))
                    }
                })),
        )
        .child(
            view()
                .flex_col()
                .gap_3()
                .rounded(px(12.0))
                .bg(move || rgb(card.get()))
                .border_1()
                .border_color(move || rgb(border.get()))
                .p_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text("链路状态")
                                .text_xs()
                                .text_color(move || rgb(sidebar_muted.get())),
                        )
                        .child(view().size(px(7.0)).rounded_full().bg(move || {
                            if connected.get() && link_online.get() {
                                rgb(success.get())
                            } else if connected.get() {
                                rgb(warning.get())
                            } else {
                                rgb(sidebar_muted.get())
                            }
                        })),
                )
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
                    .font_weight(FontWeight::SEMIBOLD),
                )
                .child(divider(dark.clone()))
                .child(
                    text("v1.0.0 · NSH")
                        .text_xs()
                        .text_color(move || rgb(sidebar_muted.get())),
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
    let top_bar = reactive_color(dark.clone(), |palette| palette.top_bar);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    view()
        .h(px(76.0))
        .flex_row()
        .items_center()
        .justify_between()
        .px_6()
        .bg(move || rgb(top_bar.get()))
        .border_b_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_col()
                .gap_1()
                .flex_1()
                .overflow_hidden()
                .child(
                    text(move || page.get().label())
                        .text_2xl()
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    text(move || message.get())
                        .text_sm()
                        .truncate()
                        .text_color(move || rgb(muted.get())),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .child(small_badge(
                    move || {
                        if connected.get() && link_online.get() {
                            "串口已连接"
                        } else if connected.get() {
                            "链路超时"
                        } else {
                            "串口未连接"
                        }
                    },
                    move || connected.get() && link_online.get(),
                    dark.clone(),
                ))
                .child(small_badge(
                    || "协议 v1.0",
                    {
                        let link_online = link_online.clone();
                        move || link_online.get()
                    },
                    dark.clone(),
                )),
        )
        .into_element()
}
