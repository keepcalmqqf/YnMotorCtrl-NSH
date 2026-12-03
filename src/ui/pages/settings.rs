//! The settings page: appearance, sampling and serial preferences.

use nsh_base::button;
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::prelude::*;

use crate::core::config;
use crate::core::helpers::save_all;
use crate::core::protocol;
use crate::ui::theme::{CONTROL_HEIGHT, RADIUS, ROW_HEIGHT};
use crate::ui::widgets::{
    baud_select, group_label, info_table, page_header, reactive_color, theme_segmented,
    toggle_switch, value_slider,
};

pub fn settings_page(
    theme_mode: Signal<config::ThemeMode>,
    baud: Signal<u32>,
    window: Signal<u32>,
    speed: Signal<f64>,
    uvw_gain: Signal<f32>,
    sampling: Signal<bool>,
    log_timestamp: Signal<bool>,
    log_font_scale: Signal<f32>,
    apply_baud: impl Fn(u32) + Clone + 'static,
    toggle_sampling: impl Fn() + Clone + 'static,
) -> AnyElement {
    let dark = computed(move || {
        crate::ui::appearance::use_dark(nsh_core::element::dark(), theme_mode.get())
    });
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let app_background = reactive_color(dark.clone(), |palette| palette.app_background);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);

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
                .p_6()
                .child(page_header(
                    "偏好设置",
                    "外观、采样与串口通信参数",
                    dark.clone(),
                    view(),
                ))
                .child(group_label("外观", dark.clone()))
                .child(
                    settings_group(dark.clone())
                        .child(
                            settings_row(dark.clone())
                                .child(
                                    view()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            text("界面主题")
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || rgb(foreground.get())),
                                        )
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
                                            .text_xs()
                                            .text_color(move || rgb(muted.get())),
                                        ),
                                )
                                .child(theme_segmented(
                                    [
                                        (config::ThemeMode::System, "系统"),
                                        (config::ThemeMode::Light, "浅色"),
                                        (config::ThemeMode::Dark, "深色"),
                                    ]
                                    .map(|(mode, label)| (label, mode)),
                                    theme_mode.clone(),
                                    dark.clone(),
                                    {
                                        let theme_mode = theme_mode.clone();
                                        let save_settings = save_settings.clone();
                                        move |mode| {
                                            theme_mode.set(mode);
                                            save_settings();
                                        }
                                    },
                                )),
                        )
                        .child(
                            settings_row(dark.clone()).child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .child(
                                        view()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(
                                                text("日志时间戳")
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(move || rgb(foreground.get())),
                                            )
                                            .child(
                                                text("日志行是否显示采集时刻")
                                                    .text_xs()
                                                    .text_color(move || rgb(muted.get())),
                                            ),
                                    )
                                    .child(toggle_switch(
                                        log_timestamp.clone(),
                                        "日志时间戳",
                                        dark.clone(),
                                        {
                                            let log_timestamp = log_timestamp.clone();
                                            let save_settings = save_settings.clone();
                                            move |value| {
                                                log_timestamp.set(value);
                                                save_settings();
                                            }
                                        },
                                    )),
                            ),
                        ),
                )
                .child(group_label("采样与波形", dark.clone()))
                .child(
                    settings_group(dark.clone())
                        .child(slider_row(
                            "波形窗口",
                            move || format!("{} 点", window.get()),
                            value_slider(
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
                            ),
                            "监控页保留的历史采样点数，缓存按此上限滚动。",
                            dark.clone(),
                        ))
                        .child(slider_row(
                            "默认转速",
                            move || format!("{} rpm", speed.get() as u32),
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
                                    let save_settings = save_settings.clone();
                                    move |value| {
                                        speed.set(value);
                                        save_settings();
                                    }
                                },
                            ),
                            "控制页启动电机时使用的目标转速。",
                            dark.clone(),
                        ))
                        .child(slider_row(
                            "UVW 采样增益",
                            move || format!("{:.3} V/A", uvw_gain.get()),
                            value_slider(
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
                            ),
                            "把 ADC 原始值换算为电流：raw / 4096 × 3.3 / 增益。",
                            dark.clone(),
                        ))
                        .child(
                            settings_row(dark.clone()).child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .child(
                                        view()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(
                                                text("采样开关")
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(move || rgb(foreground.get())),
                                            )
                                            .child(
                                                text(
                                                    "与串口连接相互独立，可先开启，连接后自动记录",
                                                )
                                                .text_xs()
                                                .text_color(move || rgb(muted.get())),
                                            ),
                                    )
                                    .child(
                                        button()
                                            .on_press({
                                                let toggle_sampling = toggle_sampling.clone();
                                                move || toggle_sampling()
                                            })
                                            .cursor_pointer()
                                            .h(px(CONTROL_HEIGHT))
                                            .px_3()
                                            .flex_row()
                                            .items_center()
                                            .rounded(px(RADIUS))
                                            .border_1()
                                            .border_color(move || rgb(border.get()))
                                            .bg(move || rgb(content.get()))
                                            .hover(move |style: StyleRefinement| {
                                                style.bg(move || rgb(hover.get()))
                                            })
                                            .active(|style: StyleRefinement| style.opacity(0.85))
                                            .child(
                                                text(move || {
                                                    if sampling.get() {
                                                        "停止采样"
                                                    } else {
                                                        "开启采样"
                                                    }
                                                })
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || rgb(foreground.get())),
                                            ),
                                    ),
                            ),
                        ),
                )
                .child(group_label("通信", dark.clone()))
                .child(
                    settings_group(dark.clone())
                        .child(
                            settings_row(dark.clone())
                                .child(
                                    view()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            text("串口波特率")
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || rgb(foreground.get())),
                                        )
                                        .child(
                                            text("立即应用到当前串口连接，并保存为默认值")
                                                .text_xs()
                                                .text_color(move || rgb(muted.get())),
                                        ),
                                )
                                .child(baud_select(baud.clone(), dark.clone(), {
                                    let apply_baud = apply_baud.clone();
                                    let save_settings = save_settings.clone();
                                    move |rate| {
                                        apply_baud(rate);
                                        save_settings();
                                    }
                                })),
                        )
                        .child(
                            view()
                                .px_4()
                                .h(px(ROW_HEIGHT))
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text("帧格式")
                                        .text_xs()
                                        .text_color(move || rgb(muted.get())),
                                )
                                .child(
                                    text(move || {
                                        format!(
                                            "{} · {}",
                                            crate::core::transport::SERIAL_FRAME,
                                            crate::core::transport::FLOW_CONTROL
                                        )
                                    })
                                    .text_xs()
                                    .font_family(crate::ui::widgets::MONO_FAMILY)
                                    .text_color(move || rgb(subtle.get())),
                                ),
                        ),
                )
                .child(info_table(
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
                ))
                .child(
                    text(move || {
                        let _ = app_background.get();
                        format!(
                            "配置文件保存在本机，修改后立即生效。日志字号 {:.0}%。",
                            log_font_scale.get() * 100.0
                        )
                    })
                    .text_xs()
                    .text_color(move || rgb(subtle.get())),
                ),
        )
        .into_element()
}

