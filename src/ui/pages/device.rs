//! The device page: serial port scanning and connection.

use nsh_base::button;
use nsh_core::element::{StyleRefinement, Styled};
use nsh_core::prelude::*;

use crate::core::transport::{self, SerialDevice};
use crate::ui::icons::{IconName, icon};
use crate::ui::theme::{CONTROL_HEIGHT, RADIUS};
use crate::ui::widgets::{
    MONO_FAMILY, baud_select, page_header, reactive_color, table_header, toolbar_button,
};

pub fn device_page(
    connected: Signal<bool>,
    scanning: Signal<bool>,
    connected_port: Signal<String>,
    devices_scanned: Signal<bool>,
    devices: Signal<Vec<SerialDevice>>,
    baud: Signal<u32>,
    dark: Memo<bool>,
    connect: impl Fn(String) + Clone + 'static,
    disconnect: impl Fn() + Clone + 'static,
    scan: impl Fn() + Clone + 'static,
    persist_display: impl Fn() + Clone + 'static,
    apply_baud: impl Fn(u32) + Clone + 'static,
) -> AnyElement {
    let content = reactive_color(dark.clone(), |palette| palette.content);
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let app_background = reactive_color(dark, |palette| palette.app_background);
    let scanning_state = scanning;

    scroll()
        .flex_1()
        .child(
            view()
                .flex_col()
                .gap_5()
                .p_6()
                .child(page_header(
                    "串口设备",
                    move || {
                        format!(
                            "{} · {} bps · {} · {}",
                            if scanning_state.get() {
                                "正在扫描"
                            } else if devices_scanned.get() {
                                "扫描完成"
                            } else {
                                "尚未扫描"
                            },
                            baud.get(),
                            transport::SERIAL_FRAME,
                            transport::FLOW_CONTROL,
                        )
                    },
                    dark.clone(),
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(baud_select(baud.clone(), dark.clone(), {
                            let persist_display = persist_display.clone();
                            let apply_baud = apply_baud.clone();
                            move |rate| {
                                apply_baud(rate);
                                persist_display();
                            }
                        }))
                        .child(toolbar_button(
                            "扫描设备",
                            Some(IconName::Refresh),
                            true,
                            scan.clone(),
                            dark.clone(),
                        )),
                ))
                .child(
                    view()
                        .rounded(px(RADIUS))
                        .overflow_hidden()
                        .border_1()
                        .border_color(move || rgb(border.get()))
                        .bg(move || rgb(content.get()))
                        .child(
                            view()
                                .flex_col()
                                .gap_2()
                                .px_4()
                                .py_3()
                                .border_b_1()
                                .border_color(move || rgb(border.get()))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_baseline()
                                        .justify_between()
                                        .gap_4()
                                        .child(
                                            text("可用端口")
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || rgb(foreground.get())),
                                        )
                                        .child(
                                            text(move || format!("{} 个设备", devices.get().len()))
                                                .text_xs()
                                                .text_color(move || rgb(subtle.get())),
                                        ),
                                )
                                .child(
                                    text("选择端口后连接；同一时间仅保持一条串口链路。")
                                        .text_xs()
                                        .text_color(move || rgb(subtle.get())),
                                ),
                        )
                        .child(table_header(
                            vec![("设备", 340.0), ("类型", 60.0), ("状态", 120.0)],
                            dark.clone(),
                        ))
                        .child(dynamic({
                            let devices = devices.clone();
                            let connected = connected.clone();
                            let connected_port = connected_port.clone();
                            let connect = connect.clone();
                            let disconnect = disconnect.clone();
                            let dark = dark.clone();
                            let subtle = subtle.clone();
                            let app_background = app_background.clone();
                            move || {
                                let list = devices.get();
                                if list.is_empty() {
                                    return view()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap_2()
                                        .py_16()
                                        .bg(move || rgb(app_background.get()))
                                        .child(
                                            icon(IconName::Device, 20.0)
                                                .text_color(move || rgb(subtle.get())),
                                        )
                                        .child(
                                            text("尚未发现串口设备")
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || rgb(foreground.get())),
                                        )
                                        .child(
                                            text("插入设备后点击“扫描设备”重新读取")
                                                .text_xs()
                                                .text_color(move || rgb(subtle.get())),
                                        )
                                        .into_element();
                                }
                                view()
                                    .flex_col()
                                    .children(list.into_iter().map({
                                        let connected = connected.clone();
                                        let connected_port = connected_port.clone();
                                        let connect = connect.clone();
                                        let disconnect = disconnect.clone();
                                        let dark = dark.clone();
                                        move |device| {
                                            let path = device.path;
                                            let kind = device_kind(&device.description);
                                            device_row(
                                                device.name,
                                                path,
                                                device.description,
                                                kind,
                                                connected.clone(),
                                                connected_port.clone(),
                                                connect.clone(),
                                                disconnect.clone(),
                                                dark.clone(),
                                            )
                                        }
                                    }))
                                    .into_element()
                            }
                        })),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text("链路参数")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || rgb(muted.get())),
                        )
                        .child(
                            text(move || {
                                format!(
                                    "{}  ·  {}  ·  心跳 {}ms",
                                    transport::SERIAL_FRAME,
                                    transport::FLOW_CONTROL,
                                    crate::core::protocol::HEARTBEAT_INTERVAL.as_millis()
                                )
                            })
                            .text_xs()
                            .text_color(move || rgb(subtle.get())),
                        ),
                ),
        )
        .into_element()
}

