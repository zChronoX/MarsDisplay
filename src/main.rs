#![cfg_attr(feature = "gui-subsystem", windows_subsystem = "windows")]

mod autostart;
mod config;
mod display;
mod media;
mod render;
mod telemetry;
mod ui;

use crate::config::{AppConfig, Ms9132PixFmt, ThemePreset};
use crate::display::hlvmax::{build_hlvmax_packet, list_hlvmax_ports};
use crate::display::ms9132::{
    build_ms9132_rgb_frame, build_ms9132_uyvy_frame, find_libusb0_path, list_ms9132_devices,
};
use crate::display::{DisplayOutputHandle, DisplayStatus};
use crate::media::{spawn_media_poller, MediaSnapshot};
use crate::render::FrameRenderer;
use crate::telemetry::hwinfo::read_hwinfo_shared_memory;
use crate::telemetry::pawnio::is_process_elevated;
use crate::telemetry::ping::spawn_ping_poller;
use crate::telemetry::weather::{spawn_weather_poller, WeatherSnapshot, WeatherTrigger};
use crate::telemetry::{current_process_ram_mb, HybridTelemetryCollector, TelemetrySnapshot};
use crate::ui::window::{
    render_desktop_window, DesktopUiState, DEFAULT_LOGICAL_H, DEFAULT_LOGICAL_W,
};
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(code) = handle_cli(&args) {
        std::process::exit(code);
    }
}

