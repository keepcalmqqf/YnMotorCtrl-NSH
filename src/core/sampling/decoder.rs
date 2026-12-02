//! Per-pipe incremental decoding: raw payload bytes → complete sample groups.

use std::time::Instant;

use super::ring::RingBuffer;

/// Monotonic clock shared by all pipes, so timestamps from different pipes
/// live on the same time base.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    t0: Instant,
}

impl Clock {
    pub fn new() -> Self {
        Self { t0: Instant::now() }
    }

    /// Microseconds elapsed since `t0`.
    pub fn now_us(&self) -> u64 {
        self.t0.elapsed().as_micros() as u64
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

/// One decoded sampling group. `values` holds 3 values for UVW and 2 for
/// Id/Iq and Vd/Vq (unused slots are zero).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplePoint {
    pub seq: u64,
    pub t_us: u64,
    pub values: [f64; 3],
}

/// How to turn one complete group of bytes into channel values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupFormat {
    /// 6 bytes: `i16 U, i16 V, i16 W` (ADC counts), scaled to amperes.
    Uvw,
    /// 8 bytes: `f32 Id, f32 Iq`.
    FloatPair,
}

impl GroupFormat {
    pub fn group_size(self) -> usize {
        match self {
            Self::Uvw => 6,
            Self::FloatPair => 8,
        }
    }

    #[allow(dead_code)]
    pub fn channel_count(self) -> usize {
        match self {
            Self::Uvw => 3,
            Self::FloatPair => 2,
        }
    }
}

/// Decodes one pipe's byte stream into complete groups.
///
/// A frame payload can end in the middle of a group (58-byte max payload is
/// not a multiple of 6 or 8). The leftover bytes are kept in `tail` and joined
/// with the next payload, so a group is only emitted once fully received.
#[derive(Debug, Clone)]
pub struct PipeDecoder {
    format: GroupFormat,
    tail: Vec<u8>,
    clock: Clock,
    ring: RingBuffer<SamplePoint>,
    uvw_gain: f32,
}

/// ADC count → amperes: `3.3 / 4096 / (0.02 * 6.0)` ≈ 0.00671 A/count.
///
/// The nominal shunt gain is `0.02 * 6.0 = 0.12` V/A and is user-configurable;
/// the reference C++ code uses exactly `3.3 / 4096 / 0.12`.
pub const ADC_TO_CURRENT_NOMINAL: f64 = 3.3 / 4096.0 / (0.02 * 6.0);
pub const UVW_SHUNT_GAIN: f32 = 0.12;

/// Converts a little-endian `i16` ADC count to amperes.
pub fn uvw_adc_to_amps(raw: i16, gain: f32) -> f64 {
    raw as f64 * ADC_TO_CURRENT_NOMINAL * (UVW_SHUNT_GAIN as f64 / gain.max(f32::EPSILON) as f64)
}

impl PipeDecoder {
    pub fn new(format: GroupFormat, capacity: usize, clock: Clock) -> Self {
        Self {
            format,
            tail: Vec::with_capacity(format.group_size()),
            clock,
            ring: RingBuffer::new(capacity),
            uvw_gain: UVW_SHUNT_GAIN,
        }
    }

    pub fn set_uvw_gain(&mut self, gain: f32) {
        if gain.is_finite() && gain > 0.0 {
            self.uvw_gain = gain;
        }
    }

    pub fn ring(&self) -> &RingBuffer<SamplePoint> {
        &self.ring
    }

    #[allow(dead_code)]
    pub fn tail_len(&self) -> usize {
        self.tail.len()
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.tail.clear();
        self.ring.clear();
    }

    /// Restart: drops recorded points and resets the counters, matching Qt's
    /// `startSampling()` (`clearSamples()` + fresh file). The `< group_size`
    /// tail is deliberately kept: the firmware splits its continuous group
    /// stream at arbitrary 58-byte frame boundaries, so the tail is what keeps
    /// later groups byte-aligned. Dropping it here would misalign every group
    /// after a sampling restart.
    pub fn restart(&mut self) {
        self.ring.clear();
    }