pub fn is_active_port(path: &str, connected: bool, connected_port: &str) -> bool {
    connected && connected_port == path
}

pub fn disconnect_label(path: &str, connected: bool, connected_port: &str) -> &'static str {
    if is_active_port(path, connected, connected_port) {
        "断开"
    } else {
        "连接"
    }
}

fn device_kind(description: &str) -> &'static str {
    if description.starts_with("Bluetooth") {
        "BT"
    } else if description.starts_with("PCI") {
        "PCI"
    } else if description.starts_with("USB") {
        "USB"
    } else {
        "COM"
    }
}

fn press_device_action(
    path: &str,
    connected: Signal<bool>,
    connected_port: Signal<String>,
    connect: impl Fn(String),
    disconnect: impl Fn(),
) {
    if is_active_port(path, connected.get(), &connected_port.get()) {
        disconnect();
    } else {
        connect(path.to_owned());
    }
}

fn device_row(
    name: String,
    path: String,
    _description: String,
    kind: &'static str,
    connected: Signal<bool>,
    connected_port: Signal<String>,
    connect: impl Fn(String) + Clone + 'static,
    disconnect: impl Fn() + Clone + 'static,
    dark: Memo<bool>,
) -> AnyElement {
    let border = reactive_color(dark.clone(), |palette| palette.border);
    let muted = reactive_color(dark.clone(), |palette| palette.muted);
    let subtle = reactive_color(dark.clone(), |palette| palette.subtle);
    let foreground = reactive_color(dark.clone(), |palette| palette.foreground);
    let hover = reactive_color(dark.clone(), |palette| palette.hover);
    let selected = reactive_color(dark.clone(), |palette| palette.selected);
    let accent = reactive_color(dark.clone(), |palette| palette.accent);
    let on_accent = reactive_color(dark.clone(), |palette| palette.on_accent);
    let success = reactive_color(dark, |palette| palette.success);

    let path_for_state = path.clone();
    let path_for_bg = path.clone();
    let path_for_icon = path.clone();
    let path_for_badge = path.clone();
    let path_for_press = path.clone();
    let path_for_label = path.clone();
    let path_for_button = path.clone();

    view()
        .flex_row()
        .items_center()
        .gap_4()
        .h(px(52.0))
        .px_4()
        .border_b_1()
        .border_color(move || rgb(border.get()))
        .bg(move || {
            if is_active_port(&path_for_bg, connected.get(), &connected_port.get()) {
                rgb(selected.get())
            } else {
                rgba(0x00000000)
            }
        })
        .hover(move |style: StyleRefinement| {
            style.bg(move || {
                if is_active_port(&path_for_state, connected.get(), &connected_port.get()) {
                    rgb(selected.get())
                } else {
                    rgb(hover.get())
                }
            })
        })
        .child(
            view()
                .w(px(340.0))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap_3()
                .overflow_hidden()
                .child(
                    view()
                        .size(px(30.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(RADIUS))
                        .bg(move || rgb(hover.get()))
                        .child(icon(IconName::Plug, 15.0).text_color(move || {
                            if is_active_port(
                                &path_for_icon,
                                connected.get(),
                                &connected_port.get(),
                            ) {
                                rgb(accent.get())
                            } else {
                                rgb(muted.get())
                            }
                        })),
                )
                .child(
                    view()
                        .flex_col()
                        .gap_0p5()
                        .overflow_hidden()
                        .child(
                            text(name)
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || rgb(foreground.get()))
                                .truncate(),
                        )
                        .child(
                            text(path.clone())
                                .text_xs()
                                .font_family(MONO_FAMILY)
                                .text_color(move || rgb(muted.get()))
                                .truncate(),
                        ),
                ),
        )
        .child(
            view().w(px(60.0)).flex_shrink_0().child(
                text(kind)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || rgb(subtle.get())),
            ),
        )
        .child(
            view()
                .w(px(120.0))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(view().size(px(6.0)).rounded_full().bg(move || {
                    if is_active_port(&path_for_badge, connected.get(), &connected_port.get()) {
                        rgb(success.get())
                    } else {
                        rgb(subtle.get())
                    }
                }))
                .child(
                    text({
                        let path = path.clone();
                        let connected = connected.clone();
                        let connected_port = connected_port.clone();
                        move || {
                            if is_active_port(&path, connected.get(), &connected_port.get()) {
                                "已连接"
                            } else {
                                "可用"
                            }
                        }
                    })
                    .text_xs()
                    .text_color(move || rgb(muted.get())),
                ),
        )
        .child(view().flex_1())
        .child(
            button()
                .on_press({
                    let path = path_for_press.clone();
                    let connected = connected.clone();
                    let connected_port = connected_port.clone();
                    let connect = connect.clone();
                    let disconnect = disconnect.clone();
                    move || {
                        press_device_action(
                            &path,
                            connected.clone(),
                            connected_port.clone(),
                            connect.clone(),
                            disconnect.clone(),
                        );
                    }
                })
                .cursor_pointer()
                .test_id(&format!("connect-{}", path))
                .h(px(CONTROL_HEIGHT))
                .px_3()
                .flex_row()
                .items_center()
                .justify_center()
                .rounded(px(RADIUS))
                .border_1()
                .border_color({
                    let path = path_for_button.clone();
                    let connected = connected.clone();
                    let connected_port = connected_port.clone();
                    let border = border.clone();
                    let accent = accent.clone();
                    move || {
                        if is_active_port(&path, connected.get(), &connected_port.get()) {
                            rgb(border.get())
                        } else {
                            rgb(accent.get())
                        }
                    }
                })
                .bg({
                    let path = path_for_button.clone();
                    let connected = connected.clone();
                    let connected_port = connected_port.clone();
                    let content = reactive_color(dark.clone(), |palette| palette.content);
                    let accent = accent.clone();
                    move || {
                        if is_active_port(&path, connected.get(), &connected_port.get()) {
                            rgb(content.get())
                        } else {
                            rgb(accent.get())
                        }
                    }
                })
                .hover({
                    let path = path_for_button.clone();
                    let connected = connected.clone();
                    let connected_port = connected_port.clone();
                    let accent = accent.clone();
                    let hover = hover.clone();
                    move |style: StyleRefinement| {
                        let path = path.clone();
                        let connected = connected.clone();
                        let connected_port = connected_port.clone();
                        let accent = accent.clone();
                        let hover = hover.clone();
                        style.bg(move || {
                            if is_active_port(&path, connected.get(), &connected_port.get()) {
                                rgb(hover.get())
                            } else {
                                rgb(accent.get())
                            }
                        })
                    }
                })
                .active(|style: StyleRefinement| style.opacity(0.85))
                .focus_visible(|style: StyleRefinement| {
                    style
                        .outline(px(2.0))
                        .outline_color(move || rgb(accent.get()))
                })
                .child(
                    text({
                        let path = path_for_label.clone();
                        let connected = connected.clone();
                        let connected_port = connected_port.clone();
                        move || disconnect_label(&path, connected.get(), &connected_port.get())
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color({
                        let path = path.clone();
                        let connected = connected.clone();
                        let connected_port = connected_port.clone();
                        let foreground = foreground.clone();
                        let on_accent = on_accent.clone();
                        move || {
                            if is_active_port(&path, connected.get(), &connected_port.get()) {
                                rgb(foreground.get())
                            } else {
                                rgb(on_accent.get())
                            }
                        }
                    }),
                )
                .into_element(),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::{disconnect_label, is_active_port};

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
    fn only_the_connected_port_is_active() {
        assert!(is_active_port("/dev/cu.one", true, "/dev/cu.one"));
        assert!(!is_active_port("/dev/cu.two", true, "/dev/cu.one"));
        assert!(!is_active_port("/dev/cu.one", false, "/dev/cu.one"));
    }
}
