//! Schermata del pannello 360×960 (layout attuale "Liquid Glass").
//!
//! Il disegno è diviso in due strati:
//! - `draw_chrome`: sfondo, card, icone ed etichette fisse. Cambia solo con tema, sfondo o
//!   opzioni, quindi `FrameRenderer` lo disegna una volta e poi lo copia (memcpy).
//! - `draw_content`: numeri, grafici, meteo, musica. Ridisegnato a ogni aggiornamento.

use crate::config::AppConfig;
use crate::media::MediaSnapshot;
use crate::render::draw::{
    draw_ambient_background, draw_circle, draw_glass_card, draw_pill, draw_progress_bar,
    draw_ring_gauge, draw_rounded_rgba_image, draw_sparkline, rounded_rect_path,
};
use crate::render::icons::{
    draw_icon_cpu, draw_icon_disk, draw_icon_fan, draw_icon_gpu, draw_icon_music,
    draw_icon_network, draw_icon_platform, draw_icon_ram, draw_icon_weather,
};
use crate::render::text::{FontWeight, TextRenderer};
use crate::render::theme::GlassTheme;
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::TelemetrySnapshot;
use tiny_skia::{Paint, PixmapMut, Stroke, Transform};

const MARGIN: f32 = 16.0;
const CPU_Y: f32 = 98.0;
const GPU_Y: f32 = 296.0;
const CARD_H: f32 = 186.0;
const SPLIT_Y: f32 = 494.0;
const SPLIT_H: f32 = 126.0;
const GAP: f32 = 12.0;
const NET_Y: f32 = 632.0;
const NET_H: f32 = 152.0;
const MUS_Y: f32 = 796.0;
const MUS_H: f32 = 148.0;
const ART: f32 = 112.0;
const ART_R: f32 = 18.0;

/// Colonne della riga RAM / Disco / (Ventole): (x, larghezza) di ogni card.
fn split_columns(w: f32, show_fans: bool) -> Vec<(f32, f32)> {
    let card_w = w - MARGIN * 2.0;
    let n = if show_fans { 3.0 } else { 2.0 };
    let cw = (card_w - GAP * (n - 1.0)) / n;
    (0..n as usize)
        .map(|i| (MARGIN + i as f32 * (cw + GAP), cw))
        .collect()
}

pub fn draw_chrome(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    cfg: &AppConfig,
    with_ambient: bool,
) {
    if with_ambient {
        draw_ambient_background(pixmap, theme, None);
    }
    let w = pixmap.width() as f32;
    let card_w = w - MARGIN * 2.0;

    for (y, label) in [(CPU_Y, Some("CPU")), (GPU_Y, None)] {
        draw_glass_card(pixmap, MARGIN, y, card_w, CARD_H, 22.0, theme, false);
        if let Some(label) = label {
            text.draw_text(
                pixmap,
                FontWeight::Medium,
                13.5,
                MARGIN + 40.0,
                y + 15.0,
                theme.text_secondary,
                label,
            );
        }
    }
    draw_icon_cpu(pixmap, MARGIN + 16.0, CPU_Y + 15.0, 17.0, theme.accent);
    draw_icon_gpu(
        pixmap,
        MARGIN + 16.0,
        GPU_Y + 15.0,
        17.0,
        theme.accent_secondary,
    );

    let cols = split_columns(w, cfg.show_fans);
    let compact = cfg.show_fans;
    for (i, &(x, cw)) in cols.iter().enumerate() {
        draw_glass_card(pixmap, x, SPLIT_Y, cw, SPLIT_H, 22.0, theme, false);
        match i {
            0 => {
                draw_icon_ram(pixmap, x + 14.0, SPLIT_Y + 14.0, 16.0, theme.accent);
                text.draw_text(
                    pixmap,
                    FontWeight::Medium,
                    12.5,
                    x + 36.0,
                    SPLIT_Y + 14.0,
                    theme.text_secondary,
                    "RAM",
                );
            }
            1 => {
                draw_icon_disk(
                    pixmap,
                    x + 14.0,
                    SPLIT_Y + 14.0,
                    16.0,
                    theme.accent_secondary,
                );
                let title = if compact { "C:" } else { "DISCO C:" };
                text.draw_text(
                    pixmap,
                    FontWeight::Medium,
                    12.5,
                    x + 36.0,
                    SPLIT_Y + 14.0,
                    theme.text_secondary,
                    title,
                );
            }
            _ => {
                draw_icon_fan(pixmap, x + 12.0, SPLIT_Y + 14.0, 15.0, theme.accent);
                text.draw_text(
                    pixmap,
                    FontWeight::Medium,
                    12.0,
                    x + 32.0,
                    SPLIT_Y + 14.0,
                    theme.text_secondary,
                    "FAN",
                );
            }
        }
    }

    draw_glass_card(pixmap, MARGIN, NET_Y, card_w, NET_H, 22.0, theme, false);
    draw_icon_network(pixmap, MARGIN + 16.0, NET_Y + 15.0, 17.0, theme.accent);
    text.draw_text(
        pixmap,
        FontWeight::Medium,
        13.5,
        MARGIN + 40.0,
        NET_Y + 15.0,
        theme.text_secondary,
        "RETE",
    );

    draw_glass_card(pixmap, MARGIN, MUS_Y, card_w, MUS_H, 24.0, theme, true);
}

