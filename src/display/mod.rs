pub mod hlvmax;
pub mod ms9132;

use crate::config::{AppConfig, BackendKind};
use crate::display::hlvmax::HlvmaxSerialBackend;
use crate::display::ms9132::Ms9132Backend;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub trait DisplayBackend: Send {
    fn status_text(&self) -> String;
    fn is_connected(&self) -> bool;
    fn update_runtime_config(&mut self, _cfg: &AppConfig) {}
    fn send_frame(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String>;
    fn disconnect(&mut self);
}

#[derive(Debug, Clone)]
pub struct PendingFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct DisplayStatus {
    pub connected: bool,
    pub label: String,
    pub tx_fps: f32,
}

impl Default for DisplayStatus {
    fn default() -> Self {
        Self {
            connected: false,
            label: "Anteprima (USB non collegato)".to_string(),
            tx_fps: 0.0,
        }
    }
}

pub struct DisplayOutputHandle {
    slot: Arc<(Mutex<Option<PendingFrame>>, Condvar)>,
    config: Arc<Mutex<AppConfig>>,
    status: Arc<Mutex<DisplayStatus>>,
    reconnect_flag: Arc<Mutex<bool>>,
}

impl DisplayOutputHandle {
    pub fn spawn(config: Arc<Mutex<AppConfig>>) -> Self {
        let slot = Arc::new((Mutex::new(None), Condvar::new()));
        let status = Arc::new(Mutex::new(DisplayStatus::default()));
        let reconnect_flag = Arc::new(Mutex::new(false));

        let slot_bg = Arc::clone(&slot);
        let cfg_bg = Arc::clone(&config);
        let status_bg = Arc::clone(&status);
        let reconn_bg = Arc::clone(&reconnect_flag);

        std::thread::Builder::new()
            .name("mars-display-tx".to_string())
            .spawn(move || {
                writer_loop(slot_bg, cfg_bg, status_bg, reconn_bg);
            })
            .ok();

        Self {
            slot,
            config,
            status,
            reconnect_flag,
        }
    }

    pub fn submit_frame(&self, width: u32, height: u32, rgba: &[u8]) {
        let (lock, cvar) = &*self.slot;
        if let Ok(mut guard) = lock.lock() {
            // Single-slot drop-frame overwrite so USB stalls never queue latency
            *guard = Some(PendingFrame {
                width,
                height,
                rgba: rgba.to_vec(),
            });
            cvar.notify_one();
        }
    }

    pub fn request_reconnect(&self) {
        if let Ok(mut r) = self.reconnect_flag.lock() {
            *r = true;
        }
        let (_, cvar) = &*self.slot;
        cvar.notify_one();
    }

    pub fn clone_handle(&self) -> Self {
        Self {
            slot: Arc::clone(&self.slot),
            config: Arc::clone(&self.config),
            status: Arc::clone(&self.status),
            reconnect_flag: Arc::clone(&self.reconnect_flag),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.status
            .lock()
            .map(|g| g.connected)
            .unwrap_or(false)
    }

    pub fn status(&self) -> DisplayStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn update_config(&self, next: AppConfig) {
        if let Ok(mut g) = self.config.lock() {
            *g = next;
        }
    }
}

fn writer_loop(
    slot: Arc<(Mutex<Option<PendingFrame>>, Condvar)>,
    config: Arc<Mutex<AppConfig>>,
    status: Arc<Mutex<DisplayStatus>>,
    reconnect_flag: Arc<Mutex<bool>>,
) {
    let mut backend: Option<Box<dyn DisplayBackend>> = None;
    let mut active_kind = BackendKind::Auto;
    let mut last_probe = Instant::now() - Duration::from_secs(10);
    let mut fps_counter = 0u32;
    let mut fps_window = Instant::now();
    let mut current_fps = 0.0f32;

    loop {
        let cfg = config.lock().map(|g| g.clone()).unwrap_or_default();

        let force_reconnect = reconnect_flag
            .lock()
            .map(|mut r| std::mem::replace(&mut *r, false))
            .unwrap_or(false);

        if force_reconnect || cfg.backend != active_kind {
            if let Some(mut b) = backend.take() {
                b.disconnect();
            }
            active_kind = cfg.backend;
            last_probe = Instant::now() - Duration::from_secs(10);
        }

        if cfg.backend == BackendKind::PreviewOnly {
            if let Some(mut b) = backend.take() {
                b.disconnect();
            }
            if let Ok(mut st) = status.lock() {
                *st = DisplayStatus {
                    connected: false,
                    label: "Solo Anteprima".to_string(),
                    tx_fps: 0.0,
                };
            }
        } else if backend.is_none() && last_probe.elapsed() >= Duration::from_secs(2) {
            last_probe = Instant::now();
            backend = try_open_backend(&cfg);
            if let Ok(mut st) = status.lock() {
                if let Some(ref b) = backend {
                    *st = DisplayStatus {
                        connected: true,
                        label: b.status_text(),
                        tx_fps: current_fps,
                    };
                } else {
                    *st = DisplayStatus {
                        connected: false,
                        label: "Anteprima · USB in attesa".to_string(),
                        tx_fps: 0.0,
                    };
                }
            }
        }

        let frame = {
            let (lock, cvar) = &*slot;
            let guard = lock.lock().unwrap();
            if guard.is_none() {
                let (mut g, _) = cvar.wait_timeout(guard, Duration::from_millis(500)).unwrap();
                g.take()
            } else {
                let mut g = guard;
                g.take()
            }
        };

        if let Some(f) = frame {
            if let Some(ref mut b) = backend {
                b.update_runtime_config(&cfg);
                if let Err(_err) = b.send_frame(f.width, f.height, &f.rgba) {
                    b.disconnect();
                    backend = None;
                    current_fps = 0.0;
                    if let Ok(mut st) = status.lock() {
                        *st = DisplayStatus {
                            connected: false,
                            label: "USB disconnesso · Riconnessione...".to_string(),
                            tx_fps: 0.0,
                        };
                    }
                } else {
                    fps_counter += 1;
                    let dt = fps_window.elapsed().as_secs_f32();
                    if dt >= 1.0 {
                        current_fps = fps_counter as f32 / dt;
                        fps_counter = 0;
                        fps_window = Instant::now();
                    }
                    if let Ok(mut st) = status.lock() {
                        *st = DisplayStatus {
                            connected: b.is_connected(),
                            label: b.status_text(),
                            tx_fps: current_fps,
                        };
                    }
                }
            }
        }
    }
}

fn try_open_backend(cfg: &AppConfig) -> Option<Box<dyn DisplayBackend>> {
    match cfg.backend {
        BackendKind::PreviewOnly => None,
        BackendKind::HlvmaxSerial => {
            HlvmaxSerialBackend::connect(cfg.serial_port.as_deref(), cfg.jpeg_quality)
                .ok()
                .map(|b| Box::new(b) as Box<dyn DisplayBackend>)
        }
        BackendKind::Ms9132 => Ms9132Backend::connect(
            cfg.ms9132_dll_path.as_deref(),
            cfg.width,
            cfg.height,
            cfg.ms9132_pixfmt,
            cfg.ms9132_vic,
        )
        .ok()
        .map(|b| Box::new(b) as Box<dyn DisplayBackend>),
        BackendKind::Auto => {
            if let Ok(b) =
                HlvmaxSerialBackend::connect(cfg.serial_port.as_deref(), cfg.jpeg_quality)
            {
                return Some(Box::new(b));
            }
            if let Ok(b) = Ms9132Backend::connect(
                cfg.ms9132_dll_path.as_deref(),
                cfg.width,
                cfg.height,
                cfg.ms9132_pixfmt,
                cfg.ms9132_vic,
            ) {
                return Some(Box::new(b));
            }
            None
        }
    }
}
