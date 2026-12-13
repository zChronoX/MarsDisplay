use crate::config::ThemePreset;
use tiny_skia::Color;

#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn to_skia(self) -> Color {
        Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

/// Colori del pannello "Telemetria" (layout N · Fasce).
#[derive(Debug, Clone, Copy)]
pub struct PanelPalette {
    pub bg: Rgba,
    pub ink: Rgba,
    pub mute: Rgba,
    /// Tracce di gauge e barre
    pub track: Rgba,
    /// Tacche secondarie della scala
    pub tick: Rgba,
    /// Zona calda (80–100 °C) e temperature alte
    pub hot: Rgba,
    /// Linee sottili tra le sezioni
    pub line: Rgba,
}

impl PanelPalette {
    pub fn for_preset(p: ThemePreset) -> Self {
        match p {
            ThemePreset::Dark => Self {
                bg: Rgba::rgb(0x11, 0x13, 0x16),
                ink: Rgba::rgb(0xF1, 0xF2, 0xF4),
                mute: Rgba::rgb(0x8E, 0x94, 0x9C),
                track: Rgba::rgb(0x26, 0x2A, 0x30),
                tick: Rgba::rgb(0x5A, 0x60, 0x6A),
                hot: Rgba::rgb(0xFF, 0x8A, 0x3D),
                line: Rgba::rgb(0x2A, 0x2E, 0x35),
            },
            ThemePreset::Light => Self {
                bg: Rgba::rgb(0xF2, 0xF3, 0xF5),
                ink: Rgba::rgb(0x15, 0x18, 0x1C),
                mute: Rgba::rgb(0x5B, 0x62, 0x6C),
                track: Rgba::rgb(0xDD, 0xE0, 0xE5),
                tick: Rgba::rgb(0xB3, 0xB8, 0xC0),
                hot: Rgba::rgb(0xC2, 0x41, 0x0C),
                line: Rgba::rgb(0xD6, 0xDA, 0xE0),
            },
        }
    }
}
