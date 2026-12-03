use std::time::{Duration, Instant};

pub const PIPE_LOG: u8 = 0x00;
/// Firmware command pipe (`ynDataObject.c` 3.2): pipe1, `rx + auto-ack`.
/// The host registers it as `tx + need_ack`; the firmware answers with an
/// empty frame on the same pipe. Note this is a *user* pipe (low 4 bits), not
/// a functional code — anything above 0x0F is dropped by the firmware.
pub const PIPE_COMMAND: u8 = 0x01;
// Heartbeat frames carry a functional code in the high nibble:
// PIPE_FUNC_HEARTBEAT = 1 → request 0x10, response 0x11 (ynDataObject.c).
pub const PIPE_HEARTBEAT_REQUEST: u8 = 0x10;
pub const PIPE_HEARTBEAT_RESPONSE: u8 = 0x11;
pub const PIPE_UVW: u8 = 0x03;
pub const PIPE_ID_IQ: u8 = 0x04;
pub const PIPE_VD_VQ: u8 = 0x05;

pub const FRAME_HEADER: u8 = 0xaa;
pub const FRAME_TAIL: u8 = 0x55;
pub const MAX_PAYLOAD: usize = 58;
/// All timing constants below are expressed in the firmware's 10ms tick
/// (`ynDataObject.c`): 50 ticks ≈ 500ms, 70 ticks ≈ 700ms, 5 ticks ≈ 50ms.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(500);
pub const LINK_TIMEOUT: Duration = Duration::from_millis(700);
pub const PARTIAL_FRAME_TIMEOUT: Duration = Duration::from_millis(50);
/// `PIPE_ACK_TIMEOUT_TICK = 20` in `ynDataObject.c` → 200ms.
pub const COMMAND_TIMEOUT: Duration = Duration::from_millis(200);

const COMMAND_START: u8 = 0x01;
const COMMAND_STOP: u8 = 0x00;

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
    /// Any inbound frame on the host's `tx` command pipe clears the pending
    /// command; the firmware's auto-ack is an empty frame on that pipe. The
    /// protocol carries no accept/reject status, so reception is the signal.
    CommandAck,
    CommandTimeout,
    LinkState(LinkState),
    Error(String),
}

