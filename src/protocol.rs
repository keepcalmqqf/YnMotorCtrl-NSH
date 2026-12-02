#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    Uvw,
    IdIq,
    VdVq,
}


#[derive(Debug, Clone, Copy)]
pub enum MotorCommand {
    Start(u16),
    Stop,
}

#[derive(Debug, Clone)]
pub enum ProtocolEvent {
    Log(String),
    Sample(SampleKind, Vec<f32>),
}

#[derive(Debug, Default)]
pub struct SerialProtocol {
    buffer: Vec<u8>,
    log_line: String,
}

impl SerialProtocol {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<ProtocolEvent> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(frame) = self.next_frame() {
            let payload = frame.payload;
            match frame.pipe {
                0 => {
                    for byte in payload {
                        if byte == b'\n' {
                            if !self.log_line.is_empty() {
                                events.push(ProtocolEvent::Log(std::mem::take(&mut self.log_line)));
                            }
                        } else if byte >= 0x20 {
                            self.log_line.push(byte as char);
                        }
                    }
                }
                3 => {
                    for chunk in payload.chunks_exact(6) {
                        let values = [0, 2, 4]
                            .map(|offset| i16::from_le_bytes([chunk[offset], chunk[offset + 1]]) as f32 / 4096.0 * 3.3 / 0.12);
                        events.push(ProtocolEvent::Sample(SampleKind::Uvw, values.to_vec()));
                    }
                }
                4 => {
                    for chunk in payload.chunks_exact(8) {
                        let values = [0, 4].map(|offset| {
                            f32::from_le_bytes([chunk[offset], chunk[offset + 1], chunk[offset + 2], chunk[offset + 3]])
                        });
                        events.push(ProtocolEvent::Sample(SampleKind::IdIq, values.to_vec()));
                    }
                }
                5 => {
                    for chunk in payload.chunks_exact(8) {
                        let values = [0, 4].map(|offset| {
                            f32::from_le_bytes([chunk[offset], chunk[offset + 1], chunk[offset + 2], chunk[offset + 3]])
                        });
                        events.push(ProtocolEvent::Sample(SampleKind::VdVq, values.to_vec()));
                    }
                }
                _ => {}
            }
        }
        events
    }

    fn next_frame(&mut self) -> Option<Frame> {
        while self.buffer.len() >= 6 {
            if self.buffer[0] != 0xaa {
                self.buffer.remove(0);
                continue;
            }
            if self.buffer[5] != 0x55 {
                self.buffer.remove(0);
                continue;
            }
            let pipe = self.buffer[1] & 0x0f;
            let length = self.buffer[2] as usize;
            if length > 58 || self.buffer.len() < 6 + length {
                return None;
            }
            let payload = self.buffer[6..6 + length].to_vec();
            self.buffer.drain(0..6 + length);
            return Some(Frame { pipe, payload });
        }
        None
    }

    pub fn command(&self, command: MotorCommand) -> Vec<u8> {
        let payload = match command {
            MotorCommand::Start(rpm) => vec![0x01, (rpm & 0xff) as u8, (rpm >> 8) as u8],
            MotorCommand::Stop => vec![0x00],
        };
        let pipe = 0x21;
        let length = payload.len() as u8;
        let payload_crc = crc8(&payload);
        let header_crc = crc8(&[pipe, length, payload_crc]);
        let mut frame = vec![0xaa, pipe, length, payload_crc, header_crc, 0x55];
        frame.extend(payload);
        frame
    }
}

struct Frame {
    pipe: u8,
    payload: Vec<u8>,
}

fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for byte in bytes {
        crc ^= *byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
    }
    crc
}
