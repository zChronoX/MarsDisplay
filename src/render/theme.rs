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
    pub accent_secondary: Rgba,
    pub track_bg: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
}

impl GlassTheme {
    pub fn from_config(cfg: &AppConfig) -> Self {
        let mut t = Self::from_preset(cfg.theme);
        if let Some(ref hex) = cfg.custom_bg_hex {
            if let Some((r, g, b)) = parse_hex_rgb(hex) {
                t.bg_top = Rgba::rgb(r, g, b);
                t.bg_bottom = Rgba::rgb(
                    r.saturating_add(12),
                    g.saturating_add(16),
                    b.saturating_add(26),
                );
            }
        }
        if let Some(ref hex) = cfg.custom_accent_hex {
            if let Some((r, g, b)) = parse_hex_rgb(hex) {
                t.accent = Rgba::rgb(r, g, b);
            }
        }
        t
    }

    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::FrostLight => Self {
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
                accent_secondary: Rgba::rgb(88, 86, 214),
                track_bg: Rgba::new(15, 23, 42, 22),
                success: Rgba::rgb(22, 163, 74),
                warning: Rgba::rgb(217, 119, 6),
                danger: Rgba::rgb(220, 38, 38),
            },
            ThemePreset::MidnightGlass => Self {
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
                accent_secondary: Rgba::rgb(147, 197, 253),
                track_bg: Rgba::new(255, 255, 255, 34),
                success: Rgba::rgb(74, 222, 128),
                warning: Rgba::rgb(251, 191, 36),
                danger: Rgba::rgb(248, 113, 113),
            },
            ThemePreset::BurgundyGlass => Self {
                is_light: false,
                bg_top: Rgba::rgb(27, 6, 14),
                bg_bottom: Rgba::rgb(66, 14, 36),
                orb_primary: Rgba::new(190, 18, 60, 102),
                orb_secondary: Rgba::new(225, 29, 72, 72),
                orb_tertiary: Rgba::new(245, 158, 11, 44),
                card_fill_top: Rgba::new(255, 230, 238, 32),
                card_fill_bottom: Rgba::new(255, 210, 224, 15),
                card_elevated_top: Rgba::new(255, 236, 242, 46),
                card_elevated_bottom: Rgba::new(255, 218, 230, 22),
                rim_top: Rgba::new(255, 242, 246, 112),
                rim_bottom: Rgba::new(255, 195, 215, 30),
                specular_line: Rgba::new(255, 246, 249, 128),
                shadow_color: Rgba::new(16, 2, 8, 92),
                pill_fill: Rgba::new(255, 230, 238, 28),
                pill_border: Rgba::new(255, 236, 242, 66),
                text_primary: Rgba::rgb(255, 248, 250),
                text_secondary: Rgba::rgb(248, 218, 228),
                text_muted: Rgba::rgb(212, 158, 178),
                accent: Rgba::rgb(251, 113, 133),
                accent_secondary: Rgba::rgb(253, 186, 116),
                track_bg: Rgba::new(255, 235, 242, 34),
                success: Rgba::rgb(74, 222, 128),
                warning: Rgba::rgb(251, 191, 36),
                danger: Rgba::rgb(252, 165, 165),
            },
            ThemePreset::EmeraldGlass => Self {
                is_light: false,
                bg_top: Rgba::rgb(4, 26, 21),
                bg_bottom: Rgba::rgb(11, 61, 50),
                orb_primary: Rgba::new(16, 185, 129, 98),
                orb_secondary: Rgba::new(20, 184, 166, 76),
                orb_tertiary: Rgba::new(52, 211, 153, 52),
                card_fill_top: Rgba::new(220, 255, 246, 32),
                card_fill_bottom: Rgba::new(195, 245, 232, 15),
                card_elevated_top: Rgba::new(232, 255, 248, 46),
                card_elevated_bottom: Rgba::new(205, 248, 236, 22),
                rim_top: Rgba::new(238, 255, 250, 112),
                rim_bottom: Rgba::new(175, 240, 222, 30),
                specular_line: Rgba::new(242, 255, 252, 128),
                shadow_color: Rgba::new(2, 14, 11, 90),
                pill_fill: Rgba::new(225, 255, 247, 28),
                pill_border: Rgba::new(238, 255, 250, 66),
                text_primary: Rgba::rgb(245, 255, 252),
                text_secondary: Rgba::rgb(206, 242, 232),
                text_muted: Rgba::rgb(138, 198, 182),
                accent: Rgba::rgb(52, 211, 153),
                accent_secondary: Rgba::rgb(45, 212, 191),
                track_bg: Rgba::new(230, 255, 248, 34),
                success: Rgba::rgb(110, 231, 183),
                warning: Rgba::rgb(251, 191, 36),
                danger: Rgba::rgb(248, 113, 113),
            },
        }
    }
}

pub fn parse_hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((r, g, b))
}