    /// Feeds one frame payload. Returns the number of complete groups emitted.
    pub fn push(&mut self, payload: &[u8]) -> usize {
        self.consume(payload, true)
    }

    /// Consumes a payload without retaining any point (sampling disabled).
    /// Still advances the byte alignment so a later re-enable starts on a
    /// group boundary instead of decoding a stale partial group.
    pub fn drain(&mut self, payload: &[u8]) {
        self.consume(payload, false);
    }

    fn consume(&mut self, payload: &[u8], record: bool) -> usize {
        let group_size = self.format.group_size();
        let mut buf = Vec::with_capacity(self.tail.len() + payload.len());
        buf.extend_from_slice(&self.tail);
        buf.extend_from_slice(payload);
        self.tail.clear();

        // All groups from one payload share one arrival timestamp: the host
        // cannot recover the true intra-frame sampling interval.
        let t_us = self.clock.now_us();
        let mut pos = 0;
        let mut emitted = 0;
        while pos + group_size <= buf.len() {
            if record {
                let values = self.decode_group(&buf[pos..pos + group_size]);
                self.ring.push(SamplePoint {
                    seq: self.ring.next_seq(),
                    t_us,
                    values,
                });
            }
            pos += group_size;
            emitted += 1;
        }
        // Only the trailing incomplete group is retained; it is always shorter
        // than group_size, so `tail` can never grow without bound.
        self.tail.extend_from_slice(&buf[pos..]);
        debug_assert!(self.tail.len() < group_size);
        emitted
    }

