use std::time::{Duration, Instant};

pub const PIPE_LOG: u8 = 0x00;
pub const PIPE_ACK: u8 = 0x01;
// Heartbeat frames carry a functional code in the high nibble:
// PIPE_FUNC_HEARTBEAT = 1 → request 0x10, response 0x11 (ynDataObject.c).
pub const PIPE_HEARTBEAT_REQUEST: u8 = 0x10;
pub const PIPE_HEARTBEAT_RESPONSE: u8 = 0x11;
pub const PIPE_UVW: u8 = 0x03;
pub const PIPE_ID_IQ: u8 = 0x04;
pub const PIPE_VD_VQ: u8 = 0x05;
pub const PIPE_COMMAND: u8 = 0x21;

pub const FRAME_HEADER: u8 = 0xaa;
pub const FRAME_TAIL: u8 = 0x55;
pub const MAX_PAYLOAD: usize = 58;
/// All timing constants below are expressed in the firmware's 10ms tick
/// (`ynDataObject.c`): 50 ticks ≈ 500ms, 70 ticks ≈ 700ms, 5 ticks ≈ 50ms.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(500);
pub const LINK_TIMEOUT: Duration = Duration::from_millis(700);
pub const PARTIAL_FRAME_TIMEOUT: Duration = Duration::from_millis(50);
pub const COMMAND_TIMEOUT: Duration = Duration::from_millis(300);

const COMMAND_START: u8 = 0x01;
const COMMAND_STOP: u8 = 0x00;
const ACK_ACCEPTED: u8 = 0x00;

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

/// A validated frame payload handed to the sampling layer. The protocol layer
/// does not decode sample groups: payloads can end mid-group (58 is not a
/// multiple of 6 or 8), so only the aggregator may split them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipePayload {
    pub pipe: u8,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum ProtocolEvent {
    Log(String),
    PipeData(PipePayload),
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
    last_frame: Option<Instant>,
    pending_since: Option<Instant>,
    last_outbound: Option<Instant>,
    ever_connected: bool,
    pending_command: Option<Instant>,
    link_state: LinkState,
}

