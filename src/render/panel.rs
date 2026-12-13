//! Schermata del pannello 360×960: layout "Telemetria · Fasce" (bozza N), temi scuro e chiaro.
//!
//! Dall'alto: ora e meteo; fascia CPU (modello, core/thread), gauge della temperatura con
//! carico sull'anello interno, carico · potenza · clock; scheda madre (chipset, bus GPU,
//! processi) tra due linee sottili; fascia GPU con gauge e carico · potenza · VRAM; barre di
//! memoria (tipo e velocità reale) e disco C:; rete; brano in riproduzione.
//!
//! Il disegno è diviso in due strati:
//! - `draw_chrome`: sfondo, linee, scale dei gauge, etichette fisse. `FrameRenderer` lo
//!   disegna una volta e poi lo copia.
//! - `draw_content`: tutti i valori, ridisegnati a ogni aggiornamento.

use crate::media::MediaSnapshot;
use crate::render::draw::draw_rounded_rgba_image;
use crate::render::icons::{draw_icon_music, draw_icon_weather};
use crate::render::text::{FontWeight, TextRenderer};
use crate::render::theme::{PanelPalette, Rgba};
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::TelemetrySnapshot;
use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, PixmapMut, Rect, Stroke, Transform};

// Coordinate prese dalla bozza N (misurate sul rendering del browser, pixel per pixel)
const L: f32 = 20.0; // margine sinistro
const R: f32 = 340.0; // margine destro
const MID: f32 = 180.0;

const CPU_BAND: f32 = 102.0;
const CPU_GAUGE: f32 = 127.0; // origine del riquadro 312×206 del gauge
const CPU_STATS: f32 = 319.0;
const BOARD_TOP: f32 = 374.0;
const BOARD_BOTTOM: f32 = 455.0;
const GPU_BAND: f32 = 474.0;
const GPU_GAUGE: f32 = 499.0;
const GPU_STATS: f32 = 691.0;
const MEM_Y: f32 = 747.0;
const DISK_Y: f32 = 789.0;
const NET_Y: f32 = 836.0;
const MUSIC_LINE: f32 = 883.0;
const MUSIC_Y: f32 = 896.0;

const GAUGE_R: f32 = 96.0;
const LOAD_R: f32 = 76.0;
const ARC_START: f32 = 150.0; // gradi, 0 = destra, senso orario
const ARC_SWEEP: f32 = 240.0;
const TEMP_MIN: f32 = 20.0;
const TEMP_MAX: f32 = 100.0;
const HOT_FROM: f32 = 80.0;

const LABEL: f32 = 11.0; // etichette maiuscole spaziate
const LABEL_TRACKING: f32 = 1.32; // 0,12 em

fn gauge_center(top: f32) -> (f32, f32) {
    (MID, top + GAUGE_R + 30.0)
}

// ----------------------------------------------------------------------- primitive

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.to_skia());
    p.anti_alias = true;
    p
}

fn fill_rect(pm: &mut PixmapMut<'_>, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
    if let Some(r) = Rect::from_xywh(x, y, w, h) {
        pm.fill_rect(r, &paint(c), Transform::identity(), None);
    }
}

/// Linea orizzontale da 1 px allineata ai pixel (nitida).
fn hline(pm: &mut PixmapMut<'_>, y: f32, c: Rgba) {
    fill_rect(pm, L, y.floor(), R - L, 1.0, c);
}

fn round_bar(pm: &mut PixmapMut<'_>, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
    round_rect(pm, x, y, w, h, h / 2.0, c);
}

fn bar(pm: &mut PixmapMut<'_>, y: f32, h: f32, frac: f32, track: Rgba, fill: Rgba) {
    round_bar(pm, L, y, R - L, h, track);
    let w = (R - L) * frac.clamp(0.0, 1.0);
    if w >= h {
        round_bar(pm, L, y, w, h, fill);
    }
}