    fn decode_group(&self, group: &[u8]) -> [f64; 3] {
        let mut values = [0.0; 3];
        match self.format {
            GroupFormat::Uvw => {
                for channel in 0..3 {
                    let offset = channel * 2;
                    let raw = i16::from_le_bytes([group[offset], group[offset + 1]]);
                    values[channel] = uvw_adc_to_amps(raw, self.uvw_gain);
                }
            }
            GroupFormat::FloatPair => {
                for channel in 0..2 {
                    let offset = channel * 4;
                    let bits = u32::from_le_bytes([
                        group[offset],
                        group[offset + 1],
                        group[offset + 2],
                        group[offset + 3],
                    ]);
                    values[channel] = f32::from_bits(bits) as f64;
                }
            }
        }
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uvw_group(u: i16, v: i16, w: i16) -> [u8; 6] {
        let mut group = [0u8; 6];
        group[0..2].copy_from_slice(&u.to_le_bytes());
        group[2..4].copy_from_slice(&v.to_le_bytes());
        group[4..6].copy_from_slice(&w.to_le_bytes());
        group
    }

    fn float_pair(a: f32, b: f32) -> [u8; 8] {
        let mut group = [0u8; 8];
        group[0..4].copy_from_slice(&a.to_le_bytes());
        group[4..8].copy_from_slice(&b.to_le_bytes());
        group
    }

    #[test]
    fn crc_reference_scaling_matches_cpp_constant() {
        assert!((ADC_TO_CURRENT_NOMINAL - 3.3 / 4096.0 / 0.12).abs() < 1e-15);
        let amps = uvw_adc_to_amps(1000, UVW_SHUNT_GAIN);
        assert!((amps - 1000.0 * 3.3 / 4096.0 / 0.12).abs() < 1e-9);
        assert!((uvw_adc_to_amps(1000, 0.24) - amps / 2.0).abs() < 1e-9);
    }

    #[test]
    fn uvw_group_decodes_little_endian_i16_with_scaling() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::Uvw, 16, clock);
        let emitted = decoder.push(&uvw_group(1000, -500, 0));
        assert_eq!(emitted, 1);
        let point = decoder.ring().latest().unwrap();
        assert_eq!(point.seq, 0);
        assert!((point.values[0] - uvw_adc_to_amps(1000, UVW_SHUNT_GAIN)).abs() < 1e-9);
        assert!((point.values[1] - uvw_adc_to_amps(-500, UVW_SHUNT_GAIN)).abs() < 1e-9);
        assert_eq!(point.values[2], 0.0);
    }

    #[test]
    fn float_pair_restores_bits_including_nan_and_inf() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::FloatPair, 16, clock);
        decoder.push(&float_pair(f32::NAN, f32::NEG_INFINITY));
        let point = decoder.ring().latest().unwrap();
        assert!(point.values[0].is_nan());
        assert_eq!(point.values[1], f64::NEG_INFINITY);
    }

    #[test]
    fn partial_group_is_retained_not_emitted() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::Uvw, 16, clock);
        let group = uvw_group(1, 2, 3);
        assert_eq!(decoder.push(&group[..4]), 0);
        assert_eq!(decoder.tail_len(), 4);
        assert!(decoder.ring().is_empty());
        assert_eq!(decoder.push(&group[4..]), 1);
        assert_eq!(decoder.tail_len(), 0);
        let point = decoder.ring().latest().unwrap();
        assert!((point.values[2] - uvw_adc_to_amps(3, UVW_SHUNT_GAIN)).abs() < 1e-9);
    }

    #[test]
    fn fifty_eight_byte_payload_split_across_frames_has_no_misalignment() {
        // 58 = 6*9 + 4. Feeding 58 bytes in one frame emits 9 complete
        // groups and keeps 4 tail bytes; the next 2 bytes complete group 10.
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::Uvw, 64, clock);
        let mut payload = Vec::new();
        for index in 0..10 {
            payload.extend_from_slice(&uvw_group(index, index + 100, index + 200));
        }
        assert_eq!(payload.len(), 60);
        assert_eq!(decoder.push(&payload[..58]), 9);
        assert_eq!(decoder.tail_len(), 4);
        assert_eq!(decoder.push(&payload[58..]), 1);
        assert_eq!(decoder.tail_len(), 0);
        assert_eq!(decoder.ring().len(), 10);

        let points: Vec<_> = decoder.ring().iter().collect();
        for (index, point) in points.iter().enumerate() {
            assert_eq!(point.seq, index as u64);
            assert!((point.values[0] - uvw_adc_to_amps(index as i16, UVW_SHUNT_GAIN)).abs() < 1e-9);
            assert!(
                (point.values[1] - uvw_adc_to_amps(index as i16 + 100, UVW_SHUNT_GAIN)).abs()
                    < 1e-9
            );
            assert!(
                (point.values[2] - uvw_adc_to_amps(index as i16 + 200, UVW_SHUNT_GAIN)).abs()
                    < 1e-9
            );
        }
        // All groups from one payload share the same arrival timestamp.
        assert!(points[0].t_us <= points[8].t_us);
    }

    #[test]
    fn fifty_eight_byte_float_payload_keeps_two_tail_bytes() {
        // 58 = 8*7 + 2
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::FloatPair, 64, clock);
        let mut payload = Vec::new();
        for index in 0..8 {
            payload.extend_from_slice(&float_pair(index as f32, -(index as f32)));
        }
        assert_eq!(decoder.push(&payload[..58]), 7);
        assert_eq!(decoder.tail_len(), 2);
        assert_eq!(decoder.push(&payload[58..]), 1);
        assert_eq!(decoder.ring().len(), 8);
        let last = decoder.ring().latest().unwrap();
        assert_eq!(last.values[0], 7.0);
        assert_eq!(last.values[1], -7.0);
    }

    #[test]
    fn byte_at_a_time_never_misaligns_and_tail_stays_bounded() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::FloatPair, 64, clock);
        let mut payload = Vec::new();
        for index in 0..13 {
            payload.extend_from_slice(&float_pair(index as f32, index as f32 + 0.5));
        }
        for byte in &payload {
            decoder.push(std::slice::from_ref(byte));
            assert!(decoder.tail_len() < 8);
        }
        assert_eq!(decoder.ring().len(), 13);
        let last = decoder.ring().latest().unwrap();
        assert_eq!(last.values[0], 12.0);
        assert_eq!(last.values[1], 12.5);
    }

    #[test]
    fn timestamps_share_one_clock_across_pipes() {
        let clock = Clock::new();
        let mut uvw = PipeDecoder::new(GroupFormat::Uvw, 16, clock);
        let mut dq = PipeDecoder::new(GroupFormat::FloatPair, 16, clock);
        uvw.push(&uvw_group(1, 2, 3));
        dq.push(&float_pair(1.0, 2.0));
        assert!(dq.ring().latest().unwrap().t_us >= uvw.ring().latest().unwrap().t_us);
    }

    #[test]
    fn clear_drops_tail_and_history() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::Uvw, 16, clock);
        decoder.push(&[1, 2, 3]);
        decoder.clear();
        assert_eq!(decoder.tail_len(), 0);
        assert!(decoder.ring().is_empty());
        assert_eq!(decoder.ring().next_seq(), 0);
    }

    #[test]
    fn restart_drops_history_but_keeps_group_alignment() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::Uvw, 16, clock);
        assert_eq!(decoder.push(&uvw_group(7, 8, 9)), 1);
        assert_eq!(decoder.push(&uvw_group(1, 2, 3)[..4]), 0);
        assert_eq!(decoder.ring().len(), 1);

        decoder.restart();
        assert!(decoder.ring().is_empty());
        assert_eq!(decoder.tail_len(), 4, "alignment survives the restart");

        // Completing the split group must yield the *same* group, not a
        // misaligned mix of the old and new bytes.
        let group = uvw_group(1, 2, 3);
        assert_eq!(decoder.push(&group[4..]), 1);
        let point = decoder.ring().latest().unwrap();
        assert!((point.values[0] - uvw_adc_to_amps(1, UVW_SHUNT_GAIN)).abs() < 1e-9);
        assert!((point.values[2] - uvw_adc_to_amps(3, UVW_SHUNT_GAIN)).abs() < 1e-9);
        assert_eq!(point.seq, 0, "the restarted run starts its own sequence");
    }

    #[test]
    fn drain_keeps_byte_alignment_without_recording_points() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::Uvw, 16, clock);
        // 4 bytes of group 0 while sampling is off.
        decoder.drain(&uvw_group(1, 2, 3)[..4]);
        assert_eq!(decoder.tail_len(), 4);
        assert!(decoder.ring().is_empty());
        // The remaining 2 bytes complete group 0; then a full group 1.
        assert_eq!(decoder.push(&uvw_group(1, 2, 3)[4..]), 1);
        assert_eq!(decoder.push(&uvw_group(4, 5, 6)), 1);
        let points: Vec<_> = decoder.ring().iter().collect();
        assert_eq!(points.len(), 2);
        assert!((points[0].values[2] - uvw_adc_to_amps(3, UVW_SHUNT_GAIN)).abs() < 1e-9);
        assert!((points[1].values[0] - uvw_adc_to_amps(4, UVW_SHUNT_GAIN)).abs() < 1e-9);
    }

    #[test]
    fn draining_complete_groups_discards_them() {
        let clock = Clock::new();
        let mut decoder = PipeDecoder::new(GroupFormat::FloatPair, 16, clock);
        decoder.drain(&float_pair(1.0, 2.0));
        decoder.drain(&float_pair(3.0, 4.0));
        assert!(decoder.ring().is_empty());
        assert_eq!(decoder.tail_len(), 0);
        assert_eq!(decoder.ring().total_count(), 0);
    }
}