impl SerialProtocol {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<ProtocolEvent> {
        let now = Instant::now();
        if !bytes.is_empty() {
            self.buffer.extend_from_slice(bytes);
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
            // Any valid frame (data or heartbeat) refreshes link liveness.
            self.pending_since = None;
            events.push(ProtocolEvent::Traffic);
            let payload = frame.payload;
            // Functional-code frames are matched on the full pipe_id byte,
            // before the low-4-bit user pipe masking (ynDataObject.c).
            if frame.pipe == PIPE_HEARTBEAT_REQUEST && payload.is_empty() {
                events.push(ProtocolEvent::Outbound(
                    self.heartbeat(PIPE_HEARTBEAT_RESPONSE),
                ));
                continue;
            }
            if frame.pipe == PIPE_HEARTBEAT_RESPONSE && payload.is_empty() {
                continue;
            }
            if frame.pipe > 0x0f {
                // Any other functional frame is not a user pipe; discard it.
                continue;
            }
            if payload.is_empty() && frame.pipe != PIPE_ACK {
                // An empty payload on an rx pipe is an ack frame, not data.
                // The firmware auto-ack is empty, so PIPE_ACK must still pass.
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
                                if self.log_line.last() == Some(&b'\r') {
                                    self.log_line.pop();
                                }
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
                PIPE_UVW | PIPE_ID_IQ | PIPE_VD_VQ => {
                    events.push(ProtocolEvent::PipeData(PipePayload {
                        pipe: frame.pipe,
                        bytes: payload,
                    }));
                }
                _ => {}
            }
        }
        // If a partial frame remains after this read, start the half-package
        // timer from now (the firmware resets it on every byte that arrives).
        if !self.buffer.is_empty() && self.pending_since.is_none() {
            self.pending_since = Some(now);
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
        // Firmware semantics (ynDataObject.c): if no data has been received
        // for HEARTBEAT_INTERVAL, actively probe with 0x10. This keeps working
        // even after isLink() went offline, which is exactly when a heartbeats
        // is needed to bring the link back. `ever_connected` prevents probing
        // before the user has opened a port.
        if self.ever_connected
            && self
                .last_frame
                .is_none_or(|at| now.duration_since(at) >= HEARTBEAT_INTERVAL)
            && self
                .last_outbound
                .is_none_or(|at| now.duration_since(at) >= HEARTBEAT_INTERVAL)
        {
            self.last_outbound = Some(now);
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
        self.last_outbound = Some(now);
        self.ever_connected = true;
        self.link_state = LinkState::Online;
    }

    pub fn mark_disconnected(&mut self) {
        self.buffer.clear();
        self.log_line.clear();
        self.last_frame = None;
        self.pending_since = None;
        self.last_outbound = None;
        self.ever_connected = false;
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
            if length > MAX_PAYLOAD {
                // The firmware drops an out-of-range length immediately; do
                // not stall waiting for bytes that can never form a frame.
                self.buffer.remove(0);
                continue;
            }
            if self.buffer.len() < 6 + length {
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
            let pipe = self.buffer[1];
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

/// CRC8: poly 0x07, init 0x00, no reflection, no final XOR.
/// `"123456789" → 0xF4` (CRC-8/SMBus variant, tool_crc8.c).
const CRC8_TABLE: [u8; 256] = build_crc8_table();

const fn build_crc8_table() -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut crc = index as u8;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

pub fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for byte in bytes {
        crc = CRC8_TABLE[(crc ^ *byte) as usize];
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
    fn crc8_matches_the_firmware_vector() {
        // "123456789" -> 0xF4 (tool_crc8.c / CRC-8/SMBus).
        assert_eq!(crc8(b"123456789"), 0xf4);
        assert_eq!(crc8(&[]), 0x00);
        // Table-driven result must match the bitwise implementation.
        assert_eq!(crc8(&[0xaa]), crc8_bitwise(&[0xaa]));
        assert_eq!(crc8(b"frame header bytes"), crc8_bitwise(b"frame header bytes"));
    }

    fn crc8_bitwise(bytes: &[u8]) -> u8 {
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
    fn uvw_payload_is_forwarded_as_raw_bytes() {
        let mut protocol = SerialProtocol::new();
        let payload = 1000_i16.to_le_bytes();
        let payload = [payload[0], payload[1], 0, 0, 0, 0];
        let events = protocol.feed(&frame(PIPE_UVW, &payload));
        let forwarded = events
            .iter()
            .find_map(|event| match event {
                ProtocolEvent::PipeData(payload) if payload.pipe == PIPE_UVW => {
                    Some(payload.bytes.clone())
                }
                _ => None,
            })
            .expect("pipe3 must still parse UVW samples");
        assert_eq!(forwarded, payload);
    }

    #[test]
    fn partial_group_payload_is_forwarded_without_truncation() {
        // 58-byte payload ends mid-group; the protocol layer must forward all
        // bytes and let the sampling layer keep the tail.
        let mut protocol = SerialProtocol::new();
        let payload = [0xabu8; 58];
        let events = protocol.feed(&frame(PIPE_ID_IQ, &payload));
        let forwarded = events
            .iter()
            .find_map(|event| match event {
                ProtocolEvent::PipeData(data) => Some(data.bytes.clone()),
                _ => None,
            })
            .expect("58-byte payload must be forwarded in full");
        assert_eq!(forwarded.len(), 58);
    }

    #[test]
    fn heartbeat_response_does_not_enter_pipe_dispatch() {
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(PIPE_HEARTBEAT_RESPONSE, &[]));
        assert!(!events.iter().any(|event| matches!(event, ProtocolEvent::PipeData(_))));
        assert!(!events.iter().any(|event| matches!(event, ProtocolEvent::Log(_))));
    }

    #[test]
    fn log_lines_are_reassembled_across_frames_and_strip_cr() {
        let mut protocol = SerialProtocol::new();
        protocol.feed(&frame(PIPE_LOG, b"hel"));
        let events = protocol.feed(&frame(PIPE_LOG, b"lo\r\nworld\n"));
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                ProtocolEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(lines, ["hello", "world"]);
    }

    #[test]
    fn oversized_length_field_is_discarded_not_stalled() {
        let mut protocol = SerialProtocol::new();
        let mut bytes = vec![FRAME_HEADER, PIPE_LOG, MAX_PAYLOAD as u8 + 1, 0, 0, FRAME_TAIL];
        bytes.extend_from_slice(&frame(PIPE_LOG, b"ok\n"));
        let events = protocol.feed(&bytes);
        assert!(events.iter().any(|event| matches!(event, ProtocolEvent::Log(line) if line == "ok")));
    }

    #[test]
    fn partial_frame_is_discarded_after_timeout() {
        let mut protocol = SerialProtocol::new();
        protocol.feed(&[FRAME_HEADER, PIPE_LOG, 3, 0, 0]);
        assert!(!protocol.feed(&[]).iter().any(|event| matches!(event, ProtocolEvent::Error(_))));
        std::thread::sleep(PARTIAL_FRAME_TIMEOUT + Duration::from_millis(20));
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_)))
        );
    }

