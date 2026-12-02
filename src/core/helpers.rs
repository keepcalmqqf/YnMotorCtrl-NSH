//! Small pure helpers shared by the app and its pages.

use std::time::{SystemTime, UNIX_EPOCH};

use nsh_core::prelude::*;

use crate::core::config;
use crate::core::protocol;
use crate::core::sampling::{SamplePoint, Snapshot};
use crate::core::types::{
    CHANNEL_COLORS, CHANNEL_COLORS_DARK, MonitorTab, PROTOCOL_PIPES, WaveStats,
};

pub fn channel_colors(dark: bool) -> [u32; 3] {
    if dark {
        CHANNEL_COLORS_DARK
    } else {
        CHANNEL_COLORS
    }
}

pub fn clock_text() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!(
        "[{:02}:{:02}:{:02}]",
        (seconds / 3600) % 24,
        (seconds / 60) % 60,
        seconds % 60
    )
}

pub fn save_all(
    theme_mode: Signal<config::ThemeMode>,
    baud: Signal<u32>,
    sample_window: Signal<u32>,
    speed: Signal<f64>,
    uvw_gain: Signal<f32>,
    log_timestamp: Signal<bool>,
    log_font_scale: Signal<f32>,
) {
    config::AppSettings {
        theme: theme_mode.get(),
        baud: baud.get(),
        sample_window: sample_window.get(),
        speed: speed.get(),
        uvw_gain: uvw_gain.get(),
        log_timestamp: log_timestamp.get(),
        log_font_scale: log_font_scale.get(),
    }
    .save();
}

pub fn wave_stats(samples: &[f32]) -> WaveStats {
    if samples.is_empty() {
        return WaveStats {
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            count: 0,
        };
    }
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    let mut sum = 0.0_f64;
    for value in samples.iter().copied().filter(|value| value.is_finite()) {
        min = min.min(value);
        max = max.max(value);
        sum += value as f64;
    }
    if min == f32::INFINITY {
        min = 0.0;
        max = 0.0;
    }
    WaveStats {
        min,
        max,
        mean: (sum / samples.len() as f64) as f32,
        count: samples.len(),
    }
}

/// Extracts one channel's recent values as `f32` from a sampling `Snapshot`.
/// The snapshot already contains only the visible window.
pub fn snapshot_series(tab: MonitorTab, index: usize, snapshot: &Snapshot) -> Vec<f32> {
    let points = match tab {
        MonitorTab::Uvw => &snapshot.uvw,
        MonitorTab::IdIq => &snapshot.id_iq,
        MonitorTab::VdVq => &snapshot.vd_vq,
    };
    points
        .iter()
        .map(|point: &SamplePoint| point.values[index] as f32)
        .collect()
}

pub fn wave_extent(series: &[&[f32]]) -> f32 {
    series
        .iter()
        .flat_map(|values| values.iter())
        .copied()
        .filter(|value| value.is_finite())
        .fold(0.0_f32, |max, value| max.max(value.abs()))
        .max(1e-6)
}

pub fn protocol_summary() -> Vec<(&'static str, String)> {
    vec![
        (
            "帧头 / 帧尾",
            format!(
                "0x{:02X} / 0x{:02X}",
                protocol::FRAME_HEADER,
                protocol::FRAME_TAIL
            ),
        ),
        ("CRC8", "poly 0x07，初值 0x00".to_owned()),
        (
            "心跳",
            format!(
                "{}ms 请求，{}ms 超时",
                protocol::HEARTBEAT_INTERVAL.as_millis(),
                protocol::LINK_TIMEOUT.as_millis()
            ),
        ),
        ("接收管道", PROTOCOL_PIPES.to_owned()),
        (
            "控制管道",
            format!(
                "TX pipe{}（需应答，同管道空帧确认，{}ms 超时）",
                protocol::PIPE_COMMAND,
                protocol::COMMAND_TIMEOUT.as_millis()
            ),
        ),
        (
            "采样架构",
            "协议解码即聚合 · 环形缓冲 · 无文件中转".to_owned(),
        ),
    ]
}

pub fn trim<T>(items: &mut Vec<T>, limit: usize) {
    if items.len() > limit {
        let excess = items.len() - limit;
        items.drain(0..excess);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_series_reads_the_selected_channel() {
        let mut snapshot = Snapshot::default();
        snapshot.uvw.push(SamplePoint {
            seq: 0,
            t_us: 10,
            values: [1.0, 2.0, 3.0],
        });
        snapshot.uvw.push(SamplePoint {
            seq: 1,
            t_us: 20,
            values: [4.0, 5.0, 6.0],
        });
        assert_eq!(
            snapshot_series(MonitorTab::Uvw, 0, &snapshot),
            vec![1.0, 4.0]
        );
        assert_eq!(
            snapshot_series(MonitorTab::VdVq, 1, &snapshot),
            Vec::<f32>::new()
        );
    }

    #[test]
    fn wave_stats_reports_range_and_mean() {
        let stats = wave_stats(&[-2.0, 0.0, 4.0]);
        assert_eq!(stats.min, -2.0);
        assert_eq!(stats.max, 4.0);
        assert!((stats.mean - 2.0 / 3.0).abs() < f32::EPSILON);
        assert_eq!(stats.count, 3);
    }

    #[test]
    fn wave_extent_is_symmetric_and_nonzero() {
        let a = [-3.0_f32, 1.0];
        let b = [2.0_f32];
        assert_eq!(wave_extent(&[&a, &b]), 3.0);
        assert_eq!(wave_extent(&[&[]]), 1e-6);
    }

    #[test]
    fn protocol_summary_follows_the_timing_constants() {
        let rows = protocol_summary();
        assert!(
            rows[2]
                .1
                .contains(&protocol::HEARTBEAT_INTERVAL.as_millis().to_string())
        );
        assert!(
            rows[2]
                .1
                .contains(&protocol::LINK_TIMEOUT.as_millis().to_string())
        );
    }
}
