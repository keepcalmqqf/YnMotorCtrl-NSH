#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub app_background: u32,
    pub foreground: u32,
    pub sidebar: u32,
    pub top_bar: u32,
    pub card: u32,
    pub card_border: u32,
    pub surface_raised: u32,
    pub border_strong: u32,
    pub subtle: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub on_accent: u32,
    pub accent_soft: u32,
    pub accent_soft_text: u32,
    pub secondary_button: u32,
    pub secondary_button_text: u32,
    pub secondary_button_hover: u32,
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
            app_background: 0x0a0f1c,
            foreground: 0xe8eef9,
            sidebar: 0x0d1526,
            top_bar: 0x0d1526,
            card: 0x131d31,
            card_border: 0x243250,
            surface_raised: 0x18233a,
            border_strong: 0x33456b,
            subtle: 0x6f819c,
            muted: 0x9aabc4,
            accent: 0x3b82f6,
            accent_hover: 0x60a5fa,
            on_accent: 0xffffff,
            accent_soft: 0x172554,
            accent_soft_text: 0x93c5fd,
            secondary_button: 0x1b2740,
            secondary_button_text: 0xdbe4f2,
            secondary_button_hover: 0x243252,
            success: 0x4ade80,
            success_soft: 0x14351f,
            warning: 0xfbbf24,
            warning_soft: 0x3a2a0c,
            danger: 0xf87171,
            danger_soft: 0x3f1717,
            canvas: 0x0d1626,
            grid: 0x24314a,
            log_background: 0x050a14,
        }
    } else {
        Palette {
            app_background: 0xf4f6fa,
            foreground: 0x0f172a,
            sidebar: 0xffffff,
            top_bar: 0xffffff,
            card: 0xffffff,
            card_border: 0xe5e9f0,
            surface_raised: 0xffffff,
            border_strong: 0xd3dbe6,
            subtle: 0x8a97aa,
            muted: 0x5b6b82,
            accent: 0x2563eb,
            accent_hover: 0x1d4ed8,
            on_accent: 0xffffff,
            accent_soft: 0xe8f0ff,
            accent_soft_text: 0x1d4ed8,
            secondary_button: 0xeef2f7,
            secondary_button_text: 0x334155,
            secondary_button_hover: 0xe2e8f0,
            success: 0x15803d,
            success_soft: 0xdcfce7,
            warning: 0xb45309,
            warning_soft: 0xfef3c7,
            danger: 0xb91c1c,
            danger_soft: 0xfee2e2,
            canvas: 0xf8fafc,
            grid: 0xe6ebf3,
            log_background: 0x0b1220,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_uses_dark_surfaces_and_light_text() {
        let theme = palette(true);
        assert_eq!(theme.app_background, 0x0a0f1c);
        assert_eq!(theme.card, 0x131d31);
        assert_eq!(theme.card_border, 0x243250);
        assert_eq!(theme.foreground, 0xe8eef9);
        assert_eq!(theme.muted, 0x9aabc4);
        assert_eq!(theme.secondary_button_text, 0xdbe4f2);
    }

    #[test]
    fn light_palette_uses_light_surfaces_and_dark_text() {
        let theme = palette(false);
        assert_eq!(theme.app_background, 0xf4f6fa);
        assert_eq!(theme.card, 0xffffff);
        assert_eq!(theme.card_border, 0xe5e9f0);
        assert_eq!(theme.foreground, 0x0f172a);
        assert_eq!(theme.muted, 0x5b6b82);
        assert_eq!(theme.secondary_button_text, 0x334155);
    }

    #[test]
    fn log_console_keeps_dark_background_in_both_themes() {
        assert_eq!(palette(true).log_background, 0x050a14);
        assert_eq!(palette(false).log_background, 0x0b1220);
    }
}
