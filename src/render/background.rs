use crate::render::theme::GlassTheme;
use image::codecs::gif::GifDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Instant;
use tiny_skia::PixmapMut;

const MAX_GIF_FRAMES: usize = 90;

pub struct BgFrame {
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

pub struct CustomBackground {
    pub width: u32,
    pub height: u32,
    frames: Vec<BgFrame>,
    current_idx: usize,
    last_step: Instant,
}

impl CustomBackground {
    pub fn load(path: &Path, width: u32, height: u32) -> Result<Self, String> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        if ext == "gif" {
            let file = File::open(path).map_err(|e| format!("open gif: {e}"))?;
            let decoder =
                GifDecoder::new(BufReader::new(file)).map_err(|e| format!("decode gif: {e}"))?;
            let raw_frames: Vec<_> = decoder
                .into_frames()
                .collect_frames()
                .map_err(|e| format!("gif frames: {e}"))?;
            if raw_frames.is_empty() {
                return Err("GIF senza frame".to_string());
            }

            let step = if raw_frames.len() > MAX_GIF_FRAMES {
                raw_frames.len() as f32 / MAX_GIF_FRAMES as f32
            } else {
                1.0
            };

            let mut frames = Vec::with_capacity(raw_frames.len().min(MAX_GIF_FRAMES));
            let mut idx_f = 0.0f32;
            while (idx_f as usize) < raw_frames.len() && frames.len() < MAX_GIF_FRAMES {
                let f = &raw_frames[idx_f as usize];
                let (num, den) = f.delay().numer_denom_ms();
                let delay_ms = ((num as f32 / den.max(1) as f32).round() as u32).max(20);
                let dyn_img = DynamicImage::ImageRgba8(f.buffer().clone());
                let resized = dyn_img
                    .resize_to_fill(width, height, FilterType::Triangle)
                    .to_rgba8();
                frames.push(BgFrame {
                    rgba: resized.into_raw(),
                    delay_ms,
                });
                idx_f += step;
            }

            Ok(Self {
                width,
                height,
                frames,
                current_idx: 0,
                last_step: Instant::now(),
            })
        } else {
            let img = image::open(path).map_err(|e| format!("open image: {e}"))?;
            let resized = img
                .resize_to_fill(width, height, FilterType::Lanczos3)
                .to_rgba8();
            Ok(Self {
                width,
                height,
                frames: vec![BgFrame {
                    rgba: resized.into_raw(),
                    delay_ms: 1000,
                }],
                current_idx: 0,
                last_step: Instant::now(),
            })
        }
    }

    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub fn draw_into(&mut self, pixmap: &mut PixmapMut<'_>, theme: &GlassTheme, dim_pct: u8) {
        if self.frames.is_empty() {
            return;
        }
        if self.frames.len() > 1 {
            let delay = self.frames[self.current_idx].delay_ms as u128;
            if self.last_step.elapsed().as_millis() >= delay {
                self.current_idx = (self.current_idx + 1) % self.frames.len();
                self.last_step = Instant::now();
            }
        }

        let pw = pixmap.width();
        let ph = pixmap.height();
        if pw != self.width || ph != self.height {
            return;
        }

        let src = &self.frames[self.current_idx].rgba;
        let dst = pixmap.data_mut();
        let dim = (dim_pct.clamp(0, 80) as f32) / 100.0;
        let veil_r = theme.bg_top.r as f32;
        let veil_g = theme.bg_top.g as f32;
        let veil_b = theme.bg_top.b as f32;
        let inv = 1.0 - dim;

        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d[0] = (s[0] as f32 * inv + veil_r * dim).round().clamp(0.0, 255.0) as u8;
            d[1] = (s[1] as f32 * inv + veil_g * dim).round().clamp(0.0, 255.0) as u8;
            d[2] = (s[2] as f32 * inv + veil_b * dim).round().clamp(0.0, 255.0) as u8;
            d[3] = 255;
        }
    }
}
