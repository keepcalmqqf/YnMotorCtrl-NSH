//! Small pure helpers shared by the app and its pages.

use std::time::{SystemTime, UNIX_EPOCH};

use nsh_core::prelude::*;

use crate::config;
use crate::protocol;
use crate::types::{CHANNEL_COLORS, CHANNEL_COLORS_DARK, MonitorTab, PROTOCOL_PIPES, WaveStats};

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

pub fn sample_series(
    tab: MonitorTab,
    index: usize,
    samples3: &[[f32; 3]],
    samples2: &[[f32; 2]],
    window: usize,
) -> Vec<f32> {
    let recent3 = &samples3[samples3.len().saturating_sub(window)..];
    let recent2 = &samples2[samples2.len().saturating_sub(window)..];
    match tab {
        MonitorTab::Uvw => recent3.iter().map(|sample| sample[index]).collect(),
        MonitorTab::IdIq | MonitorTab::VdVq => recent2.iter().map(|sample| sample[index]).collect(),
    }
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
    fn sample_series_uses_only_the_visible_window() {
        let samples = [[1.0; 3], [2.0; 3], [3.0; 3]];
        assert_eq!(
            sample_series(MonitorTab::Uvw, 0, &samples, &[], 2),
            vec![2.0, 3.0]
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
