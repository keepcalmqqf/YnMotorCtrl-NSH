//! The NSH implementation of the YnMotorCtrl host prototype.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_base::{button, theme};
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

mod protocol;
mod transport;

use protocol::{MotorCommand, SampleKind, SerialProtocol};
use transport::SerialTransportHandle;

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
pub fn App() -> impl IntoElement {
    let page = signal(Page::Device);
    let connected = signal(false);
    let scanning = signal(false);
    let port_path = signal(default_port_path().to_owned());
    let devices_scanned = signal(false);
    let sampling = signal(false);
    let motor_running = signal(false);
    let logs_paused = signal(false);
    let dark = signal(false);
    let speed = signal(1200.0_f64);
    let baud = signal(115_200_u32);
    let sample_window = signal(1000_u32);
    let message = signal("等待连接串口设备".to_owned());
    let transport: Signal<Option<Arc<SerialTransportHandle>>> = signal(None);
    let protocol = Arc::new(Mutex::new(SerialProtocol::new()));
    let uvw: Signal<Vec<[f32; 3]>> = signal(Vec::new());
    let id_iq: Signal<Vec<[f32; 2]>> = signal(Vec::new());
    let vd_vq: Signal<Vec<[f32; 2]>> = signal(Vec::new());
    let logs = signal(vec![
        "[00:00:01] 系统启动完成".to_owned(),
        "[00:00:02] 协议栈已就绪，CRC8 poly=0x07".to_owned(),
        "[00:00:03] 已注册 pipe0 / pipe3 / pipe4 / pipe5".to_owned(),
    ]);
    let tick = signal(0_u64);
    set_interval(Duration::from_millis(200), {
        let tick = tick.clone();
        move || tick.update(|value| *value = value.wrapping_add(1))
    });

    let connect = {
        let connected = connected.clone();
        let scanning = scanning.clone();
        let message = message.clone();
        let logs = logs.clone();
        let transport = transport.clone();
        let protocol = protocol.clone();
        let logs_paused = logs_paused.clone();
        let uvw = uvw.clone();
        let id_iq = id_iq.clone();
        let vd_vq = vd_vq.clone();
        let port_path = port_path.clone();
        let baud = baud.clone();
        move || {
            let port_path = port_path.get();
            match transport::open(&port_path, baud.get()) {
                Ok(handle) => {
                    let log_sink = logs.clone();
                    let protocol_reader = protocol.clone();
                    handle.on_data(move |bytes| {
                        let mut decoder = protocol_reader.lock().unwrap();
                        let events = decoder.feed(bytes);
                        drop(decoder);
                        for event in events {
                            match event {
                                protocol::ProtocolEvent::Log(line) => {
                                    if !logs_paused.get() {
                                        log_sink.update(|items| {
                                            items.push(line);
                                            if items.len() > 5000 {
                                                let excess = items.len() - 5000;
                                                items.drain(0..excess);
                                            }
                                        });
                                    }
                                }
                                protocol::ProtocolEvent::Sample(kind, values) => match kind {
                                    SampleKind::Uvw => {
                                        if values.len() >= 3 {
                                            uvw.update(|items| {
                                                items.push([values[0], values[1], values[2]]);
                                                trim(items, 1000);
                                            });
                                        }
                                    }
                                    SampleKind::IdIq => {
                                        if values.len() >= 2 {
                                            id_iq.update(|items| {
                                                items.push([values[0], values[1]]);
                                                trim(items, 1000);
                                            });
                                        }
                                    }
                                    SampleKind::VdVq => {
                                        if values.len() >= 2 {
                                            vd_vq.update(|items| {
                                                items.push([values[0], values[1]]);
                                                trim(items, 1000);
                                            });
                                        }
                                    }
                                },
                            }
                        }
                    });
                    transport.set(Some(Arc::new(handle)));
                    connected.set(true);
                    scanning.set(false);
                    message.set(format!("设备已连接：{}", port_path));
                    logs.update(|items| items.push("[00:00:04] 串口链路建立：115200-8-N-1".to_owned()));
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
        let sampling = sampling.clone();
        let motor_running = motor_running.clone();
        let message = message.clone();
        let transport = transport.clone();
        move || {
            if let Some(handle) = transport.get() {
                handle.close();
            }
            transport.set(None);
            connected.set(false);
            sampling.set(false);
            motor_running.set(false);
            message.set("设备已断开".to_owned());
        }
    };

    let scan = {
        let scanning = scanning.clone();
        let message = message.clone();
        let devices_scanned = devices_scanned.clone();
        move || {
            scanning.set(true);
            message.set("正在扫描串口设备…".to_owned());
            set_timeout(Duration::from_millis(400), {
                let scanning = scanning.clone();
                let message = message.clone();
                let devices_scanned = devices_scanned.clone();
                move || {
                    scanning.set(false);
                    devices_scanned.set(true);
                    message.set("发现 1 个设备：YnMotorCtrl".to_owned());
                }
            });
        }
    };

    let start_stop_motor = {
        let connected = connected.clone();
        let motor_running = motor_running.clone();
        let speed = speed.clone();
        let message = message.clone();
        let transport = transport.clone();
        let protocol = protocol.clone();
        move || {
            if !connected.get() {
                message.set("请先连接设备".to_owned());
                return;
            }
            if motor_running.get() {
                if let Some(handle) = transport.get() {
                    let frame = protocol.lock().unwrap().command(MotorCommand::Stop);
                    handle.send(&frame);
                }
                motor_running.set(false);
                message.set("停止命令已发送".to_owned());
            } else {
                if let Some(handle) = transport.get() {
                    let frame = protocol.lock().unwrap().command(MotorCommand::Start(speed.get() as u16));
                    handle.send(&frame);
                }
                motor_running.set(true);
                message.set(format!("启动命令已发送，目标转速 {} rpm", speed.get() as u32));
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
                message.set("采样中：pipe3 / pipe4 / pipe5".to_owned());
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

    app_window().id("main").content({
        let page = page.clone();
        let connected = connected.clone();
        let scanning = scanning.clone();
        let port_path = port_path.clone();
        let devices_scanned = devices_scanned.clone();
        let sampling = sampling.clone();
        let motor_running = motor_running.clone();
        let logs_paused = logs_paused.clone();
        let dark = dark.clone();
        let speed = speed.clone();
        let baud = baud.clone();
        let sample_window = sample_window.clone();
        let message = message.clone();
        let logs = logs.clone();
        let tick = tick.clone();
        let uvw = uvw.clone();
        let id_iq = id_iq.clone();
        let vd_vq = vd_vq.clone();
        let connect = connect.clone();
        let disconnect = disconnect.clone();
        let scan = scan.clone();
        let start_stop_motor = start_stop_motor.clone();
        let toggle_sampling = toggle_sampling.clone();
        let toggle_logs = toggle_logs.clone();
        let clear_logs = clear_logs.clone();
        move || {
            view()
                .flex_1()
                .flex_row()
                .bg(move || if dark.get() { rgb(0x0f172a).into() } else { theme().background })
                .text_color(move || if dark.get() { rgb(0xe2e8f0).into() } else { theme().foreground })
                .child(sidebar(page.clone(), connected.clone(), dark.clone()))
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .child(top_bar(
                            page.clone(),
                            connected.clone(),
                            message.clone(),
                            dark.clone(),
                        ))
                        .child(view().flex_1().p_5().child(dynamic({
                            let page = page.clone();
                            let connected = connected.clone();
                            let scanning = scanning.clone();
                            let port_path = port_path.clone();
                            let devices_scanned = devices_scanned.clone();
                            let baud = baud.clone();
                            let connect = connect.clone();
                            let disconnect = disconnect.clone();
                            let scan = scan.clone();
                            let motor_running = motor_running.clone();
                            let speed = speed.clone();
                            let start_stop_motor = start_stop_motor.clone();
                            let sampling = sampling.clone();
                            let sample_window = sample_window.clone();
                            let tick = tick.clone();
                            let uvw = uvw.clone();
                            let id_iq = id_iq.clone();
                            let vd_vq = vd_vq.clone();
                            let toggle_sampling = toggle_sampling.clone();
                            let logs = logs.clone();
                            let logs_paused = logs_paused.clone();
                            let toggle_logs = toggle_logs.clone();
                            let clear_logs = clear_logs.clone();
                            let dark = dark.clone();
                            move || match page.get() {
                                Page::Device => device_page(
                                    connected.clone(),
                                    scanning.clone(),
                                    port_path.clone(),
                                    devices_scanned.clone(),
                                    baud.clone(),
                                    connect.clone(),
                                    disconnect.clone(),
                                    scan.clone(),
                                ).into_element(),
                                Page::Control => control_page(
                                    connected.clone(),
                                    motor_running.clone(),
                                    speed.clone(),
                                    start_stop_motor.clone(),
                                ).into_element(),
                                Page::Monitor => monitor_page(
                                    connected.clone(),
                                    sampling.clone(),
                                    sample_window.clone(),
                                    tick.clone(),
                                    uvw.clone(),
                                    id_iq.clone(),
                                    vd_vq.clone(),
                                    toggle_sampling.clone(),
                                ).into_element(),
                                Page::Log => log_page(
                                    logs.clone(),
                                    logs_paused.clone(),
                                    toggle_logs.clone(),
                                    clear_logs.clone(),
                                ).into_element(),
                                Page::Settings => settings_page(
                                    dark.clone(),
                                    baud.clone(),
                                    sample_window.clone(),
                                    connected.clone(),
                                    toggle_sampling.clone(),
                                ).into_element(),
                            }
                        }))),
                )
        }
    })
}

fn sidebar(page: Signal<Page>, connected: Signal<bool>, dark: Signal<bool>) -> AnyElement {
    view()
        .w(px(190.0))
        .flex_col()
        .gap_1()
        .p_4()
        .bg(move || if dark.get() { rgb(0x111c33) } else { rgb(0xf1f5f9) })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .mb_5()
                .child(
                    view()
                        .size(px(36.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .bg(rgb(0x2563eb))
                        .child(text("M").text_lg().text_color(white())),
                )
                .child(
                    view()
                        .child(text("YnMotorCtrl").text_base().font_weight(FontWeight::BOLD))
                        .child(text("电机监控与调试上位机").text_xs().text_color(move || {
                            if dark.get() { rgb(0x94a3b8) } else { rgb(0x64748b) }
                        })),
                ),
        )
        .children(PAGES.into_iter().map(move |item| {
            let page = page.clone();
            button()
                .on_press(move || page.set(item))
                .flex_row()
                .items_center()
                .gap_3()
                .px_3()
                .py_3()
                .rounded(px(10.0))
                .bg(move || {
                    if page.get() == item { rgb(0x2563eb) } else { rgba(0x00000000) }
                })
                .active(|style| style.opacity(0.75))
                .child(text(item.icon()).text_lg().text_color(move || {
                    if page.get() == item || dark.get() { rgb(0xffffff) } else { rgb(0x475569) }
                }))
                .child(text(item.label()).text_color(move || {
                    if page.get() == item || dark.get() { rgb(0xffffff) } else { rgb(0x334155) }
                }))
        }))
        .child(
            view().flex_1().justify_end().child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .rounded(px(8.0))
                    .bg(move || if dark.get() { rgb(0x172554) } else { rgb(0xe0f2fe) })
                    .px_3()
                    .py_2()
                    .child(
                        view()
                            .size(px(8.0))
                            .rounded_full()
                            .bg(move || {
                                if connected.get() { rgb(0x22c55e) } else { rgb(0x94a3b8) }
                            }),
                    )
                    .child(text(move || {
                        if connected.get() { "链路在线" } else { "链路离线" }
                    }).text_sm()),
            ),
        ).into_element()
}

fn top_bar(
    page: Signal<Page>,
    connected: Signal<bool>,
    message: Signal<String>,
    dark: Signal<bool>,
) -> AnyElement {
    view()
        .h(px(64.0))
        .flex_row()
        .items_center()
        .justify_between()
        .px_6()
        .bg(move || if dark.get() { rgb(0x0b1220) } else { rgb(0xffffff) })
        .child(
            view()
                .child(text(move || page.get().label()).text_xl().font_weight(FontWeight::SEMIBOLD))
                .child(text(move || message.get()).text_sm().text_color(move || {
                    if dark.get() { rgb(0x94a3b8) } else { rgb(0x64748b) }
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(small_badge(
                    move || if connected.get() { "串口已连接" } else { "串口未连接" },
                    move || connected.get(),
                    dark.clone(),
                ))
                .child(small_badge(|| "协议 v1.0", || true, dark.clone())),
        ).into_element()
}

fn small_badge(
    label: impl Fn() -> &'static str + 'static,
    ok: impl Fn() -> bool + 'static,
    dark: Signal<bool>,
) -> impl IntoElement {
    view()
        .px_3()
        .py_1()
        .rounded_full()
        .bg(move || if dark.get() { rgb(0x1e293b) } else { rgb(0xf1f5f9) })
        .child(text(label).text_xs().text_color(move || {
            if ok() {
                rgb(0x16a34a)
            } else if dark.get() {
                rgb(0x94a3b8)
            } else {
                rgb(0x64748b)
            }
        }))
}

fn device_page(
    connected: Signal<bool>,
    scanning: Signal<bool>,
    port_path: Signal<String>,
    devices_scanned: Signal<bool>,
    baud: Signal<u32>,
    connect: impl Fn() + Clone + 'static,
    disconnect: impl Fn() + Clone + 'static,
    scan: impl Fn() + Clone + 'static,
) -> AnyElement {
    let devices = device_entries();
    scroll().flex_1().child(
        view()
            .flex_col()
            .gap_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .child(text("串口设备").text_lg().font_weight(FontWeight::SEMIBOLD))
                            .child(text(move || if devices_scanned.get() { "扫描完成" } else { "尚未扫描" }).text_xs().text_color(rgb(0x94a3b8)))
                            .child(text("默认 115200-8-N-1，无流控").text_sm().text_color(rgb(0x64748b))),
                    )
                    .child(
                        button()
                            .on_press(scan.clone())
                            .px_4()
                            .py_2()
                            .rounded(px(8.0))
                            .bg(rgb(0xe2e8f0))
                            .active(|style| style.opacity(0.7))
                            .child(text(move || if scanning.get() { "扫描中…" } else { "扫描设备" })),
                    ),
            )
            .child(
                view()
                    .flex_col()
                    .gap_2()
                    .children(devices.into_iter().map({
                        let connected = connected.clone();
                        let port_path = port_path.clone();
                        let connect = connect.clone();
                        let disconnect = disconnect.clone();
                        move |(path, name, description)| {
                            let card = device_card(
                                name,
                                path,
                                description,
                                connected.clone(),
                                connect.clone(),
                                disconnect.clone(),
                            );
                            view()
                                .flex_col()
                                .gap_1()
                                .child(card)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(text({
                                    let port_path = port_path.clone();
                                    let path = path.to_owned();
                                    move || if port_path.get() == path { "已选择" } else { "点击选择" }
                                }).text_sm())
                                        .child(button()
                                            .on_press({
                                                let port_path = port_path.clone();
                                                let path = path.to_owned();
                                                move || port_path.set(path.clone())
                                            })
                                            .px_3()
                                            .py_1()
                                            .rounded(px(6.0))
                                            .bg({
                                        let port_path = port_path.clone();
                                        let path = path.to_owned();
                                        move || if port_path.get() == path { rgb(0x2563eb) } else { rgb(0xe2e8f0) }
                                    })
                                            .child(text({
                                            let port_path = port_path.clone();
                                            let path = path.to_owned();
                                            move || if port_path.get() == path { "当前设备" } else { "选择设备" }
                                        })
                                                .text_sm()
                                                .text_color({
                                            let port_path = port_path.clone();
                                            let path = path.to_owned();
                                            move || if port_path.get() == path { rgb(0xffffff) } else { rgb(0x334155) }
                                        }))),
                                )
                                .into_element()
                        }
                    })),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .p_4()
                    .rounded(px(12.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .child(text("波特率"))
                    .children([9600_u32, 19200, 38400, 57600, 115200, 230400].into_iter().map({
                        let baud = baud.clone();
                        move |rate| {
                            let baud = baud.clone();
                            button()
                                .on_press(move || baud.set(rate))
                                .px_3()
                                .py_1()
                                .rounded(px(6.0))
                                .bg(move || if baud.get() == rate { rgb(0xdbeafe) } else { rgb(0xf8fafc) })
                                .child(text(format!("{}", rate)).text_sm())
                        }
                    })),
            )
            .child(info_card(
                "协议状态",
                vec![
                    ("帧头 / 帧尾", "0xAA / 0x55"),
                    ("CRC8", "poly 0x07，初值 0x00"),
                    ("心跳", "500ms 请求，700ms 超时"),
                    ("接收管道", "pipe0 / pipe3 / pipe4 / pipe5"),
                ],
            )),
    ).into_element()
}

#[cfg(unix)]
fn default_port_path() -> &'static str {
    "/dev/cu.usbmodem-YNM01"
}

#[cfg(windows)]
fn default_port_path() -> &'static str {
    "127.0.0.1:8765"
}

#[cfg(not(any(unix, windows)))]
fn default_port_path() -> &'static str {
    ""
}

#[cfg(unix)]
fn device_entries() -> [(&'static str, &'static str, &'static str); 2] {
    [
        ("/dev/cu.usbmodem-YNM01", "YnMotorCtrl", "USB Serial Device"),
        ("/dev/cu.usbserial-YNM02", "YnMotorCtrl Backup", "USB Serial Device"),
    ]
}

#[cfg(windows)]
fn device_entries() -> [(&'static str, &'static str, &'static str); 2] {
    [
        ("127.0.0.1:8765", "YnMotorCtrl", "本机串口桥接服务"),
        ("127.0.0.1:8766", "YnMotorCtrl Backup", "本机串口桥接服务"),
    ]
}

#[cfg(not(any(unix, windows)))]
fn device_entries() -> [(&'static str, &'static str, &'static str); 0] {
    []
}

fn device_card(
    name: &'static str,
    path: &'static str,
    description: &'static str,
    connected: Signal<bool>,
    connect: impl Fn() + Clone + 'static,
    disconnect: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .p_5()
        .rounded(px(14.0))
        .bg(white())
        .border_1()
        .border_color(rgb(0xe2e8f0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_4()
                .child(
                    view()
                        .size(px(44.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .bg(rgb(0xdbeafe))
                        .child(text("USB").text_sm().text_color(rgb(0x1d4ed8))),
                )
                .child(
                    view()
                        .child(text(name).font_weight(FontWeight::SEMIBOLD))
                        .child(text(path).text_sm().text_color(rgb(0x64748b)))
                        .child(text(description).text_xs().text_color(rgb(0x94a3b8))),
                ),
        )
        .child(
            button()
                .on_press({
                    let connect = connect.clone();
                    let disconnect = disconnect.clone();
                    move || {
                        if connected.get() {
                            disconnect();
                        } else {
                            connect();
                        }
                    }
                })
                .px_5()
                .py_2()
                .rounded(px(8.0))
                .bg(move || if connected.get() { rgb(0xf1f5f9) } else { rgb(0x2563eb) })
                .active(|style| style.opacity(0.8))
                .child(
                    text(move || if connected.get() { "断开" } else { "连接" })
                        .text_color(move || if connected.get() { rgb(0x334155) } else { rgb(0xffffff) }),
                ),
        )
}

fn control_page(
    connected: Signal<bool>,
    running: Signal<bool>,
    speed: Signal<f64>,
    start_stop: impl Fn() + Clone + 'static,
) -> AnyElement {
    scroll().flex_1().child(
        view()
            .flex_col()
            .gap_4()
            .child(
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .flex_col()
                    .gap_3()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(text("目标转速").font_weight(FontWeight::SEMIBOLD))
                            .child(text(move || format!("{} rpm", speed.get() as u32)).text_lg().text_color(rgb(0x2563eb))),
                    )
                    .child(nsh_base::slider().value(move || Some(nsh_base::SliderValue::Single(speed.get()))).min(0.0).max(3000.0).step(50.0).on_change({
                        let speed = speed.clone();
                        move |value: &nsh_base::SliderValue| speed.set(value.start())
                    }))
                    .child(text("速度指令将通过新增 TX 管道下发；当前原型保留命令边界。").text_sm().text_color(rgb(0x64748b))),
            )
            .child(
                view()
                    .flex_row()
                    .gap_3()
                    .child(action_button_dynamic(running.clone(), start_stop.clone()))
                    .child(status_card("电机状态", move || {
                        if running.get() { "运行中" } else { "已停止" }
                    }, running))
                    .child(status_card("设备状态", move || {
                        if connected.get() { "已连接" } else { "未连接" }
                    }, connected)),
            ),
    ).into_element()
}

fn action_button_dynamic(
    running: Signal<bool>,
    on_press: impl Fn() + Clone + 'static,
) -> AnyElement {
    button()
        .on_press(move || on_press())
        .px_5()
        .py_3()
        .rounded(px(9.0))
        .bg(move || if running.get() { rgb(0xf97316) } else { rgb(0x2563eb) })
        .active(|style| style.opacity(0.75))
        .child(text(move || if running.get() { "停止电机" } else { "启动电机" })
            .text_color(rgb(0xffffff)))
        .into_element()
}

fn status_card(
    title: &'static str,
    value: impl Fn() -> &'static str + 'static,
    active: Signal<bool>,
) -> impl IntoElement {
    view()
        .flex_1()
        .p_4()
        .rounded(px(12.0))
        .bg(white())
        .border_1()
        .border_color(rgb(0xe2e8f0))
        .child(text(title).text_sm().text_color(rgb(0x64748b)))
        .child(
            text(value)
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || if active.get() { rgb(0x16a34a) } else { rgb(0x475569) }),
        )
}

fn monitor_page(
    connected: Signal<bool>,
    sampling: Signal<bool>,
    window: Signal<u32>,
    tick: Signal<u64>,
    uvw: Signal<Vec<[f32; 3]>>,
    id_iq: Signal<Vec<[f32; 2]>>,
    vd_vq: Signal<Vec<[f32; 2]>>,
    toggle_sampling: impl Fn() + Clone + 'static,
) -> AnyElement {
    let tab = signal(MonitorTab::Uvw);
    let width = signal(0.0_f32);
    scroll().flex_1().child(
        view()
            .flex_col()
            .gap_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .child(text("实时波形").font_weight(FontWeight::SEMIBOLD))
                            .child(text("UVW 电流 / Id-Iq / Vd-Vq").text_sm().text_color(rgb(0x64748b))),
                    )
                    .child(
                        button()
                            .on_press(toggle_sampling)
                            .px_4()
                            .py_2()
                            .rounded(px(8.0))
                            .bg(move || if sampling.get() { rgb(0xf1f5f9) } else { rgb(0x2563eb) })
                            .active(|style| style.opacity(0.75))
                            .child(
                                text(move || if sampling.get() { "停止采样" } else { "开始采样" })
                                    .text_color(move || if sampling.get() { rgb(0x334155) } else { rgb(0xffffff) }),
                            ),
                    ),
            )
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .children([MonitorTab::Uvw, MonitorTab::IdIq, MonitorTab::VdVq]
                        .into_iter()
                        .map({
                            let tab = tab.clone();
                            move |item| {
                                let tab = tab.clone();
                                button()
                                    .on_press(move || tab.set(item))
                                    .px_4()
                                    .py_2()
                                    .rounded(px(8.0))
                                    .bg(move || {
                                        if tab.get() == item { rgb(0xdbeafe) } else { rgb(0xf1f5f9) }
                                    })
                                    .active(|style| style.opacity(0.75))
                                    .child(text(item.label()).text_sm().text_color(move || {
                                        if tab.get() == item { rgb(0x1d4ed8) } else { rgb(0x475569) }
                                    }))
                            }
                        })),
            )
            .child(
                view()
                    .p_4()
                    .rounded(px(14.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .flex_col()
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(text(move || tab.get().label()).font_weight(FontWeight::MEDIUM))
                            .child(
                                text(move || {
                                    if connected.get() && sampling.get() {
                                        format!("采样中 · {} 点窗口", window.get())
                                    } else {
                                        "等待采样".to_owned()
                                    }
                                })
                                .text_sm()
                                .text_color(rgb(0x64748b)),
                            ),
                    )
                    .child(
                        canvas({
                            let tab = tab.clone();
                            let tick = tick.clone();
                            let width = width.clone();
                            let uvw = uvw.clone();
                            let id_iq = id_iq.clone();
                            let vd_vq = vd_vq.clone();
                            move || {
                                let w = width.get();
                                let phase = tick.get() as f32 * 0.08;
                                let active = tab.get();
                                let channels = active.channels();
                                let mut painter = Painter::new()
                                    .stroke_color(rgb(0xe2e8f0))
                                    .line_width(1.0);
                                for row in 1..4 {
                                    let y = row as f32 * 40.0;
                                    painter = painter.begin_path().move_to(0.0, y).line_to(w, y).stroke();
                                }
                                for (index, color) in [0x2563eb_u32, 0x16a34a, 0xf97316].into_iter().enumerate() {
                                    if channels[index].is_empty() {
                                        continue;
                                    }
                                    let mut path = Painter::new()
                                        .stroke_color(rgb(color))
                                        .line_width(2.0)
                                        .begin_path();
                                    for column in 0..120 {
                                        let x = column as f32 / 119.0 * w;
                                        let signal = match active {
                                            MonitorTab::Uvw => {
                                                let samples = uvw.get();
                                                if samples.is_empty() {
                                                    (column as f32 * 0.13 + phase + index as f32 * 2.1).sin()
                                                } else {
                                                    let at = (column as f32 / 119.0 * (samples.len().saturating_sub(1)) as f32).round() as usize;
                                                    samples[at][index]
                                                }
                                            }
                                            MonitorTab::IdIq => {
                                                let samples = id_iq.get();
                                                if samples.is_empty() {
                                                    (column as f32 * 0.11 + phase + index as f32 * 1.7).sin()
                                                } else {
                                                    let at = (column as f32 / 119.0 * (samples.len().saturating_sub(1)) as f32).round() as usize;
                                                    samples[at][index]
                                                }
                                            }
                                            MonitorTab::VdVq => {
                                                let samples = vd_vq.get();
                                                if samples.is_empty() {
                                                    (column as f32 * 0.09 + phase + index as f32 * 1.3).sin()
                                                } else {
                                                    let at = (column as f32 / 119.0 * (samples.len().saturating_sub(1)) as f32).round() as usize;
                                                    samples[at][index]
                                                }
                                            }
                                        };
                                        let y = 80.0 + signal.clamp(-1.0, 1.0) * 32.0 + index as f32 * 4.0;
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
                        .h(px(170.0))
                        .rounded(px(10.0))
                        .bg(rgb(0xf8fafc))
                        .on_layout(move |frame: &Bounds<Points>| width.set(frame.size.width.0)),
                    )
                    .child({
                        let tab = tab.clone();
                        view()
                            .flex_row()
                            .gap_4()
                            .children(tab.get().channels().into_iter().filter(|label| !label.is_empty()).map(|label| {
                                legend(label, 0x2563eb)
                            }))
                    }),
            )
            .child(info_card(
                "采样通道",
                vec![
                    ("pipe3", "U/V/W 三相电流，int16 ADC × 6"),
                    ("pipe4", "Id/Iq 电流，小端 float32 × 2"),
                    ("pipe5", "Vd/Vq 电压，小端 float32 × 2"),
                ],
            )),
    ).into_element()
}

fn legend(label: &'static str, color: u32) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(view().size(px(8.0)).rounded_full().bg(rgb(color)))
        .child(text(label).text_xs().text_color(rgb(0x475569)))
}

fn log_page(
    logs: Signal<Vec<String>>,
    paused: Signal<bool>,
    toggle_logs: impl Fn() + Clone + 'static,
    clear_logs: impl Fn() + Clone + 'static,
) -> AnyElement {
    scroll().flex_1().child(
        view()
            .flex_col()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .child(text("设备日志").font_weight(FontWeight::SEMIBOLD))
                            .child(text("pipe0 UTF-8 字节流，按换行重组").text_sm().text_color(rgb(0x64748b))),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(small_action(
                                if paused.get() { "继续" } else { "暂停" },
                                toggle_logs.clone(),
                            ))
                            .child(small_action("清空", clear_logs.clone())),
                    ),
            )
            .child(
                view()
                    .flex_col()
                    .p_4()
                    .min_h(px(260.0))
                    .rounded(px(12.0))
                    .bg(rgb(0x0f172a))
                    .children(logs.get().into_iter().map(|line| {
                        text(line).text_sm().text_color(rgb(0x86efac))
                    })),
            )
            .child(text(move || {
                if paused.get() { "日志已暂停" } else { "日志实时显示" }
            }).text_sm().text_color(rgb(0x64748b))),
    ).into_element()
}

fn small_action(label: &'static str, on_press: impl Fn() + Clone + 'static) -> impl IntoElement {
    button()
        .on_press(move || on_press())
        .px_3()
        .py_2()
        .rounded(px(7.0))
        .bg(rgb(0xe2e8f0))
        .active(|style| style.opacity(0.7))
        .child(text(label).text_sm())
}

fn settings_page(
    dark: Signal<bool>,
    baud: Signal<u32>,
    window: Signal<u32>,
    connected: Signal<bool>,
    toggle_sampling: impl Fn() + Clone + 'static,
) -> AnyElement {
    scroll().flex_1().child(
        view()
            .flex_col()
            .gap_4()
            .child(
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .child(text("深色主题").font_weight(FontWeight::MEDIUM))
                            .child(text("切换界面配色").text_sm().text_color(rgb(0x64748b))),
                    )
                    .child(nsh_base::switch().checked(move || dark.get()).on_change({
                        let dark = dark.clone();
                        move |value: &bool| dark.set(*value)
                    })),
            )
            .child(
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .flex_col()
                    .gap_3()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(text("波形窗口").font_weight(FontWeight::MEDIUM))
                            .child(text(move || format!("{} 点", window.get())).text_lg().text_color(rgb(0x2563eb))),
                    )
                    .child(nsh_base::slider().value(move || Some(nsh_base::SliderValue::Single(window.get() as f64))).min(200.0).max(2000.0).step(100.0).on_change({
                        let window = window.clone();
                        move |value: &nsh_base::SliderValue| window.set(value.start() as u32)
                    }))
                    .child(text("设置监控页默认显示的历史采样点数。").text_sm().text_color(rgb(0x64748b))),
            )
            .child(
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .child(text("串口波特率").font_weight(FontWeight::MEDIUM))
                            .child(text(move || format!("当前 {}", baud.get())).text_sm().text_color(rgb(0x64748b))),
                    )
                    .child(text("在设备页选择后生效").text_sm().text_color(rgb(0x64748b))),
            )
            .child(
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .bg(white())
                    .border_1()
                    .border_color(rgb(0xe2e8f0))
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        view()
                            .child(text("采样开关").font_weight(FontWeight::MEDIUM))
                            .child(text(move || if connected.get() { "设备已连接" } else { "请先连接设备" }).text_sm().text_color(rgb(0x64748b))),
                    )
                    .child(button()
                        .on_press(toggle_sampling)
                        .px_4()
                        .py_2()
                        .rounded(px(8.0))
                        .bg(rgb(0x2563eb))
                        .active(|style| style.opacity(0.75))
                        .child(text("切换采样").text_color(rgb(0xffffff)))),
            )
            .child(info_card(
                "当前配置",
                vec![
                    ("串口波特率", "由设备页选择"),
                    ("采样窗口", "默认 1000 点"),
                    ("日志缓存", "最近 5000 行"),
                    ("心跳策略", "500ms 请求 / 700ms 超时"),
                ],
            )),
    ).into_element()
}

fn info_card(title: &'static str, rows: Vec<(&'static str, &'static str)>) -> AnyElement {
    view()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded(px(12.0))
        .bg(white())
        .border_1()
        .border_color(rgb(0xe2e8f0))
        .child(text(title).font_weight(FontWeight::SEMIBOLD))
        .children(rows.into_iter().map(|(label, value)| {
            view()
                .flex_row()
                .justify_between()
                .child(text(label).text_sm().text_color(rgb(0x64748b)))
                .child(text(value).text_sm())
        })).into_element()
}

fn trim<T>(items: &mut Vec<T>, limit: usize) {
    if items.len() > limit {
        let excess = items.len() - limit;
        items.drain(0..excess);
    }
}
