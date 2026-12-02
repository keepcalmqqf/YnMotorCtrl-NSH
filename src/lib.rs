//! The NSH implementation of the YnMotorCtrl host prototype.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nsh_base::{SelectItem, button};
use nsh_core::desktop::{WindowAttributes, WindowKind};
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

mod config;
mod log_view;
mod protocol;
mod theme;
mod theme_test;
mod transport;

use config::AppSettings;
use protocol::{LinkState, MotorCommand, SampleKind, SerialProtocol};
use transport::{SerialDevice, SerialTransportHandle};

const PROTOCOL_PIPES: &str = "pipe0 / pipe3 / pipe4 / pipe5";
const CHANNEL_COLORS: [u32; 3] = [0x2563eb, 0x16a34a, 0xf97316];
const CHANNEL_COLORS_DARK: [u32; 3] = [0x60a5fa, 0x4ade80, 0xfb923c];
const UI_TICK: Duration = Duration::from_millis(50);
const SCAN_FEEDBACK_DELAY: Duration = Duration::from_millis(400);

fn channel_colors(dark: bool) -> [u32; 3] {
    if dark {
        CHANNEL_COLORS_DARK
    } else {
        CHANNEL_COLORS
    }
}

fn clock_text() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!(
        "[{:02}:{:02}:{:02}]",
        (seconds / 3600) % 24,
        (seconds / 60) % 60,
        seconds % 60
    )
}

fn save_all(
    theme_mode: Signal<config::ThemeMode>,
    baud: Signal<u32>,
    sample_window: Signal<u32>,
    speed: Signal<f64>,
    uvw_gain: Signal<f32>,
    log_timestamp: Signal<bool>,
    log_font_scale: Signal<f32>,
) {
    AppSettings {
        theme: theme_mode.get(),
        baud: baud.get(),
        sample_window: sample_window.get(),
        speed: speed.get(),
        uvw_gain: uvw_gain.get(),
        log_timestamp: log_timestamp.get(),
        log_font_scale: log_font_scale.get(),
    }
    .save();
}

#[derive(Clone, Copy)]
struct WaveStats {
    min: f32,
    max: f32,
    mean: f32,
    count: usize,
}

fn wave_stats(samples: &[f32]) -> WaveStats {
    if samples.is_empty() {
        return WaveStats {
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            count: 0,
        };
    }
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    let mut sum = 0.0_f64;
    for value in samples.iter().copied().filter(|value| value.is_finite()) {
        min = min.min(value);
        max = max.max(value);
        sum += value as f64;
    }
    if min == f32::INFINITY {
        min = 0.0;
        max = 0.0;
    }
    WaveStats {
        min,
        max,
        mean: (sum / samples.len() as f64) as f32,
        count: samples.len(),
    }
}

fn sample_series(
    tab: MonitorTab,
    index: usize,
    samples3: &[[f32; 3]],
    samples2: &[[f32; 2]],
    window: usize,
) -> Vec<f32> {
    let recent3 = &samples3[samples3.len().saturating_sub(window)..];
    let recent2 = &samples2[samples2.len().saturating_sub(window)..];
    match tab {
        MonitorTab::Uvw => recent3.iter().map(|sample| sample[index]).collect(),
        MonitorTab::IdIq | MonitorTab::VdVq => recent2.iter().map(|sample| sample[index]).collect(),
    }
}

fn wave_extent(series: &[&[f32]]) -> f32 {
    series
        .iter()
        .flat_map(|values| values.iter())
        .copied()
        .filter(|value| value.is_finite())
        .fold(0.0_f32, |max, value| max.max(value.abs()))
        .max(1e-6)
}

fn protocol_summary() -> Vec<(&'static str, String)> {
    vec![
        (
            "帧头 / 帧尾",
            format!(
                "0x{:02X} / 0x{:02X}",
                protocol::FRAME_HEADER,
                protocol::FRAME_TAIL
            ),
        ),
        ("CRC8", "poly 0x07，初值 0x00".to_owned()),
        (
            "心跳",
            format!(
                "{}ms 请求，{}ms 超时",
                protocol::HEARTBEAT_INTERVAL.as_millis(),
                protocol::LINK_TIMEOUT.as_millis()
            ),
        ),
        ("接收管道", PROTOCOL_PIPES.to_owned()),
    ]
}

fn reactive_color(dark: Memo<bool>, select: fn(theme::Palette) -> u32) -> Memo<u32> {
    let dark = dark.clone();
    computed(move || select(theme::palette(dark.get())))
}

fn card_surface(dark: Memo<bool>) -> View {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    view()
        .p_5()
        .rounded(px(16.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
}

fn icon_tile(glyph: &'static str, dark: Memo<bool>) -> View {
    let soft = reactive_color(dark.clone(), |palette| palette.accent_soft);
    view()
        .size(px(42.0))
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .bg(move || rgb(soft.get()))
        .child(
            text_element(glyph, dark)
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD),
        )
}

fn text_element(glyph: &'static str, dark: Memo<bool>) -> Text {
    let text_color = reactive_color(dark, |palette| palette.accent_soft_text);
    text(glyph).text_color(move || rgb(text_color.get()))
}

fn divider(dark: Memo<bool>) -> View {
    let border = reactive_color(dark, |palette| palette.card_border);
    view().h(px(1.0)).w_full().bg(move || rgb(border.get()))
}

fn baud_select(
    baud: Signal<u32>,
    card: Memo<u32>,
    card_border: Memo<u32>,
    muted: Memo<u32>,
    accent: Memo<u32>,
    on_change: impl Fn(u32) + Clone + 'static,
) -> impl IntoElement {
    let items: Vec<SelectItem> = config::BAUD_RATES
        .into_iter()
        .map(|rate| SelectItem::new(rate.to_string(), format!("{rate} bps")))
        .collect();
    let value = {
        let baud = baud.clone();
        move || Some(SharedString::from(baud.get().to_string()))
    };
    let trigger_bg = card.clone();
    let trigger_border = card_border.clone();
    let popup_bg = card.clone();
    let popup_border = card_border.clone();
    let row_text = muted.clone();
    nsh_base::select()
        .items(items)
        .value(value)
        .accessibility_label("波特率")
        .trigger(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_2()
                .rounded(px(10.0))
                .bg(move || rgb(trigger_bg.get()))
                .border_1()
                .border_color(move || rgb(trigger_border.get()))
                .child(
                    text(move || format!("{} bps", baud.get()))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    text("▾")
                        .text_sm()
                        .text_color(move || rgb(muted.get())),
                ),
        )
        .popup_style(move |style: StyleRefinement| {
            style
                .bg(move || rgb(popup_bg.get()))
                .border_1()
                .border_color(move || rgb(popup_border.get()))
                .rounded(px(12.0))
                .p_1()
        })
        .item_style(move |style: StyleRefinement| {
            style
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .text_sm()
                .text_color(move || rgb(row_text.get()))
                .selected(|style| style.text_color(move || rgb(accent.get())))
        })
        .on_change(move |selected: &Option<SharedString>| {
            if let Some(rate) = selected
                .as_ref()
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|rate| config::BAUD_RATES.contains(rate))
            {
                on_change(rate);
            }
        })
        .w(px(180.0))
}

