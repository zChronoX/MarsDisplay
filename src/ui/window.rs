//! Finestra delle impostazioni, nello stesso stile del pannello "Telemetria".
//!
//! A sinistra l'anteprima del pannello su un fondo appena più scuro; a destra le impostazioni
//! divise in fasce (titolo maiuscolo spaziato + linea sottile), ogni riga con l'etichetta a
//! sinistra e il controllo a destra. Colori presi da `PanelPalette`: la finestra segue il tema
//! scelto per il pannello. Nessun vetro, gradiente o ombra: linee da 1 px, inchiostro e grigi.

use crate::config::{AppConfig, BackendKind, Orientation, ThemePreset};
use crate::display::{DisplayStatus, Link};
use crate::i18n::Lang;
use crate::render::draw::{
    draw_circle, draw_rounded_rgba_image, fill_rect, round_rect, stroke_line, stroke_round_rect,
};
use crate::render::icons::draw_app_mark;
use crate::render::text::{FontWeight, TextRenderer};
use crate::render::theme::{PanelPalette, Rgba};
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::CpuSensorSource;
use crate::telemetry::TelemetrySnapshot;
use std::path::Path;
use tiny_skia::PixmapMut;

pub const DEFAULT_LOGICAL_W: u32 = 1080;
pub const DEFAULT_LOGICAL_H: u32 = 840;
pub const MIN_LOGICAL_W: u32 = 880;
pub const MIN_LOGICAL_H: u32 = 700;
/// Altezza della barra del titolo: sotto questa quota si trascina la finestra.
pub const TITLEBAR_H: f32 = 48.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    MinimizeToTray,
    MinimizeWindow,
    ToggleMaximize,
    SetTheme(ThemePreset),
    SetLanguage(Lang),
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
    ToggleAutostart,
    ToggleStartMinimized,
    OpenConfigFile,
    QuitApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderKind {
    BgDim,
    JpegQuality,
}

/// Zona cliccabile. Per i cursori la traccia va da `x + 8` a `x + w - 8`.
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
    pub autostart_on: bool,
}

// ------------------------------------------------------------------------------ misure

const CTRL_H: f32 = 32.0;
const RADIUS: f32 = 6.0;
const HEAD_H: f32 = 34.0;
const LABEL_COL: f32 = 136.0;
const BODY: f32 = 13.0;
const SMALL: f32 = 12.5;
const SECTION_LABEL: f32 = 11.0;
const SECTION_TRACKING: f32 = 1.32;
const MAX_RIGHT_W: f32 = 720.0;

/// Colori della finestra: quelli del pannello più tre toni di servizio.
struct Colors {
    bg: Rgba,
    ink: Rgba,
    mute: Rgba,
    track: Rgba,
    line: Rgba,
    hot: Rgba,
    /// Fondo della colonna con l'anteprima
    stage: Rgba,
    /// Fondo dei controlli sotto il mouse
    soft: Rgba,
    /// Fondo del campo di testo
    field: Rgba,
    /// Pallino "funziona"
    ok: Rgba,
}

impl Colors {
    fn for_preset(t: ThemePreset) -> Self {
        let p = PanelPalette::for_preset(t);
        let (stage, soft, field, ok) = match t {
            ThemePreset::Dark => (
                Rgba::rgb(0x0B, 0x0C, 0x0E),
                Rgba::rgb(0x1C, 0x1F, 0x24),
                Rgba::rgb(0x0B, 0x0C, 0x0E),
                Rgba::rgb(0x5F, 0xBF, 0x8A),
            ),
            ThemePreset::Light => (
                Rgba::rgb(0xE6, 0xE8, 0xEC),
                Rgba::rgb(0xE4, 0xE7, 0xEB),
                Rgba::rgb(0xFF, 0xFF, 0xFF),
                Rgba::rgb(0x1D, 0x8A, 0x56),
            ),
        };
        Self {
            bg: p.bg,
            ink: p.ink,
            mute: p.mute,
            track: p.track,
            line: p.line,
            hot: p.hot,
            stage,
            soft,
            field,
            ok,
        }
    }
}

