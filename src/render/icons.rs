//! Icone vettoriali a tratto (1,5 px, estremità arrotondate) e pulsanti della finestra.

use crate::media::MediaPlatform;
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

pub fn draw_icon_cpu(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    if let Some(outer) = rounded_rect_path(x + s * 0.18, y + s * 0.18, s * 0.64, s * 0.64, s * 0.14)
    {
        stroke_path(pixmap, &outer, color, 1.6);
    }
    if let Some(core) = rounded_rect_path(x + s * 0.36, y + s * 0.36, s * 0.28, s * 0.28, s * 0.06)
    {
        stroke_path(pixmap, &core, color, 1.4);
    }
    let mut pb = PathBuilder::new();
    for p in [0.35, 0.65] {
        pb.move_to(x + s * p, y + s * 0.04);
        pb.line_to(x + s * p, y + s * 0.16);
        pb.move_to(x + s * p, y + s * 0.84);
        pb.line_to(x + s * p, y + s * 0.96);
        pb.move_to(x + s * 0.04, y + s * p);
        pb.line_to(x + s * 0.16, y + s * p);
        pb.move_to(x + s * 0.84, y + s * p);
        pb.line_to(x + s * 0.96, y + s * p);
    }
    if let Some(pins) = pb.finish() {
        stroke_path(pixmap, &pins, color, 1.4);
    }
}

pub fn draw_icon_gpu(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    if let Some(body) = rounded_rect_path(x + s * 0.08, y + s * 0.22, s * 0.84, s * 0.52, s * 0.12)
    {
        stroke_path(pixmap, &body, color, 1.6);
    }
    if let Some(fan) = PathBuilder::from_circle(x + s * 0.36, y + s * 0.48, s * 0.14) {
        stroke_path(pixmap, &fan, color, 1.4);
    }
    if let Some(fan2) = PathBuilder::from_circle(x + s * 0.68, y + s * 0.48, s * 0.11) {
        stroke_path(pixmap, &fan2, color, 1.4);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x + s * 0.26, y + s * 0.76);
    pb.line_to(x + s * 0.26, y + s * 0.88);
    pb.line_to(x + s * 0.64, y + s * 0.88);
    if let Some(pcie) = pb.finish() {
        stroke_path(pixmap, &pcie, color, 1.5);
    }
}

pub fn draw_icon_ram(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    if let Some(stick) = rounded_rect_path(x + s * 0.10, y + s * 0.24, s * 0.80, s * 0.44, s * 0.10)
    {
        stroke_path(pixmap, &stick, color, 1.6);
    }
    let mut pb = PathBuilder::new();
    for p in [0.28, 0.50, 0.72] {
        pb.move_to(x + s * p, y + s * 0.36);
        pb.line_to(x + s * p, y + s * 0.54);
    }
    for p in [0.24, 0.42, 0.60, 0.76] {
        pb.move_to(x + s * p, y + s * 0.70);
        pb.line_to(x + s * p, y + s * 0.84);
    }
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, color, 1.4);
    }
}

pub fn draw_icon_fan(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    let cx = x + s * 0.5;
    let cy = y + s * 0.5;
    if let Some(ring) = PathBuilder::from_circle(cx, cy, s * 0.40) {
        stroke_path(pixmap, &ring, color, 1.5);
    }
    if let Some(hub) = PathBuilder::from_circle(cx, cy, s * 0.08) {
        stroke_path(pixmap, &hub, color, 1.5);
    }
    let mut pb = PathBuilder::new();
    for i in 0..3 {
        let ang = (i as f32) * std::f32::consts::TAU / 3.0 - 0.4;
        pb.move_to(cx + s * 0.09 * ang.cos(), cy + s * 0.09 * ang.sin());
        pb.quad_to(
            cx + s * 0.28 * (ang + 0.55).cos(),
            cy + s * 0.28 * (ang + 0.55).sin(),
            cx + s * 0.34 * (ang + 0.1).cos(),
            cy + s * 0.34 * (ang + 0.1).sin(),
        );
    }
    if let Some(blades) = pb.finish() {
        stroke_path(pixmap, &blades, color, 1.5);
    }
}