fn kv_row(label: &'static str, value: impl IntoReactive<SharedString>, dark: Memo<bool>) -> View {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .py_2()
        .child(text(label).text_sm().text_color(move || rgb(muted.get())))
        .child(text(value).text_sm().font_weight(FontWeight::MEDIUM))
}

fn value_slider(
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    dark: Memo<bool>,
    on_change: impl Fn(f64) + 'static,
) -> impl IntoElement {
    let rail = reactive_color(dark.clone(), |palette| palette.secondary_button_hover);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let thumb_border = reactive_color(dark, |palette| palette.card);
    nsh_base::slider()
        .value(move || Some(nsh_base::SliderValue::Single(value())))
        .min(min)
        .max(max)
        .step(step)
        .track_style(|style| style.h(px(28.0)).justify_center())
        .indicator_style({
            let rail = rail.clone();
            move |style| {
                let rail = rail.clone();
                style.h(px(6.0)).rounded_full().bg(move || rgb(rail.get()))
            }
        })
        .range_style({
            let accent = accent.clone();
            move |style| {
                let accent = accent.clone();
                style.h_full().rounded_full().bg(move || rgb(accent.get()))
            }
        })
        .thumb_style({
            let accent = accent.clone();
            let thumb_border = thumb_border.clone();
            move |style| {
                let accent = accent.clone();
                let thumb_border = thumb_border.clone();
                style
                    .size(px(18.0))
                    .rounded_full()
                    .bg(move || rgb(accent.get()))
                    .border_2()
                    .border_color(move || rgb(thumb_border.get()))
            }
        })
        .on_change(move |value: &nsh_base::SliderValue| on_change(value.start()))
}

#[native_module("ynmotorctrl-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Device,
    Control,
    Monitor,
    Log,
    Settings,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Self::Device => "设备",
            Self::Control => "控制",
            Self::Monitor => "监控",
            Self::Log => "日志",
            Self::Settings => "设置",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Device => "◉",
            Self::Control => "⌁",
            Self::Monitor => "∿",
            Self::Log => "≡",
            Self::Settings => "⚙",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MonitorTab {
    Uvw,
    IdIq,
    VdVq,
}

impl MonitorTab {
    fn label(self) -> &'static str {
        match self {
            Self::Uvw => "UVW 电流",
            Self::IdIq => "Id / Iq",
            Self::VdVq => "Vd / Vq",
        }
    }

    fn channels(self) -> [&'static str; 3] {
        match self {
            Self::Uvw => ["U 相", "V 相", "W 相"],
            Self::IdIq => ["Id", "Iq", ""],
            Self::VdVq => ["Vd", "Vq", ""],
        }
    }
}

const PAGES: [Page; 5] = [
    Page::Device,
    Page::Control,
    Page::Monitor,
    Page::Log,
    Page::Settings,
];