/// Contesto di disegno: superficie, testo, colori, mouse e zone cliccabili raccolte.
struct Ui<'a, 'b> {
    pm: &'a mut PixmapMut<'b>,
    t: &'a mut TextRenderer,
    c: Colors,
    hover: Option<(f32, f32)>,
    hits: Vec<HitTarget>,
}

/// Quota del testo perché stia centrato in verticale in una riga alta `h`.
fn vcenter(y: f32, h: f32, size: f32) -> f32 {
    y + (h - size * 1.25) * 0.5
}

impl Ui<'_, '_> {
    fn hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.hover
            .is_some_and(|(hx, hy)| hx >= x && hx <= x + w && hy >= y && hy <= y + h)
    }

    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, action: UiAction) {
        self.hits.push(HitTarget {
            x,
            y,
            w,
            h,
            action,
            slider: None,
        });
    }

    fn hline(&mut self, x0: f32, x1: f32, y: f32) {
        fill_rect(self.pm, x0, y.floor(), x1 - x0, 1.0, self.c.line);
    }

    fn text(&mut self, w: FontWeight, size: f32, x: f32, y: f32, col: Rgba, s: &str) {
        self.t.draw_text(self.pm, w, size, x, y, col, s);
    }

    fn text_right(&mut self, w: FontWeight, size: f32, x: f32, y: f32, col: Rgba, s: &str) {
        self.t.draw_text_right(self.pm, w, size, x, y, col, s);
    }

    fn text_centered(&mut self, w: FontWeight, size: f32, cx: f32, y: f32, col: Rgba, s: &str) {
        self.t.draw_text_centered(self.pm, w, size, cx, y, col, s);
    }

    fn width(&mut self, w: FontWeight, size: f32, s: &str) -> f32 {
        self.t.measure_width(w, size, s)
    }

    /// Titolo di una fascia, maiuscolo e spaziato come sul pannello, con la linea sotto.
    /// `info` va a destra, in grigio. Restituisce la quota della prima riga.
    fn section(&mut self, x0: f32, x1: f32, y: f32, title: &str, info: Option<&str>) -> f32 {
        self.t.set_tracking(SECTION_TRACKING);
        let mute = self.c.mute;
        self.text(FontWeight::Medium, SECTION_LABEL, x0, y, mute, title);
        self.t.set_tracking(0.0);
        if let Some(info) = info {
            let max_w = (x1 - x0) * 0.6;
            let s = self.t.fit(FontWeight::Regular, SMALL, info, max_w);
            self.text_right(FontWeight::Regular, SMALL, x1, y - 1.0, mute, &s);
        }
        self.hline(x0, x1, y + 22.0);
        y + HEAD_H
    }

    fn row_label(&mut self, x: f32, y: f32, label: &str) {
        let mute = self.c.mute;
        self.text(
            FontWeight::Regular,
            BODY,
            x,
            vcenter(y, CTRL_H, BODY),
            mute,
            label,
        );
    }

    /// Controllo a segmenti: il segmento scelto è pieno d'inchiostro, come gli archi del pannello.
    fn segmented<T: Copy + PartialEq>(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        items: &[(T, &str)],
        current: T,
        action: impl Fn(T) -> UiAction,
    ) {
        // Segmenti uguali se le scritte ci stanno, altrimenti larghi in proporzione alle scritte
        let n = items.len().max(1) as f32;
        let natural: Vec<f32> = items
            .iter()
            .map(|(_, l)| self.width(FontWeight::Medium, SMALL, l) + 20.0)
            .collect();
        let widest = natural.iter().cloned().fold(0.0, f32::max);
        let widths: Vec<f32> = if widest * n <= w {
            vec![w / n; items.len()]
        } else {
            let extra = (w - natural.iter().sum::<f32>()) / n;
            natural.iter().map(|nw| nw + extra).collect()
        };
        let starts: Vec<f32> = widths
            .iter()
            .scan(x, |acc, sw| {
                let s = *acc;
                *acc += sw;
                Some(s)
            })
            .collect();
        let sel_idx = items.iter().position(|(v, _)| *v == current);
        let hov_idx = (0..items.len()).find(|&i| self.hovered(starts[i], y, widths[i], CTRL_H));
        for (i, (v, label)) in items.iter().enumerate() {
            let (sx, seg_w) = (starts[i], widths[i]);
            let selected = sel_idx == Some(i);
            if selected {
                round_rect(self.pm, sx, y, seg_w, CTRL_H, RADIUS, self.c.ink);
            } else if hov_idx == Some(i) {
                round_rect(
                    self.pm,
                    sx + 1.0,
                    y + 1.0,
                    seg_w - 2.0,
                    CTRL_H - 2.0,
                    RADIUS - 1.0,
                    self.c.soft,
                );
            }
            // Separatori solo tra due segmenti non scelti
            if i > 0 && !selected && sel_idx != Some(i - 1) {
                let lx = sx.floor();
                fill_rect(self.pm, lx, y + 8.0, 1.0, CTRL_H - 16.0, self.c.line);
            }
            let (weight, col) = if selected {
                (FontWeight::Medium, self.c.bg)
            } else if hov_idx == Some(i) {
                (FontWeight::Regular, self.c.ink)
            } else {
                (FontWeight::Regular, self.c.mute)
            };
            let fitted = self.t.fit(weight, SMALL, label, seg_w - 12.0);
            self.text_centered(
                weight,
                SMALL,
                sx + seg_w * 0.5,
                vcenter(y, CTRL_H, SMALL),
                col,
                &fitted,
            );
            self.hit(sx, y, seg_w, CTRL_H, action(*v));
        }
        stroke_round_rect(self.pm, x, y, w, CTRL_H, RADIUS, self.c.line);
    }

    /// Pulsante a contorno. `danger`: al passaggio del mouse diventa arancione.
    fn button(&mut self, x: f32, y: f32, w: f32, label: &str, action: UiAction, danger: bool) {
        let hov = self.hovered(x, y, w, CTRL_H);
        let (border, col) = match (hov, danger) {
            (true, true) => (self.c.hot, self.c.hot),
            (true, false) => (self.c.mute, self.c.ink),
            _ => (self.c.line, self.c.ink),
        };
        if hov {
            round_rect(self.pm, x, y, w, CTRL_H, RADIUS, self.c.soft);
        }
        stroke_round_rect(self.pm, x, y, w, CTRL_H, RADIUS, border);
        self.text_centered(
            FontWeight::Regular,
            SMALL,
            x + w * 0.5,
            vcenter(y, CTRL_H, SMALL),
            col,
            label,
        );
        self.hit(x, y, w, CTRL_H, action);
    }

    fn button_w(&mut self, label: &str) -> f32 {
        (self.width(FontWeight::Regular, SMALL, label) + 32.0).max(88.0)
    }

    /// Cursore: traccia da 4 px come le barre del pannello, valore a destra.
    #[allow(clippy::too_many_arguments)]
    fn slider(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        frac: f32,
        value: &str,
        kind: SliderKind,
        action: UiAction,
    ) {
        let value_w = 52.0;
        let tw = (w - value_w).max(60.0);
        let cy = y + CTRL_H * 0.5;
        let frac = frac.clamp(0.0, 1.0);
        round_rect(self.pm, x, cy - 2.0, tw, 4.0, 2.0, self.c.track);
        if frac > 0.0 {
            round_rect(
                self.pm,
                x,
                cy - 2.0,
                (tw * frac).max(4.0),
                4.0,
                2.0,
                self.c.ink,
            );
        }
        let hov = self.hovered(x - 8.0, y, tw + 16.0, CTRL_H);
        let kx = x + tw * frac;
        if hov {
            draw_circle(self.pm, kx, cy, 11.0, self.c.ink.with_alpha(40));
        }
        draw_circle(self.pm, kx, cy, 7.0, self.c.ink);
        let ink = self.c.ink;
        self.text_right(
            FontWeight::Regular,
            BODY,
            x + w,
            vcenter(y, CTRL_H, BODY),
            ink,
            value,
        );
        self.hits.push(HitTarget {
            x: x - 8.0,
            y,
            w: tw + 16.0,
            h: CTRL_H,
            action,
            slider: Some(kind),
        });
    }

    /// Interruttore con etichetta a destra; tutta la coppia è cliccabile.
    fn toggle(&mut self, x: f32, y: f32, label: &str, on: bool, action: UiAction) -> f32 {
        let (sw, sh) = (34.0, 20.0);
        let sy = y + (CTRL_H - sh) * 0.5;
        let label_w = self.width(FontWeight::Regular, BODY, label);
        let total = sw + 10.0 + label_w;
        let hov = self.hovered(x, y, total, CTRL_H);
        let (track, knob, kx) = if on {
            (self.c.ink, self.c.bg, x + sw - sh * 0.5)
        } else {
            (
                if hov { self.c.line } else { self.c.track },
                self.c.mute,
                x + sh * 0.5,
            )
        };
        round_rect(self.pm, x, sy, sw, sh, sh * 0.5, track);
        draw_circle(self.pm, kx, sy + sh * 0.5, 7.0, knob);
        let col = if on || hov { self.c.ink } else { self.c.mute };
        self.text(
            FontWeight::Regular,
            BODY,
            x + sw + 10.0,
            vcenter(y, CTRL_H, BODY),
            col,
            label,
        );
        self.hit(x, y, total, CTRL_H, action);
        total
    }

    /// Pallino colorato + testo; restituisce la larghezza occupata.
    fn status(&mut self, x: f32, y: f32, h: f32, dot: Rgba, label: &str, col: Rgba) -> f32 {
        draw_circle(self.pm, x + 3.5, y + h * 0.5, 3.5, dot);
        self.text(
            FontWeight::Regular,
            SMALL,
            x + 13.0,
            vcenter(y, h, SMALL),
            col,
            label,
        );
        13.0 + self.width(FontWeight::Regular, SMALL, label)
    }
}

