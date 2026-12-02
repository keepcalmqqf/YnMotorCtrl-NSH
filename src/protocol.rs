use std::time::{Duration, Instant};

pub const PIPE_LOG: u8 = 0x00;
pub const PIPE_ACK: u8 = 0x01;
pub const PIPE_HEARTBEAT_REQUEST: u8 = 0x02;
pub const PIPE_HEARTBEAT_RESPONSE: u8 = 0x03;
pub const PIPE_UVW: u8 = 0x03;
pub const PIPE_ID_IQ: u8 = 0x04;
pub const PIPE_VD_VQ: u8 = 0x05;
pub const PIPE_COMMAND: u8 = 0x21;

pub const FRAME_HEADER: u8 = 0xaa;
pub const FRAME_TAIL: u8 = 0x55;
pub const MAX_PAYLOAD: usize = 58;
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(500);
pub const LINK_TIMEOUT: Duration = Duration::from_millis(700);
pub const PARTIAL_FRAME_TIMEOUT: Duration = Duration::from_millis(50);
pub const COMMAND_TIMEOUT: Duration = Duration::from_millis(300);

const UVW_ADC_REFERENCE: f32 = 3.3;
const UVW_ADC_RESOLUTION: f32 = 4096.0;
pub const UVW_SHUNT_GAIN: f32 = 0.12;

const COMMAND_START: u8 = 0x01;
const COMMAND_STOP: u8 = 0x00;
const ACK_ACCEPTED: u8 = 0x00;

pub fn uvw_adc_to_amps(raw: i16, gain: f32) -> f32 {
    raw as f32 / UVW_ADC_RESOLUTION * UVW_ADC_REFERENCE / gain.max(f32::EPSILON)
}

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinkState {
    #[default]
    Offline,
    Online,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    InvalidHeaderCrc,
    InvalidPayloadCrc,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidHeaderCrc => formatter.write_str("包头 CRC 校验失败"),
            Self::InvalidPayloadCrc => formatter.write_str("负载 CRC 校验失败"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone)]
pub enum ProtocolEvent {
    Log(String),
    Sample(SampleKind, Vec<f32>),
    Traffic,
    Outbound(Vec<u8>),
    CommandAck { accepted: bool },
    CommandTimeout,
    LinkState(LinkState),
    Error(String),
}

#[derive(Debug, Default)]
pub struct SerialProtocol {
    buffer: Vec<u8>,
    log_line: Vec<u8>,
    uvw_gain: f32,
    last_frame: Option<Instant>,
    pending_since: Option<Instant>,
    last_heartbeat: Option<Instant>,
    pending_command: Option<Instant>,
    link_state: LinkState,
}

impl SerialProtocol {
    pub fn new() -> Self {
        Self {
            uvw_gain: UVW_SHUNT_GAIN,
            ..Self::default()
        }
    }

