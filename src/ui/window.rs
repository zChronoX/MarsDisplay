use crate::autostart;
use crate::config::{AppConfig, BackendKind, Orientation, ThemePreset};
use crate::display::DisplayStatus;
use crate::render::glass::{
    draw_ambient_background, draw_circle, draw_glass_card, draw_pill, draw_progress_bar,
    draw_rounded_rgba_image, draw_traffic_light, TrafficLightKind,
};
use crate::render::text::{FontWeight, TextRenderer};
use crate::render::theme::{GlassTheme, Rgba};
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::TelemetrySnapshot;
use std::path::Path;

pub const DEFAULT_LOGICAL_W: u32 = 1080;
pub const DEFAULT_LOGICAL_H: u32 = 840;
pub const MIN_LOGICAL_W: u32 = 880;
pub const MIN_LOGICAL_H: u32 = 700;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    MinimizeToTray,
    MinimizeWindow,
    ToggleMaximize,
    SetTheme(ThemePreset),
    PickBackground,
    ClearBackground,
    SetBgDim(u8),
    FocusCityInput,
    ApplyWeatherCity,
    SetBackend(BackendKind),
    SetFps(u32),
    SetOrientation(Orientation),
    SetJpegQuality(u8),
    ReconnectUsb,
    SavePng,
    ToggleShowFans,
    ToggleAutostart,
    ToggleStartMinimized,
    ElevateAdmin,
    OpenConfigFile,
    QuitApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderKind {
    BgDim,
    JpegQuality,
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: UiAction,
    pub slider: Option<SliderKind>,
}

impl HitTarget {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PreviewRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

pub struct WindowRenderOut {
    pub hits: Vec<HitTarget>,
    pub preview_rect: PreviewRect,
}

pub struct DesktopUiState<'a> {
    pub cfg: &'a AppConfig,
    pub tele: &'a TelemetrySnapshot,
    pub weather: &'a WeatherSnapshot,
    pub disp: &'a DisplayStatus,
    pub preview_rgba: &'a [u8],
    pub preview_w: u32,
    pub preview_h: u32,
    pub paused: bool,
    pub is_maximized: bool,
    pub hover_pos: Option<(f32, f32)>,
    pub city_draft: &'a str,
    pub city_focused: bool,
    pub notice: Option<&'a str>,
}