// ----------------------------------------------------------------------------- finestra

pub fn render_desktop_window(
    pixmap: &mut PixmapMut<'_>,
    text: &mut TextRenderer,
    state: &DesktopUiState<'_>,
) -> WindowRenderOut {
    let w = (pixmap.width() as f32).max(MIN_LOGICAL_W as f32);
    let h = (pixmap.height() as f32).max(MIN_LOGICAL_H as f32);
    let lang = state.cfg.lang();
    let tr = lang.tr();
    let mut ui = Ui {
        pm: pixmap,
        t: text,
        c: Colors::for_preset(state.cfg.theme),
        hover: state.hover_pos,
        hits: Vec::with_capacity(40),
    };
    ui.pm.fill(ui.c.bg.to_skia());

    // Colonna dell'anteprima: altezza piena, larghezza secondo le proporzioni del pannello
    let aspect = state.cfg.width.max(1) as f32 / state.cfg.height.max(1) as f32;
    let max_pv_h = h - TITLEBAR_H - 28.0 - 44.0;
    let max_pv_w = (w - 560.0 - 64.0).max(200.0);
    let (mut pv_w, mut pv_h) = (max_pv_h * aspect, max_pv_h);
    if pv_w > max_pv_w {
        pv_w = max_pv_w;
        pv_h = pv_w / aspect;
    }
    let left_w = (pv_w + 64.0).max(280.0).round();
    fill_rect(ui.pm, 0.0, TITLEBAR_H, left_w, h - TITLEBAR_H, ui.c.stage);
    fill_rect(ui.pm, left_w, TITLEBAR_H, 1.0, h - TITLEBAR_H, ui.c.line);

    let preview_rect = draw_preview(&mut ui, state, left_w, pv_w, pv_h);
    draw_titlebar(&mut ui, state, w);

    // Colonna delle impostazioni
    let x0 = left_w + 40.0;
    let x1 = (w - 40.0).min(x0 + MAX_RIGHT_W);
    let footer_y = h - 24.0 - CTRL_H;
    let top = TITLEBAR_H + 28.0;

    // Spaziatura verticale: 10 righe in 4 fasce; si stringe se la finestra è bassa
    let (rows, inner_gaps, section_gaps) = (10.0f32, 6.0f32, 3.0f32);
    let avail = footer_y - 28.0 - top;
    let base = 4.0 * HEAD_H + rows * CTRL_H;
    let gap = ((avail - base - section_gaps * 18.0) / inner_gaps).clamp(4.0, 16.0);
    let pitch = CTRL_H + gap;
    let section_gap = (gap * 2.5).max(18.0);
    let cx = x0 + LABEL_COL;
    let cw = x1 - cx;

    // --- Pannello
    let mut y = ui.section(x0, x1, top, tr.sec_panel, None);
    // Tema e lingua sulla stessa riga: due controlli a metà larghezza
    ui.row_label(x0, y, tr.theme);
    let lang_lbl_w = ui.width(FontWeight::Regular, BODY, tr.language);
    let half = (cw - 24.0 - lang_lbl_w - 14.0) * 0.5;
    ui.segmented(
        cx,
        y,
        half,
        &[(ThemePreset::Dark, tr.dark), (ThemePreset::Light, tr.light)],
        state.cfg.theme,
        UiAction::SetTheme,
    );
    let lx = cx + half + 24.0;
    let mute = ui.c.mute;
    ui.text(
        FontWeight::Regular,
        BODY,
        lx,
        vcenter(y, CTRL_H, BODY),
        mute,
        tr.language,
    );
    ui.segmented(
        x1 - half,
        y,
        half,
        &[(Lang::It, "Italiano"), (Lang::En, "English")],
        lang,
        UiAction::SetLanguage,
    );
    y += pitch;
    ui.row_label(x0, y, tr.orientation);
    let orients: Vec<(Orientation, &str)> = [
        Orientation::Deg0,
        Orientation::Deg90,
        Orientation::Deg180,
        Orientation::Deg270,
    ]
    .iter()
    .map(|o| (*o, o.label()))
    .collect();
    ui.segmented(
        cx,
        y,
        cw,
        &orients,
        state.cfg.orientation,
        UiAction::SetOrientation,
    );
    y += pitch;

    ui.row_label(x0, y, tr.background);
    let bg_name = state
        .cfg
        .background_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()));
    let pick_w = ui.button_w(tr.choose);
    let clear_w = ui.button_w(tr.remove);
    let name_w = cw - pick_w - clear_w - 20.0;
    let (name, name_col) = match bg_name {
        Some(n) => (ui.t.fit(FontWeight::Regular, BODY, n, name_w), ui.c.ink),
        None => (tr.bg_none.to_string(), ui.c.mute),
    };
    ui.text(
        FontWeight::Regular,
        BODY,
        cx,
        vcenter(y, CTRL_H, BODY),
        name_col,
        &name,
    );
    ui.button(
        x1 - clear_w - pick_w - 8.0,
        y,
        pick_w,
        tr.choose,
        UiAction::PickBackground,
        false,
    );
    ui.button(
        x1 - clear_w,
        y,
        clear_w,
        tr.remove,
        UiAction::ClearBackground,
        false,
    );
    y += pitch;
    ui.row_label(x0, y, tr.dim);
    let dim = state.cfg.background_dim.min(80);
    ui.slider(
        cx + 2.0,
        y,
        cw - 2.0,
        dim as f32 / 80.0,
        &format!("{dim}%"),
        SliderKind::BgDim,
        UiAction::SetBgDim(dim),
    );
    y += CTRL_H + section_gap;

    // --- Meteo
    let wx = state.weather;
    let sky = tr.sky(wx.sky);
    let info = match wx.temp_c {
        Some(t) => format!(
            "{:.0}° · {} · {:.0}° / {:.0}°",
            t,
            sky,
            wx.min_c.unwrap_or(t),
            wx.max_c.unwrap_or(t)
        ),
        None => sky.to_string(),
    };
    y = ui.section(x0, x1, y, tr.sec_weather, Some(&info));
    ui.row_label(x0, y, tr.location);
    let apply_w = ui.button_w(tr.apply);
    let field_w = cw - apply_w - 8.0;
    draw_field(
        &mut ui,
        cx,
        y,
        field_w,
        state.city_draft,
        state.city_focused,
        tr.city_hint,
    );
    ui.button(
        x1 - apply_w,
        y,
        apply_w,
        tr.apply,
        UiAction::ApplyWeatherCity,
        false,
    );
    y += CTRL_H + section_gap;

    // --- Collegamento
    y = ui.section(x0, x1, y, tr.sec_link, None);
    ui.row_label(x0, y, tr.controller);
    ui.segmented(
        cx,
        y,
        cw,
        &[
            (BackendKind::Auto, "Auto"),
            (BackendKind::HlvmaxSerial, "HLVMAX"),
            (BackendKind::Ms9132, "MS9132"),
            (BackendKind::PreviewOnly, tr.preview_only),
        ],
        state.cfg.backend,
        UiAction::SetBackend,
    );
    y += pitch;
    ui.row_label(x0, y, tr.animations);
    ui.segmented(
        cx,
        y,
        cw,
        &[(15u32, "15 fps"), (30, "30 fps"), (60, "60 fps")],
        state.cfg.fps,
        UiAction::SetFps,
    );
    y += pitch;
    ui.row_label(x0, y, tr.jpeg);
    let q = state.cfg.jpeg_quality.clamp(50, 95);
    ui.slider(
        cx + 2.0,
        y,
        cw - 2.0,
        (q - 50) as f32 / 45.0,
        &format!("{q}%"),
        SliderKind::JpegQuality,
        UiAction::SetJpegQuality(q),
    );
    y += CTRL_H + section_gap;

    // --- Sistema
    y = ui.section(x0, x1, y, tr.sec_system, None);
    ui.row_label(x0, y, tr.sensors);
    let (cpu_txt, cpu_dot) = match state.tele.cpu_source {
        CpuSensorSource::Afterburner => ("CPU · MSI Afterburner", ui.c.ok),
        CpuSensorSource::HwInfo => ("CPU · HWiNFO", ui.c.ok),
        CpuSensorSource::None => (tr.cpu_missing, ui.c.hot),
    };
    let (gpu_txt, gpu_dot) = if state.tele.nvml_active {
        ("GPU · NVML", ui.c.ok)
    } else {
        (tr.gpu_missing, ui.c.mute)
    };
    let ink = ui.c.ink;
    let mut sx = cx;
    sx += ui.status(sx, y, CTRL_H, cpu_dot, cpu_txt, ink) + 24.0;
    sx += ui.status(sx, y, CTRL_H, gpu_dot, gpu_txt, ink) + 24.0;
    let ram = format!("{} {:.0} MB", tr.app_ram, state.tele.app_ram_mb);
    if sx + ui.width(FontWeight::Regular, SMALL, &ram) <= x1 {
        let mute = ui.c.mute;
        ui.text(
            FontWeight::Regular,
            SMALL,
            sx,
            vcenter(y, CTRL_H, SMALL),
            mute,
            &ram,
        );
    }
    y += pitch;
    ui.row_label(x0, y, tr.startup);
    let tw = ui.toggle(
        cx,
        y,
        tr.with_windows,
        state.autostart_on,
        UiAction::ToggleAutostart,
    );
    ui.toggle(
        cx + tw + 32.0,
        y,
        tr.to_tray,
        state.cfg.start_minimized,
        UiAction::ToggleStartMinimized,
    );

    // --- Azioni in fondo
    ui.hline(x0, x1, footer_y - 20.0);
    let mut bx = x0;
    for (label, action) in [
        (tr.reconnect, UiAction::ReconnectUsb),
        (tr.save_png, UiAction::SavePng),
        (tr.open_config, UiAction::OpenConfigFile),
    ] {
        let bw = ui.button_w(label);
        ui.button(bx, footer_y, bw, label, action, false);
        bx += bw + 8.0;
    }
    let quit_w = ui.button_w(tr.quit);
    ui.button(
        x1 - quit_w,
        footer_y,
        quit_w,
        tr.quit,
        UiAction::QuitApp,
        true,
    );

    WindowRenderOut {
        hits: ui.hits,
        preview_rect,
    }
}

