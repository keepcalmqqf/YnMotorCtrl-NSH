//! Owns the three pipe decoders and produces read-only UI snapshots.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::decoder::{Clock, GroupFormat, PipeDecoder, SamplePoint};

/// Default per-pipe history capacity. Bounded memory: roughly
/// `capacity * (8+8+3*8)` for UVW plus `2 * capacity * (8+8+3*8)` for the
/// float pairs (≈ 24 MB at 200k points), independent of how long sampling runs.
pub const DEFAULT_CAPACITY: usize = 200_000;

/// Which sampling pipe a payload belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    Uvw,
    IdIq,
    VdVq,
}

impl SampleKind {
    #[allow(dead_code)]
    fn format(self) -> GroupFormat {
        match self {
            Self::Uvw => GroupFormat::Uvw,
            Self::IdIq | Self::VdVq => GroupFormat::FloatPair,
        }
    }
}

/// A lightweight, read-only view for the UI. It holds only the visible window
/// plus small metadata — never the whole history.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub uvw: Vec<SamplePoint>,
    pub id_iq: Vec<SamplePoint>,
    pub vd_vq: Vec<SamplePoint>,
    /// Most recent value card per pipe: [U,V,W] / [Id,Iq] / [Vd,Vq].
    /// Unused slots are zero. Zeroed when no point has been recorded.
    pub latest: [[f64; 3]; 3],
    pub uvw_total: u64,
    pub id_iq_total: u64,
    pub vd_vq_total: u64,
    pub uvw_rate_hz: f64,
    pub id_iq_rate_hz: f64,
    pub vd_vq_rate_hz: f64,
    pub enabled: bool,
}

impl Snapshot {
    #[allow(dead_code)]
    pub fn series(&self, kind: SampleKind) -> &[SamplePoint] {
        match kind {
            SampleKind::Uvw => &self.uvw,
            SampleKind::IdIq => &self.id_iq,
            SampleKind::VdVq => &self.vd_vq,
        }
    }

    #[allow(dead_code)]
    pub fn total(&self, kind: SampleKind) -> u64 {
        match kind {
            SampleKind::Uvw => self.uvw_total,
            SampleKind::IdIq => self.id_iq_total,
            SampleKind::VdVq => self.vd_vq_total,
        }
    }

    #[allow(dead_code)]
    pub fn rate_hz(&self, kind: SampleKind) -> f64 {
        match kind {
            SampleKind::Uvw => self.uvw_rate_hz,
            SampleKind::IdIq => self.id_iq_rate_hz,
            SampleKind::VdVq => self.vd_vq_rate_hz,
        }
    }
}

/// The aggregator: parses payloads immediately (no file, no polling) and
/// exposes a `watch`-style snapshot. Serial I/O, decoding and aggregation all
/// happen inside `push`; only the final snapshot is shared with the UI.
pub struct SamplingAggregator {
    uvw: PipeDecoder,
    id_iq: PipeDecoder,
    vd_vq: PipeDecoder,
    enabled: Arc<AtomicBool>,
}

impl SamplingAggregator {
    pub fn new(capacity: usize, enabled: Arc<AtomicBool>) -> Self {
        let clock = Clock::new();
        Self {
            uvw: PipeDecoder::new(GroupFormat::Uvw, capacity, clock),
            id_iq: PipeDecoder::new(GroupFormat::FloatPair, capacity, clock),
            vd_vq: PipeDecoder::new(GroupFormat::FloatPair, capacity, clock),
            enabled,
        }
    }

    pub fn set_uvw_gain(&mut self, gain: f32) {
        self.uvw.set_uvw_gain(gain);
    }

    /// Feeds one pipe payload. When `enabled` is false the bytes are discarded
    /// from the history but still consumed for byte alignment, so toggling
    /// sampling off/on cannot misalign a mid-group stream.
    pub fn push(&mut self, kind: SampleKind, payload: &[u8]) -> usize {
        let enabled = self.enabled.load(Ordering::Relaxed);
        let decoder = self.decoder_mut(kind);
        if enabled {
            decoder.push(payload)
        } else {
            decoder.drain(payload);
            0
        }
    }

