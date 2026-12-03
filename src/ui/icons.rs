//! Shared Lucide-style SVG icons.

use nsh_core::element::{ImageSrc, Styled};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    Device,
    Control,
    Monitor,
    Log,
    Settings,
    Motor,
    ChevronDown,
    Play,
    Stop,
    Loader,
    Refresh,
    Pause,
    Plus,
    Minus,
    Trash,
    Plug,
    Clock,
    Activity,
    PanelLeft,
}

const DEVICE_PATH: &str = r#"<path d="M12 22v-5"/><path d="M9 8V2"/><path d="M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/>"#;
const CONTROL_PATH: &str = r#"<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>"#;
const MONITOR_PATH: &str = r#"<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>"#;
const LOG_PATH: &str = r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>"#;
const SETTINGS_PATH: &str = r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#;
const MOTOR_PATH: &str = r#"<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>"#;
const CHEVRON_DOWN_PATH: &str = r#"<path d="m6 9 6 6 6-6"/>"#;
const PLAY_PATH: &str =
    r#"<path d="M6 3.5v17a1 1 0 0 0 1.5.86l14-8.5a1 1 0 0 0 0-1.72l-14-8.5A1 1 0 0 0 6 3.5Z"/>"#;
const STOP_PATH: &str = r#"<rect x="6" y="6" width="12" height="12" rx="1.5"/>"#;
const LOADER_PATH: &str = r#"<path d="M12 2v4"/><path d="m16.24 7.76 2.83-2.83"/><path d="M18 12h4"/><path d="m16.24 16.24 2.83 2.83"/><path d="M12 18v4"/><path d="m4.93 19.07 2.83-2.83"/><path d="M2 12h4"/><path d="m4.93 4.93 2.83 2.83"/>"#;
const REFRESH_PATH: &str = r#"<path d="M3 12a9 9 0 0 1 15-6.7L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-15 6.7L3 16"/><path d="M3 21v-5h5"/>"#;
const PAUSE_PATH: &str = r#"<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>"#;
const PLUS_PATH: &str = r#"<path d="M12 5v14"/><path d="M5 12h14"/>"#;
const MINUS_PATH: &str = r#"<path d="M5 12h14"/>"#;
const TRASH_PATH: &str = r#"<path d="M3 6h18"/><path d="M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/>"#;
const PLUG_PATH: &str = r#"<path d="M12 22v-5"/><path d="M9 8V2"/><path d="M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/>"#;
const CLOCK_PATH: &str = r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#;
const ACTIVITY_PATH: &str = r#"<path d="M22 12h-4l-3 9L9 3l-3 9H2"/>"#;
const PANEL_LEFT_PATH: &str =
    r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18"/>"#;

pub fn icon(name: IconName, size: f32) -> Svg {
    svg(ImageSrc::svg_markup(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
        name.markup()
    )))
    .fill_none()
    .stroke_current()
    .stroke_width(px(1.8))
    .size(px(size))
    .accessible(false)
}

impl IconName {
    const fn markup(self) -> &'static str {
        match self {
            Self::Device => DEVICE_PATH,
            Self::Control => CONTROL_PATH,
            Self::Monitor => MONITOR_PATH,
            Self::Log => LOG_PATH,
            Self::Settings => SETTINGS_PATH,
            Self::Motor => MOTOR_PATH,
            Self::ChevronDown => CHEVRON_DOWN_PATH,
            Self::Play => PLAY_PATH,
            Self::Stop => STOP_PATH,
            Self::Loader => LOADER_PATH,
            Self::Refresh => REFRESH_PATH,
            Self::Pause => PAUSE_PATH,
            Self::Plus => PLUS_PATH,
            Self::Minus => MINUS_PATH,
            Self::Trash => TRASH_PATH,
            Self::Plug => PLUG_PATH,
            Self::Clock => CLOCK_PATH,
            Self::Activity => ACTIVITY_PATH,
            Self::PanelLeft => PANEL_LEFT_PATH,
        }
    }
}