/// Disegna i dati. Restituisce `true` se c'è un'animazione in corso (titolo che scorre).
#[allow(clippy::too_many_arguments)]
pub fn draw_content(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    cfg: &AppConfig,
    tele: &TelemetrySnapshot,
    media: &MediaSnapshot,
    weather: &WeatherSnapshot,
    elapsed_secs: f64,
) -> bool {
    let w = pixmap.width() as f32;
    let card_w = w - MARGIN * 2.0;

    draw_header(pixmap, text, theme, weather, w);

    // CPU
    let cpu_sub = match (tele.cpu_freq_mhz, tele.cpu_power_w) {
        (Some(mhz), Some(p)) => format!("{:.2} GHz  ·  {p:.0} W", mhz as f32 / 1000.0),
        (Some(mhz), None) => format!("{:.2} GHz", mhz as f32 / 1000.0),
        (None, Some(p)) => format!("{p:.0} W"),
        (None, None) => "Processore".to_string(),
    };
    draw_compute_values(
        pixmap,
        text,
        theme,
        CPU_Y,
        Some(tele.cpu_usage_pct),
        tele.cpu_temp_c,
        &cpu_sub,
        &tele.cpu_history,
        theme.accent,
    );

    // GPU
    text.draw_text_clipped(
        pixmap,
        FontWeight::Medium,
        13.5,
        MARGIN + 40.0,
        GPU_Y + 15.0,
        theme.text_secondary,
        &tele.gpu_name,
        MARGIN + 40.0,
        MARGIN + card_w - 72.0,
    );
    let gpu_sub = match (
        tele.gpu_vram_used_mb,
        tele.gpu_vram_total_mb,
        tele.gpu_power_w,
    ) {
        (Some(u), Some(t), Some(p)) => {
            format!(
                "{:.1}/{:.0} GB  ·  {p:.0} W",
                u as f32 / 1024.0,
                t as f32 / 1024.0
            )
        }
        (Some(u), Some(t), None) => {
            format!("VRAM {:.1}/{:.0} GB", u as f32 / 1024.0, t as f32 / 1024.0)
        }
        (_, _, Some(p)) => format!("{p:.0} W"),
        _ => "Scheda video".to_string(),
    };
    draw_compute_values(
        pixmap,
        text,
        theme,
        GPU_Y,
        tele.gpu_usage_pct,
        tele.gpu_temp_c,
        &gpu_sub,
        &tele.gpu_history,
        theme.accent_secondary,
    );

    // RAM / Disco / Ventole
    let cols = split_columns(w, cfg.show_fans);
    let compact = cfg.show_fans;
    let (rx, rw) = cols[0];
    let ram_sub = if compact {
        format!("{:.0}/{:.0}G", tele.ram_used_gb, tele.ram_total_gb)
    } else {
        format!("{:.1} / {:.0} GB", tele.ram_used_gb, tele.ram_total_gb)
    };
    draw_split_values(
        pixmap,
        text,
        theme,
        rx,
        rw,
        tele.ram_usage_pct,
        &ram_sub,
        compact,
        theme.accent,
    );
    let (dx, dw) = cols[1];
    let disk_sub = if compact {
        format!("{:.0}/{:.0}G", tele.disk_used_gb, tele.disk_total_gb)
    } else {
        format!("{:.0} / {:.0} GB", tele.disk_used_gb, tele.disk_total_gb)
    };
    draw_split_values(
        pixmap,
        text,
        theme,
        dx,
        dw,
        tele.disk_usage_pct,
        &disk_sub,
        compact,
        theme.accent_secondary,
    );
    if let Some(&(fx, fw)) = cols.get(2) {
        draw_fan_values(pixmap, text, theme, fx, fw, tele);
    }

    draw_network(pixmap, text, theme, tele, card_w);
    draw_media(pixmap, text, theme, media, card_w, elapsed_secs)
}