pub fn draw_icon_network(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    let mut pb = PathBuilder::new();
    // Up & Down sleek arrows
    pb.move_to(x + s * 0.32, y + s * 0.18);
    pb.line_to(x + s * 0.32, y + s * 0.82);
    pb.move_to(x + s * 0.16, y + s * 0.64);
    pb.line_to(x + s * 0.32, y + s * 0.82);
    pb.line_to(x + s * 0.48, y + s * 0.64);

    pb.move_to(x + s * 0.68, y + s * 0.82);
    pb.line_to(x + s * 0.68, y + s * 0.18);
    pb.move_to(x + s * 0.52, y + s * 0.36);
    pb.line_to(x + s * 0.68, y + s * 0.18);
    pb.line_to(x + s * 0.84, y + s * 0.36);
    if let Some(path) = pb.finish() {
        stroke_path(pixmap, &path, color, 1.6);
    }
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

pub fn draw_icon_disk(pixmap: &mut PixmapMut<'_>, x: f32, y: f32, s: f32, color: Rgba) {
    if let Some(body) = rounded_rect_path(x + s * 0.14, y + s * 0.16, s * 0.72, s * 0.68, s * 0.14)
    {
        stroke_path(pixmap, &body, color, 1.6);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x + s * 0.16, y + s * 0.62);
    pb.line_to(x + s * 0.84, y + s * 0.62);
    if let Some(line) = pb.finish() {
        stroke_path(pixmap, &line, color, 1.4);
    }
    draw_circle(pixmap, x + s * 0.68, y + s * 0.73, s * 0.06, color);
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

pub fn draw_icon_platform(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    s: f32,
    platform: MediaPlatform,
    fallback_col: Rgba,
) {
    let cx = x + s * 0.5;
    let cy = y + s * 0.5;
    match platform {
        MediaPlatform::Spotify => {
            draw_circle(pixmap, cx, cy, s * 0.46, Rgba::rgb(30, 215, 96));
            let dark = Rgba::rgb(12, 20, 15);
            let mut pb = PathBuilder::new();
            for (dy, w, arch) in [(-0.14, 0.25, 0.07), (0.01, 0.21, 0.06), (0.15, 0.16, 0.05)] {
                pb.move_to(cx - s * w, cy + s * dy);
                pb.quad_to(cx, cy + s * (dy - arch), cx + s * w, cy + s * (dy + 0.03));
            }
            if let Some(arcs) = pb.finish() {
                stroke_path(pixmap, &arcs, dark, 1.35);
            }
        }
        MediaPlatform::YouTube => {
            if let Some(rect) =
                rounded_rect_path(x + s * 0.04, y + s * 0.18, s * 0.92, s * 0.64, s * 0.18)
            {
                let mut paint = Paint::default();
                paint.set_color(Rgba::rgb(255, 0, 51).to_skia());
                paint.anti_alias = true;
                pixmap.fill_path(
                    &rect,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            draw_play_tri(
                pixmap,
                cx + s * 0.02,
                cy,
                s * 0.17,
                Rgba::rgb(255, 255, 255),
            );
        }
        MediaPlatform::YouTubeMusic => {
            draw_circle(pixmap, cx, cy, s * 0.46, Rgba::rgb(255, 0, 51));
            if let Some(ring) = PathBuilder::from_circle(cx, cy, s * 0.28) {
                stroke_path(pixmap, &ring, Rgba::rgb(255, 255, 255), 1.15);
            }
            draw_play_tri(
                pixmap,
                cx + s * 0.02,
                cy,
                s * 0.14,
                Rgba::rgb(255, 255, 255),
            );
        }
        MediaPlatform::AppleMusic => {
            draw_circle(pixmap, cx, cy, s * 0.46, Rgba::rgb(250, 45, 72));
            draw_icon_music(
                pixmap,
                x + s * 0.18,
                y + s * 0.18,
                s * 0.64,
                Rgba::rgb(255, 255, 255),
            );
        }
        MediaPlatform::Other => {
            draw_icon_music(pixmap, x, y, s, fallback_col);
        }
    }
}

fn draw_play_tri(pixmap: &mut PixmapMut<'_>, cx: f32, cy: f32, r: f32, color: Rgba) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - r * 0.55, cy - r * 0.8);
    pb.line_to(cx + r * 0.9, cy);
    pb.line_to(cx - r * 0.55, cy + r * 0.8);
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrafficLightKind {
    Close,
    Minimize,
    Maximize { is_maximized: bool },
}

pub fn draw_traffic_light(
    pixmap: &mut PixmapMut<'_>,
    cx: f32,
    cy: f32,
    radius: f32,
    kind: TrafficLightKind,
    show_glyph: bool,
) {
    let (fill, border, glyph_col) = match kind {
        TrafficLightKind::Close => (
            Rgba::rgb(255, 95, 87),
            Rgba::rgb(224, 68, 62),
            Rgba::rgb(77, 0, 0),
        ),
        TrafficLightKind::Minimize => (
            Rgba::rgb(254, 188, 46),
            Rgba::rgb(216, 158, 36),
            Rgba::rgb(138, 82, 0),
        ),
        TrafficLightKind::Maximize { .. } => (
            Rgba::rgb(40, 200, 64),
            Rgba::rgb(26, 171, 41),
            Rgba::rgb(0, 96, 0),
        ),
    };

    draw_circle(pixmap, cx, cy, radius, fill);
    if let Some(circle) = PathBuilder::from_circle(cx, cy, radius) {
        stroke_path(pixmap, &circle, border, 0.9);
    }

    if !show_glyph {
        return;
    }

    let mut pb = PathBuilder::new();
    match kind {
        TrafficLightKind::Close => {
            let d = radius * 0.42;
            pb.move_to(cx - d, cy - d);
            pb.line_to(cx + d, cy + d);
            pb.move_to(cx + d, cy - d);
            pb.line_to(cx - d, cy + d);
        }
        TrafficLightKind::Minimize => {
            let d = radius * 0.5;
            pb.move_to(cx - d, cy);
            pb.line_to(cx + d, cy);
        }
        TrafficLightKind::Maximize { is_maximized } => {
            let d = radius * 0.42;
            if is_maximized {
                // Two inward-pointing corner chevrons near center
                pb.move_to(cx - d * 1.05, cy - d * 0.15);
                pb.line_to(cx - d * 0.15, cy - d * 0.15);
                pb.line_to(cx - d * 0.15, cy - d * 1.05);

                pb.move_to(cx + d * 1.05, cy + d * 0.15);
                pb.line_to(cx + d * 0.15, cy + d * 0.15);
                pb.line_to(cx + d * 0.15, cy + d * 1.05);
            } else {
                // Opposite corner chevrons for macOS green expand
                pb.move_to(cx - d, cy + d * 0.1);
                pb.line_to(cx - d, cy - d);
                pb.line_to(cx + d * 0.1, cy - d);

                pb.move_to(cx + d, cy - d * 0.1);
                pb.line_to(cx + d, cy + d);
                pb.line_to(cx - d * 0.1, cy + d);
            }
        }
    }
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, glyph_col, 1.35);
    }
}