#[component]
/// The app's root view: the motor control and monitoring UI.
pub fn App() -> impl IntoElement {
    let settings = config::AppSettings::load();
    let page = signal(Page::Device);
    let connected = signal(false);
    let link_online = signal(false);
    let connected_port = signal(String::new());
    let scanning = signal(false);
    let port_path = signal(String::new());
    let devices_scanned = signal(false);
    let devices: Signal<Vec<SerialDevice>> = signal(Vec::new());
    let sampling = signal(false);
    let motor_running = signal(false);
    let command_pending = signal(false);
    let pending_running: Signal<Option<bool>> = signal(None);
    let logs_paused = signal(false);
    let log_timestamp = signal(settings.log_timestamp);
    let log_font_scale = signal(settings.log_font_scale);
    let theme_mode = signal(settings.theme);
    let speed = signal(settings.speed);
    let uvw_gain = signal(settings.uvw_gain);
    let baud = signal(settings.baud);
    let sample_window = signal(settings.sample_window);
    let message = signal("等待连接串口设备".to_owned());
    let transport: Signal<Option<Arc<SerialTransportHandle>>> = signal(None);
    let protocol = Arc::new(Mutex::new(SerialProtocol::new()));
    let dark = computed(move || theme_test::use_dark(nsh_core::element::dark(), theme_mode.get()));
    effect({
        let theme_mode = theme_mode.clone();
        let protocol = protocol.clone();
        let uvw_gain = uvw_gain.clone();
        move || {
            set_color_scheme(match theme_mode.get() {
                config::ThemeMode::System => Appearance::System,
                config::ThemeMode::Light => Appearance::Light,
                config::ThemeMode::Dark => Appearance::Dark,
            });
            protocol.lock().unwrap().set_uvw_gain(uvw_gain.get());
        }
    });
    let uvw: Signal<Vec<[f32; 3]>> = signal(Vec::new());
    let id_iq: Signal<Vec<[f32; 2]>> = signal(Vec::new());
    let vd_vq: Signal<Vec<[f32; 2]>> = signal(Vec::new());
    let logs = signal(vec![
        format!("{} 系统启动完成", clock_text()),
        format!("{} 协议栈已就绪，CRC8 poly=0x07", clock_text()),
        format!("{} 已注册 {PROTOCOL_PIPES}", clock_text()),
    ]);
    set_interval(UI_TICK, {
        let protocol = protocol.clone();
        let transport = transport.clone();
        let logs = logs.clone();
        let logs_paused = logs_paused.clone();
        let connected = connected.clone();
        let link_online = link_online.clone();
        let command_pending = command_pending.clone();
        let pending_running = pending_running.clone();
        let message = message.clone();
        move || {
            let events = protocol.lock().unwrap().tick();
            for event in events {
                match event {
                    protocol::ProtocolEvent::Outbound(bytes) => {
                        if let Some(handle) = transport.get() {
                            let _ = handle.send(&bytes);
                        }
                    }
                    protocol::ProtocolEvent::CommandTimeout => {
                        if command_pending.get() {
                            command_pending.set(false);
                            pending_running.set(None);
                            message.set(format!(
                                "未收到下位机控制应答（{}ms）",
                                protocol::COMMAND_TIMEOUT.as_millis()
                            ));
                        }
                    }
                    protocol::ProtocolEvent::Error(error) => {
                        if !logs_paused.get() {
                            logs.update(|items| {
                                items.push(format!("{} [协议] {error}", clock_text()));
                                trim(items, config::LOG_LIMIT);
                            });
                        }
                    }
                    protocol::ProtocolEvent::LinkState(state) => {
                        let online = state == LinkState::Online;
                        link_online.set(online);
                        if !online && connected.get() {
                            command_pending.set(false);
                            pending_running.set(None);
                            message.set("链路超时，请检查下位机或重新连接".to_owned());
                        }
                    }
                    _ => {}
                }
            }
        }
    });
    spawn({
        let devices = devices.clone();
        let port_path = port_path.clone();
        let message = message.clone();
        async move {
            match run_on_main_thread(transport::list_devices).await {
                Ok(Ok(found)) => {
                    if let Some(first) = found.first() {
                        port_path.set(first.path.clone());
                    }
                    devices.set(found);
                }
                Ok(Err(error)) => message.set(format!("串口枚举失败：{error}")),
                Err(error) => message.set(format!("串口枚举失败：{error}")),
            }
        }
    });

    let connect = {
        let connected = connected.clone();
        let link_online = link_online.clone();
        let scanning = scanning.clone();
        let message = message.clone();
        let logs = logs.clone();
        let transport = transport.clone();
        let protocol = protocol.clone();
        let logs_paused = logs_paused.clone();
        let sampling = sampling.clone();
        let uvw = uvw.clone();
        let id_iq = id_iq.clone();
        let vd_vq = vd_vq.clone();
        let port_path = port_path.clone();
        let baud = baud.clone();
        let sample_window = sample_window.clone();
        let speed = speed.clone();
        let uvw_gain = uvw_gain.clone();
        let log_timestamp = log_timestamp.clone();
        let log_font_scale = log_font_scale.clone();
        let theme_mode = theme_mode.clone();
        let motor_running = motor_running.clone();
        let command_pending = command_pending.clone();
        let pending_running = pending_running.clone();
        move || {
            save_all(
                theme_mode.clone(),
                baud.clone(),
                sample_window.clone(),
                speed.clone(),
                uvw_gain.clone(),
                log_timestamp.clone(),
                log_font_scale.clone(),
            );
            if port_path.get().is_empty() {
                message.set("请先扫描并选择一个串口设备".to_owned());
                return;
            }
            let port_path = port_path.get();
            match transport::open(&port_path, baud.get()) {
                Ok(handle) => {
                    let log_sink = logs.clone();
                    let protocol_reader = protocol.clone();
                    protocol_reader.lock().unwrap().mark_connected();
                    let outbound = Arc::new(handle);
                    let listener = outbound.clone();
                    let responder = outbound.clone();
                    let running_sink = motor_running.clone();
                    let command_sink = command_pending.clone();
                    let pending_sink = pending_running.clone();
                    let message_sink = message.clone();
                    let sampling_sink = sampling.clone();
                    let window_sink = sample_window.clone();
                    let link_sink = link_online.clone();
                    listener.on_data(move |bytes| {
                        let mut decoder = protocol_reader.lock().unwrap();
                        let events = decoder.feed(bytes);
                        drop(decoder);
                        for event in events {
                            match event {
                                protocol::ProtocolEvent::Log(line) => {
                                    if !logs_paused.get() {
                                        log_sink.update(|items| {
                                            items.push(format!("{} {line}", clock_text()));
                                            trim(items, config::LOG_LIMIT);
                                        });
                                    }
                                }
                                protocol::ProtocolEvent::Sample(kind, values) => {
                                    if !sampling_sink.get() {
                                        continue;
                                    }
                                    let limit = window_sink.get() as usize;
                                    match kind {
                                        SampleKind::Uvw => {
                                            if values.len() >= 3 {
                                                uvw.update(|items| {
                                                    items.push([values[0], values[1], values[2]]);
                                                    trim(items, limit);
                                                });
                                            }
                                        }
                                        SampleKind::IdIq => {
                                            if values.len() >= 2 {
                                                id_iq.update(|items| {
                                                    items.push([values[0], values[1]]);
                                                    trim(items, limit);
                                                });
                                            }
                                        }
                                        SampleKind::VdVq => {
                                            if values.len() >= 2 {
                                                vd_vq.update(|items| {
                                                    items.push([values[0], values[1]]);
                                                    trim(items, limit);
                                                });
                                            }
                                        }
                                    }
                                }
                                protocol::ProtocolEvent::Traffic => {}
                                protocol::ProtocolEvent::Outbound(bytes) => {
                                    let _ = responder.send(&bytes);
                                }
                                protocol::ProtocolEvent::CommandAck { accepted } => {
                                    if command_sink.get() {
                                        command_sink.set(false);
                                        if accepted {
                                            if let Some(target) = pending_sink.get() {
                                                running_sink.set(target);
                                                message_sink.set(if target {
                                                    "下位机已确认启动".to_owned()
                                                } else {
                                                    "下位机已确认停止".to_owned()
                                                });
                                            }
                                        } else {
                                            message_sink.set("下位机拒绝执行控制命令".to_owned());
                                        }
                                        pending_sink.set(None);
                                    }
                                }
                                protocol::ProtocolEvent::Error(error) => {
                                    if !logs_paused.get() {
                                        log_sink.update(|items| {
                                            items.push(format!("{} [协议] {error}", clock_text()));
                                            trim(items, config::LOG_LIMIT);
                                        });
                                    }
                                }
                                protocol::ProtocolEvent::LinkState(state) => {
                                    link_sink.set(state == LinkState::Online);
                                }
                                _ => {}
                            }
                        }
                    });
                    transport.set(Some(outbound));
                    connected.set(true);
                    link_online.set(true);
                    connected_port.set(port_path.clone());
                    scanning.set(false);
                    message.set(format!("设备已连接：{}", port_path));
                    logs.update(|items| {
                        items.push(format!(
                            "{} 串口链路建立：{port_path} · {} · {} · {}",
                            clock_text(),
                            baud.get(),
                            transport::SERIAL_FRAME,
                            transport::FLOW_CONTROL,
                        ));
                        trim(items, config::LOG_LIMIT);
                    });
                }
                Err(error) => {
                    connected.set(false);
                    message.set(format!("连接失败：{}", error));
                }
            }
        }
    };

    let disconnect = {
        let connected = connected.clone();
        let link_online = link_online.clone();
        let sampling = sampling.clone();
        let motor_running = motor_running.clone();
        let command_pending = command_pending.clone();
        let pending_running = pending_running.clone();
        let message = message.clone();
        let transport = transport.clone();
        let protocol = protocol.clone();
        let baud = baud.clone();
        let sample_window = sample_window.clone();
        let speed = speed.clone();
        let uvw_gain = uvw_gain.clone();
        let log_timestamp = log_timestamp.clone();
        let log_font_scale = log_font_scale.clone();
        let theme_mode = theme_mode.clone();
        move || {
            if let Some(handle) = transport.get() {
                handle.close();
            }
            protocol.lock().unwrap().mark_disconnected();
            save_all(
                theme_mode.clone(),
                baud.clone(),
                sample_window.clone(),
                speed.clone(),
                uvw_gain.clone(),
                log_timestamp.clone(),
                log_font_scale.clone(),
            );
            transport.set(None);
            connected.set(false);
            link_online.set(false);
            connected_port.set(String::new());
            sampling.set(false);
            motor_running.set(false);
            command_pending.set(false);
            pending_running.set(None);
            uvw.set(Vec::new());
            id_iq.set(Vec::new());
            vd_vq.set(Vec::new());
            message.set("设备已断开".to_owned());
        }
    };

    let scan = {
        let scanning = scanning.clone();
        let message = message.clone();
        let devices_scanned = devices_scanned.clone();
        let devices = devices.clone();
        let port_path = port_path.clone();
        let connected = connected.clone();
        move || {
            scanning.set(true);
            message.set("正在扫描串口设备…".to_owned());
            set_timeout(SCAN_FEEDBACK_DELAY, {
                let scanning = scanning.clone();
                let message = message.clone();
                let devices_scanned = devices_scanned.clone();
                let devices = devices.clone();
                let port_path = port_path.clone();
                let connected = connected.clone();
                move || {
                    scanning.set(false);
                    devices_scanned.set(true);
                    spawn(async move {
                        match run_on_main_thread(transport::list_devices).await {
                            Ok(Ok(found)) => {
                                let count = found.len();
                                if let Some(first) = found.first() {
                                    if port_path.get().is_empty()
                                        || !found.iter().any(|item| item.path == port_path.get())
                                    {
                                        port_path.set(first.path.clone());
                                    }
                                } else if !connected.get() {
                                    port_path.set(String::new());
                                }
                                devices.set(found);
                                if count == 0 {
                                    message.set("未发现串口设备，请检查连接".to_owned());
                                } else {
                                    message.set(format!("发现 {count} 个真实串口设备"));
                                }
                            }
                            Ok(Err(error)) => message.set(format!("扫描失败：{error}")),
                            Err(error) => message.set(format!("扫描失败：{error}")),
                        }
                    });
                }
            });
        }
    };

    let start_stop_motor = {
        let connected = connected.clone();
        let motor_running = motor_running.clone();
        let command_pending = command_pending.clone();
        let pending_running = pending_running.clone();
        let speed = speed.clone();
        let message = message.clone();
        let transport = transport.clone();
        let protocol = protocol.clone();
        move || {
            if !connected.get() {
                message.set("请先连接设备".to_owned());
                return;
            }
            if command_pending.get() {
                message.set("上一条控制命令仍在等待下位机确认".to_owned());
                return;
            }
            let target_running = !motor_running.get();
            let frame = {
                let mut protocol = protocol.lock().unwrap();
                if target_running {
                    protocol.send_command(MotorCommand::Start(speed.get() as u16))
                } else {
                    protocol.send_command(MotorCommand::Stop)
                }
            };
            command_pending.set(true);
            pending_running.set(Some(target_running));
            let Some(handle) = transport.get() else {
                protocol.lock().unwrap().cancel_command();
                command_pending.set(false);
                pending_running.set(None);
                message.set("串口未就绪，请重新连接设备".to_owned());
                return;
            };
            if let Err(error) = handle.send(&frame) {
                protocol.lock().unwrap().cancel_command();
                command_pending.set(false);
                pending_running.set(None);
                message.set(format!("控制命令发送失败：{error}"));
                return;
            }
            if target_running {
                message.set(format!(
                    "启动命令已发送，等待下位机确认（目标 {} rpm）",
                    speed.get() as u32
                ));
            } else {
                message.set("停止命令已发送，等待下位机确认".to_owned());
            }
        }
    };

    let toggle_sampling = {
        let connected = connected.clone();
        let sampling = sampling.clone();
        let message = message.clone();
        move || {
            if !connected.get() {
                message.set("请先连接设备".to_owned());
                return;
            }
            if sampling.get() {
                sampling.set(false);
                message.set("采样已停止".to_owned());
            } else {
                sampling.set(true);
                message.set(format!("采样中：{PROTOCOL_PIPES}"));
            }
        }
    };

    let persist_display = {
        let theme_mode = theme_mode.clone();
        let baud = baud.clone();
        let sample_window = sample_window.clone();
        let speed = speed.clone();
        let uvw_gain = uvw_gain.clone();
        let log_timestamp = log_timestamp.clone();
        let log_font_scale = log_font_scale.clone();
        move || {
            save_all(
                theme_mode.clone(),
                baud.clone(),
                sample_window.clone(),
                speed.clone(),
                uvw_gain.clone(),
                log_timestamp.clone(),
                log_font_scale.clone(),
            );
        }
    };

    let toggle_logs = {
        let logs_paused = logs_paused.clone();
        let message = message.clone();
        move || {
            if logs_paused.get() {
                logs_paused.set(false);
                message.set("日志继续显示".to_owned());
            } else {
                logs_paused.set(true);
                message.set("日志已暂停".to_owned());
            }
        }
    };

    let clear_logs = {
        let logs = logs.clone();
        let message = message.clone();
        move || {
            logs.set(Vec::new());
            message.set("日志已清空".to_owned());
        }
    };

    let mut window_attributes = WindowAttributes::for_kind(WindowKind::Normal);
    window_attributes.min_size = Some(Some(size(px(920.0), px(640.0))));
    app_window()
        .id("main")
        .default_size(size(px(1180.0), px(780.0)))
        .attributes(window_attributes)
        .content({
            let page = page.clone();
            let connected = connected.clone();
            let link_online = link_online.clone();
            let scanning = scanning.clone();
            let port_path = port_path.clone();
            let connected_port = connected_port.clone();
            let devices_scanned = devices_scanned.clone();
            let devices = devices.clone();
            let sampling = sampling.clone();
            let motor_running = motor_running.clone();
            let logs_paused = logs_paused.clone();
            let theme_mode = theme_mode.clone();
            let dark = dark.clone();
            let speed = speed.clone();
            let uvw_gain = uvw_gain.clone();
            let baud = baud.clone();
            let sample_window = sample_window.clone();
            let message = message.clone();
            let logs = logs.clone();
            let uvw = uvw.clone();
            let id_iq = id_iq.clone();
            let vd_vq = vd_vq.clone();
            let connect = connect.clone();
            let disconnect = disconnect.clone();
            let scan = scan.clone();
            let start_stop_motor = start_stop_motor.clone();
            let toggle_sampling = toggle_sampling.clone();
            let persist_display = persist_display.clone();
            let toggle_logs = toggle_logs.clone();
            let clear_logs = clear_logs.clone();
            move || {
                view()
                    .flex_1()
                    .flex_row()
                    .bg(move || rgb(theme::palette(dark.get()).app_background))
                    .text_color(move || rgb(theme::palette(dark.get()).foreground))
                    .child(sidebar(
                        page.clone(),
                        connected.clone(),
                        link_online.clone(),
                        dark.clone(),
                    ))
                    .child(
                        view()
                            .flex_1()
                            .flex_col()
                            .child(top_bar(
                                page.clone(),
                                connected.clone(),
                                link_online.clone(),
                                message.clone(),
                                dark.clone(),
                            ))
                            .child(view().flex_1().p_5().child(dynamic({
                                let page = page.clone();
                                let connected = connected.clone();
                                let scanning = scanning.clone();
                                let port_path = port_path.clone();
                                let connected_port = connected_port.clone();
                                let devices_scanned = devices_scanned.clone();
                                let devices = devices.clone();
                                let baud = baud.clone();
                                let connect = connect.clone();
                                let disconnect = disconnect.clone();
                                let scan = scan.clone();
                                let motor_running = motor_running.clone();
                                let speed = speed.clone();
                                let start_stop_motor = start_stop_motor.clone();
                                let sampling = sampling.clone();
                                let sample_window = sample_window.clone();
                                let uvw = uvw.clone();
                                let id_iq = id_iq.clone();
                                let vd_vq = vd_vq.clone();
                                let uvw_gain = uvw_gain.clone();
                                let toggle_sampling = toggle_sampling.clone();
                                let logs = logs.clone();
                                let logs_paused = logs_paused.clone();
                                let log_timestamp = log_timestamp.clone();
                                let log_font_scale = log_font_scale.clone();
                                let persist_display = persist_display.clone();
                                let toggle_logs = toggle_logs.clone();
                                let clear_logs = clear_logs.clone();
                                let theme_mode = theme_mode.clone();
                                let dark = dark.clone();
                                move || match page.get() {
                                    Page::Device => device_page(
                                        connected.clone(),
                                        scanning.clone(),
                                        port_path.clone(),
                                        connected_port.clone(),
                                        devices_scanned.clone(),
                                        devices.clone(),
                                        baud.clone(),
                                        dark.clone(),
                                        connect.clone(),
                                        disconnect.clone(),
                                        scan.clone(),
                                        persist_display.clone(),
                                    )
                                    .into_element(),
                                    Page::Control => control_page(
                                        connected.clone(),
                                        motor_running.clone(),
                                        command_pending.clone(),
                                        speed.clone(),
                                        persist_display.clone(),
                                        dark.clone(),
                                        start_stop_motor.clone(),
                                    )
                                    .into_element(),
                                    Page::Monitor => monitor_page(
                                        connected.clone(),
                                        sampling.clone(),
                                        sample_window.clone(),
                                        uvw.clone(),
                                        id_iq.clone(),
                                        vd_vq.clone(),
                                        uvw_gain.clone(),
                                        toggle_sampling.clone(),
                                        dark.clone(),
                                    )
                                    .into_element(),
                                    Page::Log => log_page(
                                        logs.clone(),
                                        logs_paused.clone(),
                                        log_timestamp.clone(),
                                        log_font_scale.clone(),
                                        persist_display.clone(),
                                        dark.clone(),
                                        toggle_logs.clone(),
                                        clear_logs.clone(),
                                    )
                                    .into_element(),
                                    Page::Settings => settings_page(
                                        theme_mode.clone(),
                                        baud.clone(),
                                        sample_window.clone(),
                                        speed.clone(),
                                        uvw_gain.clone(),
                                        log_timestamp.clone(),
                                        log_font_scale.clone(),
                                        connected.clone(),
                                        toggle_sampling.clone(),
                                    )
                                    .into_element(),
                                }
                            }))),
                    )
            }
        })
}

