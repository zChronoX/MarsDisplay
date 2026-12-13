//! Icone vettoriali a tratto (1,5 px, estremità arrotondate).

use crate::render::draw::{draw_circle, rounded_rect_path};
use crate::render::theme::Rgba;
use crate::telemetry::weather::WeatherIcon;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

// ---------------------------------------------------------------------------
// Minimal SF-style vector icons (1.6px rounded stroke)
// ---------------------------------------------------------------------------

fn stroke_path(pixmap: &mut PixmapMut<'_>, path: &Path, color: Rgba, width: f32) {
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

pub fn draw_icon_music(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    let mut pb = PathBuilder::new();
    pb.move_to(x + s * 0.36, y + s * 0.72);
    pb.line_to(x + s * 0.36, y + s * 0.24);
    pb.line_to(x + s * 0.80, y + s * 0.16);
    pb.line_to(x + s * 0.80, y + s * 0.64);
    if let Some(stems) = pb.finish() {
        stroke_path(pixmap, &stems, color, 1.7);
    }
    draw_circle(pixmap, x + s * 0.26, y + s * 0.74, s * 0.12, color);
    draw_circle(pixmap, x + s * 0.70, y + s * 0.66, s * 0.12, color);
}

pub fn draw_icon_weather(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    s: f32,
    icon: WeatherIcon,
    color: Rgba,
) {
    let sun_col = Rgba::rgb(251, 191, 36);
    match icon {
        WeatherIcon::Sun => {
            let cx = x + s * 0.5;
            let cy = y + s * 0.5;
            draw_circle(pixmap, cx, cy, s * 0.24, sun_col);
            let mut pb = PathBuilder::new();
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                pb.move_to(cx + s * 0.34 * ang.cos(), cy + s * 0.34 * ang.sin());
                pb.line_to(cx + s * 0.45 * ang.cos(), cy + s * 0.45 * ang.sin());
            }
            if let Some(rays) = pb.finish() {
                stroke_path(pixmap, &rays, sun_col, 1.5);
            }
        }
        WeatherIcon::PartlyCloudy => {
            draw_circle(pixmap, x + s * 0.36, y + s * 0.38, s * 0.18, sun_col);
            draw_cloud_shape(pixmap, x + s * 0.18, y + s * 0.32, s * 0.76, color);
        }
        WeatherIcon::Cloud => {
            draw_cloud_shape(pixmap, x + s * 0.08, y + s * 0.24, s * 0.84, color);
        }
        WeatherIcon::Fog => {
            let mut pb = PathBuilder::new();
            for row in [0.30, 0.50, 0.70] {
                pb.move_to(x + s * 0.14, y + s * row);
                pb.line_to(x + s * 0.86, y + s * row);
            }
            if let Some(lines) = pb.finish() {
                stroke_path(pixmap, &lines, color, 1.6);
            }
        }
        WeatherIcon::Rain => {
            draw_cloud_shape(pixmap, x + s * 0.10, y + s * 0.16, s * 0.80, color);
            let rain_col = Rgba::rgb(96, 165, 250);
            let mut pb = PathBuilder::new();
            for dx in [0.32, 0.50, 0.68] {
                pb.move_to(x + s * dx, y + s * 0.72);
                pb.line_to(x + s * (dx - 0.06), y + s * 0.88);
            }
            if let Some(drops) = pb.finish() {
                stroke_path(pixmap, &drops, rain_col, 1.5);
            }
        }
        WeatherIcon::Snow => {
            draw_cloud_shape(pixmap, x + s * 0.10, y + s * 0.16, s * 0.80, color);
            for dx in [0.32, 0.50, 0.68] {
                draw_circle(pixmap, x + s * dx, y + s * 0.80, s * 0.055, color);
            }
        }
        WeatherIcon::Storm => {
            draw_cloud_shape(pixmap, x + s * 0.10, y + s * 0.16, s * 0.80, color);
            let mut pb = PathBuilder::new();
            pb.move_to(x + s * 0.54, y + s * 0.62);
            pb.line_to(x + s * 0.42, y + s * 0.78);
            pb.line_to(x + s * 0.54, y + s * 0.78);
            pb.line_to(x + s * 0.45, y + s * 0.94);
            if let Some(bolt) = pb.finish() {
                stroke_path(pixmap, &bolt, sun_col, 1.6);
            }
        }
    }
}

fn draw_cloud_shape(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    if let Some(base) = rounded_rect_path(x + s * 0.08, y + s * 0.30, s * 0.84, s * 0.38, s * 0.19)
    {
        let mut paint = Paint::default();
        paint.set_color(color.with_alpha(220).to_skia());
        paint.anti_alias = true;
        pixmap.fill_path(
            &base,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    draw_circle(
        pixmap,
        x + s * 0.36,
        y + s * 0.34,
        s * 0.21,
        color.with_alpha(230),
    );
    draw_circle(
        pixmap,
        x + s * 0.62,
        y + s * 0.38,
        s * 0.16,
        color.with_alpha(225),
    );
}

/// Marchio di MarsDisplay: un piccolo gauge (scala grigia, arco pieno al 60%), come sul pannello.
pub fn draw_app_mark(
    pixmap: &mut PixmapMut<'_>,
    cx: f32,
    cy: f32,
    r: f32,
    width: f32,
    track: Rgba,
    ink: Rgba,
) {
    use crate::render::draw::stroke_arc;
    stroke_arc(pixmap, cx, cy, r, 150.0, 240.0, width, track);
    stroke_arc(pixmap, cx, cy, r, 150.0, 144.0, width, ink);
}
