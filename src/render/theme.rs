use crate::config::{AppConfig, ThemePreset};
use tiny_skia::Color;

#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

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

#[derive(Debug, Clone, Copy)]
pub struct GlassTheme {
    pub is_light: bool,
    pub bg_top: Rgba,
    pub bg_bottom: Rgba,
    pub orb_primary: Rgba,
    pub orb_secondary: Rgba,
    pub orb_tertiary: Rgba,
    pub card_fill_top: Rgba,
    pub card_fill_bottom: Rgba,
    pub card_elevated_top: Rgba,
    pub card_elevated_bottom: Rgba,
    pub rim_top: Rgba,
    pub rim_bottom: Rgba,
    pub specular_line: Rgba,
    pub shadow_color: Rgba,
    pub pill_fill: Rgba,
    pub pill_border: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub track_bg: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
}

impl GlassTheme {
    pub fn from_config(cfg: &AppConfig) -> Self {
        Self::from_preset(cfg.theme)
    }

    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::Light => Self {
                is_light: true,
                bg_top: Rgba::rgb(230, 239, 253),
                bg_bottom: Rgba::rgb(245, 248, 252),
                orb_primary: Rgba::new(120, 185, 255, 96),
                orb_secondary: Rgba::new(192, 178, 255, 78),
                orb_tertiary: Rgba::new(140, 228, 224, 64),
                card_fill_top: Rgba::new(255, 255, 255, 204),
                card_fill_bottom: Rgba::new(255, 255, 255, 162),
                card_elevated_top: Rgba::new(255, 255, 255, 232),
                card_elevated_bottom: Rgba::new(255, 255, 255, 194),
                rim_top: Rgba::new(255, 255, 255, 252),
                rim_bottom: Rgba::new(255, 255, 255, 136),
                specular_line: Rgba::new(255, 255, 255, 255),
                shadow_color: Rgba::new(15, 23, 42, 20),
                pill_fill: Rgba::new(255, 255, 255, 205),
                pill_border: Rgba::new(255, 255, 255, 245),
                text_primary: Rgba::rgb(11, 15, 25),
                text_secondary: Rgba::rgb(51, 65, 85),
                text_muted: Rgba::rgb(100, 116, 139),
                accent: Rgba::rgb(0, 122, 255),
                track_bg: Rgba::new(15, 23, 42, 22),
                success: Rgba::rgb(22, 163, 74),
                warning: Rgba::rgb(217, 119, 6),
            },
            ThemePreset::Dark => Self {
                is_light: false,
                bg_top: Rgba::rgb(6, 17, 43),
                bg_bottom: Rgba::rgb(13, 37, 84),
                orb_primary: Rgba::new(29, 107, 255, 96),
                orb_secondary: Rgba::new(56, 189, 248, 70),
                orb_tertiary: Rgba::new(14, 165, 233, 56),
                card_fill_top: Rgba::new(215, 235, 255, 34),
                card_fill_bottom: Rgba::new(180, 215, 255, 16),
                card_elevated_top: Rgba::new(225, 240, 255, 48),
                card_elevated_bottom: Rgba::new(195, 225, 255, 24),
                rim_top: Rgba::new(255, 255, 255, 118),
                rim_bottom: Rgba::new(165, 210, 255, 32),
                specular_line: Rgba::new(255, 255, 255, 132),
                shadow_color: Rgba::new(2, 8, 24, 88),
                pill_fill: Rgba::new(220, 238, 255, 30),
                pill_border: Rgba::new(255, 255, 255, 68),
                text_primary: Rgba::rgb(255, 255, 255),
                text_secondary: Rgba::rgb(216, 230, 250),
                text_muted: Rgba::rgb(148, 178, 218),
                accent: Rgba::rgb(96, 197, 255),
                track_bg: Rgba::new(255, 255, 255, 34),
                success: Rgba::rgb(74, 222, 128),
                warning: Rgba::rgb(251, 191, 36),
            },
        }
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