#[derive(Debug, Default)]
pub struct SerialProtocol {
    /// Bytes handed to `feed` but not yet processed. `feed` drains it in one
    /// pass, so it is normally empty and never holds a partial frame.
    buffer: Vec<u8>,
    /// The firmware's `rx_index`: 0..=5 while the 6-byte header is being
    /// assembled (the value is also the next header byte index), then
    /// `6 + payLoadLen` while the payload is being collected.
    rx_index: usize,
    /// Bytes already written into `header` / `payload` but not dispatched yet.
    header: [u8; 6],
    payload: Vec<u8>,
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
        }
        let mut events = Vec::new();
        // Mirror `ynDataObject_rxInputData`: one byte at a time, with the
        // same `rx_index` transitions. A byte that resets the state machine is
        // consumed, not re-examined.
        for byte in std::mem::take(&mut self.buffer) {
            self.rx_input(byte, now, &mut events);
        }
        // Firmware arms the half-package timeout whenever bytes arrive, even
        // if they were noise: `parseService(len > 0)` refreshes
        // `link_lost_tick` unconditionally.
        if !bytes.is_empty() {
            self.pending_since = Some(now);
        }
        events
    }

    /// One byte through the firmware's header state machine.
    fn rx_input(&mut self, byte: u8, now: Instant, events: &mut Vec<ProtocolEvent>) {
        if self.rx_index < 6 {
            match self.rx_index {
                0 => {
                    if byte == FRAME_HEADER {
                        self.header[0] = byte;
                        self.rx_index = 1;
                    }
                }
                1 => {
                    self.header[1] = byte;
                    self.rx_index = 2;
                }
                2 => {
                    if byte as usize > MAX_PAYLOAD {
                        // Oversized length: drop the whole header.
                        self.rx_index = 0;
                    } else {
                        self.header[2] = byte;
                        self.rx_index = 3;
                    }
                }
                3 => {
                    self.header[3] = byte;
                    self.rx_index = 4;
                }
                4 => {
                    if crc8(&self.header[1..4]) == byte {
                        self.header[4] = byte;
                        self.rx_index = 5;
                    } else {
                        events.push(ProtocolEvent::Error(
                            ParseError::InvalidHeaderCrc.to_string(),
                        ));
                        self.rx_index = 0;
                    }
                }
                _ => {
                    if byte == FRAME_TAIL {
                        self.header[5] = byte;
                        self.rx_index = 6;
                        self.header_complete(now, events);
                    } else {
                        self.rx_index = 0;
                    }
                }
            }
        } else {
            self.payload.push(byte);
            self.rx_index += 1;
            if self.rx_index == 6 + self.header[2] as usize {
                self.payload_complete(events);
            }
        }
    }

    /// Firmware `rx_index == 6`: the header is complete. Heartbeat handling
    /// and pipe validation happen here, before any payload byte.
    fn header_complete(&mut self, now: Instant, events: &mut Vec<ProtocolEvent>) {
        self.payload.clear();
        // The firmware refreshes its heartbeat timestamp as soon as the header
        // completes, before the payload (and its CRC) is checked.
        self.last_frame = Some(now);
        events.push(ProtocolEvent::Traffic);
        let pipe = self.header[1];
        // Functional codes are matched on the full byte, before the low-4-bit
        // user pipe mask; the reply is queued even if a payload follows.
        if pipe == PIPE_HEARTBEAT_REQUEST {
            events.push(ProtocolEvent::Outbound(
                self.heartbeat(PIPE_HEARTBEAT_RESPONSE),
            ));
            self.rx_index = 0;
            return;
        }
        if pipe == PIPE_HEARTBEAT_RESPONSE {
            self.rx_index = 0;
            return;
        }
        if pipe > 0x0f {
            self.rx_index = 0;
            return;
        }
        if pipe == PIPE_COMMAND {
            // On the host this pipe is `tx + need_ack`, so any inbound frame
            // on it is the peer's ack: the firmware clears the waiting flag
            // and returns before dispatching the payload.
            self.pending_command = None;
            events.push(ProtocolEvent::CommandAck);
            self.rx_index = 0;
            return;
        }
        if !Self::is_registered_rx_pipe(pipe) {
            // The firmware drops frames for pipes it has not registered at the
            // header stage, so their payload bytes are rescanned as header
            // bytes. Mirroring that keeps resync byte-exact.
            self.rx_index = 0;
            return;
        }
        if self.header[2] == 0 {
            // Empty frame on an rx pipe carries nothing.
            self.rx_index = 0;
        }
    }

    /// Host-side rx pipes registered by the Qt reference
    /// (`SerialProtocolService` constructor): pipe0 log, pipe3/4/5 samples.
    fn is_registered_rx_pipe(pipe: u8) -> bool {
        matches!(pipe, PIPE_LOG | PIPE_UVW | PIPE_ID_IQ | PIPE_VD_VQ)
    }

    /// Firmware `rx_index == 6 + payLoadLen`: validate and dispatch.
    fn payload_complete(&mut self, events: &mut Vec<ProtocolEvent>) {
        let pipe = self.header[1];
        let length = self.header[2] as usize;
        debug_assert_eq!(length, self.payload.len());
        let valid = crc8(&self.payload) == self.header[3];
        self.rx_index = 0;
        if !valid {
            events.push(ProtocolEvent::Error(
                ParseError::InvalidPayloadCrc.to_string(),
            ));
            return;
        }
        match pipe {
            PIPE_LOG => {
                for byte in self.payload.drain(..) {
                    if byte == b'\n' {
                        // Emit every completed line, including empty ones,
                        // matching the Qt implementation which forwards each
                        // '\n'-terminated segment verbatim.
                        let mut line = std::mem::take(&mut self.log_line);
                        if line.last() == Some(&b'\r') {
                            line.pop();
                        }
                        events.push(ProtocolEvent::Log(
                            String::from_utf8_lossy(&line).into_owned(),
                        ));
                    } else {
                        // Keep control bytes (ESC 0x1b included) so the log view
                        // can parse ANSI SGR colors, matching Qt.
                        self.log_line.push(byte);
                    }
                }
            }
            PIPE_UVW | PIPE_ID_IQ | PIPE_VD_VQ => {
                events.push(ProtocolEvent::PipeData(PipePayload {
                    pipe,
                    bytes: self.payload.drain(..).collect(),
                }));
            }
            _ => {}
        }
    }

    pub fn tick(&mut self) -> Vec<ProtocolEvent> {
        let now = Instant::now();
        let mut events = Vec::new();
        // Firmware resets `rx_index` only when it is mid-frame and no byte
        // arrived for `LINK_LOST_TIMEOUT_TICK` (strictly more than 5 ticks);
        // pure noise never arms it.
        if self.rx_index > 0
            && self
                .pending_since
                .is_some_and(|at| now.duration_since(at) > PARTIAL_FRAME_TIMEOUT)
        {
            // Firmware resets `rx_index` only; bytes still queued here are
            // processed normally on the next call.
            self.rx_index = 0;
            self.payload.clear();
            self.pending_since = None;
            events.push(ProtocolEvent::Error(
                "半包超时，已丢弃并重新找帧头".to_owned(),
            ));
        }
        let online = self
            .last_frame
            .is_some_and(|at| now.duration_since(at) <= LINK_TIMEOUT);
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
        // for HEARTBEAT_INTERVAL (strictly more than 50 ticks), actively probe
        // with 0x10. This keeps working even after isLink() went offline, which
        // is exactly when a heartbeat is needed to bring the link back.
        // `ever_connected` prevents probing before the user has opened a port.
        if self.ever_connected
            && self
                .last_frame
                .is_none_or(|at| now.duration_since(at) > HEARTBEAT_INTERVAL)
            && self
                .last_outbound
                .is_none_or(|at| now.duration_since(at) > HEARTBEAT_INTERVAL)
        {
            self.last_outbound = Some(now);
            events.push(ProtocolEvent::Outbound(
                self.heartbeat(PIPE_HEARTBEAT_REQUEST),
            ));
        }
        if self
            .pending_command
            .is_some_and(|at| now.duration_since(at) > COMMAND_TIMEOUT)
        {
            self.pending_command = None;
            events.push(ProtocolEvent::CommandTimeout);
        }
        events
    }

    pub fn mark_connected(&mut self) {
        // Firmware semantics: `isLink()` starts offline and only goes online
        // after the first valid frame (data or heartbeat) arrives.
        self.last_frame = None;
        self.last_outbound = Some(Instant::now());
        self.ever_connected = true;
        self.link_state = LinkState::Offline;
    }

    pub fn mark_disconnected(&mut self) {
        self.buffer.clear();
        self.rx_index = 0;
        self.payload.clear();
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
        assert_eq!(
            crc8(b"frame header bytes"),
            crc8_bitwise(b"frame header bytes")
        );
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
    fn a_complete_header_keeps_the_link_alive_even_if_the_payload_crc_fails() {
        // Firmware refreshes its heartbeat timestamp when the header completes,
        // before the payload CRC is checked.
        let mut bytes = frame(PIPE_LOG, b"hello\n");
        let payload_index = bytes.len() - 6;
        bytes[payload_index] ^= 0xff;
        let mut protocol = SerialProtocol::new();
        protocol.mark_connected();
        let events = protocol.feed(&bytes);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_)))
        );
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::LinkState(LinkState::Online)))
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
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::PipeData(_)))
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Log(_)))
        );
    }

    #[test]
    fn heartbeat_request_is_answered_even_with_a_payload() {
        // Firmware replies as soon as the header completes, before looking at
        // any payload, so a non-empty heartbeat request must still be answered.
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(PIPE_HEARTBEAT_REQUEST, &[1, 2, 3]));
        assert!(events.iter().any(
            |event| matches!(event, ProtocolEvent::Outbound(bytes) if bytes[1] == PIPE_HEARTBEAT_RESPONSE)
        ));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::PipeData(_)))
        );
    }

    #[test]
    fn pure_noise_does_not_arm_the_half_frame_timer() {
        // The firmware discards non-header bytes immediately and only times out
        // while it is actually accumulating a frame.
        let mut protocol = SerialProtocol::new();
        protocol.feed(&[0x01, 0x02, 0x03]);
        std::thread::sleep(PARTIAL_FRAME_TIMEOUT + Duration::from_millis(20));
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_))),
            "noise alone must not report a half-frame timeout"
        );
    }

    #[test]
    fn header_crc_is_checked_before_the_tail() {
        // Firmware validates bytes 1..3 as soon as they arrive, so a frame with
        // both a bad header CRC and a bad tail reports the CRC error.
        let mut bytes = frame(PIPE_LOG, b"hello\n");
        bytes[4] ^= 0xff;
        bytes[5] ^= 0xff;
        let events = SerialProtocol::new().feed(&bytes);
        assert!(
            events.iter().any(
                |event| matches!(event, ProtocolEvent::Error(error) if error.contains("包头"))
            )
        );
    }

    #[test]
    fn header_crc_error_is_reported_before_the_tail_arrives() {
        // The firmware validates the header CRC on the 5th byte, so a bad
        // header must be rejected without waiting for the tail byte.
        let mut bytes = frame(PIPE_LOG, b"hello\n");
        bytes[4] ^= 0xff;
        let events = SerialProtocol::new().feed(&bytes[..5]);
        assert!(
            events.iter().any(
                |event| matches!(event, ProtocolEvent::Error(error) if error.contains("包头"))
            )
        );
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
    fn ansi_escapes_survive_the_protocol_layer() {
        // The log view parses ANSI SGR; the protocol layer must not strip the
        // ESC (0x1b) or other control bytes, matching the Qt implementation.
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(PIPE_LOG, b"\x1b[31merror\x1b[0m\n"));
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                ProtocolEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(lines, ["\u{1b}[31merror\u{1b}[0m"]);
    }

    #[test]
    fn empty_log_lines_are_emitted_like_qt() {
        // Qt's SerialProtocolService emits every '\n'-terminated segment,
        // including empty ones, so blank lines in firmware output survive.
        let mut protocol = SerialProtocol::new();
        let events = protocol.feed(&frame(PIPE_LOG, b"a\n\nb\n"));
        let lines: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                ProtocolEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(lines, ["a", "", "b"]);
    }

    #[test]
    fn oversized_length_field_is_discarded_not_stalled() {
        let mut protocol = SerialProtocol::new();
        let mut bytes = vec![
            FRAME_HEADER,
            PIPE_LOG,
            MAX_PAYLOAD as u8 + 1,
            0,
            0,
            FRAME_TAIL,
        ];
        bytes.extend_from_slice(&frame(PIPE_LOG, b"ok\n"));
        let events = protocol.feed(&bytes);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "ok"))
        );
    }

    #[test]
    fn partial_frame_is_discarded_after_timeout() {
        let mut protocol = SerialProtocol::new();
        // A valid 6-byte header whose 3-byte payload never arrives.
        let mut bytes = frame(PIPE_LOG, b"abc");
        bytes.truncate(6);
        protocol.feed(&bytes);
        assert!(
            !protocol
                .feed(&[])
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_)))
        );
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
    fn noise_without_a_header_is_dropped() {
        let mut protocol = SerialProtocol::new();
        let mut bytes = vec![0x01, 0x02, 0x03, 0x04];
        bytes.extend(frame(PIPE_LOG, b"ok\n"));
        let events = protocol.feed(&bytes);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "ok"))
        );
    }

    #[test]
    fn stray_aa_in_noise_consumes_bytes_like_the_firmware() {
        // `rx_input_parse` does not rescan a byte after a reset, so a stray
        // 0xAA in the noise enters the header state machine and swallows the
        // bytes that follow until a field check fails.
        let mut protocol = SerialProtocol::new();
        let mut bytes = vec![0x01, 0xaa, 0x03, 0x04];
        bytes.extend(frame(PIPE_LOG, b"lost\n"));
        bytes.extend(frame(PIPE_LOG, b"ok\n"));
        let lines: Vec<String> = protocol
            .feed(&bytes)
            .iter()
            .filter_map(|event| match event {
                ProtocolEvent::Log(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(lines, ["ok"]);
    }

    #[test]
    fn unregistered_pipe_payload_is_rescanned_as_header_bytes() {
        // The firmware only registers pipe0/3/4/5 on the host side and drops
        // any other user pipe as soon as the header completes, so its payload
        // is fed back through the header state machine.
        let mut protocol = SerialProtocol::new();
        let mut bytes = frame(0x02, b"ignored payload");
        bytes.extend(frame(PIPE_LOG, b"recovered\n"));
        let events = protocol.feed(&bytes);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "recovered"))
        );
    }

    #[test]
    fn half_frame_timeout_discards_and_resyncs_on_next_aa() {
        let mut protocol = SerialProtocol::new();
        protocol.feed(&[FRAME_HEADER, PIPE_LOG, 6, 0]);
        std::thread::sleep(PARTIAL_FRAME_TIMEOUT + Duration::from_millis(20));
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Error(_)))
        );
        let events = protocol.feed(&frame(PIPE_LOG, b"resync\n"));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::Log(line) if line == "resync"))
        );
    }

    #[test]
    fn heartbeat_is_sent_after_idle_interval_and_refreshes_liveness() {
        let mut protocol = SerialProtocol::new();
        protocol.mark_connected();
        // Firmware starts offline until the first valid frame arrives.
        assert!(protocol.tick().is_empty());
        protocol.feed(&frame(PIPE_HEARTBEAT_RESPONSE, &[]));
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::LinkState(LinkState::Online))),
            "first valid frame brings the link online"
        );
        protocol.feed(&frame(PIPE_HEARTBEAT_RESPONSE, &[]));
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
        protocol.feed(&frame(PIPE_HEARTBEAT_RESPONSE, &[]));
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::LinkState(LinkState::Online)))
        );
        std::thread::sleep(LINK_TIMEOUT + Duration::from_millis(30));
        assert!(
            protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::LinkState(LinkState::Offline)))
        );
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
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::PipeData(_)))
        );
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
    fn wire_bytes_match_an_independent_firmware_algorithm() {
        // Golden bytes computed from the firmware algorithm (0xAA header,
        // CRC8 poly 0x07 over bytes 1..3 and over the payload, 0x55 tail).
        let protocol = SerialProtocol::new();
        assert_eq!(
            protocol.command(MotorCommand::Start(1200)),
            [0xAA, 0x01, 0x03, 0x38, 0xFC, 0x55, 0x01, 0xB0, 0x04]
        );
        assert_eq!(
            protocol.command(MotorCommand::Stop),
            [0xAA, 0x01, 0x01, 0x00, 0x7E, 0x55, 0x00]
        );
        assert_eq!(
            protocol.heartbeat(PIPE_HEARTBEAT_REQUEST),
            [0xAA, 0x10, 0x00, 0x00, 0xA2, 0x55]
        );
        assert_eq!(
            protocol.heartbeat(PIPE_HEARTBEAT_RESPONSE),
            [0xAA, 0x11, 0x00, 0x00, 0xC9, 0x55]
        );
    }

    #[test]
    fn empty_ack_on_command_pipe_clears_pending_command() {
        // Firmware auto-ack: empty frame on the same (pipe1) user pipe.
        let mut protocol = SerialProtocol::new();
        protocol.send_command(MotorCommand::Start(900));
        let events = protocol.feed(&frame(PIPE_COMMAND, &[]));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandAck))
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::PipeData(_))),
            "the empty ack must not be forwarded as sample data"
        );
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandTimeout))
        );
    }

    #[test]
    fn any_frame_on_the_tx_command_pipe_counts_as_an_ack() {
        // On the host pipe1 is `tx`, so the firmware treats any inbound frame
        // on it as the response, whatever the payload.
        let mut protocol = SerialProtocol::new();
        protocol.send_command(MotorCommand::Stop);
        let events = protocol.feed(&frame(PIPE_COMMAND, &[0xff]));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandAck))
        );
        assert!(
            !protocol
                .tick()
                .iter()
                .any(|event| matches!(event, ProtocolEvent::CommandTimeout))
        );
    }

    #[test]
    fn command_pipe_is_a_user_pipe_inside_the_firmware_range() {
        // The firmware drops any pipe_id above 0x0F except heartbeat, so the
        // command pipe must stay a low-4-bit user pipe.
        assert!(PIPE_COMMAND <= 0x0f);
        assert_eq!(PIPE_COMMAND, 0x01);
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
