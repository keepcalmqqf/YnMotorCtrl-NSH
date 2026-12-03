//! The control page: motor start/stop and target speed.

use nsh_base::button;
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::prelude::*;

use crate::core::config;
use crate::core::protocol;
use crate::ui::icons::{IconName, icon};
use crate::ui::theme::{CONTROL_HEIGHT, RADIUS, ROW_HEIGHT};
use crate::ui::widgets::{StatusTone, divider, page_header, reactive_color, value_slider};

const SPEED_PRESETS: [u32; 6] = [0, 600, 1200, 1800, 2400, 3000];

pub fn control_page(
    connected: Signal<bool>,
    running: Signal<bool>,
    pending: Signal<bool>,
    speed: Signal<f64>,
    persist_speed: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
    start_stop: impl Fn() + Clone + 'static,
) -> AnyElement {
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let selected = reactive_color(dark.clone(), |palette| palette.selected);
    let app_background = reactive_color(dark, |palette| palette.app_background);

    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_5()
                .p_6()
                .child(page_header(
                    "电机控制",
                    "下发启动与停止命令，状态以下位机应答为准",
                    dark.clone(),
                    action_button_dynamic(
                        running.clone(),
                        pending.clone(),
                        start_stop.clone(),
                        dark.clone(),
                    ),
                ))
                .child(
                    view()
                        .flex_col()
                        .rounded(px(RADIUS))
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .bg(move || rgb(content.get()))
                        .child(
                            view()
                                .px_5()
                                .py_4()
                                .flex_row()
                                .items_end()
                                .justify_between()
                                .gap_4()
                                .border_b_1()
                                .border_color(move || rgb(border.get()))
                                .child(
                                    view()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            text("目标转速")
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || rgb(muted.get())),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_baseline()
                                                .gap_2()
                                                .child(
                                                    text(move || {
                                                        format!("{}", speed.get() as u32)
                                                    })
                                                    .text_4xl()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .tabular_nums()
                                                    .text_color(move || rgb(foreground.get())),
                                                )
                                                .child(
                                                    text("rpm")
                                                        .text_sm()
                                                        .text_color(move || rgb(subtle.get())),
                                                ),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .child(view().size(px(6.0)).rounded_full().bg(move || {
                                            if pending.get() {
                                                rgb(warning.get())
                                            } else if running.get() {
                                                rgb(success.get())
                                            } else {
                                                rgb(subtle.get())
                                            }
                                        }))
                                        .child(
                                            text(move || {
                                                if pending.get() {
                                                    "等待下位机确认"
                                                } else if running.get() {
                                                    "运行中"
                                                } else {
                                                    "已停止"
                                                }
                                            })
                                            .text_xs()
                                            .text_color(move || rgb(muted.get())),
                                        ),
                                ),
                        )
                        .child(
                            view()
                                .px_5()
                                .py_4()
                                .flex_col()
                                .gap_3()
                                .child(value_slider(
                                    {
                                        let speed = speed.clone();
                                        move || speed.get()
                                    },
                                    config::SPEED_MIN,
                                    config::SPEED_MAX,
                                    config::SPEED_STEP,
                                    dark.clone(),
                                    {
                                        let speed = speed.clone();
                                        let persist_speed = persist_speed.clone();
                                        move |value| {
                                            speed.set(value);
                                            persist_speed();
                                        }
                                    },
                                ))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text(format!("{} rpm", config::SPEED_MIN as u32))
                                                .text_xs()
                                                .text_color(move || rgb(subtle.get())),
                                        )
                                        .child(
                                            text(format!("{} rpm", config::SPEED_MAX as u32))
                                                .text_xs()
                                                .text_color(move || rgb(subtle.get())),
                                        ),
                                ),
                        )
                        .child(divider(dark.clone()))
                        .child(
                            view()
                                .px_5()
                                .py_3()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    text("常用转速")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || rgb(muted.get())),
                                )
                                .children(SPEED_PRESETS.into_iter().map({
                                    let speed = speed.clone();
                                    let persist_speed = persist_speed.clone();
                                    let hover = hover.clone();
                                    let selected = selected.clone();
                                    let accent = accent.clone();
                                    let foreground = foreground.clone();
                                    move |preset| {
                                        let speed = speed.clone();
                                        let persist_speed = persist_speed.clone();
                                        let hover = hover.clone();
                                        let selected = selected.clone();
                                        let accent = accent.clone();
                                        let foreground = foreground.clone();
                                        button()
                                            .on_press(move || {
                                                speed.set(preset as f64);
                                                persist_speed();
                                            })
                                            .cursor_pointer()
                                            .h(px(24.0))
                                            .px_2p5()
                                            .rounded(px(RADIUS))
                                            .bg(move || {
                                                if speed.get() as u32 == preset {
                                                    rgb(selected.get())
                                                } else {
                                                    rgba(0x00000000)
                                                }
                                            })
                                            .hover(move |style: StyleRefinement| {
                                                style.bg(move || {
                                                    if speed.get() as u32 == preset {
                                                        rgb(selected.get())
                                                    } else {
                                                        rgb(hover.get())
                                                    }
                                                })
                                            })
                                            .active(|style: StyleRefinement| style.opacity(0.75))
                                            .child(
                                                text(format!("{preset}"))
                                                    .text_xs()
                                                    .tabular_nums()
                                                    .text_color(move || {
                                                        if speed.get() as u32 == preset {
                                                            rgb(accent.get())
                                                        } else {
                                                            rgb(foreground.get())
                                                        }
                                                    }),
                                            )
                                    }
                                })),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .rounded(px(RADIUS))
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .bg(move || rgb(content.get()))
                        .child(
                            view()
                                .h(px(28.0))
                                .px_4()
                                .flex_row()
                                .items_center()
                                .border_b_1()
                                .border_color(move || rgb(border.get()))
                                .child(
                                    text("状态")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || rgb(muted.get())),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .child(status_cell(
                                    "电机状态",
                                    move || {
                                        if pending.get() {
                                            "确认中"
                                        } else if running.get() {
                                            "运行中"
                                        } else {
                                            "已停止"
                                        }
                                    },
                                    {
                                        let pending = pending.clone();
                                        let running = running.clone();
                                        move || {
                                            if pending.get() {
                                                StatusTone::Warning
                                            } else if running.get() {
                                                StatusTone::Success
                                            } else {
                                                StatusTone::Neutral
                                            }
                                        }
                                    },
                                    dark.clone(),
                                ))
                                .child(status_cell(
                                    "设备状态",
                                    move || {
                                        if connected.get() {
                                            "已连接"
                                        } else {
                                            "未连接"
                                        }
                                    },
                                    {
                                        let connected = connected.clone();
                                        move || {
                                            if connected.get() {
                                                StatusTone::Success
                                            } else {
                                                StatusTone::Neutral
                                            }
                                        }
                                    },
                                    dark.clone(),
                                ))
                                .child(status_cell(
                                    "控制管道",
                                    move || "0x01 · 需应答",
                                    || StatusTone::Success,
                                    dark.clone(),
                                )),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_start()
                        .gap_2p5()
                        .px_1()
                        .child(
                            icon(IconName::Clock, 13.0)
                                .flex_shrink_0()
                                .text_color(move || rgb(subtle.get())),
                        )
                        .child(
                            text(format!(
                                "启动/停止命令通过 TX 管道 0x{:02X}（需应答）下发；下位机以同管道空帧应答，收到应答后状态才会更新。",
                                protocol::PIPE_COMMAND
                            ))
                            .text_xs()
                            .line_height(px(18.0))
                            .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            text("提示")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || rgb(subtle.get())),
                        )
                        .child(
                            text("启动前请确认电机处于安全状态；命令在收到下位机应答前保持“确认中”。")
                                .text_xs()
                                .text_color(move || rgb(subtle.get())),
                        )
                        .rounded(px(RADIUS))
                        .px_3()
                        .py_2()
                        .bg(move || rgb(app_background.get())),
                ),
        )
        .into_element()
}

