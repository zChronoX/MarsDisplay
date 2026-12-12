//! Brano in riproduzione (tipi senza dipendenze da Windows). La lettura da Windows è in `gsmtc.rs`.

#[cfg(windows)]
pub mod gsmtc;

use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaPlatform {
    Spotify,
    YouTubeMusic,
    YouTube,
    AppleMusic,
    #[default]
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoverArt {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaSnapshot {
    pub active: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub platform: MediaPlatform,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub cover_rgba: Option<Arc<CoverArt>>,
}

impl MediaSnapshot {
    pub fn sample_demo() -> Self {
        let size = 128u32;
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let fx = x as f32 / size as f32;
                let fy = y as f32 / size as f32;
                let dx = fx - 0.5;
                let dy = fy - 0.45;
                let glow = (1.0 - ((dx * dx + dy * dy).sqrt() * 1.9).min(1.0)).powf(1.8);
                let r = (18.0 + fx * 38.0 + glow * 95.0).clamp(0.0, 255.0) as u8;
                let g = (48.0 + (1.0 - fy) * 85.0 + glow * 130.0).clamp(0.0, 255.0) as u8;
                let b = (62.0 + fy * 70.0 + glow * 115.0).clamp(0.0, 255.0) as u8;
                let idx = ((y * size + x) * 4) as usize;
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            }
        }
        Self {
            active: true,
            is_playing: true,
            title: "Midnight City (Liquid Glass Mix)".to_string(),
            artist: "M83".to_string(),
            source_app: "Spotify".to_string(),
            platform: MediaPlatform::Spotify,
            position_secs: 118.0,
            duration_secs: 244.0,
            cover_rgba: Some(Arc::new(CoverArt {
                width: size,
                height: size,
                rgba,
            })),
        }
    }
}

impl MediaSnapshot {
    /// Uguale a schermo: posizione confrontata al secondo, copertina per identità.
    pub fn same_display(&self, o: &Self) -> bool {
        self.active == o.active
            && self.is_playing == o.is_playing
            && self.title == o.title
            && self.artist == o.artist
            && self.source_app == o.source_app
            && self.position_secs as u64 == o.position_secs as u64
            && self.duration_secs as u64 == o.duration_secs as u64
            && match (&self.cover_rgba, &o.cover_rgba) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}
