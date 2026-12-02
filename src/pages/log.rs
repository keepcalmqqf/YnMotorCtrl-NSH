//! The log page: the device's UTF-8 log stream.

use nsh_core::prelude::*;

use crate::config;
use crate::log_view;
use crate::widgets::{reactive_color, small_action};

pub fn log_page(
    logs: Signal<Vec<String>>,
    paused: Signal<bool>,
    timestamp: Signal<bool>,
    font_scale: Signal<f32>,
    persist_display: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
    toggle_logs: impl Fn() + Clone + 'static,
    clear_logs: impl Fn() + Clone + 'static,
) -> AnyElement {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let log_background = reactive_color(dark.clone(), |palette| palette.log_background);
    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_5()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            view()
                                .child(text("设备日志").text_xl().font_weight(FontWeight::BOLD))
                                .child(
                                    text("pipe0 UTF-8 字节流，按换行重组")
                                        .text_sm()
                                        .text_color(move || rgb(muted.get())),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(small_action(
                                    if paused.get() { "继续" } else { "暂停" },
                                    toggle_logs.clone(),
                                    dark.clone(),
                                ))
                                .child(small_action(
                                    if timestamp.get() {
                                        "分离时间戳"
                                    } else {
                                        "组合时间戳"
                                    },
                                    {
                                        let timestamp = timestamp.clone();
                                        let persist_display = persist_display.clone();
                                        move || {
                                            timestamp.update(|value| *value = !*value);
                                            persist_display();
                                        }
                                    },
                                    dark.clone(),
                                ))
                                .child(
                                    text(move || format!("{:.0}%", font_scale.get() * 100.0))
                                        .text_xs()
                                        .text_color(move || rgb(subtle.get())),
                                )
                                .child(small_action(
                                    "-",
                                    {
                                        let font_scale = font_scale.clone();
                                        let persist_display = persist_display.clone();
                                        move || {
                                            font_scale.update(|value| {
                                                *value = (*value - 0.1).max(config::FONT_SCALE_MIN)
                                            });
                                            persist_display();
                                        }
                                    },
                                    dark.clone(),
                                ))
                                .child(small_action(
                                    "+",
                                    {
                                        let font_scale = font_scale.clone();
                                        let persist_display = persist_display.clone();
                                        move || {
                                            font_scale.update(|value| {
                                                *value = (*value + 0.1).min(config::FONT_SCALE_MAX)
                                            });
                                            persist_display();
                                        }
                                    },
                                    dark.clone(),
                                ))
                                .child(small_action("清空", clear_logs.clone(), dark.clone())),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .min_h(px(320.0))
                        .rounded(px(16.0))
                        .overflow_hidden()
                        .bg(move || rgb(log_background.get()))
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .px_4()
                                .py_2()
                                .bg(move || rgb(foreground.get()).opacity(0.06))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(view().size(px(7.0)).rounded_full().bg(move || {
                                            if paused.get() {
                                                rgb(warning.get())
                                            } else {
                                                rgb(success.get())
                                            }
                                        }))
                                        .child(
                                            text(move || {
                                                if paused.get() {
                                                    "已暂停"
                                                } else {
                                                    "日志实时显示"
                                                }
                                            })
                                            .text_xs()
                                            .text_color(move || rgb(muted.get())),
                                        ),
                                )
                                .child(
                                    text(move || format!("{} 行", logs.get().len()))
                                        .text_xs()
                                        .text_color(move || rgb(subtle.get())),
                                ),
                        )
                        .child(view().flex_col().gap_1().p_4().children(
                            logs.get().into_iter().map(|line| {
                                log_view::log_line_element(&line, timestamp.get(), font_scale.get())
                            }),
                        )),
                ),
        )
        .into_element()
}
