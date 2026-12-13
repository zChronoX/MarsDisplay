//! Primitive di disegno comuni a pannello e finestra: rettangoli, linee, archi, immagini.

use crate::render::theme::Rgba;
use tiny_skia::{FillRule, LineCap, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke, Transform};

pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    if r <= 0.5 {
        pb.move_to(x, y);
        pb.line_to(x + w, y);
        pb.line_to(x + w, y + h);
        pb.line_to(x, y + h);
        pb.close();
        return pb.finish();
    }
    let k = 0.5522848 * r;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.to_skia());
    p.anti_alias = true;
    p
}

pub fn fill_rect(pm: &mut PixmapMut<'_>, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
    if let Some(r) = Rect::from_xywh(x, y, w, h) {
        pm.fill_rect(r, &paint(c), Transform::identity(), None);
    }
}

pub fn round_rect(pm: &mut PixmapMut<'_>, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        pm.fill_path(
            &path,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// Bordo da 1 px di un rettangolo arrotondato, allineato ai pixel.
pub fn stroke_round_rect(pm: &mut PixmapMut<'_>, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
    let (x, y) = (x.round() + 0.5, y.round() + 0.5);
    let (w, h) = (w.round() - 1.0, h.round() - 1.0);
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let stroke = Stroke {
            width: 1.0,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint(c), &stroke, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_arc(
    pm: &mut PixmapMut<'_>,
    cx: f32,
    cy: f32,
    r: f32,
    start: f32,
    sweep: f32,
    width: f32,
    c: Rgba,
) {
    if sweep <= 0.1 {
        return;
    }
    let steps = (sweep / 2.0).ceil().max(2.0) as usize;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = (start + sweep * i as f32 / steps as f32).to_radians();
        let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    if let Some(p) = pb.finish() {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pm.stroke_path(&p, &paint(c), &stroke, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_line(
    pm: &mut PixmapMut<'_>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    c: Rgba,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(p) = pb.finish() {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pm.stroke_path(&p, &paint(c), &stroke, Transform::identity(), None);
    }
}

pub fn draw_circle(pixmap: &mut PixmapMut<'_>, cx: f32, cy: f32, r: f32, fill: Rgba) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        pixmap.fill_path(
            &path,
            &paint(fill),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_rounded_rgba_image(
    pixmap: &mut PixmapMut<'_>,
    dst_x: f32,
    dst_y: f32,
    dst_w: f32,
    dst_h: f32,
    radius: f32,
    src_w: u32,
    src_h: u32,
    src_rgba: &[u8],
) {
    if src_w == 0 || src_h == 0 || src_rgba.len() < (src_w * src_h * 4) as usize {
        return;
    }
    let x0 = (dst_x.floor() as i32).max(0);
    let y0 = (dst_y.floor() as i32).max(0);
    let x1 = ((dst_x + dst_w).ceil() as i32).min(pixmap.width() as i32);
    let y1 = ((dst_y + dst_h).ceil() as i32).min(pixmap.height() as i32);
    let pw = pixmap.width() as usize;
    let out = pixmap.data_mut();
    let r = radius.min(dst_w * 0.5).min(dst_h * 0.5);

    for py in y0..y1 {
        let ly = py as f32 + 0.5 - dst_y;
        let fy = ((ly / dst_h) * src_h as f32 - 0.5).clamp(0.0, (src_h - 1) as f32);
        let sy0 = fy.floor() as u32;
        let sy1 = (sy0 + 1).min(src_h - 1);
        let ty = fy - sy0 as f32;
        let ity = 1.0 - ty;
        for px in x0..x1 {
            let lx = px as f32 + 0.5 - dst_x;
            let cov = rounded_rect_coverage(lx, ly, dst_w, dst_h, r);
            if cov <= 0.0 {
                continue;
            }
            let fx = ((lx / dst_w) * src_w as f32 - 0.5).clamp(0.0, (src_w - 1) as f32);
            let sx0 = fx.floor() as u32;
            let sx1 = (sx0 + 1).min(src_w - 1);
            let tx = fx - sx0 as f32;
            let itx = 1.0 - tx;

            let i00 = ((sy0 * src_w + sx0) * 4) as usize;
            let i10 = ((sy0 * src_w + sx1) * 4) as usize;
            let i01 = ((sy1 * src_w + sx0) * 4) as usize;
            let i11 = ((sy1 * src_w + sx1) * 4) as usize;

            let w00 = itx * ity;
            let w10 = tx * ity;
            let w01 = itx * ty;
            let w11 = tx * ty;

            let sr = (src_rgba[i00] as f32 * w00
                + src_rgba[i10] as f32 * w10
                + src_rgba[i01] as f32 * w01
                + src_rgba[i11] as f32 * w11)
                .round() as u32;
            let sg = (src_rgba[i00 + 1] as f32 * w00
                + src_rgba[i10 + 1] as f32 * w10
                + src_rgba[i01 + 1] as f32 * w01
                + src_rgba[i11 + 1] as f32 * w11)
                .round() as u32;
            let sb = (src_rgba[i00 + 2] as f32 * w00
                + src_rgba[i10 + 2] as f32 * w10
                + src_rgba[i01 + 2] as f32 * w01
                + src_rgba[i11 + 2] as f32 * w11)
                .round() as u32;
            let alpha_base = src_rgba[i00 + 3] as f32 * w00
                + src_rgba[i10 + 3] as f32 * w10
                + src_rgba[i01 + 3] as f32 * w01
                + src_rgba[i11 + 3] as f32 * w11;
            let sa = (alpha_base * cov).round() as u32;
            let di = (py as usize * pw + px as usize) * 4;
            let inv = 255 - sa;
            let sr_p = (sr * sa + 127) / 255;
            let sg_p = (sg * sa + 127) / 255;
            let sb_p = (sb * sa + 127) / 255;
            out[di] = (sr_p + (out[di] as u32 * inv + 127) / 255).min(255) as u8;
            out[di + 1] = (sg_p + (out[di + 1] as u32 * inv + 127) / 255).min(255) as u8;
            out[di + 2] = (sb_p + (out[di + 2] as u32 * inv + 127) / 255).min(255) as u8;
            out[di + 3] = (sa + (out[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
        }
    }
}

fn rounded_rect_coverage(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = if x < r {
        r - x
    } else if x > w - r {
        x - (w - r)
    } else {
        0.0
    };
    let cy = if y < r {
        r - y
    } else if y > h - r {
        y - (h - r)
    } else {
        0.0
    };
    if cx == 0.0 || cy == 0.0 {
        return 1.0;
    }
    let d = (cx * cx + cy * cy).sqrt() - r;
    (0.5 - d).clamp(0.0, 1.0)
}
