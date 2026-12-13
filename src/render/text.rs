//! Testo con Google Sans Flex incorporato nell'eseguibile (licenza SIL OFL 1.1, vedi
//! `assets/fonts/OFL.txt`): stesso font del DeskPanel MP157, cifre tabulari (i numeri non
//! "ballano" quando cambiano) e nessun file letto da `C:\Windows\Fonts`.
//! I font stanno nelle pagine di sola lettura dell'exe: non occupano memoria privata e sono
//! condivisi tra pannello e finestra.

use crate::render::theme::Rgba;
use std::collections::HashMap;
use std::sync::OnceLock;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PixmapMut, Transform};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    /// ExtraLight 200: per i numeri grandi dei nuovi layout
    #[allow(dead_code)]
    Thin,
    Light,
    Regular,
    Medium,
}

static FONT_DATA: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/GoogleSansFlex-ExtraLight.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansFlex-Light.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansFlex-Regular.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansFlex-Medium.ttf"),
];

struct FontFace {
    face: Face<'static>,
    ascent_per_em: f32,
}

fn face(weight: FontWeight) -> &'static FontFace {
    static FACES: OnceLock<Vec<FontFace>> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        FONT_DATA
            .iter()
            .map(|data| {
                let face = Face::parse(data, 0).expect("font incorporato valido");
                let ascent_per_em = face.ascender() as f32 / face.units_per_em().max(1) as f32;
                FontFace {
                    face,
                    ascent_per_em,
                }
            })
            .collect()
    });
    &faces[weight as usize]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    weight: FontWeight,
    ch: char,
    size_tenths: u32,
}

#[derive(Debug, Clone, Copy)]
struct GlyphMetrics {
    offset_x: i32,
    offset_y: i32,
    width: usize,
    height: usize,
    advance_width: f32,
}

struct SkiaOutlineBuilder {
    pb: PathBuilder,
    scale: f32,
}

impl OutlineBuilder for SkiaOutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(x * self.scale, -y * self.scale);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(x * self.scale, -y * self.scale);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.pb.quad_to(
            x1 * self.scale,
            -y1 * self.scale,
            x * self.scale,
            -y * self.scale,
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            x1 * self.scale,
            -y1 * self.scale,
            x2 * self.scale,
            -y2 * self.scale,
            x * self.scale,
            -y * self.scale,
        );
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

pub struct TextRenderer {
    cache: HashMap<GlyphKey, (GlyphMetrics, Vec<u8>)>,
    /// Spaziatura aggiuntiva tra le lettere in px (etichette maiuscole); 0 di norma
    tracking: f32,
}

impl Default for TextRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextRenderer {
    pub fn new() -> Self {
        Self {
            cache: HashMap::with_capacity(256),
            tracking: 0.0,
        }
    }

    /// Imposta la spaziatura tra le lettere per i disegni successivi (0 per tornare normale).
    pub fn set_tracking(&mut self, px: f32) {
        self.tracking = px;
    }

    /// Accorcia `text` con "…" finché sta in `max_w`.
    pub fn fit(&mut self, weight: FontWeight, size: f32, text: &str, max_w: f32) -> String {
        if self.measure_width(weight, size, text) <= max_w {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let candidate: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
            if self.measure_width(weight, size, &candidate) <= max_w {
                return candidate;
            }
        }
        String::new()
    }

    fn glyph(&mut self, weight: FontWeight, ch: char, size: f32) -> &(GlyphMetrics, Vec<u8>) {
        let size_tenths = (size * 10.0).round().max(10.0) as u32;
        let key = GlyphKey {
            weight,
            ch,
            size_tenths,
        };
        if !self.cache.contains_key(&key) {
            if self.cache.len() > 2048 {
                self.cache.clear();
            }
            let raster = rasterize_glyph(&face(weight).face, ch, size);
            self.cache.insert(key, raster);
        }
        &self.cache[&key]
    }

    pub fn measure_width(&mut self, weight: FontWeight, size: f32, text: &str) -> f32 {
        let mut x = 0.0f32;
        let mut n = 0;
        for ch in text.chars() {
            let (m, _) = self.glyph(weight, ch, size);
            x += m.advance_width;
            n += 1;
        }
        x + self.tracking * (n.max(1) - 1) as f32
    }

    pub fn line_ascent(&self, weight: FontWeight, size: f32) -> f32 {
        face(weight).ascent_per_em * size
    }

    pub fn draw_text(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        weight: FontWeight,
        size: f32,
        x: f32,
        top_y: f32,
        color: Rgba,
        text: &str,
    ) {
        self.draw_text_clipped(
            pixmap,
            weight,
            size,
            x,
            top_y,
            color,
            text,
            0.0,
            pixmap.width() as f32,
        );
    }

