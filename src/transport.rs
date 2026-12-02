use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serialport::{DataBits, FlowControl, Parity, SerialPort, SerialPortType, StopBits};

pub const SERIAL_FRAME: &str = "8-N-1";
pub const FLOW_CONTROL: &str = "无流控";
pub const READ_TIMEOUT: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerialDevice {
    pub path: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone)]
pub struct SerialTransportHandle {
    write: Arc<Mutex<Option<Box<dyn SerialPort>>>>,
    closed: Arc<AtomicBool>,
    id: u64,
}

impl PartialEq for SerialTransportHandle {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for SerialTransportHandle {}

impl SerialTransportHandle {
    pub fn on_data<F>(&self, listener: F)
    where
        F: Fn(&[u8]) + Send + Sync + 'static,
    {
        let write = self.write.clone();
        let closed = self.closed.clone();
        thread::spawn(move || {
            let mut reader = match write
                .lock()
                .unwrap()
                .as_mut()
                .and_then(|port| port.try_clone().ok())
            {
                Some(stream) => stream,
                None => return,
            };
            let mut buffer = [0u8; 256];
            let listener: Arc<dyn Fn(&[u8]) + Send + Sync> = Arc::new(listener);
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => {
                        closed.store(true, Ordering::Release);
                        break;
                    }
                    Ok(size) => listener(&buffer[..size]),
                    Err(error) if error.kind() == std::io::ErrorKind::TimedOut => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        closed.store(true, Ordering::Release);
                        break;
                    }
                }
                if closed.load(Ordering::Acquire) {
                    break;
                }
            }
        });
    }

    pub fn send(&self, bytes: &[u8]) -> Result<(), String> {
        let mut guard = self.write.lock().unwrap();
        let Some(port) = guard.as_mut() else {
            return Err("串口未打开".to_owned());
        };
        port.write_all(bytes)
            .and_then(|()| port.flush())
            .map_err(|error| error.to_string())
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        *self.write.lock().unwrap() = None;
    }
}

pub fn list_devices() -> Result<Vec<SerialDevice>, String> {
    let ports = serialport::available_ports().map_err(|error| error.to_string())?;
    let mut devices = Vec::with_capacity(ports.len());
    for port in ports {
        if cfg!(target_os = "macos") && is_duplicate_macos_dialin_port(&port.port_name, &devices) {
            continue;
        }
        let (name, description) = match port.port_type {
            SerialPortType::UsbPort(info) => {
                let name = info
                    .product
                    .unwrap_or_else(|| format!("USB 串口 {}", info.pid))
                    .trim()
                    .to_owned();
                let vendor = info.manufacturer.unwrap_or_default().trim().to_owned();
                let serial = info.serial_number.unwrap_or_default().trim().to_owned();
                let description = match (vendor.is_empty(), serial.is_empty()) {
                    (false, false) => format!("USB {vendor} · SN {serial}"),
                    (false, true) => format!("USB {vendor}"),
                    (true, false) => format!("USB · SN {serial}"),
                    (true, true) => {
                        format!("USB {vid:04x}:{pid:04x}", vid = info.vid, pid = info.pid)
                    }
                };
                (
                    if name.is_empty() {
                        "USB 串口".to_owned()
                    } else {
                        name
                    },
                    description,
                )
            }
            SerialPortType::BluetoothPort => {
                ("蓝牙串口".to_owned(), "Bluetooth Serial Port".to_owned())
            }
            SerialPortType::PciPort => ("板载串口".to_owned(), "PCI Serial Port".to_owned()),
            SerialPortType::Unknown => ("串口设备".to_owned(), "Serial Port".to_owned()),
        };
        devices.push(SerialDevice {
            path: port.port_name,
            name,
            description,
        });
    }
    Ok(devices)
}

#[cfg(target_os = "macos")]
fn is_duplicate_macos_dialin_port(path: &str, devices: &[SerialDevice]) -> bool {
    let Some(stem) = path.strip_prefix("/dev/tty.") else {
        return false;
    };
    let callout_path = format!("/dev/cu.{stem}");
    devices.iter().any(|device| device.path == callout_path)
}

#[cfg(not(target_os = "macos"))]
fn is_duplicate_macos_dialin_port(_path: &str, _devices: &[SerialDevice]) -> bool {
    false
}

pub fn open(path: &str, baud: u32) -> Result<SerialTransportHandle, String> {
    let port = serialport::new(path, baud)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::One)
        .flow_control(FlowControl::None)
        .timeout(READ_TIMEOUT)
        .open()
        .map_err(|error| format!("{path}：{error}"))?;
    port.clear(serialport::ClearBuffer::All)
        .map_err(|error| format!("清空 {path} 缓冲区失败：{error}"))?;
    Ok(SerialTransportHandle {
        write: Arc::new(Mutex::new(Some(port))),
        closed: Arc::new(AtomicBool::new(false)),
        id: next_id(),
    })
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_callout_and_dialin_ports_collapse_to_one_device() {
        let mut devices = Vec::new();
        let mut visible = Vec::new();
        for port in [
            "/dev/cu.debug-console",
            "/dev/tty.debug-console",
            "/dev/cu.wlan-debug",
            "/dev/tty.wlan-debug",
        ] {
            if is_duplicate_macos_dialin_port(port, &devices) {
                continue;
            }
            devices.push(SerialDevice {
                path: port.to_owned(),
                name: "test".to_owned(),
                description: "PCI Serial Port".to_owned(),
            });
            visible.push(port);
        }

        assert_eq!(visible, ["/dev/cu.debug-console", "/dev/cu.wlan-debug"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_unrelated_tty_port_is_kept() {
        let existing = [SerialDevice {
            path: "/dev/cu.debug-console".to_owned(),
            name: "debug-console".to_owned(),
            description: "PCI Serial Port".to_owned(),
        }];

        assert!(is_duplicate_macos_dialin_port(
            "/dev/tty.debug-console",
            &existing
        ));
        assert!(!is_duplicate_macos_dialin_port(
            "/dev/tty.usbmodem1234",
            &existing
        ));
    }
}