fn handle_cli(args: &[String]) -> Result<(), i32> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return Ok(());
    }

    if args.iter().any(|a| a == "--list-devices") {
        cmd_list_devices();
        return Ok(());
    }

    if args.iter().any(|a| a == "--dump-hwinfo") {
        cmd_dump_hwinfo();
        return Ok(());
    }

    if args.iter().any(|a| a == "--test-cpu") {
        cmd_test_cpu();
        return Ok(());
    }

    if let Some(path) = flag_value(args, "--dry-run-hlvmax") {
        cmd_dry_run_hlvmax(args, &path)?;
        return Ok(());
    }

    if let Some(path) = flag_value(args, "--dry-run-ms9132") {
        cmd_dry_run_ms9132(args, &path)?;
        return Ok(());
    }

    if let Some(path) = flag_value(args, "--snapshot") {
        cmd_snapshot_panel(args, &path)?;
        return Ok(());
    }

    if let Some(path) = flag_value(args, "--snapshot-desktop") {
        cmd_snapshot_desktop(args, &path)?;
        return Ok(());
    }

    // Request Admin rights automatically when launching GUI without HWiNFO so PawnIO
    // can read live CPU temperature (°C) and real-time CPU power consumption (W).
    let no_elevate = args.iter().any(|a| a == "--no-elevate");
    let elevated_relaunch = args.iter().any(|a| a == "--elevated-relaunch");
    if !is_process_elevated() && !no_elevate && read_hwinfo_shared_memory().is_none() {
        if try_relaunch_elevated(args) {
            return Ok(());
        }
    }

    let mutex_name: Vec<u16> = OsStr::new("Local\\MarsDisplaySingleInstanceMutex")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let max_attempts = if elevated_relaunch { 40 } else { 1 };
    let mut mutex_handle = None;
    let mut already_running = false;
    for attempt in 0..max_attempts {
        let h = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }.ok();
        let exists = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
        if !exists {
            mutex_handle = h;
            already_running = false;
            break;
        }
        if let Some(handle) = h {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        already_running = true;
        if attempt + 1 < max_attempts {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if already_running {
        eprintln!("MarsDisplay is already running in the system tray.");
        return Ok(());
    }

    let cfg = AppConfig::load_or_default();
    let start_minimized = args.iter().any(|a| a == "--minimized");

    let media_shared = Arc::new(Mutex::new(MediaSnapshot::default()));
    spawn_media_poller(Arc::clone(&media_shared));

    let weather_trigger = WeatherTrigger::new(cfg.weather_city.clone());
    let weather_shared = Arc::new(Mutex::new(WeatherSnapshot {
        city: cfg.weather_city.clone(),
        ..Default::default()
    }));
    spawn_weather_poller(Arc::clone(&weather_trigger), Arc::clone(&weather_shared));

    let ping_host = Arc::new(Mutex::new(cfg.ping_host.clone()));
    let ping_shared = Arc::new(Mutex::new(None));
    spawn_ping_poller(ping_host, Arc::clone(&ping_shared));

    let cfg_shared = Arc::new(Mutex::new(cfg.clone()));
    let display = DisplayOutputHandle::spawn(Arc::clone(&cfg_shared));

    ui::run_app(
        cfg,
        cfg_shared,
        media_shared,
        weather_trigger,
        weather_shared,
        ping_shared,
        display,
        start_minimized,
    );

    if let Some(h) = mutex_handle {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
    Ok(())
}

pub fn try_relaunch_elevated(args: &[String]) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut forwarded: Vec<String> = args
        .iter()
        .filter(|a| *a != "--no-elevate")
        .map(|a| {
            if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect();
    forwarded.push("--no-elevate".to_string());
    let params = forwarded.join(" ");

    let verb_w: Vec<u16> = OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let exe_w: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params_w: Vec<u16> = OsStr::new(&params)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let ret = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(params_w.as_ptr()),
            None,
            SW_SHOWNORMAL,
        )
    };
    (ret.0 as isize) > 32
}

fn cmd_test_cpu() {
    let mut collector = HybridTelemetryCollector::new();
    let s1 = collector.sample();
    std::thread::sleep(Duration::from_millis(600));
    let s2 = collector.sample();
    println!(
        "Elevated: {} | PawnIO active: {} | HWiNFO active: {}",
        s2.is_elevated, s2.pawnio_active, s2.hwinfo_active
    );
    println!(
        "Sample 1 -> Temp: {:?} °C | Power: {:?} W | Freq: {:?} MHz | Usage: {:.1}%",
        s1.cpu_temp_c, s1.cpu_power_w, s1.cpu_freq_mhz, s1.cpu_usage_pct
    );
    println!(
        "Sample 2 -> Temp: {:?} °C | Power: {:?} W | Freq: {:?} MHz | Usage: {:.1}%",
        s2.cpu_temp_c, s2.cpu_power_w, s2.cpu_freq_mhz, s2.cpu_usage_pct
    );
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn parse_theme(args: &[String], default: ThemePreset) -> ThemePreset {
    match flag_value(args, "--theme").as_deref() {
        Some("frost") => ThemePreset::FrostLight,
        Some("midnight") => ThemePreset::MidnightGlass,
        Some("burgundy") => ThemePreset::BurgundyGlass,
        Some("emerald") => ThemePreset::EmeraldGlass,
        _ => default,
    }
}

fn cmd_list_devices() {
    let ports = list_hlvmax_ports();
    println!("HLVMAX Serial (33C3:F101): {} device(s)", ports.len());
    for p in &ports {
        println!("  {}  {:04X}:{:04X}  {}", p.port_name, p.vid, p.pid, p.product);
    }

    let dll = find_libusb0_path(None);
    println!(
        "libusb0.dll: {}",
        dll.as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found".to_string())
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

fn cmd_dump_hwinfo() {
    match read_hwinfo_shared_memory() {
        Some(data) => {
            println!("HWiNFO Shared Memory active ({} readings):", data.raw_readings.len());
            println!(
                "  CPU temp: {:?} C | power: {:?} W | clock: {:?} MHz",
                data.cpu_temp_c, data.cpu_power_w, data.cpu_clock_mhz
            );
            println!(
                "  GPU name: {:?} | temp: {:?} C | load: {:?}% | power: {:?} W",
                data.gpu_name, data.gpu_temp_c, data.gpu_usage_pct, data.gpu_power_w
            );
            println!("  Fans: {:?}", data.fans);
            for r in data.raw_readings.iter().take(25) {
                println!(
                    "    [{:?}] {} / {}: {:.2} {}",
                    r.kind, r.sensor_name, r.label, r.value, r.unit
                );
            }
        }
        None => {
            println!("HWiNFO Shared Memory not active (open HWiNFO Sensors with Shared Memory Support enabled).");
        }
    }
}

fn cmd_dry_run_hlvmax(args: &[String], out_path: &str) -> Result<(), i32> {
    let mut cfg = AppConfig::default();
    cfg.theme = parse_theme(args, cfg.theme);

    let tele = TelemetrySnapshot::sample_demo();
    let media = MediaSnapshot::sample_demo();
    let weather = WeatherSnapshot::sample_demo();

    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let (rgba, w, h) = renderer.render_panel(&cfg, &tele, &media, &weather);
    let pkt = build_hlvmax_packet(w, h, rgba, cfg.jpeg_quality, true).map_err(|e| {
        eprintln!("error: {e}");
        4
    })?;
    fs::write(out_path, &pkt).map_err(|e| {
        eprintln!("error writing {out_path}: {e}");
        5
    })?;
    let head_hex: Vec<String> = pkt[..20].iter().map(|b| format!("{b:02X}")).collect();
    println!(
        "HLVMAX dry-run OK: {} bytes ({}x{}, Q={})",
        pkt.len(),
        w,
        h,
        cfg.jpeg_quality
    );
    println!("Header[0..20]: {}", head_hex.join(" "));
    println!(
        "JPEG SOI={:02X} {:02X}, EOI={:02X} {:02X}",
        pkt[60],
        pkt[61],
        pkt[pkt.len() - 2],
        pkt[pkt.len() - 1]
    );
    println!("App RAM private commit: {:.2} MB", current_process_ram_mb());
    Ok(())
}

fn cmd_dry_run_ms9132(args: &[String], out_path: &str) -> Result<(), i32> {
    let width = flag_value(args, "--width")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(360);
    let height = flag_value(args, "--height")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(960);
    let pixfmt = match flag_value(args, "--pixfmt").as_deref() {
        Some("uyvy") => Ms9132PixFmt::Uyvy,
        _ => Ms9132PixFmt::Rgb888,
    };

    let mut cfg = AppConfig {
        width,
        height,
        ..Default::default()
    };
    cfg.theme = parse_theme(args, cfg.theme);
    let tele = TelemetrySnapshot::sample_demo();
    let media = MediaSnapshot::sample_demo();
    let weather = WeatherSnapshot::sample_demo();

    let mut renderer = FrameRenderer::new(width, height);
    let (rgba, w, h) = renderer.render_panel(&cfg, &tele, &media, &weather);
    let pkt = match pixfmt {
        Ms9132PixFmt::Rgb888 => build_ms9132_rgb_frame(w, h, rgba),
        Ms9132PixFmt::Uyvy => build_ms9132_uyvy_frame(w, h, rgba),
    }
    .map_err(|e| {
        eprintln!("error: {e}");
        4
    })?;
    fs::write(out_path, &pkt).map_err(|e| {
        eprintln!("error writing {out_path}: {e}");
        5
    })?;
    let head: Vec<String> = pkt[..8].iter().map(|b| format!("{b:02X}")).collect();
    let foot: Vec<String> = pkt[pkt.len() - 8..]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    println!(
        "MS9132 dry-run OK: {} bytes ({}x{} {:?})",
        pkt.len(),
        w,
        h,
        pixfmt
    );
    println!("Header: {}", head.join(" "));
    println!("Footer: {}", foot.join(" "));
    Ok(())
}

fn cmd_snapshot_panel(args: &[String], out_path: &str) -> Result<(), i32> {
    let mut cfg = AppConfig::load_or_default();
    cfg.theme = parse_theme(args, cfg.theme);
    if args.iter().any(|a| a == "--show-fans") {
        cfg.show_fans = true;
    }
    if let Some(bg) = flag_value(args, "--bg") {
        cfg.background_path = Some(bg);
    }

    let mut collector = HybridTelemetryCollector::new();
    std::thread::sleep(std::time::Duration::from_millis(250));
    let mut tele = collector.sample();
    let demo = TelemetrySnapshot::sample_demo();
    if tele.cpu_temp_c.is_none() {
        tele.cpu_temp_c = demo.cpu_temp_c;
    }
    if tele.cpu_power_w.is_none() {
        tele.cpu_power_w = demo.cpu_power_w;
    }
    if tele.gpu_usage_pct.is_none() {
        tele.gpu_name = demo.gpu_name.clone();
        tele.gpu_usage_pct = demo.gpu_usage_pct;
        tele.gpu_temp_c = demo.gpu_temp_c;
        tele.gpu_vram_used_mb = demo.gpu_vram_used_mb;
        tele.gpu_vram_total_mb = demo.gpu_vram_total_mb;
        tele.gpu_power_w = demo.gpu_power_w;
    }
    if tele.fans.is_empty() {
        tele.fans = demo.fans.clone();
    }
    if tele.net_ping_ms.is_none() {
        tele.net_ping_ms = demo.net_ping_ms;
    }
    tele.cpu_history = demo.cpu_history;
    tele.gpu_history = demo.gpu_history;
    tele.net_down_history = demo.net_down_history;
    tele.net_up_history = demo.net_up_history;

    let media = if args.iter().any(|a| a == "--idle-media") {
        MediaSnapshot::default()
    } else {
        MediaSnapshot::sample_demo()
    };
    let weather = WeatherSnapshot::sample_demo();
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let _ = renderer.render_panel(&cfg, &tele, &media, &weather);
    let pb = PathBuf::from(out_path);
    if let Some(p) = pb.parent() {
        if !p.as_os_str().is_empty() {
            let _ = fs::create_dir_all(p);
        }
    }
    renderer.save_png(&pb).map_err(|e| {
        eprintln!("error: {e}");
        5
    })?;
    println!(
        "Panel snapshot saved to {} (RAM: {:.2} MB)",
        out_path,
        current_process_ram_mb()
    );
    Ok(())
}

fn cmd_snapshot_desktop(args: &[String], out_path: &str) -> Result<(), i32> {
    let mut cfg = AppConfig::load_or_default();
    cfg.theme = parse_theme(args, cfg.theme);
    if args.iter().any(|a| a == "--show-fans") {
        cfg.show_fans = true;
    }

    let win_w = flag_value(args, "--win-w")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(DEFAULT_LOGICAL_W);
    let win_h = flag_value(args, "--win-h")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(DEFAULT_LOGICAL_H);
    let hover_tl = args.iter().any(|a| a == "--hover-tl");

    let tele = TelemetrySnapshot::sample_demo();
    let media = if args.iter().any(|a| a == "--idle-media") {
        MediaSnapshot::default()
    } else {
        MediaSnapshot::sample_demo()
    };
    let weather = WeatherSnapshot::sample_demo();
    let mut renderer = FrameRenderer::new(cfg.width, cfg.height);
    let (panel_rgba, pw, ph) = renderer.render_panel(&cfg, &tele, &media, &weather);
    let panel_copy = panel_rgba.to_vec();

    let mut desktop_pm = tiny_skia::Pixmap::new(win_w, win_h).expect("desktop pixmap");
    let disp = DisplayStatus {
        connected: false,
        label: "Anteprima · USB in attesa".to_string(),
        tx_fps: 0.0,
    };
    let city_draft = cfg.weather_city.clone();
    let state = DesktopUiState {
        cfg: &cfg,
        tele: &tele,
        weather: &weather,
        disp: &disp,
        preview_rgba: &panel_copy,
        preview_w: pw,
        preview_h: ph,
        paused: false,
        is_maximized: win_w > 1300,
        hover_pos: if hover_tl {
            Some((win_w as f32 - 32.0, 28.0))
        } else {
            None
        },
        city_draft: &city_draft,
        city_focused: false,
        notice: None,
    };
    render_desktop_window(&mut desktop_pm.as_mut(), &mut renderer.text, &state);

    let pb = PathBuf::from(out_path);
    if let Some(p) = pb.parent() {
        if !p.as_os_str().is_empty() {
            let _ = fs::create_dir_all(p);
        }
    }
    desktop_pm.save_png(&pb).map_err(|e| {
        eprintln!("error: {e}");
        5
    })?;
    println!(
        "Desktop snapshot saved to {} (RAM: {:.2} MB)",
        out_path,
        current_process_ram_mb()
    );
    Ok(())
}

fn print_help() {
    println!("MarsDisplay - Minimal Liquid Glass LCD Controller");
    println!("Usage:");
    println!("  mars-display.exe [--minimized] [--no-elevate]");
    println!("  mars-display.exe --list-devices");
    println!("  mars-display.exe --dump-hwinfo");
    println!("  mars-display.exe --test-cpu");
    println!("  mars-display.exe --dry-run-hlvmax <out.bin> [--theme frost|midnight|burgundy|emerald]");
    println!("  mars-display.exe --dry-run-ms9132 <out.bin> [--pixfmt rgb888|uyvy] [--width N] [--height N]");
    println!("  mars-display.exe --snapshot <out.png> [--theme frost|midnight|burgundy|emerald] [--show-fans] [--idle-media] [--bg PATH]");
    println!("  mars-display.exe --snapshot-desktop <out.png> [--theme frost|midnight|burgundy|emerald] [--idle-media]");
}