fn draw_preview(
    ui: &mut Ui<'_, '_>,
    state: &DesktopUiState<'_>,
    left_w: f32,
    pv_w: f32,
    pv_h: f32,
) -> PreviewRect {
    let pv_x = ((left_w - pv_w) * 0.5).round();
    let pv_y = TITLEBAR_H + 28.0;
    let radius = 4.0;
    draw_rounded_rgba_image(
        ui.pm,
        pv_x,
        pv_y,
        pv_w,
        pv_h,
        radius,
        state.preview_w,
        state.preview_h,
        state.preview_rgba,
    );
    stroke_round_rect(
        ui.pm,
        pv_x - 1.0,
        pv_y - 1.0,
        pv_w + 2.0,
        pv_h + 2.0,
        radius + 1.0,
        ui.c.line,
    );

    let tr = state.cfg.lang().tr();
    let mut caption = format!(
        "{} × {} · {} {:.0}%",
        state.cfg.width,
        state.cfg.height,
        tr.preview_at,
        pv_h / state.cfg.height.max(1) as f32 * 100.0
    );
    if state.cfg.orientation != Orientation::Deg0 {
        caption.push_str(&format!(
            " · {} {}",
            tr.rotated,
            state.cfg.orientation.label()
        ));
    }
    let mute = ui.c.mute;
    ui.text_centered(
        FontWeight::Regular,
        12.0,
        left_w * 0.5,
        pv_y + pv_h + 14.0,
        mute,
        &caption,
    );

    PreviewRect {
        x: pv_x,
        y: pv_y,
        w: pv_w,
        h: pv_h,
        radius,
    }
}

