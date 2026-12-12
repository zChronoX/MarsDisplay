pub mod background;
pub mod glass;
pub mod monitor;
pub mod text;
pub mod theme;

use crate::config::{AppConfig, Orientation};
use crate::media::MediaSnapshot;
use crate::render::background::CustomBackground;
use crate::render::monitor::render_dashboard_frame;
use crate::render::text::TextRenderer;
use crate::render::theme::GlassTheme;
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::TelemetrySnapshot;
use std::path::Path;
use std::time::Instant;
use tiny_skia::Pixmap;

pub struct FrameRenderer {
    pub text: TextRenderer,
    logical_pixmap: Pixmap,
    rotated_buf: Vec<u8>,
    started_at: Instant,
    loaded_bg_key: Option<(String, u32, u32)>,
    custom_bg: Option<CustomBackground>,
}

impl FrameRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        let logical_pixmap = Pixmap::new(width.max(1), height.max(1)).expect("pixmap");
        Self {
            text: TextRenderer::new(),
            logical_pixmap,
            rotated_buf: Vec::new(),
            started_at: Instant::now(),
            loaded_bg_key: None,
            custom_bg: None,
        }
    }

    fn sync_background(&mut self, cfg: &AppConfig) {
        let target_key = cfg
            .background_path
            .as_ref()
            .filter(|s| !s.trim().is_empty())
            .map(|p| (p.clone(), cfg.width, cfg.height));

        if target_key != self.loaded_bg_key {
            self.loaded_bg_key = target_key.clone();
            self.custom_bg = target_key.and_then(|(path, w, h)| {
                CustomBackground::load(Path::new(&path), w, h).ok()
            });
        }
    }

    pub fn has_animated_background(&self) -> bool {
        self.custom_bg
            .as_ref()
            .map(|b| b.is_animated())
            .unwrap_or(false)
    }

    pub fn render_panel(
        &mut self,
        cfg: &AppConfig,
        tele: &TelemetrySnapshot,
        media: &MediaSnapshot,
        weather: &WeatherSnapshot,
    ) -> (&[u8], u32, u32) {
        if self.logical_pixmap.width() != cfg.width || self.logical_pixmap.height() != cfg.height {
            self.logical_pixmap =
                Pixmap::new(cfg.width.max(1), cfg.height.max(1)).expect("resize pixmap");
        }
        self.sync_background(cfg);

        let theme = GlassTheme::from_config(cfg);
        let elapsed = self.started_at.elapsed().as_secs_f64();

        {
            let mut pm = self.logical_pixmap.as_mut();
            render_dashboard_frame(
                &mut pm,
                &mut self.text,
                &theme,
                cfg,
                tele,
                media,
                weather,
                self.custom_bg.as_mut(),
                elapsed,
            );
        }

        let raw = self.logical_pixmap.data();
        (raw, self.logical_pixmap.width(), self.logical_pixmap.height())
    }

    pub fn rotated_for_hardware(&mut self, orientation: Orientation) -> (&[u8], u32, u32) {
        let w = self.logical_pixmap.width();
        let h = self.logical_pixmap.height();
        let src = self.logical_pixmap.data();
        if orientation == Orientation::Deg0 {
            return (src, w, h);
        }
        let (out_w, out_h) = rotate_rgba(src, w, h, orientation, &mut self.rotated_buf);
        (&self.rotated_buf, out_w, out_h)
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        self.logical_pixmap
            .save_png(path)
            .map_err(|e| format!("save_png failed: {e}"))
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
    if orientation == Orientation::Deg0 {
        dst.copy_from_slice(src);
        return (out_w, out_h);
    }

    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match orientation {
                Orientation::Deg0 => (x, y),
                Orientation::Deg90 => (h - 1 - y, x),
                Orientation::Deg180 => (w - 1 - x, h - 1 - y),
                Orientation::Deg270 => (y, w - 1 - x),
            };
            let si = ((y * w + x) * 4) as usize;
            let di = ((ny * out_w + nx) * 4) as usize;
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
    fn renders_all_four_themes_and_rotates() {
        let mut renderer = FrameRenderer::new(360, 960);
        let tele = TelemetrySnapshot::sample_demo();
        let media = MediaSnapshot::sample_demo();
        let weather = WeatherSnapshot::sample_demo();
        for theme in [
            ThemePreset::FrostLight,
            ThemePreset::MidnightGlass,
            ThemePreset::BurgundyGlass,
            ThemePreset::EmeraldGlass,
        ] {
            let cfg = AppConfig {
                theme,
                ..Default::default()
            };
            let (buf, w, h) = renderer.render_panel(&cfg, &tele, &media, &weather);
            assert_eq!((w, h), (360, 960));
            assert_eq!(buf.len(), 360 * 960 * 4);
        }

        let (r90, rw, rh) = renderer.rotated_for_hardware(Orientation::Deg90);
        assert_eq!((rw, rh), (960, 360));
        assert_eq!(r90.len(), 960 * 360 * 4);
    }
}