    pub fn set_uvw_gain(&mut self, gain: f32) {
        if gain.is_finite() && gain > 0.0 {
            self.uvw_gain = gain;
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<ProtocolEvent> {
        let now = Instant::now();
        self.buffer.extend_from_slice(bytes);
        if self.pending_since.is_none() && !self.buffer.is_empty() {
            self.pending_since = Some(now);
        }
        let mut events = Vec::new();
        loop {
            let frame = match self.next_frame() {
                Ok(Some(frame)) => frame,
                Ok(None) => break,
                Err(error) => {
                    events.push(ProtocolEvent::Error(error.to_string()));
                    continue;
                }
            };
            self.last_frame = Some(now);
            self.pending_since = None;
            events.push(ProtocolEvent::Traffic);
            let payload = frame.payload;
            if frame.pipe == PIPE_HEARTBEAT_REQUEST && payload.is_empty() {
                events.push(ProtocolEvent::Outbound(
                    self.heartbeat(PIPE_HEARTBEAT_RESPONSE),
                ));
                continue;
            }
            if frame.pipe == PIPE_HEARTBEAT_RESPONSE && payload.is_empty() {
                continue;
            }
            match frame.pipe {
                PIPE_ACK => {
                    let accepted = payload.first().is_none_or(|status| *status == ACK_ACCEPTED);
                    self.pending_command = None;
                    events.push(ProtocolEvent::CommandAck { accepted });
                }
                PIPE_LOG => {
                    for byte in payload {
                        if byte == b'\n' {
                            if !self.log_line.is_empty() {
                                events.push(ProtocolEvent::Log(
                                    String::from_utf8_lossy(&std::mem::take(&mut self.log_line))
                                        .into_owned(),
                                ));
                            }
                        } else if byte >= 0x20 {
                            self.log_line.push(byte);
                        }
                    }
                }
                PIPE_UVW => {
                    for chunk in payload.chunks_exact(6) {
                        let values = [0, 2, 4].map(|offset| {
                            uvw_adc_to_amps(
                                i16::from_le_bytes([chunk[offset], chunk[offset + 1]]),
                                self.uvw_gain,
                            )
                        });
                        events.push(ProtocolEvent::Sample(SampleKind::Uvw, values.to_vec()));
                    }
                }
                PIPE_ID_IQ => {
                    for chunk in payload.chunks_exact(8) {
                        let values = [0, 4].map(|offset| {
                            f32::from_le_bytes([
                                chunk[offset],
                                chunk[offset + 1],
                                chunk[offset + 2],
                                chunk[offset + 3],
                            ])
                        });
                        events.push(ProtocolEvent::Sample(SampleKind::IdIq, values.to_vec()));
                    }
                }
                PIPE_VD_VQ => {
                    for chunk in payload.chunks_exact(8) {
                        let values = [0, 4].map(|offset| {
                            f32::from_le_bytes([
                                chunk[offset],
                                chunk[offset + 1],
                                chunk[offset + 2],
                                chunk[offset + 3],
                            ])
                        });
                        events.push(ProtocolEvent::Sample(SampleKind::VdVq, values.to_vec()));
                    }
                }
                _ => {}
            }
        }
        events
    }

    pub fn tick(&mut self) -> Vec<ProtocolEvent> {
        let now = Instant::now();
        let mut events = Vec::new();
        if let Some(at) = self.pending_since
            && now.duration_since(at) >= PARTIAL_FRAME_TIMEOUT
        {
            self.buffer.clear();
            self.pending_since = None;
            events.push(ProtocolEvent::Error(
                "半包超时，已丢弃并重新找帧头".to_owned(),
            ));
        }
        let online = self
            .last_frame
            .is_some_and(|at| now.duration_since(at) < LINK_TIMEOUT);
        let next_state = if online {
            LinkState::Online
        } else {
            LinkState::Offline
        };
        if next_state != self.link_state {
            self.link_state = next_state;
            events.push(ProtocolEvent::LinkState(next_state));
        }
        if self.link_state == LinkState::Online
            && self
                .last_heartbeat
                .is_none_or(|at| now.duration_since(at) >= HEARTBEAT_INTERVAL)
        {
            self.last_heartbeat = Some(now);
            events.push(ProtocolEvent::Outbound(
                self.heartbeat(PIPE_HEARTBEAT_REQUEST),
            ));
        }
        if self
            .pending_command
            .is_some_and(|at| now.duration_since(at) >= COMMAND_TIMEOUT)
        {
            self.pending_command = None;
            events.push(ProtocolEvent::CommandTimeout);
        }
        events
    }

    pub fn mark_connected(&mut self) {
        let now = Instant::now();
        self.last_frame = Some(now);
        self.last_heartbeat = Some(now);
        self.link_state = LinkState::Online;
    }

    pub fn mark_disconnected(&mut self) {
        self.buffer.clear();
        self.log_line.clear();
        self.last_frame = None;
        self.pending_since = None;
        self.last_heartbeat = None;
        self.pending_command = None;
        self.link_state = LinkState::Offline;
    }

    fn heartbeat(&self, pipe: u8) -> Vec<u8> {
        let mut frame = vec![FRAME_HEADER, pipe, 0, 0, 0, FRAME_TAIL];
        frame[3] = crc8(&[]);
        frame[4] = crc8(&frame[1..4]);
        frame
    }

    fn next_frame(&mut self) -> Result<Option<Frame>, ParseError> {
        while self.buffer.len() >= 6 {
            if self.buffer[0] != FRAME_HEADER || self.buffer[5] != FRAME_TAIL {
                self.buffer.remove(0);
                continue;
            }
            let length = self.buffer[2] as usize;
            if length > MAX_PAYLOAD || self.buffer.len() < 6 + length {
                return Ok(None);
            }
            if crc8(&self.buffer[1..4]) != self.buffer[4] {
                self.buffer.remove(0);
                return Err(ParseError::InvalidHeaderCrc);
            }
            let payload = self.buffer[6..6 + length].to_vec();
            if crc8(&payload) != self.buffer[3] {
                self.buffer.drain(0..6 + length);
                return Err(ParseError::InvalidPayloadCrc);
            }
            let pipe = self.buffer[1] & 0x0f;
            self.buffer.drain(0..6 + length);
            return Ok(Some(Frame { pipe, payload }));
        }
        Ok(None)
    }

    pub fn command(&self, command: MotorCommand) -> Vec<u8> {
        let payload = match command {
            MotorCommand::Start(rpm) => vec![COMMAND_START, (rpm & 0xff) as u8, (rpm >> 8) as u8],
            MotorCommand::Stop => vec![COMMAND_STOP],
        };
        let pipe = PIPE_COMMAND;
        let length = payload.len() as u8;
        let payload_crc = crc8(&payload);
        let header_crc = crc8(&[pipe, length, payload_crc]);
        let mut frame = vec![
            FRAME_HEADER,
            pipe,
            length,
            payload_crc,
            header_crc,
            FRAME_TAIL,
        ];
        frame.extend(payload);
        frame
    }

    pub fn send_command(&mut self, command: MotorCommand) -> Vec<u8> {
        self.pending_command = Some(Instant::now());
        self.command(command)
    }

    pub fn cancel_command(&mut self) {
        self.pending_command = None;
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
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(pipe: u8, payload: &[u8]) -> Vec<u8> {
        let payload_crc = crc8(payload);
        let mut header = vec![pipe, payload.len() as u8, payload_crc];
        let header_crc = crc8(&header);
        header.push(header_crc);
        let mut bytes = vec![FRAME_HEADER];
        bytes.extend(header);
        bytes.push(FRAME_TAIL);
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn parses_and_dispatches_valid_frame() {
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(0, b"hello\n"));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "hello"))
        );
    }

