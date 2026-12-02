//! The control page: motor start/stop and target speed.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::core::config;
use crate::core::protocol;
use crate::ui::widgets::{divider, reactive_color, status_card, value_slider};

pub fn control_page(
    connected: Signal<bool>,
    running: Signal<bool>,
    pending: Signal<bool>,
    speed: Signal<f64>,
    persist_speed: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
    start_stop: impl Fn() + Clone + 'static,
) -> AnyElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let accent_soft = reactive_color(dark.clone(), |palette| palette.accent_soft);
    let accent_soft_text = reactive_color(dark.clone(), |palette| palette.accent_soft_text);
    let secondary_button = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let secondary_button_text =
        reactive_color(dark.clone(), |palette| palette.secondary_button_text);
    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_5()
                .child(
                    view()
                        .child(
                            text("电机控制")
                                .text_xl()
                                .font_weight(FontWeight::BOLD),
                        )
                        .child(
                            text("下发启动与停止命令，状态以下位机应答为准")
                                .text_sm()
                                .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    view()
                        .p_5()
                        .rounded(px(16.0))
                        .bg(move || rgb(card.get()))
                        .border_1()
                        .border_color(move || rgb(card_border.get()))
                        .flex_col()
                        .gap_4()
                        .child(
                            view()
                                .flex_row()
                                .items_end()
                                .justify_between()
                                .child(
                                    view()
                                        .child(
                                            text("目标转速")
                                                .text_sm()
                                                .text_color(move || rgb(muted.get())),
                                        )
                                        .child(
                                            text(move || format!("{}", speed.get() as u32))
                                                .text_4xl()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(move || rgb(accent.get())),
                                        ),
                                )
                                .child(
                                    text("rpm")
                                        .text_sm()
                                        .text_color(move || rgb(muted.get())),
                                ),
                        )
                        .child(
                            value_slider(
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
                            ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    text("常用转速")
                                        .text_xs()
                                        .text_color(move || rgb(muted.get())),
                                )
                                .children([0_u32, 600, 1200, 1800, 2400, 3000].map(|preset| {
                                    let speed = speed.clone();
                                    let persist_speed = persist_speed.clone();
                                    let accent_soft = accent_soft.clone();
                                    let accent_soft_text = accent_soft_text.clone();
                                    let secondary_button = secondary_button.clone();
                                    let secondary_button_text = secondary_button_text.clone();
                                    button()
                                        .on_press(move || {
                                            speed.set(preset as f64);
                                            persist_speed();
                                        })
                                        .px_3()
                                        .py_1()
                                        .rounded_full()
                                        .bg(move || {
                                            if speed.get() as u32 == preset {
                                                rgb(accent_soft.get())
                                            } else {
                                                rgb(secondary_button.get())
                                            }
                                        })
                                        .active(|style| style.opacity(0.75))
                                        .child(
                                            text(format!("{preset}"))
                                                .text_xs()
                                                .text_color(move || {
                                                    if speed.get() as u32 == preset {
                                                        rgb(accent_soft_text.get())
                                                    } else {
                                                        rgb(secondary_button_text.get())
                                                    }
                                                }),
                                        )
                                })),
                        )
                        .child(divider(dark.clone()))
                        .child(
                            text(format!(
                                "启动/停止命令通过 TX 管道 0x{:02X}（需应答）下发；下位机以同管道空帧应答，收到应答后状态才会更新。",
                                protocol::PIPE_COMMAND
                            ))
                            .text_sm()
                            .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_3()
                        .child(action_button_dynamic(
                            running.clone(),
                            pending.clone(),
                            start_stop.clone(),
                            dark.clone(),
                        ))
                        .child(status_card(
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
                            running,
                            dark.clone(),
                        ))
                        .child(status_card(
                            "设备状态",
                            move || {
                                if connected.get() {
                                    "已连接"
                                } else {
                                    "未连接"
                                }
                            },
                            connected,
                            dark.clone(),
                        )),
                ),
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
    let running_label = running;
    let pending_label = pending;
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let danger = reactive_color(dark.clone(), |palette| palette.danger);
    let warning = reactive_color(dark.clone(), |palette| palette.warning);
    let on_accent = reactive_color(dark, |palette| palette.on_accent);
    button()
        .on_press(move || on_press())
        .flex_1()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .px_6()
        .py_4()
        .rounded(px(12.0))
        .bg(move || {
            if pending_bg.get() {
                rgb(warning.get())
            } else if running_bg.get() {
                rgb(danger.get())
            } else {
                rgb(accent.get())
            }
        })
        .active(|style| style.opacity(0.75))
        .child(
            text(move || {
                if pending_label.get() {
                    "…"
                } else if running_label.get() {
                    "■"
                } else {
                    "▶"
                }
            })
            .text_sm()
            .text_color(move || rgb(on_accent.get())),
        )
        .child(
            text(move || {
                if pending_label.get() {
                    "等待确认"
                } else if running_label.get() {
                    "停止电机"
                } else {
                    "启动电机"
                }
            })
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || rgb(on_accent.get())),
        )
        .into_element()
}
