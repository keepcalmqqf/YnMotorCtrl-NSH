use std::io::{BufReader, Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use std::net::TcpStream;

#[cfg(unix)]
type BridgeStream = UnixStream;
#[cfg(windows)]
type BridgeStream = TcpStream;

#[derive(Clone)]
pub struct SerialTransportHandle {
    state: Arc<Mutex<Option<BridgeStream>>>,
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
        let state = self.state.clone();
        thread::spawn(move || {
            let mut stream = match state.lock().unwrap().take() {
                Some(stream) => stream,
                None => return,
            };
            let mut reader = BufReader::new(&mut stream);
            let mut buffer = [0u8; 256];
            let listener: Arc<dyn Fn(&[u8]) + Send + Sync> = Arc::new(listener);
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(size) => listener(&buffer[..size]),
                    Err(_) => break,
                }
            }
        });
    }

    pub fn send(&self, bytes: &[u8]) {
        if let Some(stream) = self.state.lock().unwrap().as_mut() {
            let _ = stream.write_all(bytes);
            let _ = stream.flush();
        }
    }

    pub fn close(&self) {
        *self.state.lock().unwrap() = None;
    }
}

pub fn open(path: &str, _baud: u32) -> Result<SerialTransportHandle, String> {
    let stream = connect(path).map_err(|error| error.to_string())?;
    Ok(SerialTransportHandle {
        state: Arc::new(Mutex::new(Some(stream))),
        id: next_id(),
    })
}

#[cfg(unix)]
fn connect(path: &str) -> std::io::Result<BridgeStream> {
    if !std::path::Path::new(path).exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("串口不存在：{path}"),
        ));
    }
    UnixStream::connect(path)
}

#[cfg(windows)]
fn connect(path: &str) -> std::io::Result<BridgeStream> {
    if path.starts_with("COM") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Windows 请使用本机串口桥接服务的 TCP 地址，例如 127.0.0.1:8765",
        ));
    }
    TcpStream::connect(path)
}

#[cfg(not(any(unix, windows)))]
fn connect(path: &str) -> std::io::Result<BridgeStream> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!("此平台不支持串口桥接：{path}"),
    ))
}

fn next_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
