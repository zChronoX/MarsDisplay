#![cfg_attr(feature = "gui-subsystem", windows_subsystem = "windows")]
// Le funzioni di disegno ricevono naturalmente molte coordinate
#![allow(clippy::too_many_arguments)]

mod app;
mod autostart;
mod config;
mod display;
mod i18n;
mod media;
mod render;
mod telemetry;
mod ui;
mod util;

use crate::app::Shared;
use crate::config::{AppConfig, Ms9132PixFmt, ThemePreset};
use crate::display::hlvmax::{build_hlvmax_packet, list_hlvmax_ports};
use crate::display::ms9132::{
    build_ms9132_rgb_frame, build_ms9132_uyvy_frame, find_libusb0_path, list_ms9132_devices,
};
use crate::display::{DisplayOutputHandle, DisplayStatus};
use crate::i18n::Lang;
use crate::media::MediaSnapshot;
use crate::render::FrameRenderer;
use crate::telemetry::weather::{WeatherSnapshot, WeatherTrigger};
use crate::telemetry::{afterburner, hwinfo, TelemetryCollector, TelemetrySnapshot};
use crate::ui::window::{
    render_desktop_window, DesktopUiState, DEFAULT_LOGICAL_H, DEFAULT_LOGICAL_W,
};
use crate::util::{process_ram_mb, wide};
use std::path::Path;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // L'exe senza console (gui-subsystem) scrive nel terminale da cui è stato lanciato,
    // così --sensors, --help e gli altri comandi funzionano anche con la build finale.
    #[cfg(feature = "gui-subsystem")]
    if args
        .iter()
        .any(|a| a.starts_with("--") && a != "--minimized")
    {
        use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    if let Err(code) = run(&args) {
        std::process::exit(code);
    }
}

type CliResult = Result<(), i32>;

