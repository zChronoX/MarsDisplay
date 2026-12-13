pub mod background;
pub mod draw;
pub mod icons;
pub mod panel;
pub mod text;
pub mod theme;

use crate::config::{AppConfig, Orientation};
use crate::media::MediaSnapshot;
use crate::render::background::CustomBackground;
use crate::render::text::TextRenderer;
use crate::render::theme::PanelPalette;
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::TelemetrySnapshot;
use std::path::Path;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// Tutto ciò che cambia lo strato fisso (sfondo + card): se resta uguale, lo strato si copia.
#[derive(Clone, PartialEq)]
struct ChromeKey {
    width: u32,
    height: u32,
    theme: crate::config::ThemePreset,
    lang: crate::i18n::Lang,
    background: Option<String>,
    dim: u8,
}

impl ChromeKey {
    fn of(cfg: &AppConfig) -> Self {
        Self {
            width: cfg.width,
            height: cfg.height,
            theme: cfg.theme,
            lang: cfg.lang(),
            background: cfg.background_path.clone().filter(|p| !p.trim().is_empty()),
            dim: cfg.background_dim,
        }
    }
}

pub struct FrameRenderer {
    pub text: TextRenderer,
    frame: Pixmap,
    chrome: Option<Pixmap>,
    chrome_key: Option<ChromeKey>,
    custom_bg: Option<CustomBackground>,
    rotated: Vec<u8>,
    started_at: Instant,
    marquee: bool,
}

impl FrameRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            text: TextRenderer::new(),
            frame: Pixmap::new(width.max(1), height.max(1)).expect("pixmap"),
            chrome: None,
            chrome_key: None,
            custom_bg: None,
            rotated: Vec::new(),
            started_at: Instant::now(),
            marquee: false,
        }
    }

    /// Fra quanto serve il prossimo frame per le animazioni (`None` = immagine ferma).
    pub fn next_animation_in(&self) -> Option<Duration> {
        let gif = self
            .custom_bg
            .as_ref()
            .filter(|b| b.is_animated())
            .map(|b| b.next_frame_in());
        let marquee = self.marquee.then_some(Duration::from_millis(50)); // 20 fps
        match (gif, marquee) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn render_panel(
        &mut self,
        cfg: &AppConfig,
        tele: &TelemetrySnapshot,
        media: &MediaSnapshot,
        weather: &WeatherSnapshot,
    ) -> (&[u8], u32, u32) {
        if self.frame.width() != cfg.width || self.frame.height() != cfg.height {
            self.frame = Pixmap::new(cfg.width.max(1), cfg.height.max(1)).expect("pixmap");
        }
        let palette = PanelPalette::for_preset(cfg.theme);
        let key = ChromeKey::of(cfg);
        if self.chrome_key.as_ref() != Some(&key) {
            self.rebuild_chrome(cfg, &palette, &key);
            self.chrome_key = Some(key);
        }

        match (&mut self.custom_bg, &self.chrome) {
            // GIF animata: le card vanno ridisegnate sopra ogni fotogramma
            (Some(bg), _) if bg.is_animated() => {
                bg.advance();
                bg.draw_into(&mut self.frame.as_mut());
                panel::draw_chrome(
                    &mut self.frame.as_mut(),
                    &mut self.text,
                    &palette,
                    cfg.lang(),
                    false,
                );
            }
            (_, Some(chrome)) => self.frame.data_mut().copy_from_slice(chrome.data()),
            _ => {}
        }

        let elapsed = self.started_at.elapsed().as_secs_f64();
        self.marquee = panel::draw_content(
            &mut self.frame.as_mut(),
            &mut self.text,
            &palette,
            cfg.lang(),
            tele,
            media,
            weather,
            elapsed,
        );
        (self.frame.data(), self.frame.width(), self.frame.height())
    }

    fn rebuild_chrome(&mut self, cfg: &AppConfig, palette: &PanelPalette, key: &ChromeKey) {
        self.custom_bg = key.background.as_ref().and_then(|p| {
            CustomBackground::load(
                Path::new(p),
                cfg.width,
                cfg.height,
                palette.bg,
                cfg.background_dim,
            )
            .ok()
        });
        let mut chrome = Pixmap::new(cfg.width.max(1), cfg.height.max(1)).expect("pixmap");
        match &self.custom_bg {
            Some(bg) if bg.is_animated() => {
                self.chrome = None;
                return;
            }
            Some(bg) => {
                bg.draw_into(&mut chrome.as_mut());
                panel::draw_chrome(
                    &mut chrome.as_mut(),
                    &mut self.text,
                    palette,
                    key.lang,
                    false,
                );
            }
            None => panel::draw_chrome(
                &mut chrome.as_mut(),
                &mut self.text,
                palette,
                key.lang,
                true,
            ),
        }
        self.chrome = Some(chrome);
    }

    /// Ultimo frame ruotato per il pannello fisico.
    pub fn rotated_for_hardware(&mut self, orientation: Orientation) -> (&[u8], u32, u32) {
        let (w, h) = (self.frame.width(), self.frame.height());
        if orientation == Orientation::Deg0 {
            return (self.frame.data(), w, h);
        }
        let (ow, oh) = rotate_rgba(self.frame.data(), w, h, orientation, &mut self.rotated);
        (&self.rotated, ow, oh)
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        self.frame
            .save_png(path)
            .map_err(|e| format!("save_png: {e}"))
    }
}

pub fn rotate_rgba(
    src: &[u8],
    w: u32,
    h: u32,
    orientation: Orientation,
    dst: &mut Vec<u8>,
) -> (u32, u32) {
    let (out_w, out_h) = match orientation {
        Orientation::Deg0 | Orientation::Deg180 => (w, h),
        Orientation::Deg90 | Orientation::Deg270 => (h, w),
    };
    dst.resize((out_w * out_h * 4) as usize, 0);
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match orientation {
                Orientation::Deg0 => (x, y),
                Orientation::Deg90 => (h - 1 - y, x),
                Orientation::Deg180 => (w - 1 - x, h - 1 - y),
                Orientation::Deg270 => (y, w - 1 - x),
            };
            let (si, di) = (((y * w + x) * 4) as usize, ((ny * out_w + nx) * 4) as usize);
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    (out_w, out_h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ThemePreset;

    #[test]
    fn renders_all_themes_and_rotates() {
        let mut r = FrameRenderer::new(360, 960);
        let (tele, media, weather) = (
            TelemetrySnapshot::sample_demo(),
            MediaSnapshot::sample_demo(),
            WeatherSnapshot::sample_demo(),
        );
        for theme in [ThemePreset::Dark, ThemePreset::Light] {
            let cfg = AppConfig {
                theme,
                ..Default::default()
            };
            let (buf, w, h) = r.render_panel(&cfg, &tele, &media, &weather);
            assert_eq!((w, h, buf.len()), (360, 960, 360 * 960 * 4));
        }
        let (buf, w, h) = r.rotated_for_hardware(Orientation::Deg90);
        assert_eq!((w, h, buf.len()), (960, 360, 960 * 360 * 4));
    }

    #[test]
    fn rotation_maps_corners() {
        // 2×1: pixel A a sinistra, B a destra → ruotato di 90° diventa 1×2 con A in alto
        let src = [1, 0, 0, 255, 2, 0, 0, 255];
        let mut dst = Vec::new();
        let (w, h) = rotate_rgba(&src, 2, 1, Orientation::Deg90, &mut dst);
        assert_eq!((w, h), (1, 2));
        assert_eq!((dst[0], dst[4]), (1, 2));
    }
}
