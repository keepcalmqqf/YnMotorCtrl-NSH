//! Resolves the effective appearance (dark or light) from the user's setting
//! and the current system appearance.

use crate::core::config::ThemeMode;

pub fn use_dark(system_dark: bool, mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::System => system_dark,
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_follows_system_appearance() {
        assert!(use_dark(true, ThemeMode::System));
        assert!(!use_dark(false, ThemeMode::System));
    }

    #[test]
    fn explicit_theme_overrides_system_appearance() {
        assert!(!use_dark(true, ThemeMode::Light));
        assert!(use_dark(false, ThemeMode::Dark));
    }
}
