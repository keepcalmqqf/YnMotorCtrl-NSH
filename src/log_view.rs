use nsh_core::prelude::*;
use vte::{Params, Parser, Perform};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogSegment {
    Text(String),
    Bold,
    Dim,
    Reset,
    Color(u32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Intensity {
    #[default]
    Normal,
    Bold,
    Dim,
}

#[derive(Default)]
struct AnsiSink {
    segments: Vec<LogSegment>,
    intensity: Intensity,
    foreground: Option<u32>,
}

impl Perform for AnsiSink {
    fn print(&mut self, character: char) {
        match self.segments.last_mut() {
            Some(LogSegment::Text(text)) => text.push(character),
            _ => self.segments.push(LogSegment::Text(character.to_string())),
        }
    }

    fn execute(&mut self, _byte: u8) {}

    fn csi_dispatch(
        &mut self,
        params: &Params,
        _intermediates: &[u8],
        _ignore: bool,
        final_byte: char,
    ) {
        if final_byte != 'm' {
            return;
        }
        if params.is_empty() {
            self.segments.extend([LogSegment::Reset]);
            self.intensity = Intensity::Normal;
            self.foreground = None;
            return;
        }
        for parameter in params.iter() {
            match (
                parameter.iter().next().copied().unwrap_or(0),
                self.intensity,
            ) {
                (0, _) => {
                    self.segments.push(LogSegment::Reset);
                    self.intensity = Intensity::Normal;
                    self.foreground = None;
                }
                (1, _) => {
                    self.segments.push(LogSegment::Bold);
                    self.intensity = Intensity::Bold;
                }
                (2, _) => {
                    self.segments.push(LogSegment::Dim);
                    self.intensity = Intensity::Dim;
                }
                (code @ 30..=37 | code @ 90..=97, intensity) => {
                    let base = [
                        0x000000, 0xdc2626, 0x16a34a, 0xca8a04, 0x2563eb, 0xc026d3, 0x0891b2,
                        0xe2e8f0,
                    ];
                    let mut color = base[(code - 30) as usize % 8];
                    if code >= 90 {
                        color = brighten(color);
                    }
                    let color = match intensity {
                        Intensity::Normal => color,
                        Intensity::Bold => brighten(color),
                        Intensity::Dim => dim(color),
                    };
                    self.segments.push(LogSegment::Color(color));
                    self.foreground = Some(color);
                }
                (39, _) => {
                    self.segments.push(LogSegment::Reset);
                    self.foreground = None;
                }
                _ => {}
            }
        }
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}
}

pub fn parse_ansi(line: &str) -> Vec<LogSegment> {
    let mut parser = Parser::new();
    let mut sink = AnsiSink::default();
    parser.advance(&mut sink, line.as_bytes());
    sink.segments
}

pub fn log_line_element(line: &str, timestamp: bool, font_scale: f32) -> AnyElement {
    let mut segments = parse_ansi(line);
    if segments.is_empty() {
        segments.push(LogSegment::Text(line.to_owned()));
    }
    let mut runs = Vec::new();
    let mut color = if timestamp { 0x94a3b8 } else { 0x86efac };
    let mut bold = false;
    let mut dim = false;
    for segment in segments {
        match segment {
            LogSegment::Text(text) => runs.push(text_element(text, color, bold, dim, font_scale)),
            LogSegment::Reset => {
                color = 0x86efac;
                bold = false;
                dim = false;
            }
            LogSegment::Bold => bold = true,
            LogSegment::Dim => dim = true,
            LogSegment::Color(next) => color = next,
        }
    }
    view()
        .flex_row()
        .flex_wrap()
        .gap_1()
        .children(runs)
        .into_element()
}

fn text_element(content: String, color: u32, bold: bool, dim: bool, font_scale: f32) -> AnyElement {
    let mut element = nsh_core::prelude::text(content)
        .text_sm()
        .text_color(rgb(color));
    if bold {
        element = element.font_weight(FontWeight::BOLD);
    }
    if dim {
        element = element.opacity(0.65);
    }
    element
        .text_size(px((14.0 * font_scale).max(8.0).min(32.0)))
        .into_element()
}

fn brighten(color: u32) -> u32 {
    scale_channel(color, 1.35)
}

fn dim(color: u32) -> u32 {
    scale_channel(color, 0.65)
}

fn scale_channel(color: u32, factor: f32) -> u32 {
    let channel = |shift: u32| -> u32 {
        let value = ((color >> shift) & 0xff_u32) as f32 * factor;
        value.round().clamp(0.0, 255.0) as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colored_log_line() {
        assert_eq!(
            parse_ansi("\u{1b}[31merror\u{1b}[0m"),
            vec![
                LogSegment::Color(0xdc2626),
                LogSegment::Text("error".to_owned()),
                LogSegment::Reset,
            ]
        );
    }

    #[test]
    fn parses_bold_bright_foreground() {
        let segments = parse_ansi("\u{1b}[1;32mready");
        assert_eq!(segments[0], LogSegment::Bold);
        assert_eq!(segments[1], LogSegment::Color(0x1edc64));
        assert_eq!(segments[2], LogSegment::Text("ready".to_owned()));
    }

    #[test]
    fn keeps_plain_text() {
        assert_eq!(
            parse_ansi("plain text"),
            vec![LogSegment::Text("plain text".to_owned())]
        );
    }
}