fn draw_header(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    weather: &WeatherSnapshot,
    w: f32,
) {
    let now = crate::util::local_time();
    let time_str = format!("{:02}:{:02}", now.wHour, now.wMinute);
    text.draw_text(
        pixmap,
        FontWeight::Light,
        42.0,
        MARGIN + 2.0,
        14.0,
        theme.text_primary,
        &time_str,
    );
    text.draw_text(
        pixmap,
        FontWeight::Regular,
        13.0,
        MARGIN + 4.0,
        66.0,
        theme.text_muted,
        &italian_date(now.wDayOfWeek, now.wDay, now.wMonth),
    );

    let temp = weather
        .temp_c
        .map(|t| format!("{t:.0}°"))
        .unwrap_or_else(|| "--°".to_string());
    let temp_w = text.measure_width(FontWeight::Light, 26.0, &temp);
    let cond_w = text.measure_width(FontWeight::Regular, 12.0, &weather.condition);
    let icon_x = (w - MARGIN - temp_w - cond_w - 30.0).max(158.0);
    draw_icon_weather(pixmap, icon_x, 22.0, 22.0, weather.icon, theme.text_primary);
    text.draw_text_right(
        pixmap,
        FontWeight::Regular,
        12.0,
        w - MARGIN - temp_w - 6.0,
        29.0,
        theme.text_secondary,
        &weather.condition,
    );
    text.draw_text_right(
        pixmap,
        FontWeight::Light,
        26.0,
        w - MARGIN,
        19.0,
        theme.text_primary,
        &temp,
    );

    let minmax = match (weather.min_c, weather.max_c) {
        (Some(mn), Some(mx)) => format!("↓{mn:.0}° ↑{mx:.0}° · {}", weather.city),
        _ => weather.city.clone(),
    };
    let mm_x = (w - MARGIN - text.measure_width(FontWeight::Regular, 12.0, &minmax)).max(154.0);
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        mm_x,
        58.0,
        theme.text_muted,
        &minmax,
        154.0,
        w - MARGIN,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_compute_values(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    y: f32,
    usage: Option<f32>,
    temp: Option<f32>,
    sub: &str,
    history: &[f32],
    color: crate::render::theme::Rgba,
) {
    let card_w = pixmap.width() as f32 - MARGIN * 2.0;
    let temp_str = temp
        .map(|t| format!("{t:.0}°"))
        .unwrap_or_else(|| "--°".to_string());
    draw_temp_pill(
        pixmap,
        text,
        theme,
        MARGIN + card_w - 64.0,
        y + 12.0,
        50.0,
        &temp_str,
        temp,
    );

    let pct = usage
        .map(|u| format!("{u:.0}%"))
        .unwrap_or_else(|| "--%".to_string());
    text.draw_text(
        pixmap,
        FontWeight::Light,
        40.0,
        MARGIN + 16.0,
        y + 42.0,
        theme.text_primary,
        &pct,
    );
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        MARGIN + 18.0,
        y + 96.0,
        theme.text_muted,
        sub,
        MARGIN + 18.0,
        MARGIN + card_w - 78.0,
    );
    draw_ring_gauge(
        pixmap,
        MARGIN + card_w - 42.0,
        y + 74.0,
        21.0,
        5.0,
        usage.unwrap_or(0.0) / 100.0,
        theme.track_bg,
        color,
    );
    draw_sparkline(
        pixmap,
        MARGIN + 14.0,
        y + 118.0,
        card_w - 28.0,
        54.0,
        history,
        100.0,
        color,
        if theme.is_light { 58 } else { 54 },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_split_values(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    w: f32,
    pct: f32,
    sub: &str,
    compact: bool,
    color: crate::render::theme::Rgba,
) {
    let y = SPLIT_Y;
    let size = if compact { 26.0 } else { 30.0 };
    text.draw_text(
        pixmap,
        FontWeight::Light,
        size,
        x + 14.0,
        y + 39.0,
        theme.text_primary,
        &format!("{pct:.0}%"),
    );
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        11.5,
        x + 14.0,
        y + 80.0,
        theme.text_muted,
        sub,
        x + 14.0,
        x + w - 12.0,
    );
    draw_progress_bar(
        pixmap,
        x + 14.0,
        y + SPLIT_H - 20.0,
        w - 28.0,
        5.5,
        pct / 100.0,
        theme.track_bg,
        color,
        false,
    );
}

fn draw_fan_values(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    w: f32,
    tele: &TelemetrySnapshot,
) {
    let y = SPLIT_Y;
    let (value, label, color) = if let Some((name, rpm)) = tele.fans.first() {
        (rpm.to_string(), name.as_str(), theme.text_primary)
    } else if let Some(pct) = tele.gpu_fan_pct {
        (format!("{pct}%"), "GPU Fan", theme.text_primary)
    } else if let Some(rpm) = tele.gpu_fan_rpm {
        (rpm.to_string(), "GPU RPM", theme.text_primary)
    } else {
        ("--".to_string(), "RPM", theme.text_muted)
    };
    text.draw_text(
        pixmap,
        FontWeight::Light,
        24.0,
        x + 12.0,
        y + 40.0,
        color,
        &value,
    );
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        11.0,
        x + 12.0,
        y + 78.0,
        theme.text_muted,
        label,
        x + 12.0,
        x + w - 10.0,
    );
}