fn settings_group(dark: Memo<bool>) -> View {
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark, |palette| palette.border);
    view()
        .flex_col()
        .rounded(px(RADIUS))
        .overflow_hidden()
        .border_1()
        .border_color(move || rgb(border.get()))
        .bg(move || rgb(content.get()))
}

fn settings_row(dark: Memo<bool>) -> View {
    let border = reactive_color(dark, |palette| palette.border);
    view()
        .min_h(px(48.0))
        .px_4()
        .py_2()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .border_b_1()
        .border_color(move || rgb(border.get()))
}

fn slider_row(
    label: &'static str,
    value: impl Fn() -> String + 'static,
    slider: impl IntoElement,
    help: &'static str,
    dark: Memo<bool>,
) -> AnyElement {
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let accent = reactive_color(dark, |palette| palette.accent);
    view()
        .px_4()
        .py_3()
        .flex_col()
        .gap_2()
        .border_b_1()
        .border_color({
            let border = reactive_color(dark.clone(), |palette| palette.border);
            move || rgb(border.get())
        })
        .child(
            view()
                .flex_row()
                .items_baseline()
                .justify_between()
                .gap_4()
                .child(
                    text(label)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || rgb(foreground.get())),
                )
                .child(
                    text(value)
                        .text_sm()
                        .tabular_nums()
                        .text_color(move || rgb(accent.get())),
                ),
        )
        .child(slider)
        .child(text(help).text_xs().text_color(move || rgb(subtle.get())))
        .into_element()
}