fn draw_titlebar(ui: &mut Ui<'_, '_>, state: &DesktopUiState<'_>, w: f32) {
    let mid = TITLEBAR_H * 0.5;
    let (track, ink, mute) = (ui.c.track, ui.c.ink, ui.c.mute);
    draw_app_mark(ui.pm, 28.0, mid + 1.0, 7.5, 2.4, track, ink);
    ui.text(
        FontWeight::Medium,
        14.0,
        46.0,
        vcenter(0.0, TITLEBAR_H, 14.0),
        ink,
        "MarsDisplay",
    );
    let mut x = 46.0 + ui.width(FontWeight::Medium, 14.0, "MarsDisplay") + 22.0;

    let tr = state.cfg.lang().tr();
    let (status, dot) = if state.paused {
        (tr.paused.to_string(), ui.c.hot)
    } else {
        match &state.disp.link {
            Link::Connected(name) if state.disp.tx_fps > 0.5 => {
                (format!("{name} · {:.0} FPS", state.disp.tx_fps), ui.c.ok)
            }
            Link::Connected(name) => (name.clone(), ui.c.ok),
            Link::PreviewOnly => (tr.preview_only.to_string(), mute),
            Link::Waiting => (tr.usb_waiting.to_string(), mute),
            Link::Lost => (tr.usb_lost.to_string(), ui.c.hot),
        }
    };
    x += ui.status(x, 0.0, TITLEBAR_H, dot, &status, mute) + 22.0;

    if let Some(msg) = state.notice {
        let max_w = (w - 3.0 * 46.0 - 16.0 - x).max(0.0);
        let msg = ui.t.fit(FontWeight::Regular, SMALL, msg, max_w);
        ui.text(
            FontWeight::Regular,
            SMALL,
            x,
            vcenter(0.0, TITLEBAR_H, SMALL),
            ink,
            &msg,
        );
    }

    // Pulsanti della finestra alla maniera di Windows: riduci, ingrandisci, chiudi nella tray
    let bw = 46.0;
    let buttons = [
        (w - bw * 3.0, UiAction::MinimizeWindow),
        (w - bw * 2.0, UiAction::ToggleMaximize),
        (w - bw, UiAction::MinimizeToTray),
    ];
    for (bx, action) in buttons {
        let hov = ui.hovered(bx, 0.0, bw, TITLEBAR_H);
        let close = action == UiAction::MinimizeToTray;
        let glyph = match (hov, close) {
            (true, true) => {
                fill_rect(ui.pm, bx, 0.0, bw, TITLEBAR_H, Rgba::rgb(0xC4, 0x2B, 0x1C));
                Rgba::rgb(0xFF, 0xFF, 0xFF)
            }
            (true, false) => {
                fill_rect(ui.pm, bx, 0.0, bw, TITLEBAR_H, ui.c.soft);
                ink
            }
            _ => mute,
        };
        let (gx, gy) = (bx + bw * 0.5, mid);
        match action {
            UiAction::MinimizeWindow => {
                fill_rect(ui.pm, gx - 5.0, gy.floor(), 10.0, 1.0, glyph);
            }
            UiAction::ToggleMaximize if state.is_maximized => {
                stroke_round_rect(ui.pm, gx - 5.0, gy - 3.0, 8.0, 8.0, 1.0, glyph);
                fill_rect(ui.pm, gx - 3.0, gy - 5.0, 8.0, 1.0, glyph);
                fill_rect(ui.pm, gx + 4.0, gy - 5.0, 1.0, 8.0, glyph);
            }
            UiAction::ToggleMaximize => {
                stroke_round_rect(ui.pm, gx - 5.0, gy - 5.0, 10.0, 10.0, 1.0, glyph);
            }
            _ => {
                stroke_line(ui.pm, gx - 5.0, gy - 5.0, gx + 5.0, gy + 5.0, 1.1, glyph);
                stroke_line(ui.pm, gx + 5.0, gy - 5.0, gx - 5.0, gy + 5.0, 1.1, glyph);
            }
        }
        ui.hit(bx, 0.0, bw, TITLEBAR_H, action);
    }

    ui.hline(0.0, w, TITLEBAR_H - 1.0);
}

