//! The app's root component and its state/action wiring.

use std::sync::{Arc, Mutex};

use nsh_core::desktop::{WindowAttributes, WindowKind};
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

use crate::config;
use crate::helpers::{clock_text, save_all, trim};
use crate::pages::{
    control::control_page, device::device_page, log::log_page, monitor::monitor_page,
    settings::settings_page,
};
use crate::protocol::{self, LinkState, MotorCommand, SampleKind, SerialProtocol};
use crate::shell::{sidebar, top_bar};
use crate::theme;
use crate::theme_test;
use crate::transport::{self, SerialDevice, SerialTransportHandle};
use crate::types::{PROTOCOL_PIPES, Page, SCAN_FEEDBACK_DELAY, UI_TICK};

#[component]
/// The app's root view: the motor control and monitoring UI.
pub fn App() -> impl IntoElement {
    let settings = config::AppSettings::load();
    let page = signal(Page::Device);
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
        let sampling = sampling.clone();
        let motor_running = motor_running.clone();
        let command_pending = command_pending.clone();
        let pending_running = pending_running.clone();
        let uvw = uvw.clone();
        let id_iq = id_iq.clone();
        let vd_vq = vd_vq.clone();
        move || {
            if let Some(handle) = transport.get() {
                handle.close();
            }
            protocol.lock().unwrap().mark_disconnected();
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
        let uvw = uvw.clone();
        let id_iq = id_iq.clone();
        let vd_vq = vd_vq.clone();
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
                    let sampling_sink = sampling.clone();
                    let window_sink = sample_window.clone();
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
