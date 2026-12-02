#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub app_background: u32,
    pub foreground: u32,
    pub sidebar: u32,
    pub top_bar: u32,
    pub card: u32,
    pub card_border: u32,
    pub subtle: u32,
    pub muted: u32,
    pub accent_soft: u32,
    pub accent_soft_text: u32,
    pub secondary_button: u32,
    pub secondary_button_text: u32,
    pub secondary_button_hover: u32,
    pub canvas: u32,
    pub grid: u32,
    pub log_background: u32,
}

pub const fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            app_background: 0x0f172a,
            foreground: 0xe2e8f0,
            sidebar: 0x111c33,
            top_bar: 0x0b1220,
            card: 0x1e293b,
            card_border: 0x334155,
            subtle: 0x94a3b8,
            muted: 0xcbd5e1,
            accent_soft: 0x172554,
            accent_soft_text: 0xbfdbfe,
            secondary_button: 0x334155,
            secondary_button_text: 0xe2e8f0,
            secondary_button_hover: 0x1e293b,
            canvas: 0x0f172a,
            grid: 0x334155,
            log_background: 0x020617,
        }
    } else {
        Palette {
            app_background: 0xffffff,
            foreground: 0x334155,
            sidebar: 0xf1f5f9,
            top_bar: 0xffffff,
            card: 0xffffff,
            card_border: 0xe2e8f0,
            subtle: 0x94a3b8,
            muted: 0x64748b,
            accent_soft: 0xe0f2fe,
            accent_soft_text: 0x1d4ed8,
            secondary_button: 0xe2e8f0,
            secondary_button_text: 0x334155,
            secondary_button_hover: 0xf1f5f9,
            canvas: 0xf8fafc,
            grid: 0xe2e8f0,
            log_background: 0x0f172a,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_uses_dark_surfaces_and_light_text() {
        let theme = palette(true);
        assert_eq!(theme.app_background, 0x0f172a);
        assert_eq!(theme.card, 0x1e293b);
        assert_eq!(theme.card_border, 0x334155);
        assert_eq!(theme.foreground, 0xe2e8f0);
        assert_eq!(theme.muted, 0xcbd5e1);
        assert_eq!(theme.secondary_button_text, 0xe2e8f0);
    }

    #[test]
    fn light_palette_uses_light_surfaces_and_dark_text() {
        let theme = palette(false);
        assert_eq!(theme.app_background, 0xffffff);
        assert_eq!(theme.card, 0xffffff);
        assert_eq!(theme.card_border, 0xe2e8f0);
        assert_eq!(theme.foreground, 0x334155);
        assert_eq!(theme.muted, 0x64748b);
        assert_eq!(theme.secondary_button_text, 0x334155);
    }

    #[test]
    fn log_console_keeps_dark_background_in_both_themes() {
        assert_eq!(palette(true).log_background, 0x020617);
        assert_eq!(palette(false).log_background, 0x0f172a);
    }
}
