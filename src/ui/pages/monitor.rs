//! The monitor page: live waveform tabs and sampling statistics.

use nsh_core::prelude::*;

use crate::core::helpers::{
    channel_colors, protocol_summary, snapshot_series, wave_extent, wave_stats,
};
use crate::core::sampling::{SamplingHandle, Snapshot};
use crate::core::types::MonitorTab;
use crate::ui::icons::IconName;
use crate::ui::theme::{RADIUS, ROW_HEIGHT};
use crate::ui::widgets::{
    action_button, info_table, legend, page_header, reactive_color, segmented_tabs,
};

pub fn monitor_page(
    connected: Signal<bool>,
    sampling: Signal<bool>,
    window: Signal<u32>,
    sampling_handle: SamplingHandle,
    uvw_gain: Signal<f32>,
    toggle_sampling: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
    tab: Signal<MonitorTab>,
) -> AnyElement {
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
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let canvas_bg = reactive_color(dark.clone(), |palette| palette.canvas);
    let grid = reactive_color(dark.clone(), |palette| palette.grid);
    let app_background = reactive_color(dark.clone(), |palette| palette.app_background);

    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_5()
                .p_6()
                .child(page_header(
                    "实时波形",
                    "三路采样管道 · 幅值按当前窗口归一化",
                    dark.clone(),
                    action_button(
                        move || {
                            if sampling.get() {
                                "停止采样"
                            } else {
                                "开始采样"
                            }
                        },
                        move || {
                            if sampling.get() {
                                IconName::Stop
                            } else {
                                IconName::Activity
                            }
                        },
                        move || sampling.get(),
                        toggle_sampling.clone(),
                        dark.clone(),
                    ),
                ))
                .child(segmented_tabs(
                    [
                        (MonitorTab::Uvw.label(), MonitorTab::Uvw),
                        (MonitorTab::IdIq.label(), MonitorTab::IdIq),
                        (MonitorTab::VdVq.label(), MonitorTab::VdVq),
                    ],
                    tab.clone(),
                    dark.clone(),
                ))
                .child(
                    view()
                        .flex_col()
                        .rounded(px(RADIUS))
                        .overflow_hidden()
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .bg(move || rgb(content.get()))
                        .child(
                            view()
                                .h(px(40.0))
                                .px_4()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .border_b_1()
                                .border_color(move || rgb(border.get()))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(move || tab.get().label())
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || rgb(foreground.get())),
                                        )
                                        .child(
                                            text(move || format!("{} 点窗口", window.get()))
                                                .text_xs()
                                                .text_color(move || rgb(subtle.get())),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .child(view().size(px(6.0)).rounded_full().bg(move || {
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
                                                    "采样中".to_owned()
                                                } else {
                                                    "已开启，等待设备连接".to_owned()
                                                }
                                            })
                                            .text_xs()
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
                                            .line_width(1.5)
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
                            .h(px(240.0))
                            .bg(move || rgb(canvas_bg.get()))
                            .on_layout(move |frame: &Bounds<Points>| width.set(frame.size.width.0)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_stretch()
                                .px_4()
                                .py_2()
                                .border_t_1()
                                .border_color(move || rgb(border.get()))
                                .children({
                                    let tab = tab.clone();
                                    let snapshot = snapshot.clone();
                                    let channels = tab.get().channels();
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
                                        .collect::<Vec<_>>()
                                }),
                        )
                        .child(
                            view()
                                .h(px(ROW_HEIGHT))
                                .px_4()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .border_t_1()
                                .border_color(move || rgb(border.get()))
                                .bg(move || rgb(app_background.get()))
                                .child(
                                    text("当前值")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || rgb(subtle.get())),
                                )
                                .child(
                                    text({
                                        let tab = tab.clone();
                                        let snapshot = snapshot.clone();
                                        move || {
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
                                                .map(|(index, label)| {
                                                    format!("{} {:.3}", label, values[index])
                                                })
                                                .collect();
                                            parts.join("   ·   ")
                                        }
                                    })
                                    .text_xs()
                                    .font_family(crate::ui::widgets::MONO_FAMILY)
                                    .tabular_nums()
                                    .text_color(move || rgb(muted.get())),
                                ),
                        ),
                )
                .child(info_table(
                    "采样通道",
                    vec![
                        (
                            "pipe3",
                            format!(
                                "U/V/W 三相电流 · int16 ADC × 6 · 增益 {:.3} V/A",
                                uvw_gain.get()
                            ),
                        ),
                        ("pipe4", "Id/Iq 电流 · 小端 float32 × 2".to_owned()),
                        ("pipe5", "Vd/Vq 电压 · 小端 float32 × 2".to_owned()),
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