    /// Builds a snapshot containing at most `window` recent points per pipe.
    pub fn snapshot(&self, window: usize) -> Snapshot {
        let enabled = self.enabled.load(Ordering::Relaxed);
        Snapshot {
            uvw: recent(&self.uvw, window),
            id_iq: recent(&self.id_iq, window),
            vd_vq: recent(&self.vd_vq, window),
            latest: [
                latest_values(&self.uvw),
                latest_values(&self.id_iq),
                latest_values(&self.vd_vq),
            ],
            uvw_total: self.uvw.ring().total_count(),
            id_iq_total: self.id_iq.ring().total_count(),
            vd_vq_total: self.vd_vq.ring().total_count(),
            uvw_rate_hz: estimate_rate(&self.uvw),
            id_iq_rate_hz: estimate_rate(&self.id_iq),
            vd_vq_rate_hz: estimate_rate(&self.vd_vq),
            enabled,
        }
    }

    /// Drops all retained history and pending partial groups.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.uvw.clear();
        self.id_iq.clear();
        self.vd_vq.clear();
    }

    /// Restart: drops retained history, matching Qt's `startSampling()`
    /// (`clearSamples()`). Each decoder keeps its `< group_size` tail so the
    /// continuous firmware stream stays byte-aligned across the restart.
    pub fn restart(&mut self) {
        self.uvw.restart();
        self.id_iq.restart();
        self.vd_vq.restart();
    }

    fn decoder_mut(&mut self, kind: SampleKind) -> &mut PipeDecoder {
        match kind {
            SampleKind::Uvw => &mut self.uvw,
            SampleKind::IdIq => &mut self.id_iq,
            SampleKind::VdVq => &mut self.vd_vq,
        }
    }
}

fn recent(decoder: &PipeDecoder, window: usize) -> Vec<SamplePoint> {
    let ring = decoder.ring();
    let from = ring
        .next_seq()
        .saturating_sub(window.min(ring.len()) as u64);
    ring.range(from, ring.next_seq())
        .into_iter()
        .copied()
        .collect()
}

fn latest_values(decoder: &PipeDecoder) -> [f64; 3] {
    decoder
        .ring()
        .latest()
        .map(|point| point.values)
        .unwrap_or([0.0; 3])
}

/// Estimates the average arrival rate from the retained window. This is an
/// estimate only: groups inside one frame share one `t_us`, so the true
/// intra-frame sampling interval cannot be recovered without a firmware
/// timestamp.
fn estimate_rate(decoder: &PipeDecoder) -> f64 {
    let ring = decoder.ring();
    let Some(first) = ring.iter().next() else {
        return 0.0;
    };
    let Some(last) = ring.latest() else {
        return 0.0;
    };
    let span_us = last.t_us.saturating_sub(first.t_us);
    let count = ring.len() as f64;
    if span_us == 0 || count < 2.0 {
        return 0.0;
    }
    (count - 1.0) * 1_000_000.0 / span_us as f64
}

/// Thread-safe handle used by the serial thread to push payloads and publish
/// snapshots. `Arc<Mutex<...>>` is only contended briefly per frame.
#[derive(Clone)]
pub struct SamplingHandle {
    aggregator: Arc<Mutex<SamplingAggregator>>,
    snapshot: Arc<Mutex<Snapshot>>,
    enabled: Arc<AtomicBool>,
    window: Arc<Mutex<usize>>,
    version: Arc<AtomicU64>,
}

