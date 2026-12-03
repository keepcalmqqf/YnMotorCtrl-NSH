//! The log page: the device's UTF-8 log stream in a console surface.

use nsh_core::prelude::*;

use crate::core::config;
use crate::ui::icons::IconName;
use crate::ui::theme::RADIUS;
use crate::ui::widgets::{icon_button, log_view, page_header, reactive_color, toolbar_button};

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
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let log_background = reactive_color(dark.clone(), |palette| palette.log_background);
    let console_header = reactive_color(dark, |palette| palette.content);

    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_5()
                .p_6()
                .child(page_header(
                    "设备日志",
                    "pipe0 UTF-8 字节流 · 按换行重组",
                    dark.clone(),
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(toolbar_button(
                            if paused.get() { "继续" } else { "暂停" },
                            Some(if paused.get() {
                                IconName::Play
                            } else {
                                IconName::Pause
                            }),
                            false,
                            toggle_logs.clone(),
                            dark.clone(),
                        ))
                        .child(toolbar_button(
                            if timestamp.get() {
                                "分离时间戳"
                            } else {
                                "组合时间戳"
                            },
                            Some(IconName::Clock),
                            false,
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
                            view()
                                .h(px(28.0))
                                .flex_row()
                                .items_center()
                                .rounded(px(RADIUS))
                                .border_1()
                                .border_color(move || rgb(border.get()))
                                .child(icon_button(
                                    IconName::Minus,
                                    "缩小字号",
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
                                .child(
                                    text(move || format!("{:.0}%", font_scale.get() * 100.0))
                                        .text_xs()
                                        .tabular_nums()
                                        .text_color(move || rgb(subtle.get())),
                                )
                                .child(icon_button(
                                    IconName::Plus,
                                    "放大字号",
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
                                )),
                        )
                        .child(toolbar_button(
                            "清空",
                            Some(IconName::Trash),
                            false,
                            clear_logs.clone(),
                            dark.clone(),
                        )),
                ))
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_h(px(420.0))
                        .rounded(px(RADIUS))
                        .overflow_hidden()
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .child(
                            view()
                                .h(px(32.0))
                                .px_4()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .bg(move || rgb(console_header.get()))
                                .border_b_1()
                                .border_color(move || rgb(border.get()))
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
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || rgb(muted.get())),
                                        )
                                        .child(
                                            text("pipe0")
                                                .text_xs()
                                                .font_family(crate::ui::widgets::MONO_FAMILY)
                                                .text_color(move || rgb(subtle.get())),
                                        ),
                                )
                                .child(
                                    text(move || format!("{} 行", logs.get().len()))
                                        .text_xs()
                                        .tabular_nums()
                                        .text_color(move || rgb(subtle.get())),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .p_4()
                                .flex_1()
                                .bg(move || rgb(log_background.get()))
                                .children(logs.get().into_iter().map(|line| {
                                    log_view::log_line_element(
                                        &line,
                                        timestamp.get(),
                                        font_scale.get(),
                                    )
                                })),
                        ),
                ),
        )
        .into_element()
}
