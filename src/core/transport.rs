use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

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
    #[cfg(unix)]
    read_port: Arc<Mutex<Option<serialport::TTYPort>>>,
    #[cfg(unix)]
    wake_read: Arc<Mutex<Option<OwnedFd>>>,
    #[cfg(unix)]
    wake: Arc<Mutex<Option<OwnedFd>>>,
    #[cfg(unix)]
    reader: Arc<Mutex<Option<thread::JoinHandle<()>>>>,
    id: u64,
}

impl PartialEq for SerialTransportHandle {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for SerialTransportHandle {}

impl SerialTransportHandle {
    #[cfg(unix)]
    pub fn on_data<F>(&self, listener: F)
    where
        F: Fn(&[u8]) + Send + Sync + 'static,
    {
        let Some(mut reader) = self.read_port.lock().unwrap().take() else {
            return;
        };
        let Some(wake) = self.wake_read.lock().unwrap().take() else {
            return;
        };
        let closed = self.closed.clone();
        let handle = thread::spawn(move || {
            let mut poll_fds = [
                libc::pollfd {
                    fd: reader.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: wake.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let mut buffer = [0u8; 256];
            let listener: Arc<dyn Fn(&[u8]) + Send + Sync> = Arc::new(listener);
            loop {
                if closed.load(Ordering::Acquire) {
                    break;
                }
                poll_fds[0].revents = 0;
                poll_fds[1].revents = 0;
                let ready = unsafe { libc::poll(poll_fds.as_mut_ptr(), poll_fds.len() as _, 100) };
                if ready < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if ready == 0 {
                    continue;
                }
                if poll_fds[1].revents != 0 {
                    break;
                }
                if poll_fds[0].revents == 0 {
                    continue;
                }
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(size) => listener(&buffer[..size]),
                    Err(error) if error.kind() == std::io::ErrorKind::TimedOut => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        *self.reader.lock().unwrap() = Some(handle);
    }

    #[cfg(not(unix))]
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

    /// Applies a new baud rate to an already-open port, matching Qt's
    /// `setBaudRate` on a live `QSerialPort`. The reader keeps the same handle.
    pub fn set_baud(&self, baud: u32) -> Result<(), String> {
        let mut guard = self.write.lock().unwrap();
        let Some(port) = guard.as_mut() else {
            return Err("串口未打开".to_owned());
        };
        port.set_baud_rate(baud)
            .map_err(|error| format!("设置波特率 {baud} 失败：{error}"))
    }

    /// The rate the OS actually applied, used to mirror Qt's
    /// `connectPort()` early return (same port *and* same live baud rate).
    pub fn baud_rate(&self) -> Option<u32> {
        self.write
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|port| port.baud_rate().ok())
    }

    #[cfg(unix)]
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        if let Some(wake) = self.wake.lock().unwrap().take() {
            let byte = 1u8;
            unsafe {
                libc::write(
                    wake.as_raw_fd(),
                    &byte as *const u8 as *const libc::c_void,
                    1,
                );
            }
        }
        *self.read_port.lock().unwrap() = None;
        *self.write.lock().unwrap() = None;
        if let Some(reader) = self.reader.lock().unwrap().take() {
            let _ = reader.join();
        }
    }

    #[cfg(not(unix))]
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

#[cfg(unix)]
pub fn open(path: &str, baud: u32) -> Result<SerialTransportHandle, String> {
    let port = serialport::new(path, baud)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::One)
        .flow_control(FlowControl::None)
        .timeout(READ_TIMEOUT)
        .open_native()
        .map_err(|error| format!("{path}：{error}"))?;
    // Qt's `connectPort()` opens the port without clearing its buffers, so
    // bytes already queued by the device stay in the stream.
    let read_port = port
        .try_clone_native()
        .map_err(|error| format!("克隆 {path} 读句柄失败：{error}"))?;
    let (wake_read, wake) = wake_pair()?;
    Ok(SerialTransportHandle {
        write: Arc::new(Mutex::new(Some(Box::new(port) as Box<dyn SerialPort>))),
        closed: Arc::new(AtomicBool::new(false)),
        read_port: Arc::new(Mutex::new(Some(read_port))),
        wake_read: Arc::new(Mutex::new(Some(wake_read))),
        wake: Arc::new(Mutex::new(Some(wake))),
        reader: Arc::new(Mutex::new(None)),
        id: next_id(),
    })
}

#[cfg(not(unix))]
pub fn open(path: &str, baud: u32) -> Result<SerialTransportHandle, String> {
    let port = serialport::new(path, baud)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::One)
        .flow_control(FlowControl::None)
        .timeout(READ_TIMEOUT)
        .open()
        .map_err(|error| format!("{path}：{error}"))?;
    Ok(SerialTransportHandle {
        write: Arc::new(Mutex::new(Some(port))),
        closed: Arc::new(AtomicBool::new(false)),
        id: next_id(),
    })
}

#[cfg(unix)]
fn wake_pair() -> Result<(OwnedFd, OwnedFd), String> {
    let mut fds = [0i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(format!(
            "创建串口唤醒管道失败：{}",
            std::io::Error::last_os_error()
        ));
    }
    for fd in fds {
        unsafe {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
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
