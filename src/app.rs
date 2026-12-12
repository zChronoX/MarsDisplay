//! Stato condiviso tra i thread e ciclo di rendering del pannello.
//!
//! Il pannello viene ridisegnato solo quando qualcosa cambia: telemetria (1 volta al secondo),
//! musica, meteo, impostazioni, oppure un'animazione in corso (GIF di sfondo, titolo lungo che
//! scorre). Prima il frame veniva ridisegnato, copiato e codificato in JPEG 30 volte al secondo
//! anche a schermo fermo.

use crate::config::AppConfig;
use crate::display::DisplayOutputHandle;
use crate::media::MediaSnapshot;
use crate::render::FrameRenderer;
use crate::telemetry::weather::WeatherSnapshot;
use crate::telemetry::{TelemetryCollector, TelemetrySnapshot};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const TELEMETRY_PERIOD: Duration = Duration::from_secs(1);

/// Un valore condiviso con un contatore di versione: chi legge copia solo se è cambiato.
pub struct Versioned<T> {
    value: Mutex<T>,
    version: AtomicU64,
}

impl<T: Clone> Versioned<T> {
    pub fn new(v: T) -> Self {
        Self {
            value: Mutex::new(v),
            version: AtomicU64::new(1),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.value.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> T {
        self.lock().clone()
    }

    pub fn set(&self, v: T) {
        *self.lock() = v;
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// Copia il valore in `dst` se la versione è diversa da `seen`. `true` se è cambiato.
    pub fn sync(&self, seen: &mut u64, dst: &mut T) -> bool {
        let v = self.version();
        if v == *seen {
            return false;
        }
        *dst = self.get();
        *seen = v;
        true
    }
}

/// Frame più recente per l'anteprima della finestra (aggiornato solo con la finestra aperta).
#[derive(Default)]
pub struct Preview {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub tele: TelemetrySnapshot,
    /// Cambia a ogni frame
    pub seq: u64,
    /// Cambia a ogni nuova lettura dei sensori (la finestra ridisegna i suoi valori)
    pub tele_seq: u64,
}

/// Richiesta di salvataggio PNG: percorso e, quando fatto, il risultato.
pub type PngRequest = Option<(PathBuf, Option<Result<(), String>>)>;

pub struct Shared {
    pub cfg: Versioned<AppConfig>,
    pub media: Versioned<MediaSnapshot>,
    pub weather: Versioned<WeatherSnapshot>,
    pub ping_ms: Arc<Mutex<Option<u32>>>,
    pub preview: Mutex<Preview>,
    pub paused: AtomicBool,
    pub ui_open: AtomicBool,
    pub save_png: Mutex<PngRequest>,
    wake: Mutex<Sender<()>>,
}

impl Shared {
    pub fn new(cfg: AppConfig) -> (Arc<Self>, Receiver<()>) {
        let (tx, rx) = channel();
        let weather = WeatherSnapshot {
            city: cfg.weather_city.clone(),
            ..Default::default()
        };
        let me = Arc::new(Self {
            cfg: Versioned::new(cfg),
            media: Versioned::new(MediaSnapshot::default()),
            weather: Versioned::new(weather),
            ping_ms: Arc::new(Mutex::new(None)),
            preview: Mutex::new(Preview::default()),
            paused: AtomicBool::new(false),
            ui_open: AtomicBool::new(false),
            save_png: Mutex::new(None),
            wake: Mutex::new(tx),
        });
        (me, rx)
    }

    /// Sveglia il thread del pannello (impostazioni cambiate, nuovo brano, ecc.).
    pub fn wake(&self) {
        if let Ok(tx) = self.wake.lock() {
            let _ = tx.send(());
        }
    }

    pub fn set_config(&self, cfg: AppConfig) {
        self.cfg.set(cfg);
        self.wake();
    }

    pub fn preview(&self) -> MutexGuard<'_, Preview> {
        self.preview.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub fn spawn_panel_worker(
    shared: Arc<Shared>,
    wake_rx: Receiver<()>,
    display: DisplayOutputHandle,
) {
    std::thread::Builder::new()
        .name("mars-panel".to_string())
        .spawn(move || panel_loop(shared, wake_rx, display))
        .expect("thread del pannello");
}

fn panel_loop(shared: Arc<Shared>, wake_rx: Receiver<()>, display: DisplayOutputHandle) {
    let mut collector = TelemetryCollector::new(Some(Arc::clone(&shared.ping_ms)));
    let mut tele = collector.sample();
    let mut tele_seq = 1u64;
    let mut next_tele = Instant::now() + TELEMETRY_PERIOD;

    let (mut cfg_seen, mut media_seen, mut weather_seen) = (0, 0, 0);
    let mut cfg = shared.cfg.get();
    let mut media = MediaSnapshot::default();
    let mut weather = WeatherSnapshot::default();
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let mut last_sent = Instant::now();
    let mut seq = 0u64;
    let mut dirty = true;
    let mut was_ui_open = false;

    loop {
        let now = Instant::now();
        if now >= next_tele {
            tele = collector.sample();
            tele_seq += 1;
            next_tele = now + TELEMETRY_PERIOD;
            dirty = true;
        }
        dirty |= shared.cfg.sync(&mut cfg_seen, &mut cfg);
        dirty |= shared.media.sync(&mut media_seen, &mut media);
        dirty |= shared.weather.sync(&mut weather_seen, &mut weather);
        let anim_due = renderer.next_animation_in().is_some_and(|d| d.is_zero());
        let paused = shared.paused.load(Ordering::Relaxed);
        let ui_open = shared.ui_open.load(Ordering::Relaxed);
        // Finestra appena aperta: l'anteprima deve comparire subito, non al prossimo secondo
        dirty |= ui_open && !was_ui_open;
        was_ui_open = ui_open;
        let png_requested = shared
            .save_png
            .lock()
            .map(|g| g.as_ref().is_some_and(|(_, r)| r.is_none()))
            .unwrap_or(false);

        // Si disegna solo se qualcuno guarda: il pannello collegato (e non in pausa), la finestra
        // aperta o una richiesta di PNG. In pausa l'anteprima nella finestra resta viva.
        let connected = display.is_connected();
        let needed = (connected && !paused) || ui_open || png_requested;
        if (dirty || anim_due || png_requested) && needed {
            dirty = false;
            seq += 1;
            let (rgba, w, h) = renderer.render_panel(&cfg, &tele, &media, &weather);
            if ui_open {
                let mut p = shared.preview();
                p.rgba.clear();
                p.rgba.extend_from_slice(rgba);
                (p.width, p.height, p.seq) = (w, h, seq);
                if p.tele_seq != tele_seq {
                    p.tele.clone_from(&tele);
                    p.tele_seq = tele_seq;
                }
            }
            if png_requested {
                if let Ok(mut g) = shared.save_png.lock() {
                    if let Some((path, result)) = g.as_mut() {
                        *result = Some(renderer.save_png(path));
                    }
                }
            }
            if connected && !paused {
                let (hw, hw_w, hw_h) = renderer.rotated_for_hardware(cfg.orientation);
                display.submit_frame(hw_w, hw_h, hw);
                last_sent = Instant::now();
            }
        }

        // Il pannello fisico riceve almeno un frame al secondo anche a immagine ferma
        if !paused && display.is_connected() && last_sent.elapsed() >= Duration::from_secs(1) {
            dirty = true;
        }

        // Dorme fino al prossimo evento: telemetria, fotogramma di animazione o risveglio esterno
        let mut timeout = next_tele.saturating_duration_since(Instant::now());
        if let Some(anim) = renderer.next_animation_in().filter(|_| needed) {
            let min_frame = Duration::from_millis(1000 / cfg.fps.clamp(1, 60) as u64);
            timeout = timeout.min(anim.max(min_frame));
        }
        match wake_rx.recv_timeout(timeout) {
            Ok(()) => {
                // Unisce più risvegli ravvicinati in un solo frame
                while wake_rx.try_recv().is_ok() {}
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