fn draw_network(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    tele: &TelemetrySnapshot,
    card_w: f32,
) {
    let (ping_txt, ping_dot) = match tele.net_ping_ms {
        Some(ms) => {
            let dot = if ms <= 45 {
                theme.success
            } else if ms <= 100 {
                theme.warning
            } else {
                theme.danger
            };
            (format!("{ms} ms"), dot)
        }
        None => ("-- ms".to_string(), theme.text_muted),
    };
    let ping_w = (text.measure_width(FontWeight::Medium, 11.5, &ping_txt) + 28.0).max(66.0);
    let ping_x = MARGIN + card_w - 14.0 - ping_w;
    draw_pill(
        pixmap,
        ping_x,
        NET_Y + 12.0,
        ping_w,
        24.0,
        theme.pill_fill,
        theme.pill_border,
    );
    draw_circle(pixmap, ping_x + 11.0, NET_Y + 24.0, 3.3, ping_dot);
    text.draw_text(
        pixmap,
        FontWeight::Medium,
        11.5,
        ping_x + 19.0,
        NET_Y + 16.5,
        theme.text_primary,
        &ping_txt,
    );

    text.draw_text(
        pixmap,
        FontWeight::Regular,
        18.5,
        MARGIN + 16.0,
        NET_Y + 44.0,
        theme.text_primary,
        &format!("↓ {}", format_rate(tele.net_down_kbps)),
    );
    text.draw_text_right(
        pixmap,
        FontWeight::Regular,
        15.0,
        MARGIN + card_w - 16.0,
        NET_Y + 47.0,
        theme.text_muted,
        &format!("↑ {}", format_rate(tele.net_up_kbps)),
    );

    let max_net = tele
        .net_down_history
        .iter()
        .chain(tele.net_up_history.iter())
        .copied()
        .fold(100.0f32, f32::max);
    let fill = if theme.is_light { 50 } else { 44 };
    draw_sparkline(
        pixmap,
        MARGIN + 14.0,
        NET_Y + 82.0,
        card_w - 28.0,
        56.0,
        &tele.net_down_history,
        max_net,
        theme.accent,
        fill,
    );
    draw_sparkline(
        pixmap,
        MARGIN + 14.0,
        NET_Y + 82.0,
        card_w - 28.0,
        56.0,
        &tele.net_up_history,
        max_net,
        theme.accent_secondary,
        0,
    );
}

