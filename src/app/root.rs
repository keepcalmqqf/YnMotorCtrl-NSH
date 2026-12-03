//! The app's root component and its state/action wiring.

use std::sync::{Arc, Mutex};

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes, WindowKind};
use nsh_core::element::desktop::{title_bar, window as app_window};
use nsh_core::prelude::*;

use crate::app::shell::{sidebar, top_bar};
use crate::core::config;
use crate::core::helpers::{clock_text, save_all, trim};
use crate::core::protocol::{self, LinkState, MotorCommand, SerialProtocol};
use crate::core::sampling::{self, SampleKind, SamplingHandle};
use crate::core::transport::{self, SerialDevice, SerialTransportHandle};
use crate::core::types::{PROTOCOL_PIPES, PROTOCOL_TICK, Page, SCAN_FEEDBACK_DELAY};
use crate::ui::pages::{
    control::control_page, device::device_page, log::log_page, monitor::monitor_page,
    settings::settings_page,
};
use crate::ui::theme;
use crate::ui::theme_test;

#[component]
/// The app's root view: the motor control and monitoring UI.
pub fn App() -> impl IntoElement {
    let settings = config::AppSettings::load();
    let page = signal(Page::Device);
    let monitor_tab = signal(crate::core::types::MonitorTab::Uvw);
    let connected = signal(false);
    let link_online = signal(false);
    let connected_port = signal(String::new());
    let scanning = signal(false);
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
    let sampling_handle =
        SamplingHandle::new(sampling::DEFAULT_CAPACITY, settings.sample_window as usize);
    let dark = computed(move || theme_test::use_dark(nsh_core::element::dark(), theme_mode.get()));
    effect({
        let theme_mode = theme_mode.clone();
        let uvw_gain = uvw_gain.clone();
        let sampling_handle = sampling_handle.clone();
        move || {
            set_color_scheme(match theme_mode.get() {
                config::ThemeMode::System => Appearance::System,
                config::ThemeMode::Light => Appearance::Light,
                config::ThemeMode::Dark => Appearance::Dark,
            });
            sampling_handle.set_uvw_gain(uvw_gain.get());
        }
    });
    effect({
        let sample_window = sample_window.clone();
        let sampling_handle = sampling_handle.clone();
        move || sampling_handle.set_window(sample_window.get() as usize)
    });
    let logs = signal(vec![
        format!("{} 系统启动完成", clock_text()),
        format!("{} 协议栈已就绪，CRC8 poly=0x07", clock_text()),
        format!("{} 已注册 {PROTOCOL_PIPES}", clock_text()),
    ]);
    set_interval(PROTOCOL_TICK, {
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
        let message = message.clone();
        async move {
            match run_on_main_thread(transport::list_devices).await {
                Ok(Ok(found)) => devices.set(found),
                Ok(Err(error)) => message.set(format!("串口枚举失败：{error}")),
                Err(error) => message.set(format!("串口枚举失败：{error}")),
            }
        }
    });

    let close_connection = {
        let transport = transport.clone();
        let protocol = protocol.clone();
        let connected = connected.clone();
        let link_online = link_online.clone();
        let connected_port = connected_port.clone();
        let motor_running = motor_running.clone();
        let command_pending = command_pending.clone();
        let pending_running = pending_running.clone();
        move || {
            if let Some(handle) = transport.get() {
                handle.close();
            }
            protocol.lock().unwrap().mark_disconnected();
            transport.set(None);
            connected.set(false);
            link_online.set(false);
            connected_port.set(String::new());
            // Qt's `disconnectPort()` only closes the port, so the sampling
            // switch and its history survive a disconnect.
            motor_running.set(false);
            command_pending.set(false);
            pending_running.set(None);
        }
    };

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
        let sampling_handle = sampling_handle.clone();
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
        let close_connection = close_connection.clone();
        move |port_path: String| {
            save_all(
                theme_mode.clone(),
                baud.clone(),
                sample_window.clone(),
                speed.clone(),
                uvw_gain.clone(),
                log_timestamp.clone(),
                log_font_scale.clone(),
            );
            if port_path.is_empty() {
                message.set("请先扫描串口设备".to_owned());
                return;
            }
            // Qt's `connectPort()` returns early when the same port is already
            // open at the same rate; do not reset the protocol stack then.
            let already_open = connected.get()
                && connected_port.get() == port_path
                && transport
                    .get()
                    .is_some_and(|handle| handle.baud_rate() == Some(baud.get()));
            if already_open {
                message.set(format!("串口已连接：{port_path}"));
                return;
            }
            close_connection();
            match transport::open(&port_path, baud.get()) {
                Ok(handle) => {
                    let log_sink = logs.clone();
                    let protocol_reader = protocol.clone();
                    protocol_reader.lock().unwrap().mark_connected();
                    let outbound = Arc::new(handle);
                    transport.set(Some(outbound.clone()));
                    let listener = outbound.clone();
                    let responder = outbound.clone();
                    let connection = outbound.clone();
                    let active_transport = transport.clone();
                    let running_sink = motor_running.clone();
                    let command_sink = command_pending.clone();
                    let pending_sink = pending_running.clone();
                    let message_sink = message.clone();
                    let sampling_handle = sampling_handle.clone();
                    let link_sink = link_online.clone();
                    listener.on_data(move |bytes| {
                        if !active_transport
                            .get()
                            .is_some_and(|current| current == connection)
                        {
                            return;
                        }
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
                                protocol::ProtocolEvent::PipeData(payload) => {
                                    let kind = match payload.pipe {
                                        protocol::PIPE_UVW => Some(SampleKind::Uvw),
                                        protocol::PIPE_ID_IQ => Some(SampleKind::IdIq),
                                        protocol::PIPE_VD_VQ => Some(SampleKind::VdVq),
                                        _ => None,
                                    };
                                    if let Some(kind) = kind {
                                        // Frames are parsed in the serial
                                        // thread; the aggregator decodes the
                                        // payload immediately, keeping any
                                        // trailing partial group for the next
                                        // frame. No file, no polling.
                                        sampling_handle.push(kind, &payload.bytes);
                                    }
                                }
                                protocol::ProtocolEvent::Traffic => {}
                                protocol::ProtocolEvent::Outbound(bytes) => {
                                    let _ = responder.send(&bytes);
                                }
                                protocol::ProtocolEvent::CommandAck => {
                                    if command_sink.get() {
                                        command_sink.set(false);
                                        if let Some(target) = pending_sink.get() {
                                            running_sink.set(target);
                                            message_sink.set(if target {
                                                "下位机已确认启动".to_owned()
                                            } else {
                                                "下位机已确认停止".to_owned()
                                            });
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
                    connected.set(true);
                    // Link starts offline until the first valid frame arrives
                    // (firmware `ynDataObject_isLink` semantics).
                    link_online.set(false);
                    connected_port.set(port_path.clone());
                    scanning.set(false);
                    message.set(format!("串口已打开：{}，等待下位机响应", port_path));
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
        let message = message.clone();
        let baud = baud.clone();
        let sample_window = sample_window.clone();
        let speed = speed.clone();
        let uvw_gain = uvw_gain.clone();
        let log_timestamp = log_timestamp.clone();
        let log_font_scale = log_font_scale.clone();
        let theme_mode = theme_mode.clone();
        let close_connection = close_connection.clone();
        move || {
            close_connection();
            save_all(
                theme_mode.clone(),
                baud.clone(),
                sample_window.clone(),
                speed.clone(),
                uvw_gain.clone(),
                log_timestamp.clone(),
                log_font_scale.clone(),
            );
            message.set("设备已断开".to_owned());
        }
    };

    let scan = {
        let scanning = scanning.clone();
        let message = message.clone();
        let devices_scanned = devices_scanned.clone();
        let devices = devices.clone();
        move || {
            scanning.set(true);
            message.set("正在扫描串口设备…".to_owned());
            set_timeout(SCAN_FEEDBACK_DELAY, {
                let scanning = scanning.clone();
                let message = message.clone();
                let devices_scanned = devices_scanned.clone();
                let devices = devices.clone();
                move || {
                    scanning.set(false);
                    devices_scanned.set(true);
                    spawn(async move {
                        match run_on_main_thread(transport::list_devices).await {
                            Ok(Ok(found)) => {
                                let count = found.len();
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
        let sampling = sampling.clone();
        let message = message.clone();
        let sampling_handle = sampling_handle.clone();
        move || {
            // Qt's `toggleSampling()` is independent of the port: sampling can
            // be armed before connecting and keeps running after a disconnect.
            if sampling.get() {
                sampling.set(false);
                sampling_handle.set_enabled(false);
                message.set("采样已停止".to_owned());
            } else {
                // Qt's startSampling() truncates its files and clears every
                // series; mirror that so a restart begins with empty history.
                // The decoder keeps its < group_size tail, because the stream
                // is split at arbitrary frame boundaries and that tail is what
                // keeps later groups byte-aligned.
                sampling_handle.restart();
                sampling.set(true);
                sampling_handle.set_enabled(true);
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

    let apply_baud = {
        let baud = baud.clone();
        let transport = transport.clone();
        let message = message.clone();
        move |rate: u32| {
            baud.set(rate);
            // Qt applies the new rate to a live QSerialPort via setBaudRate;
            // with no port open it only stores the value for the next open.
            if let Some(handle) = transport.get() {
                match handle.set_baud(rate) {
                    Ok(()) => message.set(format!("波特率已更新为 {rate} bps")),
                    Err(error) => message.set(format!("波特率更新失败：{error}")),
                }
            }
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
    window_attributes.min_size = Some(Some(size(px(1000.0), px(680.0))));
    let mut title_bar_options = TitleBarOptions::default();
    title_bar_options.style = TitleBarStyle::Hidden;
    title_bar_options.height = Some(px(52.0));
    window_attributes.title_bar = Some(title_bar_options);
    app_window()
        .id("main")
        .title("YnMotorCtrl")
        .default_size(size(px(1240.0), px(820.0)))
        .attributes(window_attributes)
        .content({
            let page = page.clone();
            let connected = connected.clone();
            let link_online = link_online.clone();
            let scanning = scanning.clone();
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
            let connected_port_for_shell = connected_port.clone();
            let message = message.clone();
            let logs = logs.clone();
            let sampling_handle = sampling_handle.clone();
            let connect = connect.clone();
            let disconnect = disconnect.clone();
            let scan = scan.clone();
            let start_stop_motor = start_stop_motor.clone();
            let toggle_sampling = toggle_sampling.clone();
            let persist_display = persist_display.clone();
            let toggle_logs = toggle_logs.clone();
            let clear_logs = clear_logs.clone();
            move || {
                let chrome = title_bar();
                let title_bar_height = chrome.top.0.max(0.0);
                view()
                    .flex_1()
                    .flex_row()
                    .bg(move || rgb(theme::palette(dark.get()).app_background))
                    .text_color(move || rgb(theme::palette(dark.get()).foreground))
                    .child(sidebar(
                        page.clone(),
                        connected.clone(),
                        link_online.clone(),
                        connected_port_for_shell.clone(),
                        title_bar_height,
                        dark.clone(),
                    ))
                    .child(
                        view()
                            .flex_1()
                            .flex_col()
                            .child(view().window_drag(true).child(top_bar(
                                page.clone(),
                                connected.clone(),
                                link_online.clone(),
                                message.clone(),
                                dark.clone(),
                            )))
                            .child(view().flex_1().child(dynamic({
                                let page = page.clone();
                                let connected = connected.clone();
                                let scanning = scanning.clone();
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
                                let sampling_handle = sampling_handle.clone();
                                let uvw_gain = uvw_gain.clone();
                                let toggle_sampling = toggle_sampling.clone();
                                let logs = logs.clone();
                                let logs_paused = logs_paused.clone();
                                let log_timestamp = log_timestamp.clone();
                                let log_font_scale = log_font_scale.clone();
                                let persist_display = persist_display.clone();
                                let apply_baud = apply_baud.clone();
                                let toggle_logs = toggle_logs.clone();
                                let clear_logs = clear_logs.clone();
                                let theme_mode = theme_mode.clone();
                                let dark = dark.clone();
                                move || match page.get() {
                                    Page::Device => device_page(
                                        connected.clone(),
                                        scanning.clone(),
                                        connected_port.clone(),
                                        devices_scanned.clone(),
                                        devices.clone(),
                                        baud.clone(),
                                        dark.clone(),
                                        connect.clone(),
                                        disconnect.clone(),
                                        scan.clone(),
                                        persist_display.clone(),
                                        apply_baud.clone(),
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
                                        sampling_handle.clone(),
                                        uvw_gain.clone(),
                                        toggle_sampling.clone(),
                                        dark.clone(),
                                        monitor_tab.clone(),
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
                                        sampling.clone(),
                                        log_timestamp.clone(),
                                        log_font_scale.clone(),
                                        apply_baud.clone(),
                                        toggle_sampling.clone(),
                                    )
                                    .into_element(),
                                }
                            }))),
                    )
            }
        })
}