pub fn render_desktop_window(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    text: &mut TextRenderer,
    state: &DesktopUiState<'_>,
) -> WindowRenderOut {
    let mut hits = Vec::with_capacity(34);
    let theme = GlassTheme::from_config(state.cfg);
    draw_ambient_background(pixmap, &theme, None);

    let w = (pixmap.width() as f32).max(MIN_LOGICAL_W as f32);
    let h = (pixmap.height() as f32).max(MIN_LOGICAL_H as f32);

    // -----------------------------------------------------------------------
    // Titlebar (y = 0..56): Logo & Status on LEFT, Apple Traffic Lights on RIGHT
    // -----------------------------------------------------------------------
    draw_pill(
        pixmap,
        22.0,
        15.0,
        26.0,
        26.0,
        theme.accent.with_alpha(if theme.is_light { 36 } else { 52 }),
        theme.pill_border,
    );
    draw_circle(pixmap, 35.0, 28.0, 5.0, theme.accent);

    text.draw_text(
        pixmap,
        FontWeight::Bold,
        15.5,
        58.0,
        18.0,
        theme.text_primary,
        "MarsDisplay",
    );

    let status_txt = if state.paused {
        "In pausa".to_string()
    } else if state.disp.connected && state.disp.tx_fps > 0.5 {
        format!("{} · {:.0} FPS", state.disp.label, state.disp.tx_fps)
    } else {
        state.disp.label.clone()
    };
    let status_w =
        (text.measure_width(FontWeight::Regular, 12.0, &status_txt) + 34.0).clamp(140.0, 340.0);
    let status_x = 170.0;
    draw_pill(
        pixmap,
        status_x,
        15.0,
        status_w,
        26.0,
        theme.pill_fill,
        theme.pill_border,
    );
    let dot_col = if state.paused {
        theme.warning
    } else if state.disp.connected {
        theme.success
    } else {
        theme.accent
    };
    draw_circle(pixmap, status_x + 13.0, 28.0, 3.8, dot_col);
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        status_x + 24.0,
        20.5,
        theme.text_secondary,
        &status_txt,
        status_x + 24.0,
        status_x + status_w - 10.0,
    );

    if let Some(msg) = state.notice {
        text.draw_text_clipped(
            pixmap,
            FontWeight::Regular,
            12.0,
            status_x + status_w + 14.0,
            20.5,
            theme.accent,
            msg,
            status_x + status_w + 14.0,
            w - 106.0,
        );
    }

    // Apple Traffic Lights on TOP-RIGHT: Yellow (Minimize), Green (Maximize), Red (Close to Tray)
    let tl_cy = 28.0;
    let tl_r = 7.0;
    let tl_group_hover = is_hovered(state.hover_pos, w - 92.0, 14.0, 76.0, 28.0);
    let tl_defs = [
        (w - 76.0, TrafficLightKind::Minimize, UiAction::MinimizeWindow),
        (
            w - 54.0,
            TrafficLightKind::Maximize {
                is_maximized: state.is_maximized,
            },
            UiAction::ToggleMaximize,
        ),
        (w - 32.0, TrafficLightKind::Close, UiAction::MinimizeToTray),
    ];
    for (cx, kind, action) in tl_defs {
        draw_traffic_light(pixmap, cx, tl_cy, tl_r, kind, tl_group_hover);
        hits.push(HitTarget {
            x: cx - 10.0,
            y: tl_cy - 10.0,
            w: 20.0,
            h: 20.0,
            action,
            slider: None,
        });
    }

    // -----------------------------------------------------------------------
    // Responsive Two-Column Layout (y = 62 .. h - 22)
    // -----------------------------------------------------------------------
    let pad = 22.0;
    let top_y = 62.0;
    let col_gap = 20.0;
    let content_h = (h - top_y - 22.0).max(600.0);

    let aspect = (state.cfg.width.max(1) as f32) / (state.cfg.height.max(1) as f32);
    let min_right_w = 520.0;
    let max_left_w = (w - pad * 2.0 - col_gap - min_right_w).max(260.0);
    let max_pv_w = (max_left_w - 52.0).max(190.0);
    let max_pv_h = (content_h - 62.0).max(400.0).min(960.0);

    let mut pv_h = max_pv_h;
    let mut pv_w = pv_h * aspect;
    if pv_w > max_pv_w {
        pv_w = max_pv_w;
        pv_h = pv_w / aspect;
    }

    let left_w = (pv_w + 56.0).max(270.0).min(max_left_w);
    let left_h = content_h;
    draw_glass_card(pixmap, pad, top_y, left_w, left_h, 26.0, &theme, false);

    let pv_x = pad + (left_w - pv_w) * 0.5;
    let pv_y = top_y + ((left_h - 34.0 - pv_h) * 0.5).max(16.0);
    let bezel_r = (pv_w * 0.085).clamp(14.0, 26.0);

    draw_glass_card(
        pixmap,
        pv_x - 4.0,
        pv_y - 4.0,
        pv_w + 8.0,
        pv_h + 8.0,
        bezel_r + 2.0,
        &theme,
        true,
    );
    draw_rounded_rgba_image(
        pixmap,
        pv_x,
        pv_y,
        pv_w,
        pv_h,
        bezel_r,
        state.preview_w,
        state.preview_h,
        state.preview_rgba,
    );

    let pv_caption = format!(
        "{}×{} · {} FPS · {} · scala {:.0}%",
        state.cfg.width,
        state.cfg.height,
        state.cfg.fps,
        state.cfg.orientation.label(),
        (pv_h / state.cfg.height.max(1) as f32) * 100.0
    );
    text.draw_text_centered(
        pixmap,
        FontWeight::Regular,
        12.5,
        pad + left_w * 0.5,
        pv_y + pv_h + 14.0,
        theme.text_muted,
        &pv_caption,
    );

    let preview_rect = PreviewRect {
        x: pv_x,
        y: pv_y,
        w: pv_w,
        h: pv_h,
        radius: bezel_r,
    };

    // -----------------------------------------------------------------------
    // Right Column: 3 Refined Settings Glass Cards
    // -----------------------------------------------------------------------
    let rx = pad + left_w + col_gap;
    let rw = (w - rx - pad).max(min_right_w);
    let card_gap = 14.0;
    let extra_h = (content_h - 616.0).max(0.0);

    let c1_h = 178.0 + extra_h * 0.25;
    let c2_h = 262.0 + extra_h * 0.45;
    let c3_h = (content_h - c1_h - c2_h - card_gap * 2.0).max(166.0);

    // -----------------------------------------------------------------------
    // Card 1: Tema & Sfondo
    // -----------------------------------------------------------------------
    let c1_y = top_y;
    draw_glass_card(pixmap, rx, c1_y, rw, c1_h, 24.0, &theme, false);

    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        rx + 20.0,
        c1_y + 16.0,
        theme.text_muted,
        "TEMA LIQUID GLASS",
    );

    let themes = [
        (ThemePreset::FrostLight, "Frost Light", Rgba::rgb(225, 237, 253)),
        (ThemePreset::MidnightGlass, "Midnight", Rgba::rgb(17, 48, 108)),
        (ThemePreset::BurgundyGlass, "Burgundy", Rgba::rgb(122, 18, 52)),
        (ThemePreset::EmeraldGlass, "Emerald", Rgba::rgb(12, 108, 84)),
    ];
    let th_w = (rw - 40.0 - 24.0) / 4.0;
    let th_y = c1_y + 38.0;
    for (i, (t, label, swatch)) in themes.iter().enumerate() {
        let bx = rx + 20.0 + i as f32 * (th_w + 8.0);
        draw_theme_pill(
            pixmap,
            text,
            &theme,
            bx,
            th_y,
            th_w,
            34.0,
            label,
            *swatch,
            state.cfg.theme == *t,
            state.hover_pos,
        );
        hits.push(HitTarget {
            x: bx,
            y: th_y,
            w: th_w,
            h: 34.0,
            action: UiAction::SetTheme(*t),
            slider: None,
        });
    }

    // Custom Background + GIF row
    let bg_lbl_y = c1_y + (c1_h * 0.49).max(86.0);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        rx + 20.0,
        bg_lbl_y,
        theme.text_muted,
        "SFONDO PERSONALIZZATO (IMG / GIF)",
    );

    let bg_name = state
        .cfg
        .background_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
        .unwrap_or("Sfondo tema");
    text.draw_text_right(
        pixmap,
        FontWeight::Regular,
        11.5,
        rx + rw - 20.0,
        bg_lbl_y,
        theme.text_secondary,
        bg_name,
    );

    let bg_row_y = bg_lbl_y + 22.0;
    let pick_w = 150.0;
    let clear_w = 88.0;
    draw_action_pill(
        pixmap,
        text,
        &theme,
        rx + 20.0,
        bg_row_y,
        pick_w,
        32.0,
        "Scegli IMG / GIF",
        false,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 20.0,
        y: bg_row_y,
        w: pick_w,
        h: 32.0,
        action: UiAction::PickBackground,
        slider: None,
    });

    draw_action_pill(
        pixmap,
        text,
        &theme,
        rx + 28.0 + pick_w,
        bg_row_y,
        clear_w,
        32.0,
        "Ripristina",
        false,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 28.0 + pick_w,
        y: bg_row_y,
        w: clear_w,
        h: 32.0,
        action: UiAction::ClearBackground,
        slider: None,
    });

    // Background dim slider
    let dim_x = rx + 28.0 + pick_w + clear_w + 16.0;
    let dim_w = (rx + rw - 20.0 - dim_x).max(120.0);
    let dim_lbl = format!("Velo {}%", state.cfg.background_dim);
    text.draw_text(
        pixmap,
        FontWeight::Regular,
        11.5,
        dim_x,
        bg_row_y + 1.0,
        theme.text_muted,
        &dim_lbl,
    );
    let dim_frac = (state.cfg.background_dim.clamp(0, 80) as f32) / 80.0;
    draw_progress_bar(
        pixmap,
        dim_x,
        bg_row_y + 20.0,
        dim_w,
        6.5,
        dim_frac,
        theme.track_bg,
        theme.accent,
        true,
    );
    hits.push(HitTarget {
        x: dim_x - 8.0,
        y: bg_row_y + 10.0,
        w: dim_w + 16.0,
        h: 24.0,
        action: UiAction::SetBgDim(state.cfg.background_dim),
        slider: Some(SliderKind::BgDim),
    });

    // -----------------------------------------------------------------------
    // Card 2: Meteo, Display & Hardware
    // -----------------------------------------------------------------------
    let c2_y = c1_y + c1_h + card_gap;
    draw_glass_card(pixmap, rx, c2_y, rw, c2_h, 24.0, &theme, false);

    // Row 1: Weather city input + Apply + live summary
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        rx + 20.0,
        c2_y + 16.0,
        theme.text_muted,
        "LOCALITÀ METEO",
    );
    let w_info = match state.weather.temp_c {
        Some(t) => format!(
            "{} · {:.0}° {} (↓{:.0}° ↑{:.0}°)",
            state.weather.city,
            t,
            state.weather.condition,
            state.weather.min_c.unwrap_or(t),
            state.weather.max_c.unwrap_or(t)
        ),
        None => format!("{} · {}", state.weather.city, state.weather.condition),
    };
    text.draw_text_right(
        pixmap,
        FontWeight::Regular,
        11.5,
        rx + rw - 20.0,
        c2_y + 16.0,
        theme.text_secondary,
        &w_info,
    );

    let city_y = c2_y + 38.0;
    let apply_w = 88.0;
    let city_w = rw - 48.0 - apply_w;
    let city_border = if state.city_focused {
        theme.accent
    } else {
        theme.pill_border
    };
    draw_pill(
        pixmap,
        rx + 20.0,
        city_y,
        city_w,
        32.0,
        theme.pill_fill,
        city_border,
    );
    let shown_city = if state.city_focused {
        format!("{}|", state.city_draft)
    } else if state.city_draft.is_empty() {
        "Scrivi città (es. Milano)...".to_string()
    } else {
        state.city_draft.to_string()
    };
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.5,
        rx + 34.0,
        city_y + 8.0,
        if state.city_draft.is_empty() && !state.city_focused {
            theme.text_muted
        } else {
            theme.text_primary
        },
        &shown_city,
        rx + 34.0,
        rx + 20.0 + city_w - 12.0,
    );
    hits.push(HitTarget {
        x: rx + 20.0,
        y: city_y,
        w: city_w,
        h: 32.0,
        action: UiAction::FocusCityInput,
        slider: None,
    });

    draw_choice_pill(
        pixmap,
        text,
        &theme,
        rx + 28.0 + city_w,
        city_y,
        apply_w,
        32.0,
        "Applica",
        state.city_focused,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 28.0 + city_w,
        y: city_y,
        w: apply_w,
        h: 32.0,
        action: UiAction::ApplyWeatherCity,
        slider: None,
    });

    // Row 2: Controller USB
    let usb_lbl_y = c2_y + (c2_h * 0.31).max(80.0);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        rx + 20.0,
        usb_lbl_y,
        theme.text_muted,
        "CONTROLLER USB",
    );
    let backends = [
        (BackendKind::Auto, "Auto"),
        (BackendKind::HlvmaxSerial, "HLVMAX 33C3"),
        (BackendKind::Ms9132, "MS9132"),
        (BackendKind::PreviewOnly, "Solo Preview"),
    ];
    let bw = (rw - 40.0 - 24.0) / 4.0;
    let bk_y = usb_lbl_y + 21.0;
    for (i, (bk, label)) in backends.iter().enumerate() {
        let bx = rx + 20.0 + i as f32 * (bw + 8.0);
        draw_choice_pill(
            pixmap,
            text,
            &theme,
            bx,
            bk_y,
            bw,
            30.0,
            label,
            state.cfg.backend == *bk,
            state.hover_pos,
        );
        hits.push(HitTarget {
            x: bx,
            y: bk_y,
            w: bw,
            h: 30.0,
            action: UiAction::SetBackend(*bk),
            slider: None,
        });
    }

    // Row 3: FPS & Orientation
    let r3_lbl_y = c2_y + (c2_h * 0.56).max(142.0);
    let r3_btn_y = r3_lbl_y + 21.0;
    let left_group_w = (rw - 40.0) * 0.40;
    let right_group_x = rx + 20.0 + left_group_w + 18.0;
    let right_group_w = (rx + rw - 20.0) - right_group_x;

    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        rx + 20.0,
        r3_lbl_y,
        theme.text_muted,
        "FREQUENZA (FPS)",
    );
    let fps_opts = [15u32, 30, 60];
    let fw = (left_group_w - 12.0) / 3.0;
    for (i, &fps_val) in fps_opts.iter().enumerate() {
        let bx = rx + 20.0 + i as f32 * (fw + 6.0);
        let lbl = format!("{fps_val}");
        draw_choice_pill(
            pixmap,
            text,
            &theme,
            bx,
            r3_btn_y,
            fw,
            30.0,
            &lbl,
            state.cfg.fps == fps_val,
            state.hover_pos,
        );
        hits.push(HitTarget {
            x: bx,
            y: r3_btn_y,
            w: fw,
            h: 30.0,
            action: UiAction::SetFps(fps_val),
            slider: None,
        });
    }

    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        right_group_x,
        r3_lbl_y,
        theme.text_muted,
        "ORIENTAMENTO",
    );
    let orients = [
        Orientation::Deg0,
        Orientation::Deg90,
        Orientation::Deg180,
        Orientation::Deg270,
    ];
    let ow = (right_group_w - 18.0) / 4.0;
    for (i, &ori) in orients.iter().enumerate() {
        let bx = right_group_x + i as f32 * (ow + 6.0);
        draw_choice_pill(
            pixmap,
            text,
            &theme,
            bx,
            r3_btn_y,
            ow,
            30.0,
            ori.label(),
            state.cfg.orientation == ori,
            state.hover_pos,
        );
        hits.push(HitTarget {
            x: bx,
            y: r3_btn_y,
            w: ow,
            h: 30.0,
            action: UiAction::SetOrientation(ori),
            slider: None,
        });
    }

    // Row 4: JPEG Quality Slider + USB/PNG action buttons
    let q_y = c2_y + (c2_h * 0.74).max(192.0);
    let q_lbl = format!("QUALITÀ JPEG ({}%)", state.cfg.jpeg_quality);
    text.draw_text(
        pixmap,
        FontWeight::Bold,
        11.5,
        rx + 20.0,
        q_y,
        theme.text_muted,
        &q_lbl,
    );
    let sx = rx + 178.0;
    let sw = rw - 198.0;
    let q_frac = (state.cfg.jpeg_quality.clamp(50, 95) - 50) as f32 / 45.0;
    draw_progress_bar(
        pixmap,
        sx,
        q_y + 4.0,
        sw,
        7.0,
        q_frac,
        theme.track_bg,
        theme.accent,
        true,
    );
    hits.push(HitTarget {
        x: sx - 8.0,
        y: q_y - 8.0,
        w: sw + 16.0,
        h: 26.0,
        action: UiAction::SetJpegQuality(state.cfg.jpeg_quality),
        slider: Some(SliderKind::JpegQuality),
    });

    let action_w = (rw - 48.0) * 0.5;
    let ay = c2_y + c2_h - 42.0;
    draw_action_pill(
        pixmap,
        text,
        &theme,
        rx + 20.0,
        ay,
        action_w,
        30.0,
        "Riconnetti USB",
        false,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 20.0,
        y: ay,
        w: action_w,
        h: 30.0,
        action: UiAction::ReconnectUsb,
        slider: None,
    });

    draw_action_pill(
        pixmap,
        text,
        &theme,
        rx + 28.0 + action_w,
        ay,
        action_w,
        30.0,
        "Salva Snapshot PNG",
        false,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 28.0 + action_w,
        y: ay,
        w: action_w,
        h: 30.0,
        action: UiAction::SavePng,
        slider: None,
    });

    // -----------------------------------------------------------------------
    // Card 3: Sistema & Sensori (3 toggles: Mostra Ventole, Avvio Windows, Tray)
    // -----------------------------------------------------------------------
    let c3_y = c2_y + c2_h + card_gap;
    draw_glass_card(pixmap, rx, c3_y, rw, c3_h, 24.0, &theme, false);

    let (hw_txt, hw_dot, hw_clickable) = if state.tele.pawnio_active {
        ("CPU: PawnIO", theme.success, false)
    } else if state.tele.hwinfo_active {
        ("HWiNFO: Attivo", theme.success, false)
    } else if state.tele.cpu_temp_c.is_some() {
        ("Temp CPU: OK", theme.success, false)
    } else if !state.tele.is_elevated {
        ("CPU: Abilita Admin", theme.warning, true)
    } else {
        ("Sensori CPU: N/D", theme.text_muted, false)
    };
    let nv_txt = if state.tele.nvml_active {
        "NVML: Attivo"
    } else {
        "NVML: N/A"
    };
    let ram_txt = format!("RAM App: {:.1} MB", state.tele.app_ram_mb);

    let badge_w = (rw - 56.0) / 3.0;
    let badges = [
        (hw_txt, hw_dot, hw_clickable),
        (
            nv_txt,
            if state.tele.nvml_active {
                theme.success
            } else {
                theme.text_muted
            },
            false,
        ),
        (ram_txt.as_str(), theme.success, false),
    ];
    for (i, (lbl, dot, clickable)) in badges.iter().enumerate() {
        let bx = rx + 20.0 + i as f32 * (badge_w + 8.0);
        let by = c3_y + 14.0;
        let hovered = *clickable && is_hovered(state.hover_pos, bx, by, badge_w, 26.0);
        let border = if hovered {
            theme.accent
        } else if *clickable {
            theme.warning.with_alpha(150)
        } else {
            theme.pill_border
        };
        draw_pill(pixmap, bx, by, badge_w, 26.0, theme.pill_fill, border);
        draw_circle(pixmap, bx + 12.0, by + 13.0, 3.3, *dot);
        text.draw_text_clipped(
            pixmap,
            if *clickable {
                FontWeight::Bold
            } else {
                FontWeight::Regular
            },
            11.5,
            bx + 21.0,
            by + 6.0,
            if *clickable {
                theme.text_primary
            } else {
                theme.text_secondary
            },
            lbl,
            bx + 21.0,
            bx + badge_w - 8.0,
        );
        if *clickable {
            hits.push(HitTarget {
                x: bx,
                y: by,
                w: badge_w,
                h: 26.0,
                action: UiAction::ElevateAdmin,
                slider: None,
            });
        }
    }

    // 3 compact Apple-style switches across the middle row
    let toggle_y = c3_y + (c3_h * 0.38).max(52.0);
    let tog_w = (rw - 64.0) / 3.0;
    let auto_on = state.cfg.autostart || autostart::is_autostart_enabled();

    let toggles = [
        ("Mostra Ventole", state.cfg.show_fans, UiAction::ToggleShowFans),
        ("Avvio Windows", auto_on, UiAction::ToggleAutostart),
        ("Avvia in Tray", state.cfg.start_minimized, UiAction::ToggleStartMinimized),
    ];
    for (i, (label, on, action)) in toggles.iter().enumerate() {
        let tx = rx + 20.0 + i as f32 * (tog_w + 12.0);
        draw_toggle_row(pixmap, text, &theme, tx, toggle_y, tog_w, label, *on);
        hits.push(HitTarget {
            x: tx,
            y: toggle_y - 2.0,
            w: tog_w,
            h: 28.0,
            action: *action,
            slider: None,
        });
    }

    // Footer buttons
    let fy = c3_y + c3_h - 44.0;
    draw_action_pill(
        pixmap,
        text,
        &theme,
        rx + 20.0,
        fy,
        action_w,
        32.0,
        "Apri config.toml",
        false,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 20.0,
        y: fy,
        w: action_w,
        h: 32.0,
        action: UiAction::OpenConfigFile,
        slider: None,
    });

    draw_action_pill(
        pixmap,
        text,
        &theme,
        rx + 28.0 + action_w,
        fy,
        action_w,
        32.0,
        "Esci da MarsDisplay",
        true,
        state.hover_pos,
    );
    hits.push(HitTarget {
        x: rx + 28.0 + action_w,
        y: fy,
        w: action_w,
        h: 32.0,
        action: UiAction::QuitApp,
        slider: None,
    });

    WindowRenderOut { hits, preview_rect }
}

