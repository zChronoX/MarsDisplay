//! Uscita verso il pannello fisico, in un thread separato.
//!
//! Coda a un posto: se l'USB rallenta, il frame vecchio non ancora inviato viene sostituito dal
//! nuovo (niente ritardo che si accumula). I buffer vengono riciclati: nessuna allocazione da
//! 1,4 MB per frame.

pub mod hlvmax;
pub mod ms9132;

use crate::app::Shared;
use crate::config::{AppConfig, BackendKind};
use crate::display::hlvmax::HlvmaxSerialBackend;
use crate::display::ms9132::Ms9132Backend;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub trait DisplayBackend: Send {
    fn status_text(&self) -> String;
    fn update_runtime_config(&mut self, _cfg: &AppConfig) {}
    fn send_frame(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String>;
    fn disconnect(&mut self);
}

/// Stato del collegamento col pannello; il testo lo sceglie l'interfaccia nella sua lingua.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Link {
    /// Controller impostato su "Solo anteprima"
    PreviewOnly,
    /// Nessun pannello trovato: si riprova
    #[default]
    Waiting,
    /// Pannello perso durante l'invio: si riconnette
    Lost,
    /// Collegato; contiene il nome del dispositivo (es. "HLVMAX (COM4)")
    Connected(String),
}

#[derive(Debug, Clone, Default)]
pub struct DisplayStatus {
    pub link: Link,
    pub tx_fps: f32,
}

#[derive(Default)]
struct Slot {
    frame: Option<(u32, u32, Vec<u8>)>,
    spare: Vec<u8>,
    reconnect: bool,
}

struct Inner {
    slot: Mutex<Slot>,
    cvar: Condvar,
    status: Mutex<DisplayStatus>,
    connected: AtomicBool,
}

#[derive(Clone)]
pub struct DisplayOutputHandle {
    inner: Arc<Inner>,
}

impl DisplayOutputHandle {
    pub fn spawn(shared: Arc<Shared>) -> Self {
        let inner = Arc::new(Inner {
            slot: Mutex::new(Slot::default()),
            cvar: Condvar::new(),
            status: Mutex::new(DisplayStatus::default()),
            connected: AtomicBool::new(false),
        });
        let bg = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("mars-display-tx".to_string())
            .spawn(move || writer_loop(bg, shared))
            .expect("thread USB");
        Self { inner }
    }

    pub fn submit_frame(&self, width: u32, height: u32, rgba: &[u8]) {
        let Ok(mut slot) = self.inner.slot.lock() else {
            return;
        };
        let mut buf = match slot.frame.take() {
            Some((_, _, b)) => b,
            None => std::mem::take(&mut slot.spare),
        };
        buf.clear();
        buf.extend_from_slice(rgba);
        slot.frame = Some((width, height, buf));
        self.inner.cvar.notify_one();
    }

    pub fn request_reconnect(&self) {
        if let Ok(mut slot) = self.inner.slot.lock() {
            slot.reconnect = true;
        }
        self.inner.cvar.notify_one();
    }

    pub fn is_connected(&self) -> bool {
        self.inner.connected.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> DisplayStatus {
        self.inner
            .status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

fn set_status(inner: &Inner, link: Link, tx_fps: f32) {
    inner
        .connected
        .store(matches!(link, Link::Connected(_)), Ordering::Relaxed);
    if let Ok(mut st) = inner.status.lock() {
        *st = DisplayStatus { link, tx_fps };
    }
}

fn writer_loop(inner: Arc<Inner>, shared: Arc<Shared>) {
    let mut backend: Option<Box<dyn DisplayBackend>> = None;
    let mut active_kind = None;
    let mut next_probe = Instant::now();
    let mut probe_interval = Duration::from_secs(2);
    let (mut sent, mut fps_window) = (0u32, Instant::now());

    loop {
        let cfg = shared.cfg.get();
        let reconnect = inner
            .slot
            .lock()
            .map(|mut s| std::mem::take(&mut s.reconnect))
            .unwrap_or(false);
        if reconnect || active_kind != Some(cfg.backend) {
            if let Some(mut b) = backend.take() {
                b.disconnect();
            }
            active_kind = Some(cfg.backend);
            next_probe = Instant::now();
            probe_interval = Duration::from_secs(2);
        }

        if cfg.backend == BackendKind::PreviewOnly {
            set_status(&inner, Link::PreviewOnly, 0.0);
        } else if backend.is_none() && Instant::now() >= next_probe {
            backend = try_open_backend(&cfg);
            match &backend {
                Some(b) => set_status(&inner, Link::Connected(b.status_text()), 0.0),
                None => {
                    // Senza pannello collegato: 2 s, poi sempre più di rado fino a 10 s
                    next_probe = Instant::now() + probe_interval;
                    probe_interval = (probe_interval * 2).min(Duration::from_secs(10));
                    set_status(&inner, Link::Waiting, 0.0);
                }
            }
        }

        // Attende un frame (o un risveglio) per al massimo mezzo secondo
        let frame = {
            let Ok(mut slot) = inner.slot.lock() else {
                return;
            };
            if slot.frame.is_none() && !slot.reconnect {
                slot = match inner.cvar.wait_timeout(slot, Duration::from_millis(500)) {
                    Ok((g, _)) => g,
                    Err(_) => return,
                };
            }
            slot.frame.take()
        };
        let Some((w, h, buf)) = frame else {
            continue;
        };

        if let Some(b) = backend.as_mut() {
            b.update_runtime_config(&cfg);
            match b.send_frame(w, h, &buf) {
                Ok(()) => {
                    sent += 1;
                    let dt = fps_window.elapsed().as_secs_f32();
                    if dt >= 1.0 {
                        let fps = sent as f32 / dt;
                        sent = 0;
                        fps_window = Instant::now();
                        set_status(&inner, Link::Connected(b.status_text()), fps);
                    }
                }
                Err(_) => {
                    b.disconnect();
                    backend = None;
                    next_probe = Instant::now() + Duration::from_secs(1);
                    probe_interval = Duration::from_secs(2);
                    set_status(&inner, Link::Lost, 0.0);
                }
            }
        }
        // Il buffer torna disponibile per il prossimo frame
        if let Ok(mut slot) = inner.slot.lock() {
            if slot.spare.capacity() < buf.capacity() {
                slot.spare = buf;
            }
        }
    }
}

fn open_hlvmax(cfg: &AppConfig) -> Option<Box<dyn DisplayBackend>> {
    HlvmaxSerialBackend::connect(cfg.serial_port.as_deref(), cfg.jpeg_quality)
        .ok()
        .map(|b| Box::new(b) as Box<dyn DisplayBackend>)
}

fn open_ms9132(cfg: &AppConfig) -> Option<Box<dyn DisplayBackend>> {
    Ms9132Backend::connect(
        cfg.ms9132_dll_path.as_deref(),
        cfg.width,
        cfg.height,
        cfg.ms9132_pixfmt,
        cfg.ms9132_vic,
    )
    .ok()
    .map(|b| Box::new(b) as Box<dyn DisplayBackend>)
}

fn try_open_backend(cfg: &AppConfig) -> Option<Box<dyn DisplayBackend>> {
    match cfg.backend {
        BackendKind::PreviewOnly => None,
        BackendKind::HlvmaxSerial => open_hlvmax(cfg),
        BackendKind::Ms9132 => open_ms9132(cfg),
        BackendKind::Auto => open_hlvmax(cfg).or_else(|| open_ms9132(cfg)),
    }
}
