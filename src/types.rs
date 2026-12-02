//! Shared constants, navigation enums and small value types.

use std::time::Duration;

pub const PROTOCOL_PIPES: &str = "pipe0 / pipe3 / pipe4 / pipe5";
pub const CHANNEL_COLORS: [u32; 3] = [0x2563eb, 0x16a34a, 0xf97316];
pub const CHANNEL_COLORS_DARK: [u32; 3] = [0x60a5fa, 0x4ade80, 0xfb923c];
pub const UI_TICK: Duration = Duration::from_millis(50);
/// Protocol stack tick: 10ms, identical to the firmware's parseService cycle.
/// Heartbeats, half-frame timeouts and command timeouts are measured in these
/// ticks (ynDataObject.c), so they must not be driven by the slower UI tick.
pub const PROTOCOL_TICK: Duration = Duration::from_millis(10);
pub const SCAN_FEEDBACK_DELAY: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Device,
    Control,
    Monitor,
    Log,
    Settings,
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Self::Device => "设备",
            Self::Control => "控制",
            Self::Monitor => "监控",
            Self::Log => "日志",
            Self::Settings => "设置",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Device => "◉",
            Self::Control => "⌁",
            Self::Monitor => "∿",
            Self::Log => "≡",
            Self::Settings => "⚙",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MonitorTab {
    Uvw,
    IdIq,
    VdVq,
}

impl MonitorTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Uvw => "UVW 电流",
            Self::IdIq => "Id / Iq",
            Self::VdVq => "Vd / Vq",
        }
    }

    pub fn channels(self) -> [&'static str; 3] {
        match self {
            Self::Uvw => ["U 相", "V 相", "W 相"],
            Self::IdIq => ["Id", "Iq", ""],
            Self::VdVq => ["Vd", "Vq", ""],
        }
    }
}

pub const PAGES: [Page; 5] = [
    Page::Device,
    Page::Control,
    Page::Monitor,
    Page::Log,
    Page::Settings,
];

#[derive(Clone, Copy)]
pub struct WaveStats {
    pub min: f32,
    pub max: f32,
    pub mean: f32,
    pub count: usize,
}
