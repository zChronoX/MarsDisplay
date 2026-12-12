use crate::config::AppConfig;
use crate::media::MediaSnapshot;
use crate::render::background::CustomBackground;
use crate::render::glass::{
    draw_ambient_background, draw_circle, draw_glass_card, draw_icon_cpu, draw_icon_disk,
    draw_icon_fan, draw_icon_gpu, draw_icon_music, draw_icon_network, draw_icon_platform,
    draw_icon_ram, draw_icon_weather, draw_pill, draw_progress_bar, draw_ring_gauge,
    draw_rounded_rgba_image, draw_sparkline, rounded_rect_path,
};
use crate::render::text::{FontWeight, TextRenderer};
use crate::render::theme::{GlassTheme, Rgba};
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::TelemetrySnapshot;
use chrono::{Datelike, Local, Weekday};
use tiny_skia::{Paint, PixmapMut, Stroke, Transform};

#[allow(clippy::too_many_arguments)]
pub fn render_dashboard_frame(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    cfg: &AppConfig,
    tele: &TelemetrySnapshot,
    media: &MediaSnapshot,
    weather: &WeatherSnapshot,
    custom_bg: Option<&mut CustomBackground>,
    elapsed_secs: f64,
) {
    if let Some(bg) = custom_bg {
        bg.draw_into(pixmap, theme, cfg.background_dim);
    } else {
        draw_ambient_background(pixmap, theme, None);
    }

    let w = pixmap.width() as f32;
    let margin = 16.0;
    let card_w = w - margin * 2.0;

    // -----------------------------------------------------------------------
    // 1. Top Header: Clock & Date (left) + Weather (right) (y = 14..92)
    // -----------------------------------------------------------------------
    let now = Local::now();
    let time_str = now.format("%H:%M").to_string();
    let date_str = format_italian_date(now.weekday(), now.day(), now.month());

    text.draw_text(
        pixmap,
        FontWeight::Light,
        42.0,
        margin + 2.0,
        14.0,
        theme.text_primary,
        &time_str,
    );
    text.draw_text(
        pixmap,
        FontWeight::Regular,
        13.0,
        margin + 4.0,
        66.0,
        theme.text_muted,
        &date_str,
    );

    // Weather right side
    let weather_temp = weather
        .temp_c
        .map(|t| format!("{:.0}°", t))
        .unwrap_or_else(|| "--°".to_string());
    let temp_w = text.measure_width(FontWeight::Light, 26.0, &weather_temp);
    let cond_w = text.measure_width(FontWeight::Regular, 12.0, &weather.condition);
    let top_row_x = w - margin - temp_w - cond_w - 30.0;

    draw_icon_weather(
        pixmap,
        top_row_x.max(158.0),
        22.0,
        22.0,
        weather.icon,
        theme.text_primary,
    );
    text.draw_text_right(
        pixmap,
        FontWeight::Regular,
        12.0,
        w - margin - temp_w - 6.0,
        29.0,
        theme.text_secondary,
        &weather.condition,
    );
    text.draw_text_right(
        pixmap,
        FontWeight::Light,
        26.0,
        w - margin,
        19.0,
        theme.text_primary,
        &weather_temp,
    );

    let minmax = match (weather.min_c, weather.max_c) {
        (Some(mn), Some(mx)) => format!("↓{:.0}° ↑{:.0}° · {}", mn, mx, weather.city),
        _ => weather.city.clone(),
    };
    let mm_x = (w - margin - text.measure_width(FontWeight::Regular, 12.0, &minmax)).max(154.0);
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        mm_x,
        58.0,
        theme.text_muted,
        &minmax,
        154.0,
        w - margin,
    );

    // -----------------------------------------------------------------------
    // 2. CPU Glass Card (y = 98..284, h = 186)
    // -----------------------------------------------------------------------
    let cpu_y = 98.0;
    let card_h = 186.0;
    draw_glass_card(pixmap, margin, cpu_y, card_w, card_h, 22.0, theme, false);

    draw_icon_cpu(pixmap, margin + 16.0, cpu_y + 15.0, 17.0, theme.accent);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        13.5,
        margin + 40.0,
        cpu_y + 15.0,
        theme.text_secondary,
        "CPU",
    );

    let cpu_temp_str = tele
        .cpu_temp_c
        .map(|t| format!("{:.0}°", t))
        .unwrap_or_else(|| "--°".to_string());
    draw_temp_pill(
        pixmap,
        text,
        theme,
        margin + card_w - 64.0,
        cpu_y + 12.0,
        50.0,
        &cpu_temp_str,
        tele.cpu_temp_c,
    );

    let cpu_pct_str = format!("{:.0}%", tele.cpu_usage_pct);
    text.draw_text(
        pixmap,
        FontWeight::Light,
        40.0,
        margin + 16.0,
        cpu_y + 42.0,
        theme.text_primary,
        &cpu_pct_str,
    );

    let power_str = tele.cpu_power_w.map(|pw| format!("{:.1} W", pw));
    let cpu_sub = match (tele.cpu_freq_mhz, power_str) {
        (Some(mhz), Some(p)) => format!("{:.2} GHz  ·  {p}", mhz as f32 / 1000.0),
        (Some(mhz), None) => format!("{:.2} GHz", mhz as f32 / 1000.0),
        (None, Some(p)) => p,
        (None, None) => "Processor".to_string(),
    };
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        margin + 18.0,
        cpu_y + 96.0,
        theme.text_muted,
        &cpu_sub,
        margin + 18.0,
        margin + card_w - 78.0,
    );

    draw_ring_gauge(
        pixmap,
        margin + card_w - 42.0,
        cpu_y + 74.0,
        21.0,
        5.0,
        tele.cpu_usage_pct / 100.0,
        theme.track_bg,
        theme.accent,
    );

    draw_sparkline(
        pixmap,
        margin + 14.0,
        cpu_y + 118.0,
        card_w - 28.0,
        54.0,
        &tele.cpu_history,
        100.0,
        theme.accent,
        if theme.is_light { 58 } else { 54 },
    );

    // -----------------------------------------------------------------------
    // 3. GPU Glass Card (y = 296..482, h = 186)
    // -----------------------------------------------------------------------
    let gpu_y = 296.0;
    draw_glass_card(pixmap, margin, gpu_y, card_w, card_h, 22.0, theme, false);

    draw_icon_gpu(
        pixmap,
        margin + 16.0,
        gpu_y + 15.0,
        17.0,
        theme.accent_secondary,
    );
    text.draw_text_clipped(
        pixmap,
        FontWeight::Bold,
        13.5,
        margin + 40.0,
        gpu_y + 15.0,
        theme.text_secondary,
        &tele.gpu_name,
        margin + 40.0,
        margin + card_w - 72.0,
    );

    let gpu_temp_str = tele
        .gpu_temp_c
        .map(|t| format!("{:.0}°", t))
        .unwrap_or_else(|| "--°".to_string());
    draw_temp_pill(
        pixmap,
        text,
        theme,
        margin + card_w - 64.0,
        gpu_y + 12.0,
        50.0,
        &gpu_temp_str,
        tele.gpu_temp_c,
    );

    let gpu_pct_val = tele.gpu_usage_pct.unwrap_or(0.0);
    let gpu_pct_str = tele
        .gpu_usage_pct
        .map(|u| format!("{:.0}%", u))
        .unwrap_or_else(|| "--%".to_string());
    text.draw_text(
        pixmap,
        FontWeight::Light,
        40.0,
        margin + 16.0,
        gpu_y + 42.0,
        theme.text_primary,
        &gpu_pct_str,
    );

    let gpu_sub = match (tele.gpu_vram_used_mb, tele.gpu_vram_total_mb, tele.gpu_power_w) {
        (Some(u), Some(tot), Some(w)) => {
            format!("{:.1}/{:.0} GB  ·  {:.0} W", u as f32 / 1024.0, tot as f32 / 1024.0, w)
        }
        (Some(u), Some(tot), None) => {
            format!("VRAM {:.1}/{:.0} GB", u as f32 / 1024.0, tot as f32 / 1024.0)
        }
        (_, _, Some(w)) => format!("{:.0} W", w),
        _ => "Graphics".to_string(),
    };
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        margin + 18.0,
        gpu_y + 96.0,
        theme.text_muted,
        &gpu_sub,
        margin + 18.0,
        margin + card_w - 78.0,
    );

    draw_ring_gauge(
        pixmap,
        margin + card_w - 42.0,
        gpu_y + 74.0,
        21.0,
        5.0,
        gpu_pct_val / 100.0,
        theme.track_bg,
        theme.accent_secondary,
    );

    draw_sparkline(
        pixmap,
        margin + 14.0,
        gpu_y + 118.0,
        card_w - 28.0,
        54.0,
        &tele.gpu_history,
        100.0,
        theme.accent_secondary,
        if theme.is_light { 58 } else { 54 },
    );

    // -----------------------------------------------------------------------
    // 4. Split Row: RAM + DISCO (+ optional VENTOLE) (y = 494..620, h = 126)
    // -----------------------------------------------------------------------
    let split_y = 494.0;
    let split_h = 126.0;
    let gap = 12.0;

    if !cfg.show_fans {
        let half_w = (card_w - gap) * 0.5;
        draw_ram_card(pixmap, text, theme, margin, split_y, half_w, split_h, tele, false);
        draw_disk_card(
            pixmap,
            text,
            theme,
            margin + half_w + gap,
            split_y,
            half_w,
            split_h,
            tele,
            false,
        );
    } else {
        let third_w = (card_w - gap * 2.0) / 3.0;
        draw_ram_card(pixmap, text, theme, margin, split_y, third_w, split_h, tele, true);
        draw_disk_card(
            pixmap,
            text,
            theme,
            margin + third_w + gap,
            split_y,
            third_w,
            split_h,
            tele,
            true,
        );
        draw_fans_card(
            pixmap,
            text,
            theme,
            margin + (third_w + gap) * 2.0,
            split_y,
            third_w,
            split_h,
            tele,
        );
    }

    // -----------------------------------------------------------------------
    // 5. Network Glass Card + Ping Badge (y = 632..784, h = 152)
    // -----------------------------------------------------------------------
    let net_y = 632.0;
    let net_h = 152.0;
    draw_glass_card(pixmap, margin, net_y, card_w, net_h, 22.0, theme, false);

    draw_icon_network(pixmap, margin + 16.0, net_y + 15.0, 17.0, theme.accent);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        13.5,
        margin + 40.0,
        net_y + 15.0,
        theme.text_secondary,
        "RETE",
    );

    // Ping pill on right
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
    let ping_w = (text.measure_width(FontWeight::Bold, 11.5, &ping_txt) + 28.0).max(66.0);
    let ping_x = margin + card_w - 14.0 - ping_w;
    draw_pill(
        pixmap,
        ping_x,
        net_y + 12.0,
        ping_w,
        24.0,
        theme.pill_fill,
        theme.pill_border,
    );
    draw_circle(pixmap, ping_x + 11.0, net_y + 24.0, 3.3, ping_dot);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        ping_x + 19.0,
        net_y + 16.5,
        theme.text_primary,
        &ping_txt,
    );

    let down_str = format!("↓ {}", format_rate(tele.net_down_kbps));
    let up_str = format!("↑ {}", format_rate(tele.net_up_kbps));
    text.draw_text(
        pixmap,
        FontWeight::Regular,
        18.5,
        margin + 16.0,
        net_y + 44.0,
        theme.text_primary,
        &down_str,
    );
    text.draw_text_right(
        pixmap,
        FontWeight::Regular,
        15.0,
        margin + card_w - 16.0,
        net_y + 47.0,
        theme.text_muted,
        &up_str,
    );

    let max_net = tele
        .net_down_history
        .iter()
        .chain(tele.net_up_history.iter())
        .copied()
        .fold(100.0f32, f32::max);
    draw_sparkline(
        pixmap,
        margin + 14.0,
        net_y + 82.0,
        card_w - 28.0,
        56.0,
        &tele.net_down_history,
        max_net,
        theme.accent,
        if theme.is_light { 50 } else { 44 },
    );
    draw_sparkline(
        pixmap,
        margin + 14.0,
        net_y + 82.0,
        card_w - 28.0,
        56.0,
        &tele.net_up_history,
        max_net,
        theme.accent_secondary,
        0,
    );

    // -----------------------------------------------------------------------
    // 6. Horizontal Now Playing Liquid Glass Pill (y = 796..944, h = 148)
    //    (No touch controls; platform brand icon + cover + marquee + progress)
    // -----------------------------------------------------------------------
    let mus_y = 796.0;
    let mus_h = 148.0;
    draw_glass_card(pixmap, margin, mus_y, card_w, mus_h, 24.0, theme, true);

    let art_size = 112.0;
    let art_x = margin + 18.0;
    let art_y = mus_y + (mus_h - art_size) * 0.5;
    let art_r = 18.0;

    if let Some(ref cover) = media.cover_rgba {
        draw_rounded_rgba_image(
            pixmap,
            art_x,
            art_y,
            art_size,
            art_size,
            art_r,
            cover.width,
            cover.height,
            &cover.rgba,
        );
        if let Some(rim) = rounded_rect_path(art_x, art_y, art_size, art_size, art_r) {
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
        draw_glass_card(pixmap, art_x, art_y, art_size, art_size, art_r, theme, false);
        draw_icon_music(
            pixmap,
            art_x + art_size * 0.5 - 18.0,
            art_y + art_size * 0.5 - 18.0,
            36.0,
            theme.text_muted,
        );
    }

    let info_x = art_x + art_size + 14.0;
    let info_w = (margin + card_w - 16.0) - info_x;

    if media.active {
        // Platform badge row (Spotify / YouTube Music / YouTube / Media)
        let plat_label = if media.source_app.is_empty() {
            "Media"
        } else {
            &media.source_app
        };
        draw_icon_platform(
            pixmap,
            info_x,
            mus_y + 18.0,
            16.0,
            media.platform,
            theme.text_muted,
        );
        text.draw_text_clipped(
            pixmap,
            FontWeight::Bold,
            11.5,
            info_x + 22.0,
            mus_y + 19.0,
            theme.text_secondary,
            plat_label,
            info_x + 22.0,
            info_x + info_w - 28.0,
        );

        // Subtle animated mini equalizer bars on top-right of music pill
        if media.is_playing {
            let eq_x = info_x + info_w - 22.0;
            let eq_base = mus_y + 32.0;
            for i in 0..4 {
                let t = elapsed_secs as f32 * 5.0 + i as f32 * 1.1;
                let bh = (4.0 + ((t.sin() * 0.5 + 0.5) * 9.0)).round();
                draw_pill(
                    pixmap,
                    eq_x + i as f32 * 5.5,
                    eq_base - bh,
                    3.0,
                    bh,
                    theme.accent,
                    Rgba::new(0, 0, 0, 0),
                );
            }
        }

        let title = if media.title.is_empty() {
            "In riproduzione"
        } else {
            &media.title
        };
        text.draw_text_marquee(
            pixmap,
            FontWeight::Bold,
            16.0,
            info_x,
            mus_y + 44.0,
            info_w,
            theme.text_primary,
            title,
            elapsed_secs,
        );
        if !media.artist.is_empty() {
            text.draw_text_marquee(
                pixmap,
                FontWeight::Regular,
                13.0,
                info_x,
                mus_y + 68.0,
                info_w,
                theme.text_muted,
                &media.artist,
                elapsed_secs,
            );
        }

        let bar_y = mus_y + 102.0;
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
            let pos_s = format_mm_ss(media.position_secs);
            let dur_s = format_mm_ss(media.duration_secs);
            text.draw_text(
                pixmap,
                FontWeight::Regular,
                11.0,
                info_x,
                bar_y + 11.0,
                theme.text_muted,
                &pos_s,
            );
            text.draw_text_right(
                pixmap,
                FontWeight::Regular,
                11.0,
                info_x + info_w,
                bar_y + 11.0,
                theme.text_muted,
                &dur_s,
            );
        }
    } else {
        // Minimal clean idle state: only "Nessun brano attivo" vertically centered
        text.draw_text_clipped(
            pixmap,
            FontWeight::Bold,
            15.5,
            info_x + 4.0,
            mus_y + (mus_h - 19.0) * 0.5,
            theme.text_muted,
            "Nessun brano attivo",
            info_x,
            info_x + info_w,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ram_card(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tele: &TelemetrySnapshot,
    compact: bool,
) {
    draw_glass_card(pixmap, x, y, w, h, 22.0, theme, false);
    draw_icon_ram(pixmap, x + 14.0, y + 14.0, 16.0, theme.accent);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        12.5,
        x + 36.0,
        y + 14.0,
        theme.text_secondary,
        "RAM",
    );
    let pct_str = format!("{:.0}%", tele.ram_usage_pct);
    text.draw_text(
        pixmap,
        FontWeight::Light,
        if compact { 26.0 } else { 30.0 },
        x + 14.0,
        y + 39.0,
        theme.text_primary,
        &pct_str,
    );
    let sub = if compact {
        format!("{:.0}/{:.0}G", tele.ram_used_gb, tele.ram_total_gb)
    } else {
        format!("{:.1} / {:.0} GB", tele.ram_used_gb, tele.ram_total_gb)
    };
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        11.5,
        x + 14.0,
        y + 80.0,
        theme.text_muted,
        &sub,
        x + 14.0,
        x + w - 12.0,
    );
    draw_progress_bar(
        pixmap,
        x + 14.0,
        y + h - 20.0,
        w - 28.0,
        5.5,
        tele.ram_usage_pct / 100.0,
        theme.track_bg,
        theme.accent,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_disk_card(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tele: &TelemetrySnapshot,
    compact: bool,
) {
    draw_glass_card(pixmap, x, y, w, h, 22.0, theme, false);
    draw_icon_disk(pixmap, x + 14.0, y + 14.0, 16.0, theme.accent_secondary);
    let title = if compact {
        tele.disk_label.clone()
    } else {
        format!("DISCO {}", tele.disk_label)
    };
    text.draw_text_clipped(
        pixmap,
        FontWeight::Bold,
        12.5,
        x + 36.0,
        y + 14.0,
        theme.text_secondary,
        &title,
        x + 36.0,
        x + w - 10.0,
    );
    let pct_str = format!("{:.0}%", tele.disk_usage_pct);
    text.draw_text(
        pixmap,
        FontWeight::Light,
        if compact { 26.0 } else { 30.0 },
        x + 14.0,
        y + 39.0,
        theme.text_primary,
        &pct_str,
    );
    let sub = if compact {
        format!("{:.0}/{:.0}G", tele.disk_used_gb, tele.disk_total_gb)
    } else {
        format!("{:.0} / {:.0} GB", tele.disk_used_gb, tele.disk_total_gb)
    };
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        11.5,
        x + 14.0,
        y + 80.0,
        theme.text_muted,
        &sub,
        x + 14.0,
        x + w - 12.0,
    );
    draw_progress_bar(
        pixmap,
        x + 14.0,
        y + h - 20.0,
        w - 28.0,
        5.5,
        tele.disk_usage_pct / 100.0,
        theme.track_bg,
        theme.accent_secondary,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_fans_card(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tele: &TelemetrySnapshot,
) {
    draw_glass_card(pixmap, x, y, w, h, 22.0, theme, false);
    draw_icon_fan(pixmap, x + 12.0, y + 14.0, 15.0, theme.accent);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        12.0,
        x + 32.0,
        y + 14.0,
        theme.text_secondary,
        "FAN",
    );

    if let Some((fname, rpm)) = tele.fans.first() {
        let rpm_str = format!("{rpm}");
        text.draw_text(
            pixmap,
            FontWeight::Light,
            24.0,
            x + 12.0,
            y + 40.0,
            theme.text_primary,
            &rpm_str,
        );
        text.draw_text_clipped(
            pixmap,
            FontWeight::Regular,
            11.0,
            x + 12.0,
            y + 78.0,
            theme.text_muted,
            fname,
            x + 12.0,
            x + w - 10.0,
        );
    } else if let Some(gpu_fan) = tele.gpu_fan_pct {
        let gfan_str = format!("{gpu_fan}%");
        text.draw_text(
            pixmap,
            FontWeight::Light,
            26.0,
            x + 12.0,
            y + 40.0,
            theme.text_primary,
            &gfan_str,
        );
        text.draw_text_clipped(
            pixmap,
            FontWeight::Regular,
            11.0,
            x + 12.0,
            y + 80.0,
            theme.text_muted,
            "GPU Fan",
            x + 12.0,
            x + w - 10.0,
        );
    } else if let Some(rpm) = tele.gpu_fan_rpm {
        let rpm_str = format!("{rpm}");
        text.draw_text(
            pixmap,
            FontWeight::Light,
            24.0,
            x + 12.0,
            y + 40.0,
            theme.text_primary,
            &rpm_str,
        );
        text.draw_text_clipped(
            pixmap,
            FontWeight::Regular,
            11.0,
            x + 12.0,
            y + 78.0,
            theme.text_muted,
            "GPU RPM",
            x + 12.0,
            x + w - 10.0,
        );
    } else {
        text.draw_text(
            pixmap,
            FontWeight::Light,
            24.0,
            x + 12.0,
            y + 42.0,
            theme.text_muted,
            "--",
        );
        text.draw_text(
            pixmap,
            FontWeight::Regular,
            10.5,
            x + 12.0,
            y + 80.0,
            theme.text_muted,
            "RPM",
        );
    }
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
        FontWeight::Bold,
        12.0,
        x + w * 0.5,
        y + 4.0,
        tint,
        label,
    );
}

fn format_rate(kbps: f32) -> String {
    if kbps >= 1024.0 {
        format!("{:.1} MB/s", kbps / 1024.0)
    } else if kbps >= 10.0 {
        format!("{:.0} KB/s", kbps)
    } else {
        format!("{:.1} KB/s", kbps)
    }
}

fn format_mm_ss(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m}:{s:02}")
}

fn format_italian_date(wd: Weekday, day: u32, month: u32) -> String {
    let w = match wd {
        Weekday::Mon => "Lun",
        Weekday::Tue => "Mar",
        Weekday::Wed => "Mer",
        Weekday::Thu => "Gio",
        Weekday::Fri => "Ven",
        Weekday::Sat => "Sab",
        Weekday::Sun => "Dom",
    };
    let m = match month {
        1 => "Gen",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "Mag",
        6 => "Giu",
        7 => "Lug",
        8 => "Ago",
        9 => "Set",
        10 => "Ott",
        11 => "Nov",
        _ => "Dic",
    };
    format!("{w} {day} {m}")
}