    #[test]
    fn multiple_frames_in_one_read_are_all_parsed() {
        let mut protocol = SerialProtocol::new();
        let mut bytes = frame(PIPE_LOG, b"a\n");
        bytes.extend(frame(PIPE_LOG, b"b\n"));
        let events = protocol.feed(&bytes);
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                ProtocolEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(lines, ["a", "b"]);
    }

    #[test]
    fn bad_frame_tail_is_discarded_and_next_frame_recovers() {
        let mut protocol = SerialProtocol::new();
        let mut bytes = frame(PIPE_LOG, b"bad\n");
        bytes[5] ^= 0xff; // tail 0x55 -> wrong
        bytes.extend(frame(PIPE_LOG, b"good\n"));
        let events = protocol.feed(&bytes);
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                ProtocolEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(lines, ["good"]);
    }

    #[test]
    fn garbage_before_header_is_skipped_to_find_aa() {
        let mut protocol = SerialProtocol::new();
        let mut bytes = vec![0x01, 0x02, 0xaa, 0x03, 0x04];
        bytes.extend(frame(PIPE_LOG, b"ok\n"));
        let events = protocol.feed(&bytes);
        assert!(events
            .iter()
            .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "ok")));
    }

    #[test]
    fn half_frame_timeout_discards_and_resyncs_on_next_aa() {
        let mut protocol = SerialProtocol::new();
        protocol.feed(&[FRAME_HEADER, PIPE_LOG, 6, 0]);
        std::thread::sleep(PARTIAL_FRAME_TIMEOUT + Duration::from_millis(20));
        assert!(protocol
            .tick()
            .iter()
            .any(|event| matches!(event, ProtocolEvent::Error(_))));
        let events = protocol.feed(&frame(PIPE_LOG, b"resync\n"));
        assert!(events
            .iter()
            .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "resync")));
    }

    #[test]
    fn heartbeat_is_sent_after_idle_interval_and_refreshes_liveness() {
        let mut protocol = SerialProtocol::new();
        protocol.mark_connected();
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Outbound(_))),
            "no heartbeat immediately after connecting"
        );
        std::thread::sleep(HEARTBEAT_INTERVAL + Duration::from_millis(30));
        let events = protocol.tick();
        assert!(
            events.iter().any(
                |event| matches!(event, ProtocolEvent::Outbound(bytes) if bytes[1] == PIPE_HEARTBEAT_REQUEST)
            ),
            "idle link must actively probe with 0x10"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::LinkState(LinkState::Offline))),
            "500ms is still within the 700ms link timeout"
        );
        // A heartbeat response is a valid frame and refreshes liveness.
        protocol.feed(&frame(PIPE_HEARTBEAT_RESPONSE, &[]));
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::LinkState(LinkState::Offline)))
        );
    }

    #[test]
    fn link_goes_offline_after_700ms_without_valid_frames() {
        let mut protocol = SerialProtocol::new();
        protocol.mark_connected();
        std::thread::sleep(LINK_TIMEOUT + Duration::from_millis(30));
        assert!(protocol.tick().iter().any(|event| matches!(
            event,
            ProtocolEvent::LinkState(LinkState::Offline)
        )));
        // Probing continues even while offline: this is how the link recovers.
        std::thread::sleep(HEARTBEAT_INTERVAL + Duration::from_millis(30));
        assert!(protocol.tick().iter().any(|event| matches!(
            event,
            ProtocolEvent::Outbound(bytes) if bytes[1] == PIPE_HEARTBEAT_REQUEST
        )));
    }

    #[test]
    fn heartbeat_request_auto_replies_without_entering_user_pipes() {
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(PIPE_HEARTBEAT_REQUEST, &[]));
        let reply = events
            .iter()
            .find_map(|event| match event {
                ProtocolEvent::Outbound(bytes) => Some(bytes.clone()),
                _ => None,
            })
            .expect("host must auto-reply to a heartbeat request");
        assert_eq!(reply[1], PIPE_HEARTBEAT_RESPONSE);
        assert_eq!(reply[2], 0);
        assert_eq!(reply[3], crc8(&[]));
        assert_eq!(reply[4], crc8(&[PIPE_HEARTBEAT_RESPONSE, 0, 0]));
        assert_eq!(reply[5], FRAME_TAIL);
        assert!(!events.iter().any(|event| matches!(event, ProtocolEvent::PipeData(_))));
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