fn stroke_arc(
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

fn stroke_line(pm: &mut PixmapMut<'_>, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Rgba) {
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

// --------------------------------------------------------------------------- testo

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

#[allow(clippy::too_many_arguments)]
fn text(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    w: FontWeight,
    size: f32,
    x: f32,
    y: f32,
    c: Rgba,
    s: &str,
    a: Align,
) {
    match a {
        Align::Left => t.draw_text(pm, w, size, x, y, c, s),
        Align::Center => t.draw_text_centered(pm, w, size, x, y, c, s),
        Align::Right => t.draw_text_right(pm, w, size, x, y, c, s),
    }
}

/// Etichetta maiuscola, 11 px Medium, spaziata come nella bozza.
fn label(pm: &mut PixmapMut<'_>, t: &mut TextRenderer, x: f32, y: f32, c: Rgba, s: &str, a: Align) {
    t.set_tracking(LABEL_TRACKING);
    text(
        pm,
        t,
        FontWeight::Medium,
        LABEL,
        x,
        y,
        c,
        &s.to_uppercase(),
        a,
    );
    t.set_tracking(0.0);
}

fn label_width(t: &mut TextRenderer, s: &str) -> f32 {
    t.set_tracking(LABEL_TRACKING);
    let w = t.measure_width(FontWeight::Medium, LABEL, &s.to_uppercase());
    t.set_tracking(0.0);
    w
}

/// Decimali all'italiana: 4,15 GHz.
fn comma(v: f32, decimals: usize) -> String {
    format!("{v:.decimals$}").replace('.', ",")
}

fn dash<T: ToString>(v: Option<T>) -> String {
    v.map(|v| v.to_string()).unwrap_or_else(|| "—".to_string())
}

// -------------------------------------------------------------------- strato fisso

pub fn draw_chrome(pm: &mut PixmapMut<'_>, t: &mut TextRenderer, p: &PanelPalette, with_bg: bool) {
    if with_bg {
        pm.fill(p.bg.to_skia());
    }
    for (band, gauge, stats, name, cols) in [
        (
            CPU_BAND,
            CPU_GAUGE,
            CPU_STATS,
            "CPU",
            ["Carico", "Potenza", "Clock"],
        ),
        (
            GPU_BAND,
            GPU_GAUGE,
            GPU_STATS,
            "GPU",
            ["Carico", "Potenza", "VRAM"],
        ),
    ] {
        hline(pm, band + 24.0, p.line);
        draw_gauge_scale(pm, gauge, p);
        let (_, cy) = gauge_center(gauge);
        label(pm, t, MID, cy - 54.0, p.mute, name, Align::Center);
        stat_labels(pm, t, stats, p, cols);
    }

    hline(pm, BOARD_TOP, p.line);
    hline(pm, BOARD_BOTTOM, p.line);
    label(
        pm,
        t,
        R,
        BOARD_TOP + 12.0,
        p.mute,
        "Scheda madre",
        Align::Right,
    );
    stat_labels(
        pm,
        t,
        BOARD_TOP + 33.0,
        p,
        ["Chipset", "Bus GPU", "Processi"],
    );

    label(pm, t, L, MEM_Y + 3.0, p.mute, "Memoria", Align::Left);
    round_bar(pm, L, MEM_Y + 25.0, R - L, 4.0, p.track);
    label(pm, t, L, DISK_Y + 3.0, p.mute, "Disco C:", Align::Left);
    round_bar(pm, L, DISK_Y + 25.0, R - L, 4.0, p.track);

    hline(pm, MUSIC_LINE, p.line);
}

fn stat_labels(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    y: f32,
    p: &PanelPalette,
    cols: [&str; 3],
) {
    label(pm, t, L, y, p.mute, cols[0], Align::Left);
    label(pm, t, MID, y, p.mute, cols[1], Align::Center);
    label(pm, t, R, y, p.mute, cols[2], Align::Right);
}

fn draw_gauge_scale(pm: &mut PixmapMut<'_>, top: f32, p: &PanelPalette) {
    let (cx, cy) = gauge_center(top);
    let mut temp = TEMP_MIN;
    while temp <= TEMP_MAX + 0.1 {
        let a = (ARC_START + ARC_SWEEP * (temp - TEMP_MIN) / (TEMP_MAX - TEMP_MIN)).to_radians();
        let major = (temp as i32) % 20 == 0;
        let (r0, r1) = (GAUGE_R + 12.0, GAUGE_R + if major { 22.0 } else { 17.0 });
        let c = if temp >= HOT_FROM {
            p.hot
        } else if major {
            p.mute
        } else {
            p.tick
        };
        stroke_line(
            pm,
            cx + r0 * a.cos(),
            cy + r0 * a.sin(),
            cx + r1 * a.cos(),
            cy + r1 * a.sin(),
            if major { 1.6 } else { 1.0 },
            c,
        );
        temp += 5.0;
    }
    stroke_arc(pm, cx, cy, GAUGE_R, ARC_START, ARC_SWEEP, 12.0, p.track);
    stroke_arc(pm, cx, cy, LOAD_R, ARC_START, ARC_SWEEP, 3.0, p.track);
}

// ------------------------------------------------------------------------ contenuto

/// Disegna i valori. Restituisce `true` se c'è un'animazione in corso (titolo che scorre).
pub fn draw_content(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    tele: &TelemetrySnapshot,
    media: &MediaSnapshot,
    weather: &WeatherSnapshot,
    elapsed: f64,
) -> bool {
    draw_header(pm, t, p, weather);
    let hw = &tele.hw;

    // CPU
    band(pm, t, p, CPU_BAND, &hw.cpu_name, &hw.cores_label());
    gauge_values(
        pm,
        t,
        p,
        CPU_GAUGE,
        tele.cpu_temp_c,
        Some(tele.cpu_usage_pct),
    );
    let clock = tele
        .cpu_freq_mhz
        .map(|m| format!("{} GHz", comma(m as f32 / 1000.0, 2)));
    stat_values(
        pm,
        t,
        p,
        CPU_STATS,
        [
            format!("{:.0}%", tele.cpu_usage_pct),
            tele.cpu_power_w.map_or("—".into(), |w| format!("{w:.0} W")),
            dash(clock),
        ],
    );

    // Scheda madre
    let board = hw.board.as_deref().unwrap_or("Scheda madre");
    let max_w = R - L - label_width(t, "Scheda madre") - 16.0;
    let board = t.fit(FontWeight::Medium, 15.0, board, max_w);
    text(
        pm,
        t,
        FontWeight::Medium,
        15.0,
        L,
        BOARD_TOP + 9.0,
        p.ink,
        &board,
        Align::Left,
    );
    stat_values(
        pm,
        t,
        p,
        BOARD_TOP + 33.0,
        [
            dash(hw.chipset.as_deref()),
            dash(hw.gpu_bus.as_deref()),
            dash(tele.processes),
        ],
    );

    // GPU
    let clocks = match (tele.gpu_clock_mhz, tele.gpu_mem_clock_mhz) {
        (Some(c), Some(m)) => format!("{c} MHz · {m} MHz"),
        (Some(c), None) => format!("{c} MHz"),
        _ => String::new(),
    };
    band(pm, t, p, GPU_BAND, &tele.gpu_name, &clocks);
    gauge_values(pm, t, p, GPU_GAUGE, tele.gpu_temp_c, tele.gpu_usage_pct);
    let vram = match (tele.gpu_vram_used_mb, tele.gpu_vram_total_mb) {
        (Some(u), Some(tot)) => Some(format!(
            "{} / {:.0} GB",
            comma(u as f32 / 1024.0, 1),
            tot as f32 / 1024.0
        )),
        _ => None,
    };
    stat_values(
        pm,
        t,
        p,
        GPU_STATS,
        [
            tele.gpu_usage_pct
                .map_or("—".into(), |u| format!("{u:.0}%")),
            tele.gpu_power_w.map_or("—".into(), |w| format!("{w:.0} W")),
            dash(vram),
        ],
    );

    // Memoria e disco
    let ram_sub = hw.ram_label();
    if !ram_sub.is_empty() {
        let x = L + label_width(t, "Memoria") + 10.0;
        text(
            pm,
            t,
            FontWeight::Regular,
            12.0,
            x,
            MEM_Y + 2.0,
            p.mute,
            &ram_sub,
            Align::Left,
        );
    }
    let ram = format!(
        "{} / {:.0} GB",
        comma(tele.ram_used_gb, 1),
        tele.ram_total_gb
    );
    text(
        pm,
        t,
        FontWeight::Regular,
        15.0,
        R,
        MEM_Y,
        p.ink,
        &ram,
        Align::Right,
    );
    bar(
        pm,
        MEM_Y + 25.0,
        4.0,
        tele.ram_usage_pct / 100.0,
        p.track,
        p.ink,
    );
    let disk = format!("{:.0} / {:.0} GB", tele.disk_used_gb, tele.disk_total_gb);
    text(
        pm,
        t,
        FontWeight::Regular,
        15.0,
        R,
        DISK_Y,
        p.ink,
        &disk,
        Align::Right,
    );
    bar(
        pm,
        DISK_Y + 25.0,
        4.0,
        tele.disk_usage_pct / 100.0,
        p.track,
        p.ink,
    );

    draw_network(pm, t, p, tele);
    draw_music(pm, t, p, media, elapsed)
}

fn draw_header(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    w: &WeatherSnapshot,
) {
    let now = crate::util::local_time();
    text(
        pm,
        t,
        FontWeight::Light,
        44.0,
        L,
        14.0,
        p.ink,
        &format!("{:02}:{:02}", now.wHour, now.wMinute),
        Align::Left,
    );
    text(
        pm,
        t,
        FontWeight::Regular,
        14.0,
        L,
        66.0,
        p.mute,
        &italian_date(now.wDayOfWeek, now.wDay, now.wMonth),
        Align::Left,
    );

    let temp = w.temp_c.map_or("--°".to_string(), |v| format!("{v:.0}°"));
    let temp_w = t.measure_width(FontWeight::Light, 30.0, &temp);
    text(
        pm,
        t,
        FontWeight::Light,
        30.0,
        R,
        23.0,
        p.ink,
        &temp,
        Align::Right,
    );
    // Icona della condizione attuale, a sinistra della temperatura
    draw_icon_weather(pm, R - temp_w - 36.0, 27.0, 28.0, w.icon, p.ink);

    let cond = match (w.min_c, w.max_c) {
        (Some(mn), Some(mx)) => format!("{} · {mn:.0}° / {mx:.0}°", w.condition),
        _ => w.condition.clone(),
    };
    let cond = t.fit(FontWeight::Regular, 14.0, &cond, 170.0);
    text(
        pm,
        t,
        FontWeight::Regular,
        14.0,
        R,
        66.0,
        p.mute,
        &cond,
        Align::Right,
    );
}

/// Fascia con il nome a sinistra e un dettaglio a destra.
fn band(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    y: f32,
    name: &str,
    right: &str,
) {
    let right_w = t.measure_width(FontWeight::Regular, 14.0, right);
    let name = t.fit(FontWeight::Medium, 15.0, name, R - L - right_w - 12.0);
    text(
        pm,
        t,
        FontWeight::Medium,
        15.0,
        L,
        y,
        p.ink,
        &name,
        Align::Left,
    );
    text(
        pm,
        t,
        FontWeight::Regular,
        14.0,
        R,
        y,
        p.mute,
        right,
        Align::Right,
    );
}

fn gauge_values(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    top: f32,
    temp: Option<f32>,
    load: Option<f32>,
) {
    let (cx, cy) = gauge_center(top);
    let hot = temp.is_some_and(|v| v >= HOT_FROM);
    let color = if hot { p.hot } else { p.ink };
    if let Some(v) = temp {
        let frac = ((v - TEMP_MIN) / (TEMP_MAX - TEMP_MIN)).clamp(0.0, 1.0);
        stroke_arc(
            pm,
            cx,
            cy,
            GAUGE_R,
            ARC_START,
            ARC_SWEEP * frac,
            12.0,
            color,
        );
    }
    if let Some(l) = load {
        stroke_arc(
            pm,
            cx,
            cy,
            LOAD_R,
            ARC_START,
            ARC_SWEEP * (l / 100.0).clamp(0.0, 1.0),
            3.0,
            p.mute,
        );
    }
    // Numero grande + "°C" piccolo, centrati insieme
    let num = temp.map_or("--".to_string(), |v| format!("{v:.0}"));
    let nw = t.measure_width(FontWeight::Thin, 74.0, &num);
    let uw = t.measure_width(FontWeight::Light, 27.0, "°C");
    let x0 = cx - (nw + uw) / 2.0;
    text(
        pm,
        t,
        FontWeight::Thin,
        74.0,
        x0,
        cy - 47.0,
        color,
        &num,
        Align::Left,
    );
    text(
        pm,
        t,
        FontWeight::Light,
        27.0,
        x0 + nw,
        cy - 32.0,
        p.mute,
        "°C",
        Align::Left,
    );
}

fn stat_values(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    y: f32,
    v: [String; 3],
) {
    let y = y + 16.0;
    text(
        pm,
        t,
        FontWeight::Light,
        18.0,
        L,
        y,
        p.ink,
        &v[0],
        Align::Left,
    );
    text(
        pm,
        t,
        FontWeight::Light,
        18.0,
        MID,
        y,
        p.ink,
        &v[1],
        Align::Center,
    );
    text(
        pm,
        t,
        FontWeight::Light,
        18.0,
        R,
        y,
        p.ink,
        &v[2],
        Align::Right,
    );
}

fn draw_network(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    tele: &TelemetrySnapshot,
) {
    let (down, unit) = rate(tele.net_down_kbps);
    let big = format!("↓ {down}");
    text(
        pm,
        t,
        FontWeight::Light,
        24.0,
        L,
        NET_Y,
        p.ink,
        &big,
        Align::Left,
    );
    let bw = t.measure_width(FontWeight::Light, 24.0, &big);
    text(
        pm,
        t,
        FontWeight::Light,
        13.0,
        L + bw + 5.0,
        NET_Y + 10.0,
        p.mute,
        unit,
        Align::Left,
    );

    let (up, up_unit) = rate(tele.net_up_kbps);
    let ping = tele
        .net_ping_ms
        .map_or("-- ms".to_string(), |ms| format!("{ms} ms"));
    let right = format!("↑ {up} {up_unit} · {ping}");
    text(
        pm,
        t,
        FontWeight::Regular,
        15.0,
        R,
        NET_Y + 9.0,
        p.mute,
        &right,
        Align::Right,
    );
}

/// (valore, unità): "12,4" "MB/s" oppure "640" "KB/s".
fn rate(kbps: f32) -> (String, &'static str) {
    if kbps >= 1024.0 {
        (comma(kbps / 1024.0, 1), "MB/s")
    } else {
        (format!("{kbps:.0}"), "KB/s")
    }
}

fn draw_music(
    pm: &mut PixmapMut<'_>,
    t: &mut TextRenderer,
    p: &PanelPalette,
    m: &MediaSnapshot,
    elapsed: f64,
) -> bool {
    const COVER: f32 = 48.0;
    let tx = L + COVER + 12.0;
    let tw = R - tx;
    match &m.cover_rgba {
        Some(c) => draw_rounded_rgba_image(
            pm, L, MUSIC_Y, COVER, COVER, 10.0, c.width, c.height, &c.rgba,
        ),
        None => {
            round_rect(pm, L, MUSIC_Y, COVER, COVER, 10.0, p.track);
            draw_icon_music(pm, L + 12.0, MUSIC_Y + 12.0, 24.0, p.mute);
        }
    }
    if !m.active {
        text(
            pm,
            t,
            FontWeight::Medium,
            16.0,
            tx,
            MUSIC_Y + 14.0,
            p.mute,
            "Nessun brano in riproduzione",
            Align::Left,
        );
        return false;
    }
    let title = if m.title.is_empty() {
        "In riproduzione"
    } else {
        &m.title
    };
    let scrolling = t.draw_text_marquee(
        pm,
        FontWeight::Medium,
        16.0,
        tx,
        MUSIC_Y,
        tw,
        p.ink,
        title,
        elapsed,
    );
    let mut sub = m.artist.clone();
    if m.duration_secs > 0.5 {
        let times = format!("{} / {}", mm_ss(m.position_secs), mm_ss(m.duration_secs));
        sub = if sub.is_empty() {
            times
        } else {
            format!("{sub} · {times}")
        };
    }
    let sub = t.fit(FontWeight::Regular, 13.0, &sub, tw);
    text(
        pm,
        t,
        FontWeight::Regular,
        13.0,
        tx,
        MUSIC_Y + 20.0,
        p.mute,
        &sub,
        Align::Left,
    );
    let frac = if m.duration_secs > 0.1 {
        (m.position_secs / m.duration_secs) as f32
    } else {
        0.0
    };
    round_bar(pm, tx, MUSIC_Y + 45.0, tw, 3.0, p.track);
    if frac > 0.0 {
        round_bar(
            pm,
            tx,
            MUSIC_Y + 45.0,
            (tw * frac.clamp(0.0, 1.0)).max(3.0),
            3.0,
            p.ink,
        );
    }
    scrolling && m.is_playing
}

fn round_rect(pm: &mut PixmapMut<'_>, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
    if let Some(path) = crate::render::draw::rounded_rect_path(x, y, w, h, r) {
        pm.fill_path(
            &path,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn mm_ss(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// `wDayOfWeek`: 0 = domenica. "Sabato 12 dicembre".
fn italian_date(day_of_week: u16, day: u16, month: u16) -> String {
    const DAYS: [&str; 7] = [
        "Domenica",
        "Lunedì",
        "Martedì",
        "Mercoledì",
        "Giovedì",
        "Venerdì",
        "Sabato",
    ];
    const MONTHS: [&str; 12] = [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ];
    format!(
        "{} {day} {}",
        DAYS[(day_of_week as usize) % 7],
        MONTHS[(month as usize).clamp(1, 12) - 1]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn italian_formats() {
        assert_eq!(comma(4.149, 2), "4,15");
        assert_eq!(rate(12_700.0), ("12,4".to_string(), "MB/s"));
        assert_eq!(rate(640.4), ("640".to_string(), "KB/s"));
        assert_eq!(italian_date(6, 12, 12), "Sabato 12 dicembre");
        assert_eq!(mm_ss(244.9), "4:04");
    }
}