    pub fn draw_text_right(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        weight: FontWeight,
        size: f32,
        right_x: f32,
        top_y: f32,
        color: Rgba,
        text: &str,
    ) {
        let w = self.measure_width(weight, size, text);
        self.draw_text(pixmap, weight, size, right_x - w, top_y, color, text);
    }

    pub fn draw_text_centered(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        weight: FontWeight,
        size: f32,
        center_x: f32,
        top_y: f32,
        color: Rgba,
        text: &str,
    ) {
        let w = self.measure_width(weight, size, text);
        self.draw_text(pixmap, weight, size, center_x - w * 0.5, top_y, color, text);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_clipped(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        weight: FontWeight,
        size: f32,
        x: f32,
        top_y: f32,
        color: Rgba,
        text: &str,
        clip_left: f32,
        clip_right: f32,
    ) {
        if color.a == 0 || text.is_empty() {
            return;
        }
        let baseline_y = top_y + self.line_ascent(weight, size);
        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let min_x = (clip_left.floor() as i32).max(0);
        let max_x = (clip_right.ceil() as i32).min(pw);
        if min_x >= max_x {
            return;
        }

        let mut cursor_x = x;
        for ch in text.chars() {
            let (metrics, bitmap) = {
                let g = self.glyph(weight, ch, size);
                (g.0, g.1.as_slice())
            };
            let gx0 = cursor_x.round() as i32 + metrics.offset_x;
            let gy0 = baseline_y.round() as i32 + metrics.offset_y;
            let gw = metrics.width as i32;
            let gh = metrics.height as i32;

            if gx0 + gw > min_x && gx0 < max_x && gy0 + gh > 0 && gy0 < ph && gw > 0 && gh > 0 {
                let data = pixmap.data_mut();
                for row in 0..gh {
                    let py = gy0 + row;
                    if py < 0 || py >= ph {
                        continue;
                    }
                    let row_offset = (row * gw) as usize;
                    let dst_row = (py * pw) as usize;
                    for col in 0..gw {
                        let px = gx0 + col;
                        if px < min_x || px >= max_x {
                            continue;
                        }
                        let cov = bitmap[row_offset + col as usize];
                        if cov == 0 {
                            continue;
                        }
                        let alpha = ((cov as u32 * color.a as u32) / 255) as u8;
                        if alpha == 0 {
                            continue;
                        }
                        let idx = (dst_row + px as usize) * 4;
                        blend_premul_pixel(
                            &mut data[idx..idx + 4],
                            color.r,
                            color.g,
                            color.b,
                            alpha,
                        );
                    }
                }
            }

            cursor_x += metrics.advance_width + self.tracking;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_marquee(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        weight: FontWeight,
        size: f32,
        box_x: f32,
        top_y: f32,
        box_w: f32,
        color: Rgba,
        text: &str,
        time_secs: f64,
    ) -> bool {
        let text_w = self.measure_width(weight, size, text);
        if text_w <= box_w {
            self.draw_text_clipped(
                pixmap,
                weight,
                size,
                box_x,
                top_y,
                color,
                text,
                box_x,
                box_x + box_w,
            );
            return false;
        }
        let gap = 48.0f32;
        let cycle = (text_w + gap) as f64;
        let speed = 28.0f64;
        let pause_secs = 2.0f64;
        let scroll_secs = cycle / speed;
        let total_secs = pause_secs + scroll_secs;
        let phase = time_secs % total_secs;
        let offset = if phase < pause_secs {
            0.0f32
        } else {
            ((phase - pause_secs) * speed) as f32
        };

        self.draw_text_clipped(
            pixmap,
            weight,
            size,
            box_x - offset,
            top_y,
            color,
            text,
            box_x,
            box_x + box_w,
        );
        let second_x = box_x - offset + text_w + gap;
        if second_x < box_x + box_w {
            self.draw_text_clipped(
                pixmap,
                weight,
                size,
                second_x,
                top_y,
                color,
                text,
                box_x,
                box_x + box_w,
            );
        }
        true
    }
}

/// Frecce che Google Sans Flex non contiene: disegnate come vettori, con lo stesso spessore
/// del tratto del font (prima comparivano come rettangoli vuoti).
fn synthetic_arrow(ch: char, size: f32, stroke_w: f32) -> Option<(GlyphMetrics, Vec<u8>)> {
    let (dx, dy): (f32, f32) = match ch {
        '↑' => (0.0, -1.0),
        '↓' => (0.0, 1.0),
        '→' => (1.0, 0.0),
        '←' => (-1.0, 0.0),
        _ => return None,
    };
    let half = size * 0.30;
    let (cx, cy) = (size * 0.32, -size * 0.36);
    let tip = (cx + dx * half, cy + dy * half);
    let tail = (cx - dx * half, cy - dy * half);
    let head = size * 0.2;
    let (px, py) = (-dy, dx); // perpendicolare
    let mut pb = PathBuilder::new();
    pb.move_to(tail.0, tail.1);
    pb.line_to(tip.0, tip.1);
    pb.move_to(tip.0 - dx * head + px * head, tip.1 - dy * head + py * head);
    pb.line_to(tip.0, tip.1);
    pb.line_to(tip.0 - dx * head - px * head, tip.1 - dy * head - py * head);
    let path = pb.finish()?;
    let (min_x, min_y) = (
        (cx - size * 0.32).floor() as i32 - 1,
        (cy - size * 0.32).floor() as i32 - 1,
    );
    let dim = (size * 0.64).ceil() as u32 + 3;
    let mut pm = Pixmap::new(dim, dim)?;
    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke {
        width: stroke_w,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    pm.stroke_path(
        &path,
        &paint,
        &stroke,
        Transform::from_translate(-min_x as f32, -min_y as f32),
        None,
    );
    Some((
        GlyphMetrics {
            offset_x: min_x,
            offset_y: min_y,
            width: dim as usize,
            height: dim as usize,
            advance_width: size * 0.66,
        },
        pm.data().chunks_exact(4).map(|p| p[3]).collect(),
    ))
}

fn rasterize_glyph(face: &Face<'_>, ch: char, size: f32) -> (GlyphMetrics, Vec<u8>) {
    let scale = size / face.units_per_em().max(1) as f32;
    if face.glyph_index(ch).is_none() {
        // Spessore del tratto stimato dalla larghezza della "l" del peso in uso
        let stem = face
            .glyph_index('l')
            .and_then(|g| face.glyph_bounding_box(g))
            .map(|b| (b.x_max - b.x_min) as f32 * scale)
            .unwrap_or(size * 0.08);
        if let Some(g) = synthetic_arrow(ch, size, stem.max(1.0)) {
            return g;
        }
    }
    let gid = face.glyph_index(ch).unwrap_or(GlyphId(0));
    let advance_width = face.glyph_hor_advance(gid).unwrap_or(0) as f32 * scale;

    let mut builder = SkiaOutlineBuilder {
        pb: PathBuilder::new(),
        scale,
    };
    let has_outline = face.outline_glyph(gid, &mut builder).is_some();
    if !has_outline {
        return (
            GlyphMetrics {
                offset_x: 0,
                offset_y: 0,
                width: 0,
                height: 0,
                advance_width,
            },
            Vec::new(),
        );
    }

    let Some(path) = builder.pb.finish() else {
        return (
            GlyphMetrics {
                offset_x: 0,
                offset_y: 0,
                width: 0,
                height: 0,
                advance_width,
            },
            Vec::new(),
        );
    };
    let bounds = path.bounds();
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return (
            GlyphMetrics {
                offset_x: 0,
                offset_y: 0,
                width: 0,
                height: 0,
                advance_width,
            },
            Vec::new(),
        );
    }

    let min_x = bounds.left().floor() as i32 - 1;
    let min_y = bounds.top().floor() as i32 - 1;
    let max_x = bounds.right().ceil() as i32 + 1;
    let max_y = bounds.bottom().ceil() as i32 + 1;
    let w = (max_x - min_x).max(1) as u32;
    let h = (max_y - min_y).max(1) as u32;

    let Some(mut pm) = Pixmap::new(w, h) else {
        return (
            GlyphMetrics {
                offset_x: 0,
                offset_y: 0,
                width: 0,
                height: 0,
                advance_width,
            },
            Vec::new(),
        );
    };
    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;
    pm.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::from_translate(-min_x as f32, -min_y as f32),
        None,
    );

    let alpha: Vec<u8> = pm.data().chunks_exact(4).map(|px| px[3]).collect();
    (
        GlyphMetrics {
            offset_x: min_x,
            offset_y: min_y,
            width: w as usize,
            height: h as usize,
            advance_width,
        },
        alpha,
    )
}

#[inline]
fn blend_premul_pixel(dst: &mut [u8], sr: u8, sg: u8, sb: u8, sa: u8) {
    let a = sa as u32;
    let inv = 255 - a;
    let sr_p = (sr as u32 * a + 127) / 255;
    let sg_p = (sg as u32 * a + 127) / 255;
    let sb_p = (sb as u32 * a + 127) / 255;
    dst[0] = (sr_p + (dst[0] as u32 * inv + 127) / 255).min(255) as u8;
    dst[1] = (sg_p + (dst[1] as u32 * inv + 127) / 255).min(255) as u8;
    dst[2] = (sb_p + (dst[2] as u32 * inv + 127) / 255).min(255) as u8;
    dst[3] = (a + (dst[3] as u32 * inv + 127) / 255).min(255) as u8;
}