fn draw_media(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    media: &MediaSnapshot,
    card_w: f32,
    elapsed_secs: f64,
) -> bool {
    let art_x = MARGIN + 18.0;
    let art_y = MUS_Y + (MUS_H - ART) * 0.5;
    if let Some(cover) = &media.cover_rgba {
        draw_rounded_rgba_image(
            pixmap,
            art_x,
            art_y,
            ART,
            ART,
            ART_R,
            cover.width,
            cover.height,
            &cover.rgba,
        );
        if let Some(rim) = rounded_rect_path(art_x, art_y, ART, ART, ART_R) {
            let mut paint = Paint::default();
            paint.set_color(theme.rim_top.to_skia());
            paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.1,
                ..Default::default()
            };
            pixmap.stroke_path(&rim, &paint, &stroke, Transform::identity(), None);
        }
    } else {
        draw_glass_card(pixmap, art_x, art_y, ART, ART, ART_R, theme, false);
        draw_icon_music(
            pixmap,
            art_x + ART * 0.5 - 18.0,
            art_y + ART * 0.5 - 18.0,
            36.0,
            theme.text_muted,
        );
    }

    let info_x = art_x + ART + 14.0;
    let info_w = (MARGIN + card_w - 16.0) - info_x;
    if !media.active {
        text.draw_text_clipped(
            pixmap,
            FontWeight::Medium,
            15.5,
            info_x + 4.0,
            MUS_Y + (MUS_H - 19.0) * 0.5,
            theme.text_muted,
            "Nessun brano attivo",
            info_x,
            info_x + info_w,
        );
        return false;
    }

    let source = if media.source_app.is_empty() {
        "Media"
    } else {
        &media.source_app
    };
    draw_icon_platform(
        pixmap,
        info_x,
        MUS_Y + 18.0,
        16.0,
        media.platform,
        theme.text_muted,
    );
    text.draw_text_clipped(
        pixmap,
        FontWeight::Medium,
        11.5,
        info_x + 22.0,
        MUS_Y + 19.0,
        theme.text_secondary,
        source,
        info_x + 22.0,
        info_x + info_w,
    );

    let title = if media.title.is_empty() {
        "In riproduzione"
    } else {
        &media.title
    };
    let mut scrolling = text.draw_text_marquee(
        pixmap,
        FontWeight::Medium,
        16.0,
        info_x,
        MUS_Y + 44.0,
        info_w,
        theme.text_primary,
        title,
        elapsed_secs,
    );
    if !media.artist.is_empty() {
        scrolling |= text.draw_text_marquee(
            pixmap,
            FontWeight::Regular,
            13.0,
            info_x,
            MUS_Y + 68.0,
            info_w,
            theme.text_muted,
            &media.artist,
            elapsed_secs,
        );
    }

    let bar_y = MUS_Y + 102.0;
    let frac = if media.duration_secs > 0.1 {
        (media.position_secs / media.duration_secs) as f32
    } else {
        0.0
    };
    draw_progress_bar(
        pixmap,
        info_x,
        bar_y,
        info_w,
        5.0,
        frac,
        theme.track_bg,
        theme.accent,
        false,
    );
    if media.duration_secs > 0.5 {
        text.draw_text(
            pixmap,
            FontWeight::Regular,
            11.0,
            info_x,
            bar_y + 11.0,
            theme.text_muted,
            &mm_ss(media.position_secs),
        );
        text.draw_text_right(
            pixmap,
            FontWeight::Regular,
            11.0,
            info_x + info_w,
            bar_y + 11.0,
            theme.text_muted,
            &mm_ss(media.duration_secs),
        );
    }
    // Il titolo scorre solo mentre la musica suona: in pausa il pannello resta fermo
    scrolling && media.is_playing
}

#[allow(clippy::too_many_arguments)]
fn draw_temp_pill(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    temp_c: Option<f32>,
) {
    let tint = match temp_c {
        Some(t) if t >= 82.0 => theme.warning,
        _ => theme.text_primary,
    };
    draw_pill(pixmap, x, y, w, 23.0, theme.pill_fill, theme.pill_border);
    text.draw_text_centered(
        pixmap,
        FontWeight::Medium,
        12.0,
        x + w * 0.5,
        y + 4.0,
        tint,
        label,
    );
}

pub fn format_rate(kbps: f32) -> String {
    if kbps >= 1024.0 {
        format!("{:.1} MB/s", kbps / 1024.0)
    } else if kbps >= 10.0 {
        format!("{kbps:.0} KB/s")
    } else {
        format!("{kbps:.1} KB/s")
    }
}

fn mm_ss(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// `wDayOfWeek`: 0 = domenica.
fn italian_date(day_of_week: u16, day: u16, month: u16) -> String {
    const DAYS: [&str; 7] = ["Dom", "Lun", "Mar", "Mer", "Gio", "Ven", "Sab"];
    const MONTHS: [&str; 12] = [
        "Gen", "Feb", "Mar", "Apr", "Mag", "Giu", "Lug", "Ago", "Set", "Ott", "Nov", "Dic",
    ];
    format!(
        "{} {day} {}",
        DAYS[(day_of_week as usize) % 7],
        MONTHS[(month as usize).clamp(1, 12) - 1]
    )
}