fn run(args: &[String]) -> CliResult {
    let has = |f: &str| args.iter().any(|a| a == f);
    if has("--help") || has("-h") {
        print_help();
        return Ok(());
    }
    if has("--list-devices") {
        cmd_list_devices();
        return Ok(());
    }
    if has("--sensors") || has("--test-cpu") || has("--dump-hwinfo") {
        cmd_sensors();
        return Ok(());
    }
    if let Some(out) = flag_value(args, "--dry-run-hlvmax") {
        return cmd_dry_run_hlvmax(args, &out);
    }
    if let Some(out) = flag_value(args, "--dry-run-ms9132") {
        return cmd_dry_run_ms9132(args, &out);
    }
    if let Some(out) = flag_value(args, "--snapshot") {
        return cmd_snapshot_panel(args, &out);
    }
    if let Some(out) = flag_value(args, "--snapshot-desktop") {
        return cmd_snapshot_desktop(args, &out);
    }

    // Una sola istanza: il mutex resta aperto fino all'uscita del processo
    let name = wide("Local\\MarsDisplaySingleInstanceMutex");
    let mutex = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }.ok();
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        eprintln!("MarsDisplay is already running in the tray.");
        return Ok(());
    }

    let cfg = AppConfig::load_or_default();
    let (shared, wake_rx) = Shared::new(cfg.clone());
    media::gsmtc::spawn_media_poller(shared.clone());
    let weather_trigger = WeatherTrigger::new(cfg.weather_city.clone());
    telemetry::weather_poller::spawn_weather_poller(weather_trigger.clone(), shared.clone());
    telemetry::ping::spawn_ping_poller(shared.clone());
    let display = DisplayOutputHandle::spawn(shared.clone());
    app::spawn_panel_worker(shared.clone(), wake_rx, display.clone());

    ui::run_app(cfg, shared, weather_trigger, display, has("--minimized"));

    if let Some(h) = mutex {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
    Ok(())
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn parse_theme(args: &[String], default: ThemePreset) -> ThemePreset {
    match flag_value(args, "--theme").as_deref() {
        Some("dark" | "scuro") => ThemePreset::Dark,
        Some("light" | "chiaro") => ThemePreset::Light,
        _ => default,
    }
}

/// `--lang it|en` per gli snapshot; senza, vale la lingua della config.
fn apply_lang(args: &[String], cfg: &mut AppConfig) {
    match flag_value(args, "--lang").as_deref() {
        Some("it") => cfg.language = Some(Lang::It),
        Some("en") => cfg.language = Some(Lang::En),
        _ => {}
    }
}

fn fail(msg: impl std::fmt::Display, code: i32) -> i32 {
    eprintln!("error: {msg}");
    code
}

/// Diagnostica dei sensori: cosa arriva da Afterburner, HWiNFO e Windows.
fn cmd_sensors() {
    match afterburner::read() {
        Some(a) => println!(
            "MSI Afterburner: CPU {:?} °C, {:?} W | GPU {:?} °C, {:?} %",
            a.cpu_temp_c, a.cpu_power_w, a.gpu_temp_c, a.gpu_usage_pct
        ),
        None => println!(
            "MSI Afterburner: not available (open it and enable \"CPU temperature\" and \"CPU power\" in Settings > Monitoring)"
        ),
    }
    match hwinfo::read_hwinfo_shared_memory(true) {
        Some(h) => {
            println!(
                "HWiNFO: {} readings | CPU {:?} °C, {:?} W | fans {:?}",
                h.raw_readings.len(),
                h.cpu_temp_c,
                h.cpu_power_w,
                h.fans
            );
            for r in h.raw_readings.iter().take(25) {
                println!(
                    "    [{:?}] {} / {}: {:.2} {}",
                    r.kind, r.sensor_name, r.label, r.value, r.unit
                );
            }
        }
        None => println!("HWiNFO: not running (enable \"Shared Memory Support\" in its settings)"),
    }
    let mut c = TelemetryCollector::new(None);
    std::thread::sleep(Duration::from_millis(1000));
    let s = c.sample();
    let hw = &s.hw;
    println!(
        "Hardware -> CPU {} ({}) | motherboard {} (chipset {}) | RAM {} {} GB in {} modules | GPU {} {}",
        hw.cpu_name,
        hw.cores_label(),
        hw.board.as_deref().unwrap_or("?"),
        hw.chipset.as_deref().unwrap_or("?"),
        hw.ram_label(),
        hw.ram.as_ref().map_or(0, |r| r.total_gb),
        hw.ram.as_ref().map_or(0, |r| r.modules),
        s.gpu_name,
        hw.gpu_bus.as_deref().unwrap_or("")
    );
    println!(
        "Panel -> CPU {:.0}% {:?} MHz {:?} °C {:?} W (source: {}) | GPU {} {:?}% {:?} °C",
        s.cpu_usage_pct,
        s.cpu_freq_mhz,
        s.cpu_temp_c,
        s.cpu_power_w,
        s.cpu_source.label(),
        s.gpu_name,
        s.gpu_usage_pct,
        s.gpu_temp_c
    );
    println!(
        "RAM {:.1}/{:.0} GB | C: {:.0}% | network ↓{:.0} ↑{:.0} KB/s | app RAM {:.1} MB",
        s.ram_used_gb,
        s.ram_total_gb,
        s.disk_usage_pct,
        s.net_down_kbps,
        s.net_up_kbps,
        s.app_ram_mb
    );
}

fn cmd_list_devices() {
    let ports = list_hlvmax_ports();
    println!("HLVMAX serial (33C3:F101): {} device(s)", ports.len());
    for p in &ports {
        println!(
            "  {}  {:04X}:{:04X}  {}",
            p.port_name, p.vid, p.pid, p.product
        );
    }
    let dll = find_libusb0_path(None);
    println!(
        "libusb0.dll: {}",
        dll.map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found".into())
    );
    let ms = list_ms9132_devices(None);
    println!("MS9132 (345F:9132/9133): {} device(s)", ms.len());
    for d in &ms {
        println!(
            "  bus {} addr {}  {:04X}:{:04X}  {}",
            d.bus, d.address, d.vendor, d.product, d.filename
        );
    }
}

fn demo_frame(cfg: &AppConfig, renderer: &mut FrameRenderer) -> (Vec<u8>, u32, u32) {
    let (rgba, w, h) = renderer.render_panel(
        cfg,
        &TelemetrySnapshot::sample_demo(),
        &MediaSnapshot::sample_demo(),
        &WeatherSnapshot::sample_demo(),
    );
    (rgba.to_vec(), w, h)
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn cmd_dry_run_hlvmax(args: &[String], out: &str) -> CliResult {
    let mut cfg = AppConfig::default();
    cfg.theme = parse_theme(args, cfg.theme);
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let (rgba, w, h) = demo_frame(&cfg, &mut renderer);
    let pkt = build_hlvmax_packet(w, h, &rgba, cfg.jpeg_quality, true).map_err(|e| fail(e, 4))?;
    std::fs::write(out, &pkt).map_err(|e| fail(e, 5))?;
    println!(
        "HLVMAX dry-run OK: {} bytes ({w}x{h}, Q={})",
        pkt.len(),
        cfg.jpeg_quality
    );
    println!("Header[0..20]: {}", hex(&pkt[..20]));
    println!("App RAM: {:.2} MB", process_ram_mb());
    Ok(())
}

fn cmd_dry_run_ms9132(args: &[String], out: &str) -> CliResult {
    let num = |f: &str, d: u32| {
        flag_value(args, f)
            .and_then(|s| s.parse().ok())
            .unwrap_or(d)
    };
    let mut cfg = AppConfig {
        width: num("--width", 360),
        height: num("--height", 960),
        ..Default::default()
    };
    cfg.theme = parse_theme(args, cfg.theme);
    let uyvy = flag_value(args, "--pixfmt").as_deref() == Some("uyvy");
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let (rgba, w, h) = demo_frame(&cfg, &mut renderer);
    let pkt = if uyvy {
        build_ms9132_uyvy_frame(w, h, &rgba)
    } else {
        build_ms9132_rgb_frame(w, h, &rgba)
    }
    .map_err(|e| fail(e, 4))?;
    std::fs::write(out, &pkt).map_err(|e| fail(e, 5))?;
    let fmt = if uyvy {
        Ms9132PixFmt::Uyvy
    } else {
        Ms9132PixFmt::Rgb888
    };
    println!("MS9132 dry-run OK: {} bytes ({w}x{h} {fmt:?})", pkt.len());
    println!(
        "Header: {} | Footer: {}",
        hex(&pkt[..8]),
        hex(&pkt[pkt.len() - 8..])
    );
    Ok(())
}

fn ensure_parent(path: &str) {
    if let Some(p) = Path::new(path)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        let _ = std::fs::create_dir_all(p);
    }
}

/// Snapshot del pannello: dati reali dove ci sono, demo per il resto.
fn cmd_snapshot_panel(args: &[String], out: &str) -> CliResult {
    let mut cfg = AppConfig::load_or_default();
    cfg.theme = parse_theme(args, cfg.theme);
    apply_lang(args, &mut cfg);
    if let Some(bg) = flag_value(args, "--bg") {
        cfg.background_path = Some(bg);
    }
    let demo = TelemetrySnapshot::sample_demo();
    let tele = if args.iter().any(|a| a == "--demo") {
        demo
    } else {
        let mut c = TelemetryCollector::new(None);
        std::thread::sleep(Duration::from_millis(250));
        let mut t = c.sample();
        t.cpu_temp_c = t.cpu_temp_c.or(demo.cpu_temp_c);
        t.cpu_power_w = t.cpu_power_w.or(demo.cpu_power_w);
        if t.gpu_usage_pct.is_none() {
            t.gpu_name = demo.gpu_name.clone();
            t.gpu_usage_pct = demo.gpu_usage_pct;
            t.gpu_temp_c = demo.gpu_temp_c;
            t.gpu_vram_used_mb = demo.gpu_vram_used_mb;
            t.gpu_vram_total_mb = demo.gpu_vram_total_mb;
            t.gpu_power_w = demo.gpu_power_w;
        }
        t.net_ping_ms = t.net_ping_ms.or(demo.net_ping_ms);
        t
    };
    let media = if args.iter().any(|a| a == "--idle-media") {
        MediaSnapshot::default()
    } else {
        MediaSnapshot::sample_demo()
    };
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    renderer.render_panel(&cfg, &tele, &media, &WeatherSnapshot::sample_demo());
    ensure_parent(out);
    renderer.save_png(Path::new(out)).map_err(|e| fail(e, 5))?;
    println!(
        "Panel snapshot saved to {out} (RAM: {:.2} MB)",
        process_ram_mb()
    );
    Ok(())
}

fn cmd_snapshot_desktop(args: &[String], out: &str) -> CliResult {
    let mut cfg = AppConfig::load_or_default();
    cfg.theme = parse_theme(args, cfg.theme);
    apply_lang(args, &mut cfg);
    let num = |f: &str, d: u32| {
        flag_value(args, f)
            .and_then(|s| s.parse().ok())
            .unwrap_or(d)
    };
    let (win_w, win_h) = (
        num("--win-w", DEFAULT_LOGICAL_W),
        num("--win-h", DEFAULT_LOGICAL_H),
    );

    let tele = TelemetrySnapshot::sample_demo();
    let weather = WeatherSnapshot::sample_demo();
    let media = if args.iter().any(|a| a == "--idle-media") {
        MediaSnapshot::default()
    } else {
        MediaSnapshot::sample_demo()
    };
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let (panel, pw, ph) = renderer.render_panel(&cfg, &tele, &media, &weather);
    let panel = panel.to_vec();

    let mut pm =
        tiny_skia::Pixmap::new(win_w, win_h).ok_or_else(|| fail("invalid window size", 4))?;
    let disp = DisplayStatus::default();
    let state = DesktopUiState {
        cfg: &cfg,
        tele: &tele,
        weather: &weather,
        disp: &disp,
        preview_rgba: &panel,
        preview_w: pw,
        preview_h: ph,
        paused: false,
        is_maximized: win_w > 1300,
        hover_pos: args
            .iter()
            .any(|a| a == "--hover-close")
            .then_some((win_w as f32 - 32.0, 28.0)),
        city_draft: &cfg.weather_city,
        city_focused: false,
        notice: None,
        autostart_on: false,
    };
    render_desktop_window(&mut pm.as_mut(), &mut renderer.text, &state);
    ensure_parent(out);
    pm.save_png(out).map_err(|e| fail(e, 5))?;
    println!(
        "Window snapshot saved to {out} (RAM: {:.2} MB)",
        process_ram_mb()
    );
    Ok(())
}

fn print_help() {
    println!(
        "MarsDisplay {} - controller for the 360x960 LCD of the Mars Gaming MC-3TCORELCD case",
        env!("CARGO_PKG_VERSION")
    );
    println!("Usage:");
    println!("  MarsDisplay.exe [--minimized]                  start in the tray");
    println!("  MarsDisplay.exe --sensors                      sensor diagnostics (Afterburner, HWiNFO, Windows)");
    println!("  MarsDisplay.exe --list-devices                 list connected panel controllers");
    println!("  MarsDisplay.exe --snapshot <out.png> [--theme dark|light] [--lang it|en] [--demo] [--idle-media] [--bg FILE]");
    println!("  MarsDisplay.exe --snapshot-desktop <out.png> [--theme dark|light] [--lang it|en] [--idle-media] [--win-w N --win-h N]");
    println!("  MarsDisplay.exe --dry-run-hlvmax <out.bin> [--theme dark|light]");
    println!("  MarsDisplay.exe --dry-run-ms9132 <out.bin> [--pixfmt rgb888|uyvy] [--width N] [--height N]");
}