/// Campo di testo della località, con cursore quando è attivo.
fn draw_field(ui: &mut Ui<'_, '_>, x: f32, y: f32, w: f32, draft: &str, focused: bool, hint: &str) {
    let hov = ui.hovered(x, y, w, CTRL_H);
    round_rect(ui.pm, x, y, w, CTRL_H, RADIUS, ui.c.field);
    let border = if focused {
        ui.c.ink
    } else if hov {
        ui.c.mute
    } else {
        ui.c.line
    };
    stroke_round_rect(ui.pm, x, y, w, CTRL_H, RADIUS, border);
    let tx = x + 12.0;
    let ty = vcenter(y, CTRL_H, BODY);
    let max_w = w - 28.0;
    if draft.is_empty() && !focused {
        let mute = ui.c.mute;
        ui.text(FontWeight::Regular, BODY, tx, ty, mute, hint);
    } else {
        // Se il testo è più lungo del campo si vede la parte finale, dove si sta scrivendo
        let mut shown: &str = draft;
        while ui.width(FontWeight::Regular, BODY, shown) > max_w {
            let mut it = shown.chars();
            it.next();
            shown = it.as_str();
        }
        let ink = ui.c.ink;
        ui.text(FontWeight::Regular, BODY, tx, ty, ink, shown);
        if focused {
            let cx = (tx + ui.width(FontWeight::Regular, BODY, shown) + 1.0).round();
            fill_rect(ui.pm, cx, y + 8.0, 1.0, CTRL_H - 16.0, ink);
        }
    }
    ui.hit(x, y, w, CTRL_H, UiAction::FocusCityInput);
}
