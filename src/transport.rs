use std::io::{BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone)]
pub struct SerialTransportHandle {
    state: Arc<Mutex<Option<UnixStream>>>,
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
    if !Path::new(path).exists() {
        return Err(format!("串口不存在：{}", path));
    }
    UnixStream::connect(path)
        .map(|stream| SerialTransportHandle {
            state: Arc::new(Mutex::new(Some(stream))),
            id: next_id(),
        })
        .map_err(|error| error.to_string())
}

fn next_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
