use crate::i18n::Lang;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreset {
    /// Telemetria scuro (predefinito)
    #[default]
    Dark,
    /// Telemetria chiaro
    Light,
}

impl<'de> Deserialize<'de> for ThemePreset {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        // I vecchi temi "Liquid Glass" chiari diventano Chiaro, tutti gli altri Scuro
        match s.trim().to_ascii_lowercase().as_str() {
            "light" | "chiaro" | "frost_light" | "frost" => Ok(Self::Light),
            _ => Ok(Self::Dark),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    #[default]
    Auto,
    HlvmaxSerial,
    Ms9132,
    PreviewOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl Orientation {
    pub fn degrees(self) -> u16 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 90,
            Self::Deg180 => 180,
            Self::Deg270 => 270,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Deg0 => "0°",
            Self::Deg90 => "90°",
            Self::Deg180 => "180°",
            Self::Deg270 => "270°",
        }
    }
}

impl Serialize for Orientation {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u16(self.degrees())
    }
}

impl<'de> Deserialize<'de> for Orientation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = u16::deserialize(deserializer)?;
        match v {
            0 => Ok(Self::Deg0),
            90 => Ok(Self::Deg90),
            180 => Ok(Self::Deg180),
            270 => Ok(Self::Deg270),
            _ => Err(serde::de::Error::custom(format!(
                "invalid orientation {v}, expected 0, 90, 180 or 270"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ms9132PixFmt {
    #[default]
    Rgb888,
    Uyvy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemePreset,
    /// Lingua dell'interfaccia; se manca segue quella di Windows.
    pub language: Option<Lang>,
    pub background_path: Option<String>,
    pub background_dim: u8,
    pub weather_city: String,
    pub ping_host: String,
    pub backend: BackendKind,
    pub serial_port: Option<String>,
    pub width: u32,
    pub height: u32,
    pub orientation: Orientation,
    pub fps: u32,
    pub jpeg_quality: u8,
    pub ms9132_pixfmt: Ms9132PixFmt,
    pub ms9132_vic: u8,
    pub ms9132_dll_path: Option<String>,
    pub start_minimized: bool,
    pub autostart: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreset::Dark,
            language: None,
            background_path: None,
            background_dim: 25,
            weather_city: "Milano".to_string(),
            ping_host: "1.1.1.1".to_string(),
            backend: BackendKind::Auto,
            serial_port: None,
            width: 360,
            height: 960,
            orientation: Orientation::Deg0,
            fps: 30,
            jpeg_quality: 85,
            ms9132_pixfmt: Ms9132PixFmt::Rgb888,
            ms9132_vic: 0,
            ms9132_dll_path: None,
            start_minimized: false,
            autostart: false,
        }
    }
}

impl AppConfig {
    /// Lingua scelta, oppure quella di Windows (letta una volta sola).
    pub fn lang(&self) -> Lang {
        static SYSTEM: std::sync::OnceLock<Lang> = std::sync::OnceLock::new();
        self.language
            .unwrap_or_else(|| *SYSTEM.get_or_init(Lang::system))
    }

    pub fn config_path() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let portable = dir.join("config.toml");
                if portable.exists() {
                    return portable;
                }
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("MarsDisplay")
                .join("config.toml");
        }
        PathBuf::from("config.toml")
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_path();
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<AppConfig>(&text) {
                Ok(mut cfg) => {
                    cfg.sanitize();
                    cfg
                }
                Err(_) => Self::default(),
            },
            Err(_) => Self::default(),
        }
    }

    pub fn sanitize(&mut self) {
        self.fps = match self.fps {
            0..=20 => 15,
            21..=45 => 30,
            _ => 60,
        };
        self.jpeg_quality = self.jpeg_quality.clamp(50, 95);
        self.background_dim = self.background_dim.clamp(0, 80);
        if self.width == 0 {
            self.width = 360;
        }
        if self.height == 0 {
            self.height = 960;
        }
        if self.weather_city.trim().is_empty() {
            self.weather_city = "Milano".to_string();
        }
        if self.ping_host.trim().is_empty() {
            self.ping_host = "1.1.1.1".to_string();
        }
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::config_path();
        self.save_to(&path)?;
        Ok(path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
            }
        }
        let content =
            toml::to_string_pretty(self).map_err(|e| format!("toml serialize failed: {e}"))?;
        fs::write(path, content).map_err(|e| format!("write config failed: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_round_trip_and_legacy_theme_fallback() {
        let cfg = AppConfig {
            theme: ThemePreset::Light,
            language: Some(Lang::En),
            background_path: Some("wallpaper.gif".to_string()),
            background_dim: 35,
            weather_city: "Roma".to_string(),
            ping_host: "8.8.8.8".to_string(),
            backend: BackendKind::HlvmaxSerial,
            serial_port: Some("COM4".to_string()),
            width: 360,
            height: 960,
            orientation: Orientation::Deg180,
            fps: 60,
            jpeg_quality: 90,
            ms9132_pixfmt: Ms9132PixFmt::Uyvy,
            ms9132_vic: 160,
            ms9132_dll_path: Some("libusb0.dll".to_string()),
            start_minimized: true,
            autostart: true,
        };
        let encoded = toml::to_string_pretty(&cfg).expect("serialize");
        assert!(encoded.contains("orientation = 180"));
        assert!(encoded.contains("language = \"en\""));
        let no_lang = toml::to_string_pretty(&AppConfig::default()).expect("serialize");
        assert!(!no_lang.contains("language"));
        let decoded: AppConfig = toml::from_str(&encoded).expect("deserialize");
        assert_eq!(cfg, decoded);

        let legacy: AppConfig =
            toml::from_str("mode = \"auto\"\ntheme = \"obsidian_mono\"\n").expect("legacy");
        assert_eq!(legacy.theme, ThemePreset::Dark);
        let old_light: AppConfig = toml::from_str(
            "theme = \"frost_light\"\nshow_fans = true\ncustom_bg_hex = \"#000000\"\n",
        )
        .expect("vecchia config");
        assert_eq!(old_light.theme, ThemePreset::Light);
    }
}
