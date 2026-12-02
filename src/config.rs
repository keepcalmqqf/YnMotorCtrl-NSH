use nsh_core::storage::Storage;
use serde::{Deserialize, Serialize};

const SETTINGS_KEY: &str = "ynmotorctrl.settings";
const BAUD_RATES: [u32; 6] = [9600, 19200, 38400, 57600, 115200, 230400];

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub baud: u32,
    pub sample_window: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            baud: 115_200,
            sample_window: 1000,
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
            sample_window: self.sample_window.clamp(200, 2000),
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
        }
        .normalized();
        assert_eq!(settings.theme, ThemeMode::Dark);
        assert_eq!(settings.baud, 115_200);
        assert_eq!(settings.sample_window, 2000);
    }

    #[test]
    fn settings_round_trip_as_json() {
        let settings = AppSettings {
            theme: ThemeMode::Dark,
            baud: 9600,
            sample_window: 400,
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<AppSettings>(&json).unwrap(),
            settings
        );
    }
}