    #[test]
    fn rejects_invalid_header_crc() {
        let mut bytes = frame(0, b"hello\n");
        bytes[4] ^= 0xff;
        let events = SerialProtocol::new().feed(&bytes);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_)))
        );
    }

    #[test]
    fn rejects_invalid_payload_crc() {
        let mut bytes = frame(0, b"hello\n");
        let payload_index = bytes.len() - 6;
        bytes[payload_index] ^= 0xff;
        let events = SerialProtocol::new().feed(&bytes);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_)))
        );
    }

    #[test]
    fn heartbeat_request_gets_response() {
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(PIPE_HEARTBEAT_REQUEST, &[]));
        assert!(events.iter().any(|event| matches!(event, ProtocolEvent::Outbound(bytes) if bytes[1] == PIPE_HEARTBEAT_RESPONSE)));
    }

    #[test]
    fn uvw_pipe_is_not_swallowed_by_heartbeat_handling() {
        let mut protocol = SerialProtocol::new();
        let payload = 1000_i16.to_le_bytes();
        let payload = [payload[0], payload[1], 0, 0, 0, 0];
        let events = protocol.feed(&frame(PIPE_UVW, &payload));
        let sample = events
            .iter()
            .find_map(|event| match event {
                ProtocolEvent::Sample(SampleKind::Uvw, values) => Some(values.clone()),
                _ => None,
            })
            .expect("pipe3 must still parse UVW samples");
        assert_eq!(sample.len(), 3);
        assert!((sample[0] - uvw_adc_to_amps(1000, UVW_SHUNT_GAIN)).abs() < f32::EPSILON);
    }

    #[test]
    fn configurable_uvw_gain_changes_the_current() {
        assert_eq!(uvw_adc_to_amps(0, UVW_SHUNT_GAIN), 0.0);
        let nominal = uvw_adc_to_amps(1000, UVW_SHUNT_GAIN);
        let doubled = uvw_adc_to_amps(1000, UVW_SHUNT_GAIN * 2.0);
        assert!((nominal / 2.0 - doubled).abs() < f32::EPSILON);
    }

    #[test]
    fn disconnected_state_is_reset() {
        let mut protocol = SerialProtocol::new();
        protocol.feed(&frame(0, b"hello\n"));
        protocol.mark_disconnected();
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Outbound(_)))
        );
        assert!(protocol.tick().is_empty());
    }

    #[test]
    fn start_command_frame_is_well_formed() {
        let protocol = SerialProtocol::new();
        let frame = protocol.command(MotorCommand::Start(1200));
        let payload = [0x01, 0xb0, 0x04];
        assert_eq!(frame[0], FRAME_HEADER);
        assert_eq!(frame[1], PIPE_COMMAND);
        assert_eq!(frame[2], payload.len() as u8);
        assert_eq!(frame[3], crc8(&payload));
        assert_eq!(
            frame[4],
            crc8(&[PIPE_COMMAND, payload.len() as u8, crc8(&payload)])
        );
        assert_eq!(frame[5], FRAME_TAIL);
        assert_eq!(&frame[6..], &payload);
    }

    #[test]
    fn stop_command_frame_is_well_formed() {
        let protocol = SerialProtocol::new();
        let frame = protocol.command(MotorCommand::Stop);
        assert_eq!(frame[1], PIPE_COMMAND);
        assert_eq!(frame[2], 1);
        assert_eq!(frame[3], crc8(&[0x00]));
        assert_eq!(frame[4], crc8(&[PIPE_COMMAND, 1, crc8(&[0x00])]));
        assert_eq!(&frame[6..], &[0x00]);
    }

    #[test]
    fn command_ack_clears_pending_command() {
        let mut protocol = SerialProtocol::new();
        protocol.send_command(MotorCommand::Start(900));
        let events = protocol.feed(&frame(PIPE_ACK, &[ACK_ACCEPTED]));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandAck { accepted: true }))
        );
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandTimeout))
        );
    }

    #[test]
    fn rejected_command_ack_is_reported() {
        let mut protocol = SerialProtocol::new();
        protocol.send_command(MotorCommand::Stop);
        let events = protocol.feed(&frame(PIPE_ACK, &[0x02]));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandAck { accepted: false }))
        );
    }

    #[test]
    fn command_times_out_without_ack() {
        let mut protocol = SerialProtocol::new();
        protocol.send_command(MotorCommand::Start(600));
        std::thread::sleep(COMMAND_TIMEOUT + Duration::from_millis(50));
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandTimeout))
        );
    }
}
