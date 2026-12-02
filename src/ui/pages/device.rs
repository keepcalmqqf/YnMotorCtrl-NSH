//! The device page: serial port scanning and connection.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::core::transport::{self, SerialDevice};
use crate::ui::icons::IconName;
use crate::ui::widgets::{baud_select, icon_tile, reactive_color};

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
                                        let persist_display = persist_display.clone();
                                        let apply_baud = apply_baud.clone();
                                        move |rate| {
                                            apply_baud(rate);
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
                                .child(icon_tile(IconName::Device, dark.clone()))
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

fn device_card(
    name: String,
    path: String,
    description: String,
    kind: &'static str,
    connected: Signal<bool>,
    connected_port: Signal<String>,
    connect: impl Fn(String) + Clone + 'static,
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
            let connected = connected.clone();
            let connected_port = connected_port.clone();
            let accent = accent.clone();
            let card_border = card_border.clone();
            move || {
                if is_active_port(&path, connected.get(), &connected_port.get()) {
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
                        .size(px(48.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg({
                            let accent = accent.clone();
                            move || rgb(accent.get()).opacity(0.12)
                        })
                        .child(
                            text(kind)
                                .text_base()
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
                            let connected = connected.clone();
                            let connected_port = connected_port.clone();
                            let success = success.clone();
                            let subtle = subtle.clone();
                            move || {
                                if is_active_port(&path, connected.get(), &connected_port.get()) {
                                    rgb(success.get())
                                } else {
                                    rgb(subtle.get())
                                }
                            }
                        }))
                        .child(
                            text({
                                let path = path.clone();
                                let connected = connected.clone();
                                let connected_port = connected_port.clone();
                                move || {
                                    if is_active_port(&path, connected.get(), &connected_port.get())
                                    {
                                        "已连接"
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
                        .test_id(&format!("connect-{}", path))
                        .px_4()
                        .py_2()
                        .rounded(px(9.0))
                        .bg({
                            let path = path.clone();
                            let connected = connected.clone();
                            let connected_port = connected_port.clone();
                            let secondary_button = secondary_button.clone();
                            let accent = accent.clone();
                            move || {
                                if is_active_port(&path, connected.get(), &connected_port.get()) {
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
                                let connected = connected.clone();
                                let connected_port = connected_port.clone();
                                move || {
                                    disconnect_label(&path, connected.get(), &connected_port.get())
                                }
                            })
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color({
                                let path = path.clone();
                                let connected = connected.clone();
                                let connected_port = connected_port.clone();
                                let secondary_button_text = secondary_button_text.clone();
                                let on_accent = on_accent.clone();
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