fn is_hovered(hover: Option<(f32, f32)>, x: f32, y: f32, w: f32, h: f32) -> bool {
    hover
        .map(|(hx, hy)| hx >= x && hx <= x + w && hy >= y && hy <= y + h)
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
fn draw_choice_pill(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    selected: bool,
    hover: Option<(f32, f32)>,
) {
    let hov = is_hovered(hover, x, y, w, h);
    let (fill, border, txt_col) = if selected {
        (
            theme.accent.with_alpha(if theme.is_light { 42 } else { 72 }),
            theme.accent.with_alpha(200),
            theme.text_primary,
        )
    } else if hov {
        (theme.card_elevated_top, theme.rim_top, theme.text_primary)
    } else {
        (theme.pill_fill, theme.pill_border, theme.text_secondary)
    };
    draw_pill(pixmap, x, y, w, h, fill, border);
    text.draw_text_centered(
        pixmap,
        if selected {
            FontWeight::Bold
        } else {
            FontWeight::Regular
        },
        12.0,
        x + w * 0.5,
        y + (h - 15.0) * 0.5,
        txt_col,
        label,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_theme_pill(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    swatch: Rgba,
    selected: bool,
    hover: Option<(f32, f32)>,
) {
    let hov = is_hovered(hover, x, y, w, h);
    let (fill, border, txt_col) = if selected {
        (
            theme.accent.with_alpha(if theme.is_light { 42 } else { 72 }),
            theme.accent.with_alpha(200),
            theme.text_primary,
        )
    } else if hov {
        (theme.card_elevated_top, theme.rim_top, theme.text_primary)
    } else {
        (theme.pill_fill, theme.pill_border, theme.text_secondary)
    };
    draw_pill(pixmap, x, y, w, h, fill, border);
    draw_circle(
        pixmap,
        x + 16.0,
        y + h * 0.5,
        7.0,
        theme.rim_top.with_alpha(if theme.is_light { 210 } else { 170 }),
    );
    draw_circle(pixmap, x + 16.0, y + h * 0.5, 5.8, swatch);
    text.draw_text_clipped(
        pixmap,
        if selected {
            FontWeight::Bold
        } else {
            FontWeight::Regular
        },
        12.0,
        x + 28.0,
        y + (h - 15.0) * 0.5,
        txt_col,
        label,
        x + 28.0,
        x + w - 6.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_action_pill(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    subtle_danger: bool,
    hover: Option<(f32, f32)>,
) {
    let hov = is_hovered(hover, x, y, w, h);
    let fill = if hov {
        if subtle_danger {
            Rgba::new(239, 68, 68, 64)
        } else {
            theme.card_elevated_top
        }
    } else {
        theme.pill_fill
    };
    let border = if hov && subtle_danger {
        Rgba::new(248, 113, 113, 180)
    } else {
        theme.pill_border
    };
    draw_pill(pixmap, x, y, w, h, fill, border);
    text.draw_text_centered(
        pixmap,
        FontWeight::Regular,
        12.0,
        x + w * 0.5,
        y + (h - 15.0) * 0.5,
        theme.text_primary,
        label,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    pixmap: &mut tiny_skia::PixmapMut<'_>,
    text: &mut TextRenderer,
    theme: &GlassTheme,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    on: bool,
) {
    text.draw_text_clipped(
        pixmap,
        FontWeight::Regular,
        12.0,
        x,
        y + 4.0,
        theme.text_secondary,
        label,
        x,
        x + w - 42.0,
    );
    let sw = 38.0;
    let sh = 22.0;
    let sx = x + w - sw;
    let track_col = if on { theme.accent } else { theme.track_bg };
    draw_pill(pixmap, sx, y, sw, sh, track_col, theme.pill_border);
    let knob_x = if on { sx + sw - 11.0 } else { sx + 11.0 };
    draw_circle(pixmap, knob_x, y + sh * 0.5, 8.2, Rgba::rgb(255, 255, 255));
}