fn status_cell(
    label: &'static str,
    value: impl Fn() -> &'static str + 'static,
    tone: impl Fn() -> StatusTone + 'static,
    dark: Memo<bool>,
) -> AnyElement {
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let danger = reactive_color(dark.clone(), |palette| palette.danger);
    let subtle = reactive_color(dark, |palette| palette.subtle);
    let tone = std::rc::Rc::new(tone);
    let tone_dot = tone.clone();
    let tone_text = tone.clone();
    view()
        .flex_1()
        .h(px(ROW_HEIGHT + 16.0))
        .px_4()
        .flex_col()
        .justify_center()
        .gap_1()
        .border_r_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    view()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(move || match tone_dot() {
                            StatusTone::Success => rgb(success.get()),
                            StatusTone::Warning => rgb(warning.get()),
                            StatusTone::Danger => rgb(danger.get()),
                            StatusTone::Neutral => rgb(subtle.get()),
                        }),
                )
                .child(text(label).text_xs().text_color(move || rgb(muted.get()))),
        )
        .child(
            text(value)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if tone_text() != StatusTone::Neutral {
                        rgb(foreground.get())
                    } else {
                        rgb(muted.get())
                    }
                }),
        )
        .into_element()
}

fn action_button_dynamic(
    running: Signal<bool>,
    pending: Signal<bool>,
    on_press: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> AnyElement {
    let running_bg = running.clone();
    let pending_bg = pending.clone();
    let running_glyph = running.clone();
    let pending_glyph = pending;
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let accent_hover = reactive_color(dark.clone(), |palette| palette.accent_hover);
    let danger = reactive_color(dark.clone(), |palette| palette.danger);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let on_accent = reactive_color(dark, |palette| palette.on_accent);
    button()
        .on_press(move || on_press())
        .cursor_pointer()
        .h(px(CONTROL_HEIGHT + 4.0))
        .px_4()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(RADIUS))
        .bg(move || {
            if pending_bg.get() {
                rgb(warning.get())
            } else if running_bg.get() {
                rgb(danger.get())
            } else {
                rgb(accent.get())
            }
        })
        .hover(move |style: StyleRefinement| {
            style.bg(move || {
                if pending_bg.get() {
                    rgb(warning.get())
                } else if running_bg.get() {
                    rgb(danger.get())
                } else {
                    rgb(accent_hover.get())
                }
            })
        })
        .active(|style: StyleRefinement| style.opacity(0.85))
        .focus_visible(|style: StyleRefinement| {
            style
                .outline(px(2.0))
                .outline_color(move || rgb(accent.get()))
        })
        .child(
            icon(
                if pending_glyph.get() {
                    IconName::Loader
                } else if running_glyph.get() {
                    IconName::Stop
                } else {
                    IconName::Play
                },
                14.0,
            )
            .text_color(move || rgb(on_accent.get())),
        )
        .child(
            text(move || {
                if pending_glyph.get() {
                    "等待确认"
                } else if running_glyph.get() {
                    "停止电机"
                } else {
                    "启动电机"
                }
            })
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || rgb(on_accent.get())),
        )
        .into_element()
}
