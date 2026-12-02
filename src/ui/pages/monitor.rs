//! The monitor page: live waveform tabs and sampling statistics.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::core::helpers::{
    channel_colors, protocol_summary, snapshot_series, wave_extent, wave_stats,
};
use crate::core::sampling::{SamplingHandle, Snapshot};
use crate::core::types::MonitorTab;
use crate::ui::widgets::{info_card, legend, reactive_color};

pub fn monitor_page(
    connected: Signal<bool>,
    sampling: Signal<bool>,
    window: Signal<u32>,
    sampling_handle: SamplingHandle,
    uvw_gain: Signal<f32>,
    toggle_sampling: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> AnyElement {
    let tab = signal(MonitorTab::Uvw);
    let width = signal(0.0_f32);
    // A version bump means fresh sampling data arrived; the UI reads the
    // shared snapshot only then, at its own frame rate.
    let version = signal(sampling_handle.version());
    let snapshot: Signal<Snapshot> = signal(sampling_handle.snapshot());
    set_interval(crate::core::types::UI_TICK, {
        let version = version.clone();
        let snapshot = snapshot.clone();
        let sampling_handle = sampling_handle.clone();
        move || {
            if version.get() != sampling_handle.version() {
                version.set(sampling_handle.version());
                snapshot.set(sampling_handle.snapshot());
            }
        }
    });
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let on_accent = reactive_color(dark.clone(), |palette| palette.on_accent);
    let accent_soft = reactive_color(dark.clone(), |palette| palette.accent_soft);
    let accent_soft_text = reactive_color(dark.clone(), |palette| palette.accent_soft_text);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let secondary_button = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let secondary_button_text =
        reactive_color(dark.clone(), |palette| palette.secondary_button_text);
    let canvas_bg = reactive_color(dark.clone(), |palette| palette.canvas);
    let grid = reactive_color(dark.clone(), |palette| palette.grid);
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
                                .child(text("实时波形").text_xl().font_weight(FontWeight::BOLD))
                                .child(
                                    text("UVW 电流 / Id-Iq / Vd-Vq")
                                        .text_sm()
                                        .text_color(move || rgb(muted.get())),
                                ),
                        )
                        .child(
                            button()
                                .on_press(toggle_sampling)
                                .px_4()
                                .py_2()
                                .rounded(px(10.0))
                                .bg(move || {
                                    if sampling.get() {
                                        rgb(secondary_button.get())
                                    } else {
                                        rgb(accent.get())
                                    }
                                })
                                .active(|style| style.opacity(0.75))
                                .child(
                                    text(move || {
                                        if sampling.get() {
                                            "停止采样"
                                        } else {
                                            "开始采样"
                                        }
                                    })
                                    .text_color(move || {
                                        if sampling.get() {
                                            rgb(secondary_button_text.get())
                                        } else {
                                            rgb(on_accent.get())
                                        }
                                    })
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_1()
                        .p_1()
                        .rounded(px(11.0))
                        .bg(move || rgb(secondary_button.get()))
                        .children(
                            [MonitorTab::Uvw, MonitorTab::IdIq, MonitorTab::VdVq]
                                .into_iter()
                                .map({
                                    let tab = tab.clone();
                                    let accent_soft = accent_soft.clone();
                                    let accent_soft_text = accent_soft_text.clone();
                                    let muted = muted.clone();
                                    move |item| {
                                        let tab = tab.clone();
                                        let accent_soft = accent_soft.clone();
                                        let accent_soft_text = accent_soft_text.clone();
                                        let muted = muted.clone();
                                        button()
                                            .on_press(move || tab.set(item))
                                            .px_4()
                                            .py_2()
                                            .rounded(px(8.0))
                                            .bg(move || {
                                                if tab.get() == item {
                                                    rgb(accent_soft.get())
                                                } else {
                                                    rgba(0x00000000)
                                                }
                                            })
                                            .active(|style| style.opacity(0.75))
                                            .child(
                                                text(item.label())
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(move || {
                                                        if tab.get() == item {
                                                            rgb(accent_soft_text.get())
                                                        } else {
                                                            rgb(muted.get())
                                                        }
                                                    }),
                                            )
                                    }
                                }),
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
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    view()
                                        .child(
                                            text(move || tab.get().label())
                                                .text_base()
                                                .font_weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(
                                            text("幅值按当前窗口归一化")
                                                .text_xs()
                                                .text_color(move || rgb(subtle.get())),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(view().size(px(7.0)).rounded_full().bg(move || {
                                            if sampling.get() {
                                                rgb(success.get())
                                            } else {
                                                rgb(subtle.get())
                                            }
                                        }))
                                        .child(
                                            text(move || {
                                                if !sampling.get() {
                                                    "等待采样".to_owned()
                                                } else if connected.get() {
                                                    format!("采样中 · {} 点窗口", window.get())
                                                } else {
                                                    "采样已开启，等待设备连接".to_owned()
                                                }
                                            })
                                            .text_sm()
                                            .text_color(move || rgb(muted.get())),
                                        ),
                                ),
                        )
                        .child(
                            canvas({
                                let tab = tab.clone();
                                let width = width.clone();
                                let snapshot = snapshot.clone();
                                let sampling = sampling.clone();
                                let grid = grid.clone();
                                let dark = dark.clone();
                                move || {
                                    let w = width.get();
                                    let active = tab.get();
                                    let channels = active.channels();
                                    let colors = channel_colors(dark.get());
                                    let mut painter = Painter::new()
                                        .stroke_color(rgb(grid.get()))
                                        .line_width(1.0);
                                    for row in 0..=4 {
                                        let y = row as f32 * 55.0;
                                        painter = painter
                                            .begin_path()
                                            .move_to(0.0, y)
                                            .line_to(w, y)
                                            .stroke();
                                    }
                                    for column in 0..=6 {
                                        let x = column as f32 / 6.0 * w;
                                        painter = painter
                                            .begin_path()
                                            .move_to(x, 0.0)
                                            .line_to(x, 220.0)
                                            .stroke();
                                    }
                                    // Sampling is independent of the port (Qt
                                    // keeps it across disconnects); the switch
                                    // alone decides whether to draw.
                                    if !sampling.get() {
                                        return painter;
                                    }
                                    let snapshot = snapshot.get();
                                    let active_channels: Vec<usize> = colors
                                        .iter()
                                        .enumerate()
                                        .filter(|(index, _)| !channels[*index].is_empty())
                                        .map(|(index, _)| index)
                                        .collect();
                                    let series: Vec<Vec<f32>> = active_channels
                                        .iter()
                                        .map(|index| snapshot_series(active, *index, &snapshot))
                                        .collect();
                                    let refs: Vec<&[f32]> =
                                        series.iter().map(|values| values.as_slice()).collect();
                                    if refs.iter().all(|values| values.is_empty()) {
                                        return painter;
                                    }
                                    let extent = wave_extent(&refs);
                                    let columns = w.max(2.0) as usize;
                                    for (position, index) in active_channels.into_iter().enumerate()
                                    {
                                        let color = colors[index];
                                        let Some(values) = series.get(position) else {
                                            continue;
                                        };
                                        if values.is_empty() {
                                            continue;
                                        }
                                        let mut path = Painter::new()
                                            .stroke_color(rgb(color))
                                            .line_width(2.0)
                                            .begin_path();
                                        for column in 0..columns {
                                            let x = column as f32 / (columns - 1) as f32 * w;
                                            let at = (column as f32 / (columns - 1) as f32
                                                * (values.len().saturating_sub(1)) as f32)
                                                .round()
                                                as usize;
                                            let normalized = (values[at] / extent).clamp(-1.0, 1.0);
                                            let y = 110.0 - normalized * 100.0;
                                            path = if column == 0 {
                                                path.move_to(x, y)
                                            } else {
                                                path.line_to(x, y)
                                            };
                                        }
                                        painter = path.stroke();
                                    }
                                    painter
                                }
                            })
                            .h(px(220.0))
                            .rounded(px(12.0))
                            .bg(move || rgb(canvas_bg.get()))
                            .border_1()
                            .border_color(move || rgb(grid.get()))
                            .on_layout(move |frame: &Bounds<Points>| width.set(frame.size.width.0)),
                        )
                        .child({
                            let tab = tab.clone();
                            let snapshot = snapshot.clone();
                            let muted = muted.clone();
                            text(move || {
                                let pipe = match tab.get() {
                                    MonitorTab::Uvw => 0,
                                    MonitorTab::IdIq => 1,
                                    MonitorTab::VdVq => 2,
                                };
                                let values = snapshot.get().latest[pipe];
                                let labels = tab.get().channels();
                                let parts: Vec<String> = labels
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, label)| !label.is_empty())
                                    .map(|(index, label)| format!("{} {:.3}", label, values[index]))
                                    .collect();
                                format!("当前值：{}", parts.join(" · "))
                            })
                            .text_sm()
                            .text_color(move || rgb(muted.get()))
                        })
                        .child({
                            let tab = tab.clone();
                            let channels = tab.get().channels();
                            let snapshot = snapshot.clone();
                            view().flex_row().flex_wrap().gap_3().children(
                                channel_colors(dark.get())
                                    .into_iter()
                                    .enumerate()
                                    .filter_map(|(index, color)| {
                                        let label = channels[index];
                                        if label.is_empty() {
                                            return None;
                                        }
                                        let series =
                                            snapshot_series(tab.get(), index, &snapshot.get());
                                        let stats = wave_stats(&series);
                                        Some(legend(label, color, dark.clone(), stats))
                                    })
                                    .collect::<Vec<_>>(),
                            )
                        }),
                )
                .child(info_card(
                    "采样通道",
                    vec![
                        (
                            "pipe3",
                            format!(
                                "U/V/W 三相电流，int16 ADC × 6，增益 {:.3} V/A",
                                uvw_gain.get()
                            ),
                        ),
                        ("pipe4", "Id/Iq 电流，小端 float32 × 2".to_owned()),
                        ("pipe5", "Vd/Vq 电压，小端 float32 × 2".to_owned()),
                        (
                            "累计点数",
                            format!(
                                "UVW {} · Id/Iq {} · Vd/Vq {}",
                                snapshot.get().uvw_total,
                                snapshot.get().id_iq_total,
                                snapshot.get().vd_vq_total
                            ),
                        ),
                        (
                            "估算采样率",
                            format!(
                                "UVW {:.0} Hz · Id/Iq {:.0} Hz · Vd/Vq {:.0} Hz",
                                snapshot.get().uvw_rate_hz,
                                snapshot.get().id_iq_rate_hz,
                                snapshot.get().vd_vq_rate_hz
                            ),
                        ),
                    ]
                    .into_iter()
                    .chain(protocol_summary())
                    .collect(),
                    dark.clone(),
                )),
        )
        .into_element()
}