fn sidebar(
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
                        .size(px(40.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg(move || rgb(accent.get()))
                        .child(
                            text("M")
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || rgb(on_accent.get())),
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
                            .child(text(item.icon()).text_base().text_color(move || {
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

fn top_bar(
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

fn small_badge(
    label: impl Fn() -> &'static str + 'static,
    ok: impl Fn() -> bool + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .rounded_full()
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .child(view().size(px(6.0)).rounded_full().bg(move || {
            if ok() {
                rgb(success.get())
            } else {
                rgb(subtle.get())
            }
        }))
        .child(text(label).text_xs().text_color(move || rgb(muted.get())))
}

fn device_page(
    connected: Signal<bool>,
    scanning: Signal<bool>,
    port_path: Signal<String>,
    connected_port: Signal<String>,
    devices_scanned: Signal<bool>,
    devices: Signal<Vec<SerialDevice>>,
    baud: Signal<u32>,
    dark: Memo<bool>,
    connect: impl Fn() + Clone + 'static,
    disconnect: impl Fn() + Clone + 'static,
    scan: impl Fn() + Clone + 'static,
    persist_display: impl Fn() + Clone + 'static,
) -> AnyElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let on_accent = reactive_color(dark.clone(), |palette| palette.on_accent);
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
                                .child(text("串口设备").text_xl().font_weight(FontWeight::BOLD))
                                .child(
                                    text(move || {
                                        format!(
                                            "{} · {} bps · {} · {}",
                                            if devices_scanned.get() {
                                                "扫描完成"
                                            } else {
                                                "尚未扫描"
                                            },
                                            baud.get(),
                                            transport::SERIAL_FRAME,
                                            transport::FLOW_CONTROL,
                                        )
                                    })
                                    .text_sm()
                                    .text_color(rgb(muted.get())),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(
                                    text("波特率")
                                        .text_sm()
                                        .text_color(move || rgb(muted.get())),
                                )
                                .child(baud_select(
                                    baud.clone(),
                                    card.clone(),
                                    card_border.clone(),
                                    muted.clone(),
                                    accent.clone(),
                                    {
                                        let baud = baud.clone();
                                        let persist_display = persist_display.clone();
                                        move |rate| {
                                            baud.set(rate);
                                            persist_display();
                                        }
                                    },
                                ))
                                .child(
                                    button()
                                        .on_press(scan.clone())
                                        .px_4()
                                        .py_2()
                                        .rounded(px(10.0))
                                        .bg(move || rgb(accent.get()))
                                        .active(|style| style.opacity(0.7))
                                        .child(
                                            text(move || {
                                                if scanning.get() {
                                                    "扫描中…"
                                                } else {
                                                    "扫描设备"
                                                }
                                            })
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || rgb(on_accent.get())),
                                        ),
                                ),
                        ),
                )
                .child(dynamic({
                    let devices = devices.clone();
                    let connected = connected.clone();
                    let port_path = port_path.clone();
                    let connected_port = connected_port.clone();
                    let connect = connect.clone();
                    let disconnect = disconnect.clone();
                    move || {
                        let devices = devices.get();
                        if devices.is_empty() {
                            return view()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .py_10()
                                .rounded(px(16.0))
                                .bg(move || rgb(card.get()))
                                .border_1()
                                .border_color(move || rgb(card_border.get()))
                                .child(icon_tile("◉", dark.clone()))
                                .child(
                                    text("尚未发现串口设备")
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(
                                    text("请插入设备后点击“扫描设备”重新读取")
                                        .text_sm()
                                        .text_color(move || rgb(muted.get())),
                                )
                                .into_element();
                        }
                        view()
                            .flex_col()
                            .gap_2()
                            .children(devices.into_iter().map({
                                let connected = connected.clone();
                                let port_path = port_path.clone();
                                let connected_port = connected_port.clone();
                                let connect = connect.clone();
                                let disconnect = disconnect.clone();
                                move |device| {
                                    let path = device.path;
                                    let kind = if device.description.starts_with("Bluetooth") {
                                        "BT"
                                    } else if device.description.starts_with("PCI") {
                                        "PCI"
                                    } else if device.description.starts_with("USB") {
                                        "USB"
                                    } else {
                                        "COM"
                                    };
                                    device_card(
                                        device.name,
                                        path,
                                        device.description,
                                        kind,
                                        connected.clone(),
                                        connected_port.clone(),
                                        port_path.clone(),
                                        connect.clone(),
                                        disconnect.clone(),
                                        dark.clone(),
                                    )
                                }
                            }))
                            .into_element()
                    }
                }))
        )
        .into_element()
}

fn disconnect_label(path: &str, connected: bool, connected_port: &str) -> &'static str {
    if connected && connected_port == path {
        "断开"
    } else {
        "连接"
    }
}

fn press_device_action(
    path: &str,
    port_path: Signal<String>,
    connected: Signal<bool>,
    connected_port: Signal<String>,
    connect: impl Fn(),
    disconnect: impl Fn(),
) {
    if connected.get() && connected_port.get() == path {
        disconnect();
    } else {
        port_path.set(path.to_owned());
        connect();
    }
}

fn device_card(
    name: String,
    path: String,
    description: String,
    kind: &'static str,
    connected: Signal<bool>,
    connected_port: Signal<String>,
    port_path: Signal<String>,
    connect: impl Fn() + Clone + 'static,
    disconnect: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let name_for_text = name.clone();
    let path_for_text = path.clone();
    let description_for_text = description.clone();
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let on_accent = reactive_color(dark.clone(), |palette| palette.on_accent);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let secondary_button = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let secondary_button_text =
        reactive_color(dark.clone(), |palette| palette.secondary_button_text);
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .p_4()
        .rounded(px(16.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color({
            let path = path.clone();
            let port_path = port_path.clone();
            move || {
                if port_path.get() == path {
                    rgb(accent.get())
                } else {
                    rgb(card_border.get())
                }
            }
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_4()
                .flex_1()
                .child(
                    view()
                        .size(px(42.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg({
                            let accent = accent.clone();
                            move || rgb(accent.get()).opacity(0.12)
                        })
                        .child(
                            text(kind)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || rgb(accent.get())),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .overflow_hidden()
                        .child(
                            text(name_for_text)
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate(),
                        )
                        .child(
                            text(path_for_text)
                                .text_sm()
                                .truncate()
                                .text_color(move || rgb(muted.get())),
                        )
                        .child(
                            text(description_for_text)
                                .text_xs()
                                .truncate()
                                .text_color(move || rgb(subtle.get())),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(view().size(px(6.0)).rounded_full().bg({
                            let path = path.clone();
                            move || {
                                if connected.get() && connected_port.get() == path {
                                    rgb(success.get())
                                } else {
                                    rgb(subtle.get())
                                }
                            }
                        }))
                        .child(
                            text({
                                let path = path.clone();
                                move || {
                                    if connected.get() && connected_port.get() == path {
                                        "已连接"
                                    } else if port_path.get() == path {
                                        "已选择"
                                    } else {
                                        ""
                                    }
                                }
                            })
                            .text_xs()
                            .text_color(move || rgb(muted.get())),
                        ),
                )
                .child(
                    button()
                        .on_press({
                            let path = path.clone();
                            let port_path = port_path.clone();
                            let connect = connect.clone();
                            let disconnect = disconnect.clone();
                            move || {
                                press_device_action(
                                    &path,
                                    port_path.clone(),
                                    connected.clone(),
                                    connected_port.clone(),
                                    connect.clone(),
                                    disconnect.clone(),
                                );
                            }
                        })
                        .px_4()
                        .py_2()
                        .rounded(px(9.0))
                        .bg({
                            let path = path.clone();
                            move || {
                                if connected.get() && connected_port.get() == path {
                                    rgb(secondary_button.get())
                                } else {
                                    rgb(accent.get())
                                }
                            }
                        })
                        .active(|style| style.opacity(0.8))
                        .child(
                            text({
                                let path = path.clone();
                                move || {
                                    disconnect_label(&path, connected.get(), &connected_port.get())
                                }
                            })
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color({
                                let path = path.clone();
                                move || {
                                    if disconnect_label(
                                        &path,
                                        connected.get(),
                                        &connected_port.get(),
                                    ) == "断开"
                                    {
                                        rgb(secondary_button_text.get())
                                    } else {
                                        rgb(on_accent.get())
                                    }
                                }
                            }),
                        ),
                ),
        )
}

fn control_page(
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
                                "启动/停止命令通过 TX 管道 0x{:02X} 下发；收到下位机应答后状态才会更新。",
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

fn status_card(
    title: &'static str,
    value: impl Fn() -> &'static str + 'static,
    active: Signal<bool>,
    dark: Memo<bool>,
) -> impl IntoElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let success = reactive_color(dark.clone(), |palette| palette.success);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    view()
        .flex_1()
        .p_4()
        .rounded(px(14.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(card_border.get()))
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().size(px(7.0)).rounded_full().bg(move || {
                    if active.get() {
                        rgb(success.get())
                    } else {
                        rgb(subtle.get())
                    }
                }))
                .child(text(title).text_sm().text_color(move || rgb(muted.get()))),
        )
        .child(
            text(value)
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || {
                    if active.get() {
                        rgb(success.get())
                    } else {
                        rgb(muted.get())
                    }
                }),
        )
}

fn monitor_page(
    connected: Signal<bool>,
    sampling: Signal<bool>,
    window: Signal<u32>,
    uvw: Signal<Vec<[f32; 3]>>,
    id_iq: Signal<Vec<[f32; 2]>>,
    vd_vq: Signal<Vec<[f32; 2]>>,
    uvw_gain: Signal<f32>,
    toggle_sampling: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> AnyElement {
    let tab = signal(MonitorTab::Uvw);
    let width = signal(0.0_f32);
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
                                            if connected.get() && sampling.get() {
                                                rgb(success.get())
                                            } else {
                                                rgb(subtle.get())
                                            }
                                        }))
                                        .child(
                                            text(move || {
                                                if connected.get() && sampling.get() {
                                                    format!("采样中 · {} 点窗口", window.get())
                                                } else {
                                                    "等待采样".to_owned()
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
                                let uvw = uvw.clone();
                                let id_iq = id_iq.clone();
                                let vd_vq = vd_vq.clone();
                                let window = window.clone();
                                let sampling = sampling.clone();
                                let connected = connected.clone();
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
                                    if !connected.get() || !sampling.get() {
                                        return painter;
                                    }
                                    let (samples3, samples2) = match active {
                                        MonitorTab::Uvw => (uvw.get(), Vec::new()),
                                        MonitorTab::IdIq => (Vec::new(), id_iq.get()),
                                        MonitorTab::VdVq => (Vec::new(), vd_vq.get()),
                                    };
                                    let visible = window.get() as usize;
                                    let active_channels: Vec<usize> = colors
                                        .iter()
                                        .enumerate()
                                        .filter(|(index, _)| !channels[*index].is_empty())
                                        .map(|(index, _)| index)
                                        .collect();
                                    let series: Vec<Vec<f32>> = active_channels
                                        .iter()
                                        .map(|index| {
                                            sample_series(
                                                active, *index, &samples3, &samples2, visible,
                                            )
                                        })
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
                            let channels = tab.get().channels();
                            let uvw = uvw.clone();
                            let id_iq = id_iq.clone();
                            let vd_vq = vd_vq.clone();
                            let window = window.clone();
                            view().flex_row().flex_wrap().gap_3().children(
                                channel_colors(dark.get())
                                    .into_iter()
                                    .enumerate()
                                    .filter_map(|(index, color)| {
                                        let label = channels[index];
                                        if label.is_empty() {
                                            return None;
                                        }
                                        let (samples3, samples2) = match tab.get() {
                                            MonitorTab::Uvw => (uvw.get(), Vec::new()),
                                            MonitorTab::IdIq => (Vec::new(), id_iq.get()),
                                            MonitorTab::VdVq => (Vec::new(), vd_vq.get()),
                                        };
                                        let series = sample_series(
                                            tab.get(),
                                            index,
                                            &samples3,
                                            &samples2,
                                            window.get() as usize,
                                        );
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
                    ],
                    dark.clone(),
                )),
        )
        .into_element()
}

fn legend(label: &'static str, color: u32, dark: Memo<bool>, stats: WaveStats) -> impl IntoElement {
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let canvas = reactive_color(dark.clone(), |palette| palette.canvas);
    let border = reactive_color(dark, |palette| palette.card_border);
    view()
        .flex_1()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded(px(10.0))
        .bg(move || rgb(canvas.get()))
        .border_1()
        .border_color(move || rgb(border.get()))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().size(px(8.0)).rounded_full().bg(rgb(color)))
                .child(text(label).text_xs().text_color(move || rgb(muted.get()))),
        )
        .child(
            text(if stats.count == 0 {
                "--".to_owned()
            } else {
                format!("{:.2}", stats.mean)
            })
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(if stats.count == 0 {
                "暂无采样".to_owned()
            } else {
                format!("范围 {:.2} ~ {:.2}", stats.min, stats.max)
            })
            .text_xs()
            .text_color(move || rgb(subtle.get())),
        )
}

fn log_page(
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

fn small_action(
    label: &'static str,
    on_press: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> impl IntoElement {
    let button_bg = reactive_color(dark.clone(), |palette| palette.secondary_button);
    let button_text = reactive_color(dark.clone(), |palette| palette.secondary_button_text);
    button()
        .on_press(move || on_press())
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .bg(move || rgb(button_bg.get()))
        .active(|style| style.opacity(0.7))
        .child(
            text(label)
                .text_sm()
                .text_color(move || rgb(button_text.get())),
        )
}

fn settings_page(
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

fn info_card(
    title: &'static str,
    rows: Vec<(&'static str, String)>,
    dark: Memo<bool>,
) -> AnyElement {
    let card = reactive_color(dark.clone(), |palette| palette.card);
    let card_border = reactive_color(dark.clone(), |palette| palette.card_border);
    view()
        .flex_col()
        .gap_1()
        .p_5()
        .rounded(px(16.0))
        .bg(move || rgb(card.get()))
        .border_1()
        .border_color(move || rgb(card_border.get()))
        .child(text(title).text_base().font_weight(FontWeight::SEMIBOLD))
        .child(view().h(px(6.0)))
        .children(
            rows.into_iter()
                .map(|(label, value)| kv_row(label, value, dark.clone())),
        )
        .into_element()
}

fn trim<T>(items: &mut Vec<T>, limit: usize) {
    if items.len() > limit {
        let excess = items.len() - limit;
        items.drain(0..excess);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_connected_port_shows_disconnect() {
        assert_eq!(disconnect_label("/dev/cu.one", true, "/dev/cu.one"), "断开");
        assert_eq!(disconnect_label("/dev/cu.two", true, "/dev/cu.one"), "连接");
        assert_eq!(
            disconnect_label("/dev/cu.two", false, "/dev/cu.one"),
            "连接"
        );
    }

    #[test]
    fn connecting_a_port_selects_it_for_that_card() {
        assert_eq!(disconnect_label("/dev/cu.one", true, "/dev/cu.one"), "断开");
        assert_eq!(disconnect_label("/dev/cu.two", true, "/dev/cu.one"), "连接");
        assert_eq!(disconnect_label("/dev/cu.two", false, ""), "连接");
    }

    #[test]
    fn sample_series_uses_only_the_visible_window() {
        let samples = [[1.0; 3], [2.0; 3], [3.0; 3]];
        assert_eq!(
            sample_series(MonitorTab::Uvw, 0, &samples, &[], 2),
            vec![2.0, 3.0]
        );
    }

    #[test]
    fn wave_stats_reports_range_and_mean() {
        let stats = wave_stats(&[-2.0, 0.0, 4.0]);
        assert_eq!(stats.min, -2.0);
        assert_eq!(stats.max, 4.0);
        assert!((stats.mean - 2.0 / 3.0).abs() < f32::EPSILON);
        assert_eq!(stats.count, 3);
    }

    #[test]
    fn wave_extent_is_symmetric_and_nonzero() {
        let a = [-3.0_f32, 1.0];
        let b = [2.0_f32];
        assert_eq!(wave_extent(&[&a, &b]), 3.0);
        assert_eq!(wave_extent(&[&[]]), 1e-6);
    }

    #[test]
    fn protocol_summary_follows_the_timing_constants() {
        let rows = protocol_summary();
        assert!(
            rows[2]
                .1
                .contains(&protocol::HEARTBEAT_INTERVAL.as_millis().to_string())
        );
        assert!(
            rows[2]
                .1
                .contains(&protocol::LINK_TIMEOUT.as_millis().to_string())
        );
    }
}
