//! Primitive di disegno: rettangoli arrotondati, card, pillole, barre, anelli, grafici, immagini.

use crate::render::theme::{GlassTheme, Rgba};
use tiny_skia::{
    FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder, PixmapMut,
    Point, RadialGradient, SpreadMode, Stroke, Transform,
};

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

pub fn draw_ambient_background(
    pixmap: &mut PixmapMut<'_>,
    theme: &GlassTheme,
    cover_tint: Option<(u8, u8, u8)>,
) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;

    if let Some(bg_path) = rounded_rect_path(0.0, 0.0, w, h, 0.0) {
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(w * 0.25, h),
            vec![
                GradientStop::new(0.0, theme.bg_top.to_skia()),
                GradientStop::new(1.0, theme.bg_bottom.to_skia()),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                anti_alias: false,
                ..Default::default()
            };
            pixmap.fill_path(
                &bg_path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    let (orb1, orb2) = if let Some((r, g, b)) = cover_tint {
        let alpha1 = if theme.is_light { 78 } else { 85 };
        let alpha2 = if theme.is_light { 58 } else { 55 };
        (
            Rgba::new(r, g, b, alpha1),
            Rgba::new(
                r.saturating_add(35),
                g.saturating_add(25),
                b.saturating_add(45),
                alpha2,
            ),
        )
    } else {
        (theme.orb_primary, theme.orb_secondary)
    };

    draw_glow_orb(pixmap, w * 0.16, h * 0.14, w.max(h) * 0.56, orb1);
    draw_glow_orb(pixmap, w * 0.88, h * 0.54, w.max(h) * 0.50, orb2);
    draw_glow_orb(
        pixmap,
        w * 0.22,
        h * 0.90,
        w.max(h) * 0.44,
        theme.orb_tertiary,
    );
}

pub fn draw_glow_orb(pixmap: &mut PixmapMut<'_>, cx: f32, cy: f32, radius: f32, color: Rgba) {
    if color.a == 0 || radius <= 1.0 {
        return;
    }
    let Some(path) = PathBuilder::from_circle(cx, cy, radius) else {
        return;
    };
    let mid = color.with_alpha((color.a as f32 * 0.38) as u8);
    let edge = color.with_alpha(0);
    if let Some(shader) = RadialGradient::new(
        Point::from_xy(cx, cy),
        Point::from_xy(cx, cy),
        radius,
        vec![
            GradientStop::new(0.0, color.to_skia()),
            GradientStop::new(0.45, mid.to_skia()),
            GradientStop::new(1.0, edge.to_skia()),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

pub fn draw_glass_card(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    theme: &GlassTheme,
    elevated: bool,
) {
    // 1. Soft multi-layer ambient shadow
    let layers: [(f32, f32, f32); 3] = if theme.is_light {
        [(2.0, 2.0, 0.55), (5.0, 4.0, 0.35), (9.0, 8.0, 0.2)]
    } else {
        [(3.0, 2.0, 0.5), (7.0, 4.0, 0.28), (11.0, 6.0, 0.14)]
    };
    for (dy, expand, mul) in layers {
        if let Some(sp) = rounded_rect_path(
            x - expand * 0.4,
            y + dy - expand * 0.2,
            w + expand * 0.8,
            h + expand * 0.6,
            r + expand * 0.35,
        ) {
            let mut paint = Paint::default();
            paint.set_color(
                theme
                    .shadow_color
                    .with_alpha((theme.shadow_color.a as f32 * mul) as u8)
                    .to_skia(),
            );
            paint.anti_alias = true;
            pixmap.fill_path(&sp, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    // 2. Frosted translucent glass body with top-down luminous sheen
    let (top_col, bot_col) = if elevated {
        (theme.card_elevated_top, theme.card_elevated_bottom)
    } else {
        (theme.card_fill_top, theme.card_fill_bottom)
    };
    if let Some(body) = rounded_rect_path(x, y, w, h, r) {
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w * 0.15, y + h),
            vec![
                GradientStop::new(0.0, top_col.to_skia()),
                GradientStop::new(0.55, bot_col.to_skia()),
                GradientStop::new(
                    1.0,
                    top_col
                        .with_alpha((bot_col.a as f32 * 0.92) as u8)
                        .to_skia(),
                ),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Default::default()
            };
            pixmap.fill_path(
                &body,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }

        // 3. Diagonal specular glass rim
        if let Some(rim_shader) = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w, y + h),
            vec![
                GradientStop::new(0.0, theme.rim_top.to_skia()),
                GradientStop::new(
                    0.5,
                    theme
                        .rim_bottom
                        .with_alpha(
                            ((theme.rim_top.a as u16 + theme.rim_bottom.a as u16) / 2) as u8,
                        )
                        .to_skia(),
                ),
                GradientStop::new(1.0, theme.rim_bottom.to_skia()),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let rim_paint = Paint {
                shader: rim_shader,
                anti_alias: true,
                ..Default::default()
            };
            let stroke = Stroke {
                width: 1.25,
                ..Default::default()
            };
            pixmap.stroke_path(&body, &rim_paint, &stroke, Transform::identity(), None);
        }
    }

    // 4. Crisp top inner specular liquid highlight
    let inset = r.max(8.0).min(w * 0.35);
    if w > inset * 2.0 + 4.0 {
        let mut pb = PathBuilder::new();
        pb.move_to(x + inset, y + 1.2);
        pb.line_to(x + w - inset, y + 1.2);
        if let Some(line) = pb.finish() {
            if let Some(shader) = LinearGradient::new(
                Point::from_xy(x + inset, y),
                Point::from_xy(x + w - inset, y),
                vec![
                    GradientStop::new(0.0, theme.specular_line.with_alpha(0).to_skia()),
                    GradientStop::new(0.25, theme.specular_line.to_skia()),
                    GradientStop::new(0.75, theme.specular_line.to_skia()),
                    GradientStop::new(1.0, theme.specular_line.with_alpha(0).to_skia()),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let paint = Paint {
                    shader,
                    anti_alias: true,
                    ..Default::default()
                };
                let stroke = Stroke {
                    width: 1.0,
                    line_cap: LineCap::Round,
                    ..Default::default()
                };
                pixmap.stroke_path(&line, &paint, &stroke, Transform::identity(), None);
            }
        }
    }
}

pub fn draw_pill(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: Rgba,
    border: Rgba,
) {
    let r = h * 0.5;
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(fill.to_skia());
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        if border.a > 0 {
            let mut bp = Paint::default();
            bp.set_color(border.to_skia());
            bp.anti_alias = true;
            let stroke = Stroke {
                width: 1.0,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &bp, &stroke, Transform::identity(), None);
        }
    }
}

pub fn draw_circle(pixmap: &mut PixmapMut<'_>, cx: f32, cy: f32, r: f32, fill: Rgba) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(fill.to_skia());
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_progress_bar(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fraction: f32,
    track: Rgba,
    fill: Rgba,
    show_knob: bool,
) {
    let frac = fraction.clamp(0.0, 1.0);
    draw_pill(pixmap, x, y, w, h, track, Rgba::new(0, 0, 0, 0));
    let fw = (w * frac).max(if frac > 0.005 { h } else { 0.0 });
    if fw > 0.5 {
        draw_pill(pixmap, x, y, fw, h, fill, Rgba::new(0, 0, 0, 0));
    }
    if show_knob {
        let kx = (x + fw).clamp(x + h * 0.5, x + w - h * 0.5);
        draw_circle(pixmap, kx, y + h * 0.5, h * 0.95, fill);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_ring_gauge(
    pixmap: &mut PixmapMut<'_>,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    fraction: f32,
    track: Rgba,
    fill: Rgba,
) {
    let mut track_paint = Paint::default();
    track_paint.set_color(track.to_skia());
    track_paint.anti_alias = true;
    let stroke = Stroke {
        width: thickness,
        line_cap: LineCap::Round,
        ..Default::default()
    };
    if let Some(circle) = PathBuilder::from_circle(cx, cy, radius) {
        pixmap.stroke_path(&circle, &track_paint, &stroke, Transform::identity(), None);
    }

    let frac = fraction.clamp(0.0, 1.0);
    if frac <= 0.005 {
        return;
    }
    let steps = ((frac * 64.0).ceil() as usize).max(4);
    let start_angle = -std::f32::consts::FRAC_PI_2;
    let sweep = frac * std::f32::consts::TAU;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let ang = start_angle + sweep * t;
        let px = cx + radius * ang.cos();
        let py = cy + radius * ang.sin();
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    if let Some(arc) = pb.finish() {
        let mut fill_paint = Paint::default();
        fill_paint.set_color(fill.to_skia());
        fill_paint.anti_alias = true;
        pixmap.stroke_path(&arc, &fill_paint, &stroke, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sparkline(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    values: &[f32],
    max_val: f32,
    line_color: Rgba,
    fill_alpha: u8,
) {
    if values.len() < 2 || w <= 2.0 || h <= 2.0 {
        return;
    }
    let denom = max_val.max(1e-3);
    let n = values.len();
    let mut pts = Vec::with_capacity(n);
    for (i, &v) in values.iter().enumerate() {
        let px = x + (i as f32 / (n - 1) as f32) * w;
        let norm = (v / denom).clamp(0.0, 1.0);
        let py = y + h - norm * (h - 6.0) - 3.0;
        pts.push((px, py));
    }

    // Area fill
    let mut area_pb = PathBuilder::new();
    area_pb.move_to(pts[0].0, y + h);
    area_pb.line_to(pts[0].0, pts[0].1);
    for i in 0..pts.len() - 1 {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[i + 1];
        let mx = (x0 + x1) * 0.5;
        area_pb.cubic_to(mx, y0, mx, y1, x1, y1);
    }
    area_pb.line_to(pts[n - 1].0, y + h);
    area_pb.close();
    if let Some(area) = area_pb.finish() {
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h),
            vec![
                GradientStop::new(0.0, line_color.with_alpha(fill_alpha).to_skia()),
                GradientStop::new(1.0, line_color.with_alpha(0).to_skia()),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Default::default()
            };
            pixmap.fill_path(
                &area,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // Smooth curve line
    let mut line_pb = PathBuilder::new();
    line_pb.move_to(pts[0].0, pts[0].1);
    for i in 0..pts.len() - 1 {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[i + 1];
        let mx = (x0 + x1) * 0.5;
        line_pb.cubic_to(mx, y0, mx, y1, x1, y1);
    }
    if let Some(line) = line_pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(line_color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 2.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&line, &paint, &stroke, Transform::identity(), None);
    }

    // Glowing dot on latest point
    let (lx, ly) = pts[n - 1];
    draw_circle(pixmap, lx, ly, 4.5, line_color.with_alpha(65));
    draw_circle(pixmap, lx, ly, 2.5, line_color);
}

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
