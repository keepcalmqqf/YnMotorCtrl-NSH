//! The app's macOS-native design tokens.
//!
//! This palette is deliberately small and restrained: one blue accent, one
//! neutral surface ladder, and semantic status colors. Screens read these
//! tokens through `reactive_color`, never through literal values.

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub app_background: u32,
    pub content: u32,
    pub sidebar: u32,
    pub toolbar: u32,
    pub foreground: u32,
    pub muted: u32,
    pub subtle: u32,
    pub border: u32,
    pub border_strong: u32,
    pub hover: u32,
    pub selected: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_active: u32,
    pub on_accent: u32,
    pub accent_soft: u32,
    pub accent_text: u32,
    pub success: u32,
    pub success_soft: u32,
    pub warning: u32,
    pub warning_soft: u32,
    pub danger: u32,
    pub danger_soft: u32,
    pub canvas: u32,
    pub grid: u32,
    pub log_background: u32,
}

pub const fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            app_background: 0x16181c,
            content: 0x1c1f24,
            sidebar: 0x1a1d22,
            toolbar: 0x1c1f24,
            foreground: 0xe8ecf2,
            muted: 0x9ba5b4,
            subtle: 0x707b8a,
            border: 0x2c3138,
            border_strong: 0x3a414b,
            hover: 0x262b32,
            selected: 0x232e44,
            accent: 0x5b93ff,
            accent_hover: 0x76a5ff,
            accent_active: 0x4a82ee,
            on_accent: 0x0d1522,
            accent_soft: 0x1b2b46,
            accent_text: 0x8bb4ff,
            success: 0x45c08a,
            success_soft: 0x183326,
            warning: 0xe3b04a,
            warning_soft: 0x342a16,
            danger: 0xef7272,
            danger_soft: 0x3b2021,
            canvas: 0x15181c,
            grid: 0x2a3038,
            log_background: 0x101216,
        }
    } else {
        Palette {
            app_background: 0xf5f6f8,
            content: 0xffffff,
            sidebar: 0xf8f9fb,
            toolbar: 0xffffff,
            foreground: 0x172033,
            muted: 0x68758a,
            subtle: 0x8b95a5,
            border: 0xe3e7ed,
            border_strong: 0xd1d7e0,
            hover: 0xf1f3f6,
            selected: 0xedf3ff,
            accent: 0x2463eb,
            accent_hover: 0x1d57d3,
            accent_active: 0x1a4dbd,
            on_accent: 0xffffff,
            accent_soft: 0xedf3ff,
            accent_text: 0x1d57d3,
            success: 0x22a06b,
            success_soft: 0xe8f7f0,
            warning: 0xd99a26,
            warning_soft: 0xfdf5e5,
            danger: 0xd64545,
            danger_soft: 0xfdecec,
            canvas: 0xfbfcfd,
            grid: 0xe8ecf1,
            log_background: 0x151a21,
        }
    }
}

pub const RADIUS_SM: f32 = 5.0;
pub const RADIUS: f32 = 7.0;
pub const RADIUS_LG: f32 = 9.0;
pub const CONTROL_HEIGHT: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 32.0;
pub const SIDEBAR_WIDTH: f32 = 208.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_palette_matches_the_macos_console_spec() {
        let theme = palette(false);
        assert_eq!(theme.app_background, 0xf5f6f8);
        assert_eq!(theme.sidebar, 0xf8f9fb);
        assert_eq!(theme.content, 0xffffff);
        assert_eq!(theme.accent, 0x2463eb);
        assert_eq!(theme.foreground, 0x172033);
        assert_eq!(theme.muted, 0x68758a);
        assert_eq!(theme.border, 0xe3e7ed);
        assert_eq!(theme.success, 0x22a06b);
        assert_eq!(theme.danger, 0xd64545);
        assert_eq!(theme.warning, 0xd99a26);
    }

    #[test]
    fn dark_palette_keeps_the_same_semantic_roles() {
        let theme = palette(true);
        assert!(theme.app_background < theme.content);
        assert!(theme.foreground > theme.muted);
        assert!(theme.muted > theme.subtle);
        assert_ne!(theme.accent, theme.success);
        assert_ne!(theme.warning, theme.danger);
    }

    #[test]
    fn log_console_keeps_a_dark_background_in_both_appearances() {
        assert_eq!(palette(true).log_background, 0x101216);
        assert_eq!(palette(false).log_background, 0x151a21);
    }
}
