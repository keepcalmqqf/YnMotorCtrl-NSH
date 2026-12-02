use crate::core::sampling;
use nsh_core::storage::Storage;
use serde::{Deserialize, Serialize};

const SETTINGS_KEY: &str = "ynmotorctrl.settings";
/// Same selectable set as the Qt reference (`DeviceScanList.qml`).
pub const BAUD_RATES: [u32; 20] = [
    300, 600, 1200, 2400, 4800, 9600, 14400, 19200, 38400, 56000, 57600, 115200, 128000, 230400,
    256000, 460800, 921600, 1_000_000, 1_500_000, 2_000_000,
];
pub const SAMPLE_WINDOW_MIN: u32 = 200;
pub const SAMPLE_WINDOW_MAX: u32 = 2000;
pub const LOG_LIMIT: usize = 5000;
pub const SPEED_MIN: f64 = 0.0;
pub const SPEED_MAX: f64 = 3000.0;
pub const SPEED_STEP: f64 = 50.0;
pub const FONT_SCALE_MIN: f32 = 0.6;
pub const FONT_SCALE_MAX: f32 = 2.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub baud: u32,
    pub sample_window: u32,
    pub speed: f64,
    pub uvw_gain: f32,
    pub log_timestamp: bool,
    pub log_font_scale: f32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            baud: 115_200,
            sample_window: 1000,
            speed: 1200.0,
            uvw_gain: sampling::UVW_SHUNT_GAIN,
            log_timestamp: true,
            log_font_scale: 1.0,
        }
    }
}

impl AppSettings {
    pub fn load() -> Self {
        let Some(json) = Storage::get_item(SETTINGS_KEY) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&json)
            .unwrap_or_default()
            .normalized()
    }

    pub fn save(self) {
        if let Ok(json) = serde_json::to_string(&self.normalized()) {
            let _ = Storage::set_item(SETTINGS_KEY, json);
        }
    }

    pub fn normalized(self) -> Self {
        Self {
            theme: self.theme,
            baud: BAUD_RATES
                .into_iter()
                .find(|rate| *rate == self.baud)
                .unwrap_or(Self::default().baud),
            sample_window: self
                .sample_window
                .clamp(SAMPLE_WINDOW_MIN, SAMPLE_WINDOW_MAX),
            speed: (self.speed.clamp(SPEED_MIN, SPEED_MAX) / SPEED_STEP).floor() * SPEED_STEP,
            uvw_gain: if self.uvw_gain.is_finite() && self.uvw_gain > 0.0 {
                self.uvw_gain
            } else {
                Self::default().uvw_gain
            },
            log_timestamp: self.log_timestamp,
            log_font_scale: self.log_font_scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_normalized() {
        assert_eq!(AppSettings::default().normalized(), AppSettings::default());
    }

    #[test]
    fn invalid_settings_fall_back_to_safe_values() {
        let settings = AppSettings {
            theme: ThemeMode::Dark,
            baud: 12_345,
            sample_window: 20_000,
            speed: 9_999.0,
            uvw_gain: f32::NAN,
            log_timestamp: false,
            log_font_scale: 99.0,
        }
        .normalized();
        assert_eq!(settings.theme, ThemeMode::Dark);
        assert_eq!(settings.baud, 115_200);
        assert_eq!(settings.sample_window, SAMPLE_WINDOW_MAX);
        assert_eq!(settings.speed, SPEED_MAX);
        assert_eq!(settings.uvw_gain, sampling::UVW_SHUNT_GAIN);
        assert!(!settings.log_timestamp);
        assert_eq!(settings.log_font_scale, FONT_SCALE_MAX);
    }

    #[test]
    fn settings_round_trip_as_json() {
        let settings = AppSettings {
            theme: ThemeMode::Dark,
            baud: 9600,
            sample_window: 400,
            speed: 750.0,
            uvw_gain: 0.24,
            log_timestamp: false,
            log_font_scale: 1.4,
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<AppSettings>(&json).unwrap(),
            settings
        );
    }

    #[test]
    fn speed_snaps_to_the_slider_step() {
        assert_eq!(
            AppSettings {
                speed: 1234.0,
                ..Default::default()
            }
            .normalized()
            .speed,
            1200.0
        );
    }
}
