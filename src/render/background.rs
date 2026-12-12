//! Sfondo personalizzato: immagine statica o GIF animata.
//!
//! - Il velo (colore del tema + percentuale) viene applicato una volta al caricamento, non a ogni
//!   frame.
//! - I fotogrammi sono tenuti in RGB (3 byte per pixel invece di 4) e decodificati uno alla volta:
//!   prima la GIF intera veniva espansa in memoria alla risoluzione originale prima del resize.
//! - Limite di memoria: al massimo `MAX_FRAME_BYTES` di fotogrammi; le GIF più lunghe vengono
//!   campionate a intervalli regolari.

use crate::render::theme::Rgba;
use image::codecs::gif::GifDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::{Duration, Instant};
use tiny_skia::PixmapMut;

const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

struct Frame {
    rgb: Vec<u8>,
    delay: Duration,
}

pub struct CustomBackground {
    width: u32,
    height: u32,
    frames: Vec<Frame>,
    current: usize,
    shown_at: Instant,
}

impl CustomBackground {
    pub fn load(
        path: &Path,
        width: u32,
        height: u32,
        veil: Rgba,
        dim_pct: u8,
    ) -> Result<Self, String> {
        let is_gif = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        let dim = dim_pct.min(80) as u32;
        let convert = |img: DynamicImage, filter| {
            let rgb = img
                .resize_to_fill(width, height, filter)
                .to_rgb8()
                .into_raw();
            apply_veil(rgb, veil, dim)
        };

        let frames = if is_gif {
            let file = File::open(path).map_err(|e| format!("apertura GIF: {e}"))?;
            let decoder = GifDecoder::new(BufReader::new(file)).map_err(|e| format!("GIF: {e}"))?;
            let max_frames = (MAX_FRAME_BYTES / (width as usize * height as usize * 3)).max(1);
            // Prima passata solo per contare i fotogrammi (non tiene nulla in memoria)
            let total = {
                let file = File::open(path).map_err(|e| format!("apertura GIF: {e}"))?;
                let d = GifDecoder::new(BufReader::new(file)).map_err(|e| format!("GIF: {e}"))?;
                d.into_frames().count().max(1)
            };
            let step = total.div_ceil(max_frames);
            let mut frames = Vec::with_capacity(total.min(max_frames));
            for (i, f) in decoder.into_frames().enumerate() {
                let f = f.map_err(|e| format!("GIF: {e}"))?;
                if i % step != 0 {
                    continue;
                }
                let (num, den) = f.delay().numer_denom_ms();
                // Le GIF campionate durano quanto l'originale: ritardo moltiplicato per il passo
                let ms = (num as f32 / den.max(1) as f32).max(20.0) * step as f32;
                frames.push(Frame {
                    rgb: convert(
                        DynamicImage::ImageRgba8(f.into_buffer()),
                        FilterType::Triangle,
                    ),
                    delay: Duration::from_millis(ms as u64),
                });
            }
            frames
        } else {
            let img = image::open(path).map_err(|e| format!("immagine: {e}"))?;
            vec![Frame {
                rgb: convert(img, FilterType::Lanczos3),
                delay: Duration::from_secs(3600),
            }]
        };
        if frames.is_empty() {
            return Err("GIF senza fotogrammi".to_string());
        }
        Ok(Self {
            width,
            height,
            frames,
            current: 0,
            shown_at: Instant::now(),
        })
    }

    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Tempo che manca al prossimo fotogramma (per regolare il ritmo del rendering).
    pub fn next_frame_in(&self) -> Duration {
        self.frames[self.current]
            .delay
            .saturating_sub(self.shown_at.elapsed())
    }

    /// Passa al fotogramma successivo se è ora; `true` se è cambiato.
    pub fn advance(&mut self) -> bool {
        if self.is_animated() && self.next_frame_in().is_zero() {
            self.current = (self.current + 1) % self.frames.len();
            self.shown_at = Instant::now();
            return true;
        }
        false
    }

    pub fn draw_into(&self, pixmap: &mut PixmapMut<'_>) {
        if pixmap.width() != self.width || pixmap.height() != self.height {
            return;
        }
        let src = &self.frames[self.current].rgb;
        for (s, d) in src
            .chunks_exact(3)
            .zip(pixmap.data_mut().chunks_exact_mut(4))
        {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
            d[3] = 255;
        }
    }
}

fn apply_veil(mut rgb: Vec<u8>, veil: Rgba, dim: u32) -> Vec<u8> {
    if dim == 0 {
        return rgb;
    }
    let inv = 100 - dim;
    let v = [
        veil.r as u32 * dim,
        veil.g as u32 * dim,
        veil.b as u32 * dim,
    ];
    for px in rgb.chunks_exact_mut(3) {
        for c in 0..3 {
            px[c] = ((px[c] as u32 * inv + v[c] + 50) / 100) as u8;
        }
    }
    rgb
}