impl SamplingHandle {
    pub fn new(capacity: usize, window: usize) -> Self {
        let enabled = Arc::new(AtomicBool::new(false));
        Self {
            aggregator: Arc::new(Mutex::new(SamplingAggregator::new(
                capacity,
                enabled.clone(),
            ))),
            snapshot: Arc::new(Mutex::new(Snapshot::default())),
            enabled,
            window: Arc::new(Mutex::new(window)),
            version: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn set_enabled(&self, value: bool) {
        self.enabled.store(value, Ordering::Relaxed);
        self.publish();
    }

    #[allow(dead_code)]
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_uvw_gain(&self, gain: f32) {
        self.aggregator.lock().unwrap().set_uvw_gain(gain);
    }

    pub fn set_window(&self, window: usize) {
        *self.window.lock().unwrap() = window.max(1);
        self.publish();
    }

    #[allow(dead_code)]
    pub fn clear(&self) {
        self.aggregator.lock().unwrap().clear();
        self.publish();
    }

    pub fn restart(&self) {
        self.aggregator.lock().unwrap().restart();
        self.publish();
    }

    /// Parses one payload immediately and refreshes the shared snapshot.
    pub fn push(&self, kind: SampleKind, payload: &[u8]) {
        let emitted = self.aggregator.lock().unwrap().push(kind, payload);
        // A payload that only extends the tail emits no new point; avoid
        // waking the UI for a snapshot that cannot have changed.
        if emitted > 0 || payload.is_empty() {
            self.publish();
        }
    }

    /// Returns the latest snapshot for the UI (read-only view).
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().unwrap().clone()
    }

    /// Monotonic counter that changes whenever a new snapshot is published.
    /// The UI can skip redraws when no new data arrived.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    fn publish(&self) {
        let window = *self.window.lock().unwrap();
        let next = self.aggregator.lock().unwrap().snapshot(window);
        *self.snapshot.lock().unwrap() = next;
        self.version.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::protocol::{PIPE_ID_IQ, PIPE_UVW, ProtocolEvent, SerialProtocol, crc8};

    fn enabled_flag(value: bool) -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(value))
    }

    fn uvw_bytes(count: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        for index in 0..count {
            bytes.extend_from_slice(&(index as i16).to_le_bytes());
            bytes.extend_from_slice(&(index as i16 + 10).to_le_bytes());
            bytes.extend_from_slice(&(index as i16 + 20).to_le_bytes());
        }
        bytes
    }

    #[test]
    fn disabled_aggregator_ignores_payloads() {
        let mut aggregator = SamplingAggregator::new(16, enabled_flag(false));
        assert_eq!(aggregator.push(SampleKind::Uvw, &uvw_bytes(3)), 0);
        assert_eq!(aggregator.snapshot(10).uvw_total, 0);
        assert!(!aggregator.snapshot(10).enabled);
    }

    #[test]
    fn disabled_aggregator_still_keeps_tail_aligned_for_restart() {
        let flag = enabled_flag(false);
        let mut aggregator = SamplingAggregator::new(16, flag.clone());
        let bytes = uvw_bytes(2);
        // Stop sampling in the middle of a group; the bytes must still advance
        // the alignment even though no points are recorded.
        assert_eq!(aggregator.push(SampleKind::Uvw, &bytes[..7]), 0);
        flag.store(true, Ordering::Relaxed);
        assert_eq!(aggregator.push(SampleKind::Uvw, &bytes[7..]), 1);
        let snapshot = aggregator.snapshot(10);
        assert_eq!(snapshot.uvw_total, 1);
        assert!(
            (snapshot.uvw[0].values[2]
                - super::super::decoder::uvw_adc_to_amps(
                    21,
                    super::super::decoder::UVW_SHUNT_GAIN
                ))
            .abs()
                < 1e-9
        );
    }

    #[test]
    fn snapshot_exposes_latest_value_cards_per_pipe() {
        let mut aggregator = SamplingAggregator::new(16, enabled_flag(true));
        aggregator.push(SampleKind::Uvw, &uvw_bytes(2));
        aggregator.push(SampleKind::IdIq, &[0u8; 8]);
        let snapshot = aggregator.snapshot(10);
        assert_eq!(snapshot.latest[1][0], 0.0);
        assert!(
            (snapshot.latest[0][0]
                - super::super::decoder::uvw_adc_to_amps(1, super::super::decoder::UVW_SHUNT_GAIN))
            .abs()
                < 1e-9
        );
        assert_eq!(snapshot.latest[2], [0.0; 3]);
    }

    #[test]
    fn enabled_aggregator_decodes_three_pipes_independently() {
        let mut aggregator = SamplingAggregator::new(16, enabled_flag(true));
        assert_eq!(aggregator.push(SampleKind::Uvw, &uvw_bytes(3)), 3);
        assert_eq!(aggregator.push(SampleKind::IdIq, &[0u8; 16]), 2);
        assert_eq!(aggregator.push(SampleKind::VdVq, &[0u8; 8]), 1);
        let snapshot = aggregator.snapshot(10);
        assert_eq!(snapshot.uvw.len(), 3);
        assert_eq!(snapshot.id_iq.len(), 2);
        assert_eq!(snapshot.vd_vq.len(), 1);
        assert_eq!(snapshot.uvw_total, 3);
        assert_eq!(snapshot.id_iq_total, 2);
        assert_eq!(snapshot.vd_vq_total, 1);
        assert!(snapshot.enabled);
    }

    #[test]
    fn snapshot_only_holds_the_visible_window() {
        let mut aggregator = SamplingAggregator::new(64, enabled_flag(true));
        aggregator.push(SampleKind::Uvw, &uvw_bytes(20));
        let snapshot = aggregator.snapshot(5);
        assert_eq!(snapshot.uvw.len(), 5);
        assert_eq!(snapshot.uvw_total, 20);
        assert_eq!(snapshot.uvw.first().unwrap().seq, 15);
        assert_eq!(snapshot.uvw.last().unwrap().seq, 19);
        assert_eq!(snapshot.series(SampleKind::Uvw)[0].seq, 15);
        assert_eq!(snapshot.total(SampleKind::Uvw), 20);
    }

    #[test]
    fn tail_survives_between_payloads_across_the_aggregator() {
        let mut aggregator = SamplingAggregator::new(64, enabled_flag(true));
        let bytes = uvw_bytes(2);
        assert_eq!(aggregator.push(SampleKind::Uvw, &bytes[..7]), 1);
        assert_eq!(aggregator.push(SampleKind::Uvw, &bytes[7..]), 1);
        assert_eq!(aggregator.snapshot(10).uvw_total, 2);
        let points = aggregator.snapshot(10).uvw;
        assert!(
            (points[1].values[2]
                - super::super::decoder::uvw_adc_to_amps(
                    21,
                    super::super::decoder::UVW_SHUNT_GAIN
                ))
            .abs()
                < 1e-9
        );
    }

    #[test]
    fn clear_resets_history_but_keeps_enabled_state() {
        let mut aggregator = SamplingAggregator::new(16, enabled_flag(true));
        aggregator.push(SampleKind::Uvw, &uvw_bytes(4));
        aggregator.clear();
        let snapshot = aggregator.snapshot(10);
        assert_eq!(snapshot.uvw_total, 0);
        assert!(snapshot.uvw.is_empty());
        assert!(snapshot.enabled);
    }

    #[test]
    fn restart_resets_counts_but_keeps_the_stream_aligned() {
        let mut aggregator = SamplingAggregator::new(16, enabled_flag(true));
        let bytes = uvw_bytes(2);
        aggregator.push(SampleKind::Uvw, &bytes[..4]);
        aggregator.restart();
        let snapshot = aggregator.snapshot(10);
        assert_eq!(snapshot.uvw_total, 0);
        assert!(snapshot.uvw.is_empty());
        // The 4-byte tail from before the restart still completes the split
        // group, so the first points after restarting are the correct groups.
        assert_eq!(aggregator.push(SampleKind::Uvw, &bytes[4..]), 2);
        let snapshot = aggregator.snapshot(10);
        assert_eq!(snapshot.uvw_total, 2);
        assert_eq!(snapshot.uvw.first().unwrap().seq, 0);
        assert!(
            (snapshot.uvw[0].values[0] - 0.0).abs() < 1e-9,
            "the first group is the one split by the restart, not a shifted mix"
        );
        assert!(
            (snapshot.uvw[1].values[0]
                - super::super::decoder::uvw_adc_to_amps(1, super::super::decoder::UVW_SHUNT_GAIN))
            .abs()
                < 1e-9,
            "the second group stays aligned after the restart"
        );
    }

    #[test]
    fn handle_publishes_snapshots_and_toggle() {
        let handle = SamplingHandle::new(32, 8);
        assert!(!handle.enabled());
        handle.push(SampleKind::Uvw, &uvw_bytes(2));
        assert_eq!(handle.snapshot().uvw_total, 0);
        handle.set_enabled(true);
        assert!(handle.enabled());
        handle.push(SampleKind::Uvw, &uvw_bytes(10));
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.uvw_total, 10);
        assert_eq!(snapshot.uvw.len(), 8);
        handle.set_window(3);
        assert_eq!(handle.snapshot().uvw.len(), 3);
        handle.set_uvw_gain(0.24);
        handle.clear();
        assert_eq!(handle.snapshot().uvw_total, 0);
    }

    #[test]
    fn ring_overwrite_keeps_total_count_monotonic() {
        let mut aggregator = SamplingAggregator::new(8, enabled_flag(true));
        aggregator.push(SampleKind::Uvw, &uvw_bytes(20));
        let snapshot = aggregator.snapshot(100);
        assert_eq!(snapshot.uvw.len(), 8);
        assert_eq!(snapshot.uvw_total, 20);
        assert_eq!(snapshot.uvw.first().unwrap().seq, 12);
        assert_eq!(snapshot.uvw.last().unwrap().seq, 19);
    }

    #[test]
    fn rate_estimate_is_zero_for_a_single_point() {
        let mut aggregator = SamplingAggregator::new(16, enabled_flag(true));
        aggregator.push(SampleKind::Uvw, &uvw_bytes(1));
        assert_eq!(aggregator.snapshot(10).uvw_rate_hz, 0.0);
    }

    #[test]
    fn long_high_rate_stream_has_bounded_memory_and_stable_count() {
        let mut aggregator = SamplingAggregator::new(64, enabled_flag(true));
        let payload = uvw_bytes(9); // 54 bytes, a realistic near-max frame
        for _ in 0..10_000 {
            aggregator.push(SampleKind::Uvw, &payload);
        }
        let snapshot = aggregator.snapshot(64);
        assert_eq!(snapshot.uvw.len(), 64, "history must stay capped");
        assert_eq!(snapshot.uvw_total, 90_000);
        assert_eq!(snapshot.uvw.first().unwrap().seq, 90_000 - 64);
        assert_eq!(snapshot.uvw.last().unwrap().seq, 90_000 - 1);
    }

    fn wire_frame(pipe: u8, payload: &[u8]) -> Vec<u8> {
        let mut header = vec![pipe, payload.len() as u8, crc8(payload)];
        let header_crc = crc8(&header);
        header.push(header_crc);
        let mut bytes = vec![0xaa];
        bytes.extend(header);
        bytes.push(0x55);
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn protocol_frames_feed_aggregator_end_to_end_across_split_payloads() {
        let mut protocol = SerialProtocol::new();
        let handle = SamplingHandle::new(64, 32);
        handle.set_enabled(true);

        // 60 bytes of UVW = 10 groups, sent as a 58-byte frame + a 2-byte
        // remainder (mirrors the firmware's 58-byte stream framing).
        let mut uvw = Vec::new();
        for index in 0..10 {
            for value in [index as i16, index as i16 + 100, index as i16 + 200] {
                uvw.extend_from_slice(&value.to_le_bytes());
            }
        }
        let mut first = wire_frame(PIPE_UVW, &uvw[..58]);
        first.extend(wire_frame(PIPE_UVW, &uvw[58..]));
        let mut dq = Vec::new();
        for index in 0..3 {
            dq.extend_from_slice(&(index as f32).to_le_bytes());
            dq.extend_from_slice(&(-(index as f32)).to_le_bytes());
        }
        first.extend(wire_frame(PIPE_ID_IQ, &dq[..20]));
        first.extend(wire_frame(PIPE_ID_IQ, &dq[20..]));

        for event in protocol.feed(&first) {
            if let ProtocolEvent::PipeData(payload) = event {
                let kind = match payload.pipe {
                    PIPE_UVW => Some(SampleKind::Uvw),
                    PIPE_ID_IQ => Some(SampleKind::IdIq),
                    _ => None,
                };
                if let Some(kind) = kind {
                    handle.push(kind, &payload.bytes);
                }
            }
        }
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.uvw_total, 10, "9 groups + tail-completed group");
        assert_eq!(snapshot.id_iq_total, 3, "2 groups + tail-completed group");
        assert_eq!(snapshot.vd_vq_total, 0);
        assert_eq!(
            snapshot.uvw.last().unwrap().values[0],
            9.0 * 3.3 / 4096.0 / 0.12
        );
        assert_eq!(snapshot.id_iq.last().unwrap().values[1], -2.0);
    }
}
