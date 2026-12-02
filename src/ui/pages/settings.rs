//! The settings page: appearance, sampling and serial preferences.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::core::config;
use crate::core::helpers::save_all;
use crate::core::protocol;
use crate::ui::theme_test;
use crate::ui::widgets::{card_surface, icon_tile, info_card, reactive_color, value_slider};

pub fn settings_page(
    theme_mode: Signal<config::ThemeMode>,
    baud: Signal<u32>,
    window: Signal<u32>,
    speed: Signal<f64>,
    uvw_gain: Signal<f32>,
    log_timestamp: Signal<bool>,
    log_font_scale: Signal<f32>,
    connected: Signal<bool>,
    toggle_sampling: impl Fn() + Clone + 'static,
) -> AnyElement {
    let dark = computed(move || theme_test::use_dark(nsh_core::element::dark(), theme_mode.get()));
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let on_accent = reactive_color(dark.clone(), |palette| palette.on_accent);
    let secondary_button = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let secondary_button_text =
        reactive_color(dark.clone(), |palette| palette.secondary_button_text);
    let save_settings = {
        let theme_mode = theme_mode.clone();
        let baud = baud.clone();
        let window = window.clone();
        let speed = speed.clone();
        let uvw_gain = uvw_gain.clone();
        let log_timestamp = log_timestamp.clone();
        let log_font_scale = log_font_scale.clone();
        move || {
            save_all(
                theme_mode.clone(),
                baud.clone(),
                window.clone(),
                speed.clone(),
                uvw_gain.clone(),
                log_timestamp.clone(),
                log_font_scale.clone(),
            );
        }
    };
    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_4()
                .child(
                    view()
                        .child(text("偏好设置").text_xl().font_weight(FontWeight::BOLD))
                        .child(
                            text("外观、采样与串口通信参数")
                                .text_sm()
                                .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    text("外观")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || rgb(muted.get())),
                )
                .child(
                    card_surface(dark.clone())
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(icon_tile("◐", dark.clone()))
                                .child(
                                    view()
                                        .child(text("界面主题").font_weight(FontWeight::SEMIBOLD))
                                        .child(
                                            text(move || {
                                                format!(
                                                    "当前：{}",
                                                    match theme_mode.get() {
                                                        config::ThemeMode::System => "跟随系统",
                                                        config::ThemeMode::Light => "浅色",
                                                        config::ThemeMode::Dark => "深色",
                                                    }
                                                )
                                            })
                                            .text_sm()
                                            .text_color(move || rgb(muted.get())),
                                        ),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap_1()
                                .p_1()
                                .rounded(px(10.0))
                                .bg(move || rgb(secondary_button.get()))
                                .children(
                                    [
                                        (config::ThemeMode::System, "系统"),
                                        (config::ThemeMode::Light, "浅色"),
                                        (config::ThemeMode::Dark, "深色"),
                                    ]
                                    .into_iter()
                                    .map({
                                        let theme_mode = theme_mode.clone();
                                        let save_settings = save_settings.clone();
                                        let accent = accent.clone();
                                        let on_accent = on_accent.clone();
                                        let secondary_button = secondary_button.clone();
                                        let secondary_button_text = secondary_button_text.clone();
                                        move |(mode, label)| {
                                            let theme_mode = theme_mode.clone();
                                            let save_settings = save_settings.clone();
                                            let accent = accent.clone();
                                            let on_accent = on_accent.clone();
                                            let secondary_button = secondary_button.clone();
                                            let secondary_button_text =
                                                secondary_button_text.clone();
                                            button()
                                                .on_press(move || {
                                                    theme_mode.set(mode);
                                                    save_settings();
                                                })
                                                .px_3()
                                                .py_1()
                                                .rounded(px(8.0))
                                                .bg({
                                                    let theme_mode = theme_mode.clone();
                                                    let accent = accent.clone();
                                                    let secondary_button = secondary_button.clone();
                                                    move || {
                                                        if theme_mode.get() == mode {
                                                            rgb(accent.get())
                                                        } else {
                                                            rgb(secondary_button.get())
                                                        }
                                                    }
                                                })
                                                .child(text(label).text_sm().text_color({
                                                    let theme_mode = theme_mode.clone();
                                                    let on_accent = on_accent.clone();
                                                    let secondary_button_text =
                                                        secondary_button_text.clone();
                                                    move || {
                                                        if theme_mode.get() == mode {
                                                            rgb(on_accent.get())
                                                        } else {
                                                            rgb(secondary_button_text.get())
                                                        }
                                                    }
                                                }))
                                        }
                                    }),
                                ),
                        ),
                )
                .child(
                    text("采样与波形")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || rgb(muted.get())),
                )
                .child(
                    card_surface(dark.clone())
                        .flex_col()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(text("波形窗口").font_weight(FontWeight::SEMIBOLD))
                                .child(
                                    text(move || format!("{} 点", window.get()))
                                        .text_lg()
                                        .text_color(move || rgb(accent.get())),
                                ),
                        )
                        .child(value_slider(
                            {
                                let window = window.clone();
                                move || window.get() as f64
                            },
                            config::SAMPLE_WINDOW_MIN as f64,
                            config::SAMPLE_WINDOW_MAX as f64,
                            100.0,
                            dark.clone(),
                            {
                                let window = window.clone();
                                let save_settings = save_settings.clone();
                                move |value| {
                                    window.set(value as u32);
                                    save_settings();
                                }
                            },
                        ))
                        .child(
                            text("设置监控页显示的历史采样点数，采样缓存按此上限滚动。")
                                .text_sm()
                                .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    card_surface(dark.clone())
                        .flex_col()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(text("默认转速").font_weight(FontWeight::SEMIBOLD))
                                .child(
                                    text(move || format!("{} rpm", speed.get() as u32))
                                        .text_lg()
                                        .text_color(move || rgb(accent.get())),
                                ),
                        )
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
                                let save_settings = save_settings.clone();
                                move |value| {
                                    speed.set(value);
                                    save_settings();
                                }
                            },
                        )),
                )
                .child(
                    card_surface(dark.clone())
                        .flex_col()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(text("UVW 采样增益").font_weight(FontWeight::SEMIBOLD))
                                .child(
                                    text(move || format!("{:.3} V/A", uvw_gain.get()))
                                        .text_lg()
                                        .text_color(move || rgb(accent.get())),
                                ),
                        )
                        .child(value_slider(
                            {
                                let uvw_gain = uvw_gain.clone();
                                move || uvw_gain.get() as f64
                            },
                            0.02,
                            1.0,
                            0.01,
                            dark.clone(),
                            {
                                let uvw_gain = uvw_gain.clone();
                                let save_settings = save_settings.clone();
                                move |value| {
                                    uvw_gain.set(value as f32);
                                    save_settings();
                                }
                            },
                        ))
                        .child(
                            text("把 ADC 原始值换算为电流：raw / 4096 × 3.3 / 增益。")
                                .text_sm()
                                .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    card_surface(dark.clone())
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            view()
                                .child(text("采样开关").font_weight(FontWeight::SEMIBOLD))
                                .child(
                                    text(move || {
                                        if connected.get() {
                                            "设备已连接"
                                        } else {
                                            "请先连接设备"
                                        }
                                    })
                                    .text_sm()
                                    .text_color(move || rgb(muted.get())),
                                ),
                        )
                        .child(
                            button()
                                .on_press(toggle_sampling)
                                .px_4()
                                .py_2()
                                .rounded(px(9.0))
                                .bg(move || rgb(secondary_button.get()))
                                .active(|style| style.opacity(0.75))
                                .child(
                                    text("切换采样")
                                        .text_color(move || rgb(secondary_button_text.get())),
                                ),
                        ),
                )
                .child(
                    text("通信")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || rgb(muted.get())),
                )
                .child(
                    card_surface(dark.clone())
                        .flex_col()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(text("串口波特率").font_weight(FontWeight::SEMIBOLD))
                                .child(
                                    text(move || format!("当前 {}", baud.get()))
                                        .text_sm()
                                        .text_color(move || rgb(muted.get())),
                                ),
                        )
                        .child(view().flex_row().flex_wrap().gap_2().children(
                            config::BAUD_RATES.into_iter().map({
                                let baud = baud.clone();
                                let save_settings = save_settings.clone();
                                let accent = accent.clone();
                                let on_accent = on_accent.clone();
                                let secondary_button = secondary_button.clone();
                                let secondary_button_text = secondary_button_text.clone();
                                move |rate| {
                                    let baud = baud.clone();
                                    let save_settings = save_settings.clone();
                                    let accent = accent.clone();
                                    let on_accent = on_accent.clone();
                                    let secondary_button = secondary_button.clone();
                                    let secondary_button_text = secondary_button_text.clone();
                                    button()
                                        .on_press(move || {
                                            baud.set(rate);
                                            save_settings();
                                        })
                                        .px_3()
                                        .py_1()
                                        .rounded(px(8.0))
                                        .bg(move || {
                                            if baud.get() == rate {
                                                rgb(accent.get())
                                            } else {
                                                rgb(secondary_button.get())
                                            }
                                        })
                                        .child(text(format!("{rate}")).text_sm().text_color(
                                            move || {
                                                if baud.get() == rate {
                                                    rgb(on_accent.get())
                                                } else {
                                                    rgb(secondary_button_text.get())
                                                }
                                            },
                                        ))
                                }
                            }),
                        )),
                )
                .child(info_card(
                    "当前配置",
                    vec![
                        ("串口波特率", format!("当前 {} bps", baud.get())),
                        ("采样窗口", format!("{} 点", window.get())),
                        ("日志缓存", format!("最近 {} 行", config::LOG_LIMIT)),
                        (
                            "心跳策略",
                            format!(
                                "{}ms 请求 / {}ms 超时",
                                protocol::HEARTBEAT_INTERVAL.as_millis(),
                                protocol::LINK_TIMEOUT.as_millis()
                            ),
                        ),
                        ("UVW 增益", format!("{:.3} V/A", uvw_gain.get())),
                    ],
                    dark.clone(),
                )),
        )
        .into_element()
}
