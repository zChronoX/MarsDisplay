pub mod window;

use crate::autostart;
use crate::config::{AppConfig, ThemePreset};
use crate::display::DisplayOutputHandle;
use crate::media::MediaSnapshot;
use crate::render::glass::{draw_circle, draw_pill, draw_rounded_rgba_image};
use crate::render::text::TextRenderer;
use crate::render::FrameRenderer;
use crate::telemetry::weather::{WeatherSnapshot, WeatherTrigger};
use crate::telemetry::{HybridTelemetryCollector, TelemetrySnapshot};
use crate::ui::window::{
    render_desktop_window, DesktopUiState, HitTarget, PreviewRect, SliderKind, UiAction,
    DEFAULT_LOGICAL_H, DEFAULT_LOGICAL_W, MIN_LOGICAL_H, MIN_LOGICAL_W,
};
use std::cell::RefCell;
use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, EndPaint,
    GetMonitorInfoW, InvalidateRect, MonitorFromWindow, StretchDIBits, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetWindowRect, IsZoomed, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TrackPopupMenu, TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
    CW_USEDEFAULT, HICON, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT,
    HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, ICONINFO, IDC_ARROW, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MINMAXINFO, MSG, NCCALCSIZE_PARAMS, SPI_GETWORKAREA, SWP_FRAMECHANGED,
    SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    WM_CHAR, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_TIMER,
    WM_USER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME, WS_VISIBLE,
};

const WM_TRAY_ICON: u32 = WM_USER + 1;
const TIMER_UI_POLL_ID: usize = 1;

const MENU_OPEN: usize = 1001;
const MENU_WEATHER: usize = 1002;
const MENU_THEME_FROST: usize = 1003;
const MENU_THEME_MIDNIGHT: usize = 1004;
const MENU_THEME_BURGUNDY: usize = 1005;
const MENU_THEME_EMERALD: usize = 1006;
const MENU_TOGGLE_FANS: usize = 1007;
const MENU_PAUSE: usize = 1008;
const MENU_EXIT: usize = 1009;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

struct SharedPanelState {
    tele: TelemetrySnapshot,
    panel_rgba: Vec<u8>,
    panel_w: u32,
    panel_h: u32,
    frame_seq: u64,
    tele_seq: u64,
    save_png_req: Option<PathBuf>,
    save_png_result: Option<Result<(), String>>,
}

struct AppRuntime {
    cfg: AppConfig,
    cfg_shared: Arc<Mutex<AppConfig>>,
    weather_trigger: Arc<WeatherTrigger>,
    weather_shared: Arc<Mutex<WeatherSnapshot>>,
    shared_panel: Arc<Mutex<SharedPanelState>>,
    paused_flag: Arc<AtomicBool>,
    ui_open_flag: Arc<AtomicBool>,
    display: DisplayOutputHandle,

    // Tray owner
    tray_hwnd: HWND,
    tray_icon: HICON,

    // On-demand companion window (None when closed to tray -> zero GUI memory!)
    ui_hwnd: Option<HWND>,
    ui_text: Option<TextRenderer>,
    ui_logical_w: u32,
    ui_logical_h: u32,
    ui_pixmap: Option<tiny_skia::Pixmap>,
    ui_bgra_buf: Vec<u8>,
    ui_hits: Vec<HitTarget>,
    ui_preview_rect: Option<PreviewRect>,
    ui_static_dirty: bool,
    last_frame_seq: u64,
    last_tele_seq: u64,
    hover_pos: Option<(f32, f32)>,
    last_hover_idx: Option<usize>,
    active_slider: Option<SliderKind>,
    in_size_move: bool,
    city_draft: String,
    city_focused: bool,
    notice: Option<(String, Instant)>,
}

thread_local! {
    static APP_STATE: RefCell<Option<AppRuntime>> = const { RefCell::new(None) };
}

#[allow(clippy::too_many_arguments)]
pub fn run_app(
    initial_cfg: AppConfig,
    cfg_shared: Arc<Mutex<AppConfig>>,
    media_shared: Arc<Mutex<MediaSnapshot>>,
    weather_trigger: Arc<WeatherTrigger>,
    weather_shared: Arc<Mutex<WeatherSnapshot>>,
    ping_shared: Arc<Mutex<Option<u32>>>,
    display: DisplayOutputHandle,
    start_minimized: bool,
) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let paused_flag = Arc::new(AtomicBool::new(false));
    let ui_open_flag = Arc::new(AtomicBool::new(false));

    let shared_panel = Arc::new(Mutex::new(SharedPanelState {
        tele: TelemetrySnapshot::default(),
        panel_rgba: vec![0; (initial_cfg.width * initial_cfg.height * 4) as usize],
        panel_w: initial_cfg.width,
        panel_h: initial_cfg.height,
        frame_seq: 0,
        tele_seq: 0,
        save_png_req: None,
        save_png_result: None,
    }));

    spawn_panel_worker(
        Arc::clone(&cfg_shared),
        Arc::clone(&media_shared),
        Arc::clone(&weather_shared),
        ping_shared,
        Arc::clone(&shared_panel),
        Arc::clone(&paused_flag),
        Arc::clone(&ui_open_flag),
        display.clone_handle(),
    );

    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let tray_class = wide("MarsDisplayTrayClass");
    let ui_class = wide("MarsDisplayWindowClass");
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };

    let wc_tray = WNDCLASSW {
        lpfnWndProc: Some(tray_wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: PCWSTR(tray_class.as_ptr()),
        ..Default::default()
    };
    let wc_ui = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(ui_wnd_proc),
        hInstance: hinstance.into(),
        hCursor: cursor,
        lpszClassName: PCWSTR(ui_class.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc_tray);
        RegisterClassW(&wc_ui);
    }

    let tray_title = wide("MarsDisplayTray");
    let tray_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(tray_class.as_ptr()),
            PCWSTR(tray_title.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .expect("create tray window")
    };

    let tray_icon = create_liquid_glass_tray_icon();
    add_tray_icon(tray_hwnd, tray_icon);

    let city_draft = initial_cfg.weather_city.clone();
    let runtime = AppRuntime {
        cfg: initial_cfg.clone(),
        cfg_shared,
        weather_trigger,
        weather_shared,
        shared_panel,
        paused_flag,
        ui_open_flag,
        display,
        tray_hwnd,
        tray_icon,
        ui_hwnd: None,
        ui_text: None,
        ui_logical_w: DEFAULT_LOGICAL_W,
        ui_logical_h: DEFAULT_LOGICAL_H,
        ui_pixmap: None,
        ui_bgra_buf: Vec::new(),
        ui_hits: Vec::new(),
        ui_preview_rect: None,
        ui_static_dirty: true,
        last_frame_seq: 0,
        last_tele_seq: 0,
        hover_pos: None,
        last_hover_idx: None,
        active_slider: None,
        in_size_move: false,
        city_draft,
        city_focused: false,
        notice: None,
    };

    APP_STATE.with(|cell| {
        *cell.borrow_mut() = Some(runtime);
    });

    unsafe {
        SetTimer(tray_hwnd, TIMER_UI_POLL_ID, 66, None);
    }

    if !start_minimized && !initial_cfg.start_minimized {
        open_or_focus_window();
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    APP_STATE.with(|cell| {
        if let Some(rt) = cell.borrow_mut().take() {
            remove_tray_icon(rt.tray_hwnd);
            if !rt.tray_icon.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(rt.tray_icon);
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_panel_worker(
    cfg_shared: Arc<Mutex<AppConfig>>,
    media_shared: Arc<Mutex<MediaSnapshot>>,
    weather_shared: Arc<Mutex<WeatherSnapshot>>,
    ping_shared: Arc<Mutex<Option<u32>>>,
    shared_panel: Arc<Mutex<SharedPanelState>>,
    paused_flag: Arc<AtomicBool>,
    ui_open_flag: Arc<AtomicBool>,
    display: DisplayOutputHandle,
) {
    std::thread::Builder::new()
        .name("mars-panel-render".to_string())
        .spawn(move || {
            let mut collector = HybridTelemetryCollector::new().with_ping(ping_shared);
            let mut last_tele = collector.sample();
            let mut last_tele_at = Instant::now();
            let mut tele_seq = 1u64;

            let init_cfg = cfg_shared.lock().map(|g| g.clone()).unwrap_or_default();
            let mut renderer = FrameRenderer::new(init_cfg.width, init_cfg.height);

            loop {
                let tick_start = Instant::now();
                let cfg = cfg_shared.lock().map(|g| g.clone()).unwrap_or_default();

                if last_tele_at.elapsed() >= Duration::from_secs(1) {
                    last_tele = collector.sample();
                    last_tele_at = Instant::now();
                    tele_seq = tele_seq.wrapping_add(1);
                }

                let media = media_shared
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let weather = weather_shared
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();

                if !paused_flag.load(Ordering::Relaxed) {
                    let (rgba, w, h) = renderer.render_panel(&cfg, &last_tele, &media, &weather);
                    if let Ok(mut sp) = shared_panel.lock() {
                        sp.tele = last_tele.clone();
                        sp.panel_w = w;
                        sp.panel_h = h;
                        sp.panel_rgba.resize(rgba.len(), 0);
                        sp.panel_rgba.copy_from_slice(rgba);
                        sp.frame_seq = sp.frame_seq.wrapping_add(1);
                        sp.tele_seq = tele_seq;
                        if let Some(save_path) = sp.save_png_req.take() {
                            sp.save_png_result = Some(renderer.save_png(&save_path));
                        }
                    }
                    if display.is_connected() {
                        let (hw_rgba, hw_w, hw_h) = renderer.rotated_for_hardware(cfg.orientation);
                        display.submit_frame(hw_w, hw_h, hw_rgba);
                    }
                } else if let Ok(mut sp) = shared_panel.lock() {
                    sp.tele = last_tele.clone();
                    sp.tele_seq = tele_seq;
                }

                // Target pace: USB connected -> cfg.fps; preview-only + window open -> 15 FPS (or cfg.fps if animated GIF);
                // preview-only + minimized -> 1 FPS
                let target_fps = if display.is_connected() {
                    cfg.fps
                } else if ui_open_flag.load(Ordering::Relaxed) {
                    if renderer.has_animated_background() {
                        cfg.fps.min(30)
                    } else {
                        12
                    }
                } else {
                    1
                };
                let frame_budget = Duration::from_millis((1000 / target_fps.max(1)) as u64);
                let spent = tick_start.elapsed();
                if spent < frame_budget {
                    std::thread::sleep(frame_budget - spent);
                }
            }
        })
        .ok();
}

fn on_ui_poll_tick() {
    APP_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(rt) = guard.as_mut() else {
            return;
        };
        if rt.in_size_move {
            return;
        }
        let Some(hwnd) = rt.ui_hwnd else {
            return;
        };

        let (fseq, tseq, save_res) = rt
            .shared_panel
            .lock()
            .map(|mut sp| (sp.frame_seq, sp.tele_seq, sp.save_png_result.take()))
            .unwrap_or((rt.last_frame_seq, rt.last_tele_seq, None));

        if let Some(res) = save_res {
            match res {
                Ok(()) => {
                    rt.notice = Some(("PNG salvato sul Desktop".to_string(), Instant::now()));
                }
                Err(e) => {
                    rt.notice = Some((e, Instant::now()));
                }
            }
            rt.ui_static_dirty = true;
        }

        if tseq != rt.last_tele_seq {
            rt.last_tele_seq = tseq;
            rt.ui_static_dirty = true;
        }
        if rt.ui_static_dirty || fseq != rt.last_frame_seq {
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    });
}

fn open_or_focus_window() {
    let existing = APP_STATE.with(|cell| cell.borrow().as_ref().and_then(|rt| rt.ui_hwnd));
    if let Some(hwnd) = existing {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }

    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let ui_class = wide("MarsDisplayWindowClass");
    let title = wide("MarsDisplay");

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(ui_class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            DEFAULT_LOGICAL_W as i32,
            DEFAULT_LOGICAL_H as i32,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
    };

    let Some(hwnd) = hwnd else {
        return;
    };

    let (init_lw, init_lh) = unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let mut wa = RECT::default();
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut wa as *mut _ as *mut std::ffi::c_void),
            Default::default(),
        );
        let max_w = ((wa.right - wa.left) as f32 * 0.92).round() as i32;
        let max_h = ((wa.bottom - wa.top) as f32 * 0.92).round() as i32;
        let scaled_w = ((DEFAULT_LOGICAL_W as f32 * dpi).round() as i32)
            .min(max_w)
            .max((MIN_LOGICAL_W as f32 * dpi).round() as i32);
        let scaled_h = ((DEFAULT_LOGICAL_H as f32 * dpi).round() as i32)
            .min(max_h)
            .max((MIN_LOGICAL_H as f32 * dpi).round() as i32);
        let x = wa.left + ((wa.right - wa.left - scaled_w) / 2);
        let y = wa.top + ((wa.bottom - wa.top - scaled_h) / 2);
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            scaled_w,
            scaled_h,
            SWP_NOZORDER | SWP_FRAMECHANGED,
        );
        // Extend 1px frame into client area so Windows 11 DWM rounded corners never leave black corner triangles
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&pref) as u32,
        );
        let _ = SetForegroundWindow(hwnd);
        (
            ((scaled_w as f32 / dpi).round() as u32).max(MIN_LOGICAL_W),
            ((scaled_h as f32 / dpi).round() as u32).max(MIN_LOGICAL_H),
        )
    };

    APP_STATE.with(|cell| {
        if let Some(rt) = cell.borrow_mut().as_mut() {
            rt.ui_hwnd = Some(hwnd);
            if rt.ui_text.is_none() {
                rt.ui_text = Some(TextRenderer::new());
            }
            rt.ui_logical_w = init_lw;
            rt.ui_logical_h = init_lh;
            rt.ui_pixmap = tiny_skia::Pixmap::new(init_lw, init_lh);
            rt.ui_static_dirty = true;
            rt.ui_open_flag.store(true, Ordering::Relaxed);
        }
    });
}

fn close_window_to_tray() {
    let hwnd = APP_STATE.with(|cell| cell.borrow_mut().as_mut().and_then(|rt| rt.ui_hwnd.take()));
    if let Some(h) = hwnd {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
    APP_STATE.with(|cell| {
        if let Some(rt) = cell.borrow_mut().as_mut() {
            rt.ui_open_flag.store(false, Ordering::Relaxed);
            rt.ui_pixmap = None;
            rt.ui_text = None;
            rt.ui_bgra_buf.clear();
            rt.ui_bgra_buf.shrink_to_fit();
            rt.ui_hits.clear();
            rt.ui_preview_rect = None;
            rt.hover_pos = None;
            rt.last_hover_idx = None;
            rt.active_slider = None;
            rt.city_focused = false;
        }
    });
}

fn pick_background_file(owner: HWND) -> Option<String> {
    let mut buf = vec![0u16; 512];
    let filter: Vec<u16> = "Immagini e GIF\0*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif\0Tutti i file\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = wide("Seleziona sfondo immagine o GIF");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = std::ffi::OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .to_string();
        if s.is_empty() { None } else { Some(s) }
    } else {
        None
    }
}

fn handle_ui_action(action: UiAction) {
    let mut should_close = false;
    let mut should_quit = false;
    let mut minimize_hwnd: Option<HWND> = None;
    let mut toggle_max_hwnd: Option<HWND> = None;
    let mut pick_bg_hwnd: Option<HWND> = None;

    APP_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(rt) = guard.as_mut() else {
            return;
        };

        let mut config_changed = false;
        match action {
            UiAction::MinimizeToTray => should_close = true,
            UiAction::MinimizeWindow => minimize_hwnd = rt.ui_hwnd,
            UiAction::ToggleMaximize => toggle_max_hwnd = rt.ui_hwnd,
            UiAction::QuitApp => should_quit = true,
            UiAction::SetTheme(t) => {
                rt.cfg.theme = t;
                config_changed = true;
            }
            UiAction::PickBackground => {
                pick_bg_hwnd = rt.ui_hwnd;
            }
            UiAction::ClearBackground => {
                rt.cfg.background_path = None;
                config_changed = true;
            }
            UiAction::SetBgDim(d) => {
                rt.cfg.background_dim = d.clamp(0, 80);
                config_changed = true;
            }
            UiAction::FocusCityInput => {
                rt.city_focused = true;
                rt.ui_static_dirty = true;
            }
            UiAction::ApplyWeatherCity => {
                rt.city_focused = false;
                let trimmed = rt.city_draft.trim().to_string();
                if !trimmed.is_empty() {
                    rt.cfg.weather_city = trimmed.clone();
                    rt.weather_trigger.set_city(&trimmed);
                    rt.notice = Some((format!("Meteo: {trimmed}"), Instant::now()));
                    config_changed = true;
                }
                rt.ui_static_dirty = true;
            }
            UiAction::SetBackend(b) => {
                rt.cfg.backend = b;
                config_changed = true;
            }
            UiAction::SetFps(f) => {
                rt.cfg.fps = f;
                config_changed = true;
            }
            UiAction::SetOrientation(o) => {
                rt.cfg.orientation = o;
                config_changed = true;
            }
            UiAction::SetJpegQuality(q) => {
                rt.cfg.jpeg_quality = q.clamp(50, 95);
                config_changed = true;
            }
            UiAction::ReconnectUsb => {
                rt.display.request_reconnect();
                rt.notice = Some(("Riconnessione USB...".to_string(), Instant::now()));
                rt.ui_static_dirty = true;
            }
            UiAction::SavePng => {
                let mut path = dirs::desktop_dir().unwrap_or_else(|| PathBuf::from("."));
                let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
                path.push(format!("MarsDisplay_{ts}.png"));
                if let Ok(mut sp) = rt.shared_panel.lock() {
                    sp.save_png_req = Some(path);
                }
            }
            UiAction::ToggleShowFans => {
                rt.cfg.show_fans = !rt.cfg.show_fans;
                config_changed = true;
            }
            UiAction::ToggleAutostart => {
                let target = !(rt.cfg.autostart || autostart::is_autostart_enabled());
                if autostart::set_autostart(target).is_ok() {
                    rt.cfg.autostart = target;
                    config_changed = true;
                }
            }
            UiAction::ToggleStartMinimized => {
                rt.cfg.start_minimized = !rt.cfg.start_minimized;
                config_changed = true;
            }
            UiAction::ElevateAdmin => {
                if crate::try_relaunch_elevated(&["--elevated-relaunch".to_string()]) {
                    should_quit = true;
                } else {
                    rt.notice = Some(("Permesso Admin annullato".to_string(), Instant::now()));
                    rt.ui_static_dirty = true;
                }
            }
            UiAction::OpenConfigFile => {
                if let Ok(path) = rt.cfg.save() {
                    let wpath = wide(&path.to_string_lossy());
                    let open = wide("open");
                    unsafe {
                        ShellExecuteW(
                            None,
                            PCWSTR(open.as_ptr()),
                            PCWSTR(wpath.as_ptr()),
                            None,
                            None,
                            SW_SHOW,
                        );
                    }
                }
            }
        }

        if config_changed {
            let _ = rt.cfg.save();
            if let Ok(mut g) = rt.cfg_shared.lock() {
                *g = rt.cfg.clone();
            }
            rt.display.update_config(rt.cfg.clone());
            rt.ui_static_dirty = true;
        }
        if let Some(hwnd) = rt.ui_hwnd {
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    });

    if let Some(owner) = pick_bg_hwnd {
        if let Some(chosen) = pick_background_file(owner) {
            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    rt.cfg.background_path = Some(chosen);
                    let _ = rt.cfg.save();
                    if let Ok(mut g) = rt.cfg_shared.lock() {
                        *g = rt.cfg.clone();
                    }
                    rt.display.update_config(rt.cfg.clone());
                    rt.ui_static_dirty = true;
                    rt.notice = Some(("Sfondo aggiornato".to_string(), Instant::now()));
                    if let Some(hwnd) = rt.ui_hwnd {
                        unsafe {
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                    }
                }
            });
        }
    }

    if let Some(h) = minimize_hwnd {
        unsafe {
            let _ = ShowWindow(h, SW_MINIMIZE);
        }
    }
    if let Some(h) = toggle_max_hwnd {
        unsafe {
            let cmd = if IsZoomed(h).as_bool() {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            };
            let _ = ShowWindow(h, cmd);
        }
    }
    if should_close {
        close_window_to_tray();
    }
    if should_quit {
        unsafe {
            PostQuitMessage(0);
        }
    }
}

fn show_tray_menu(hwnd: HWND) {
    let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let (theme, show_fans, paused, city) = APP_STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|rt| {
                (
                    rt.cfg.theme,
                    rt.cfg.show_fans,
                    rt.paused_flag.load(Ordering::Relaxed),
                    rt.cfg.weather_city.clone(),
                )
            })
            .unwrap_or((ThemePreset::FrostLight, false, false, "Milano".to_string()))
    });

    unsafe {
        let _ = AppendMenuW(
            hmenu,
            MF_STRING,
            MENU_OPEN,
            PCWSTR(wide("Apri Anteprima e Impostazioni").as_ptr()),
        );
        let weather_lbl = format!("Imposta Località Meteo ({city})");
        let _ = AppendMenuW(
            hmenu,
            MF_STRING,
            MENU_WEATHER,
            PCWSTR(wide(&weather_lbl).as_ptr()),
        );
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            hmenu,
            MF_STRING
                | if theme == ThemePreset::FrostLight {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            MENU_THEME_FROST,
            PCWSTR(wide("Tema: Frost Light").as_ptr()),
        );
        let _ = AppendMenuW(
            hmenu,
            MF_STRING
                | if theme == ThemePreset::MidnightGlass {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            MENU_THEME_MIDNIGHT,
            PCWSTR(wide("Tema: Midnight Glass").as_ptr()),
        );
        let _ = AppendMenuW(
            hmenu,
            MF_STRING
                | if theme == ThemePreset::BurgundyGlass {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            MENU_THEME_BURGUNDY,
            PCWSTR(wide("Tema: Burgundy Glass").as_ptr()),
        );
        let _ = AppendMenuW(
            hmenu,
            MF_STRING
                | if theme == ThemePreset::EmeraldGlass {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            MENU_THEME_EMERALD,
            PCWSTR(wide("Tema: Emerald Glass").as_ptr()),
        );
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            hmenu,
            MF_STRING | if show_fans { MF_CHECKED } else { MF_UNCHECKED },
            MENU_TOGGLE_FANS,
            PCWSTR(wide("Mostra Ventole sul pannello").as_ptr()),
        );
        let pause_label = if paused {
            "Riprendi streaming"
        } else {
            "Metti in pausa"
        };
        let _ = AppendMenuW(hmenu, MF_STRING, MENU_PAUSE, PCWSTR(wide(pause_label).as_ptr()));
        let _ = AppendMenuW(hmenu, MF_STRING, MENU_EXIT, PCWSTR(wide("Esci").as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(hmenu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = PostMessageW(hwnd, 0, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(hmenu);
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TIMER_UI_POLL_ID => {
            on_ui_poll_tick();
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                open_or_focus_window();
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                MENU_OPEN => open_or_focus_window(),
                MENU_WEATHER => {
                    open_or_focus_window();
                    handle_ui_action(UiAction::FocusCityInput);
                }
                MENU_THEME_FROST => handle_ui_action(UiAction::SetTheme(ThemePreset::FrostLight)),
                MENU_THEME_MIDNIGHT => {
                    handle_ui_action(UiAction::SetTheme(ThemePreset::MidnightGlass))
                }
                MENU_THEME_BURGUNDY => {
                    handle_ui_action(UiAction::SetTheme(ThemePreset::BurgundyGlass))
                }
                MENU_THEME_EMERALD => {
                    handle_ui_action(UiAction::SetTheme(ThemePreset::EmeraldGlass))
                }
                MENU_TOGGLE_FANS => handle_ui_action(UiAction::ToggleShowFans),
                MENU_PAUSE => {
                    APP_STATE.with(|cell| {
                        if let Some(rt) = cell.borrow_mut().as_mut() {
                            let prev = rt.paused_flag.load(Ordering::Relaxed);
                            rt.paused_flag.store(!prev, Ordering::Relaxed);
                            rt.ui_static_dirty = true;
                        }
                    });
                }
                MENU_EXIT => {
                    let _ = KillTimer(hwnd, TIMER_UI_POLL_ID);
                    close_window_to_tray();
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn client_to_logical(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px = (lparam.0 & 0xFFFF) as i16 as f32;
    let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let cw = (rc.right - rc.left).max(1) as f32;
    let ch = (rc.bottom - rc.top).max(1) as f32;
    let (lw, lh) = APP_STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|rt| (rt.ui_logical_w as f32, rt.ui_logical_h as f32))
            .unwrap_or((DEFAULT_LOGICAL_W as f32, DEFAULT_LOGICAL_H as f32))
    });
    (px * (lw / cw), py * (lh / ch))
}

fn slider_action_from_pos(hit: &HitTarget, kind: SliderKind, px: f32) -> UiAction {
    let sx = hit.x + 8.0;
    let sw = (hit.w - 16.0).max(1.0);
    let frac = ((px - sx) / sw).clamp(0.0, 1.0);
    match kind {
        SliderKind::BgDim => UiAction::SetBgDim((frac * 80.0).round() as u8),
        SliderKind::JpegQuality => UiAction::SetJpegQuality((50.0 + frac * 45.0).round() as u8),
    }
}

unsafe extern "system" fn ui_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => {
            close_window_to_tray();
            LRESULT(0)
        }
        WM_ENTERSIZEMOVE => {
            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    rt.in_size_move = true;
                }
            });
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    rt.in_size_move = false;
                    rt.ui_static_dirty = true;
                }
            });
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                if IsZoomed(hwnd).as_bool() {
                    let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                        params.rgrc[0] = mi.rcWork;
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            mmi.ptMinTrackSize.x = (MIN_LOGICAL_W as f32 * dpi).round() as i32;
            mmi.ptMinTrackSize.y = (MIN_LOGICAL_H as f32 * dpi).round() as i32;
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                mmi.ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                mmi.ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                mmi.ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                mmi.ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            if !IsZoomed(hwnd).as_bool() {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut wr = RECT::default();
                if GetWindowRect(hwnd, &mut wr).is_ok() {
                    let b = 8i32;
                    let left = sx < wr.left + b;
                    let right = sx >= wr.right - b;
                    let top = sy < wr.top + b;
                    let bottom = sy >= wr.bottom - b;
                    let hit = match (left, right, top, bottom) {
                        (true, _, true, _) => Some(HTTOPLEFT),
                        (_, true, true, _) => Some(HTTOPRIGHT),
                        (true, _, _, true) => Some(HTBOTTOMLEFT),
                        (_, true, _, true) => Some(HTBOTTOMRIGHT),
                        (true, _, _, _) => Some(HTLEFT),
                        (_, true, _, _) => Some(HTRIGHT),
                        (_, _, true, _) => Some(HTTOP),
                        (_, _, _, true) => Some(HTBOTTOM),
                        _ => None,
                    };
                    if let Some(code) = hit {
                        return LRESULT(code as isize);
                    }
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SIZE => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let cw = (rc.right - rc.left).max(1) as f32;
            let ch = (rc.bottom - rc.top).max(1) as f32;
            let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            let lw = (cw / dpi).round().max(MIN_LOGICAL_W as f32) as u32;
            let lh = (ch / dpi).round().max(MIN_LOGICAL_H as f32) as u32;

            let pref = if IsZoomed(hwnd).as_bool() {
                DWMWCP_DONOTROUND
            } else {
                DWMWCP_ROUND
            };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const _ as *const std::ffi::c_void,
                std::mem::size_of_val(&pref) as u32,
            );

            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    if rt.ui_logical_w != lw || rt.ui_logical_h != lh {
                        rt.ui_logical_w = lw;
                        rt.ui_logical_h = lh;
                        rt.ui_pixmap = tiny_skia::Pixmap::new(lw, lh);
                        rt.ui_static_dirty = true;
                    }
                }
            });
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let pos = client_to_logical(hwnd, lparam);
            let mut slider_act: Option<UiAction> = None;
            let mut hover_changed = false;

            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    rt.hover_pos = Some(pos);
                    if let Some(kind) = rt.active_slider {
                        if let Some(s) = rt.ui_hits.iter().find(|h| h.slider == Some(kind)) {
                            slider_act = Some(slider_action_from_pos(s, kind, pos.0));
                        }
                    } else {
                        let next_idx = rt.ui_hits.iter().position(|h| h.contains(pos.0, pos.1));
                        if next_idx != rt.last_hover_idx {
                            rt.last_hover_idx = next_idx;
                            rt.ui_static_dirty = true;
                            hover_changed = true;
                        }
                    }
                }
            });

            if let Some(act) = slider_act {
                handle_ui_action(act);
            } else if hover_changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let pos = client_to_logical(hwnd, lparam);
            let hit_any = APP_STATE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|rt| rt.ui_hits.iter().any(|h| h.contains(pos.0, pos.1)))
                    .unwrap_or(false)
            });
            if !hit_any && pos.1 <= 56.0 {
                handle_ui_action(UiAction::ToggleMaximize);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let pos = client_to_logical(hwnd, lparam);
            let mut matched: Option<UiAction> = None;
            let mut unfocus_city = false;

            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    if let Some(hit) = rt.ui_hits.iter().find(|h| h.contains(pos.0, pos.1)) {
                        if hit.action != UiAction::FocusCityInput && rt.city_focused {
                            unfocus_city = true;
                        }
                        if let Some(kind) = hit.slider {
                            rt.active_slider = Some(kind);
                            matched = Some(slider_action_from_pos(hit, kind, pos.0));
                        } else {
                            matched = Some(hit.action);
                        }
                    } else if rt.city_focused {
                        unfocus_city = true;
                    }
                    if unfocus_city {
                        rt.city_focused = false;
                        rt.ui_static_dirty = true;
                    }
                }
            });

            if let Some(act) = matched {
                handle_ui_action(act);
            } else if pos.1 <= 56.0 && !IsZoomed(hwnd).as_bool() {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            } else if unfocus_city {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    rt.active_slider = None;
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let mut action: Option<UiAction> = None;
            let mut dirty = false;
            APP_STATE.with(|cell| {
                if let Some(rt) = cell.borrow_mut().as_mut() {
                    if rt.city_focused {
                        if vk == 0x08 {
                            // VK_BACK
                            rt.city_draft.pop();
                            rt.ui_static_dirty = true;
                            dirty = true;
                        } else if vk == 0x0D {
                            // VK_RETURN
                            action = Some(UiAction::ApplyWeatherCity);
                        } else if vk == 0x1B {
                            // VK_ESCAPE
                            rt.city_focused = false;
                            rt.city_draft = rt.cfg.weather_city.clone();
                            rt.ui_static_dirty = true;
                            dirty = true;
                        }
                    }
                }
            });
            if let Some(act) = action {
                handle_ui_action(act);
            } else if dirty {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let code = wparam.0 as u32;
            if let Some(ch) = char::from_u32(code) {
                if !ch.is_control() {
                    let mut dirty = false;
                    APP_STATE.with(|cell| {
                        if let Some(rt) = cell.borrow_mut().as_mut() {
                            if rt.city_focused && rt.city_draft.chars().count() < 32 {
                                rt.city_draft.push(ch);
                                rt.ui_static_dirty = true;
                                dirty = true;
                            }
                        }
                    });
                    if dirty {
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dst_w = (rc.right - rc.left).max(1);
            let dst_h = (rc.bottom - rc.top).max(1);
            let is_maximized = IsZoomed(hwnd).as_bool();

            APP_STATE.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(rt) = guard.as_mut() else {
                    return;
                };
                if let Some((_, at)) = rt.notice {
                    if at.elapsed() > Duration::from_secs(3) {
                        rt.notice = None;
                        rt.ui_static_dirty = true;
                    }
                }

                let (tele, pv_rgba, pv_w, pv_h, fseq) = rt
                    .shared_panel
                    .lock()
                    .map(|sp| {
                        (
                            sp.tele.clone(),
                            sp.panel_rgba.clone(),
                            sp.panel_w,
                            sp.panel_h,
                            sp.frame_seq,
                        )
                    })
                    .unwrap_or_else(|_| {
                        (
                            TelemetrySnapshot::default(),
                            Vec::new(),
                            rt.cfg.width,
                            rt.cfg.height,
                            0,
                        )
                    });

                let lw = rt.ui_logical_w.max(MIN_LOGICAL_W);
                let lh = rt.ui_logical_h.max(MIN_LOGICAL_H);
                let mut pm = match rt.ui_pixmap.take() {
                    Some(p) if p.width() == lw && p.height() == lh => p,
                    _ => {
                        rt.ui_static_dirty = true;
                        match tiny_skia::Pixmap::new(lw, lh) {
                            Some(p) => p,
                            None => return,
                        }
                    }
                };

                if rt.ui_static_dirty || rt.ui_preview_rect.is_none() {
                    let disp = rt.display.status();
                    let weather = rt
                        .weather_shared
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    let paused = rt.paused_flag.load(Ordering::Relaxed);
                    let notice_ref = rt.notice.as_ref().map(|(s, _)| s.as_str());
                    let text = rt.ui_text.get_or_insert_with(TextRenderer::new);
                    let state = DesktopUiState {
                        cfg: &rt.cfg,
                        tele: &tele,
                        weather: &weather,
                        disp: &disp,
                        preview_rgba: &pv_rgba,
                        preview_w: pv_w,
                        preview_h: pv_h,
                        paused,
                        is_maximized,
                        hover_pos: rt.hover_pos,
                        city_draft: &rt.city_draft,
                        city_focused: rt.city_focused,
                        notice: notice_ref,
                    };
                    let out = render_desktop_window(&mut pm.as_mut(), text, &state);
                    rt.ui_hits = out.hits;
                    rt.ui_preview_rect = Some(out.preview_rect);
                    rt.ui_static_dirty = false;
                    rt.last_frame_seq = fseq;

                    let src = pm.data();
                    rt.ui_bgra_buf.resize(src.len(), 0);
                    for (s, d) in src.chunks_exact(4).zip(rt.ui_bgra_buf.chunks_exact_mut(4)) {
                        d[0] = s[2];
                        d[1] = s[1];
                        d[2] = s[0];
                        d[3] = 255;
                    }
                } else if fseq != rt.last_frame_seq {
                    // Fast path: only update preview pixels without redrawing the desktop UI
                    if let Some(pr) = rt.ui_preview_rect {
                        let mut pm_mut = pm.as_mut();
                        draw_rounded_rgba_image(
                            &mut pm_mut,
                            pr.x,
                            pr.y,
                            pr.w,
                            pr.h,
                            pr.radius,
                            pv_w,
                            pv_h,
                            &pv_rgba,
                        );
                        let src = pm.data();
                        let x0 = (pr.x.floor() as usize).min(lw as usize);
                        let y0 = (pr.y.floor() as usize).min(lh as usize);
                        let x1 = ((pr.x + pr.w).ceil() as usize).min(lw as usize);
                        let y1 = ((pr.y + pr.h).ceil() as usize).min(lh as usize);
                        for py in y0..y1 {
                            let row_start = py * lw as usize;
                            for px in x0..x1 {
                                let i = (row_start + px) * 4;
                                rt.ui_bgra_buf[i] = src[i + 2];
                                rt.ui_bgra_buf[i + 1] = src[i + 1];
                                rt.ui_bgra_buf[i + 2] = src[i];
                                rt.ui_bgra_buf[i + 3] = 255;
                            }
                        }
                    }
                    rt.last_frame_seq = fseq;
                }

                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: lw as i32,
                        biHeight: -(lh as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let _ = StretchDIBits(
                    hdc,
                    0,
                    0,
                    dst_w,
                    dst_h,
                    0,
                    0,
                    lw as i32,
                    lh as i32,
                    Some(rt.ui_bgra_buf.as_ptr() as *const std::ffi::c_void),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                rt.ui_pixmap = Some(pm);
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn add_tray_icon(hwnd: HWND, hicon: HICON) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: hicon,
        ..Default::default()
    };
    let tip = wide("MarsDisplay · Liquid Glass LCD Controller");
    let copy_len = tip.len().min(nid.szTip.len() - 1);
    nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn create_liquid_glass_tray_icon() -> HICON {
    let size = 32u32;
    let mut pm = tiny_skia::Pixmap::new(size, size).expect("tray icon pixmap");
    let mut mut_pm = pm.as_mut();
    draw_pill(
        &mut mut_pm,
        2.0,
        2.0,
        28.0,
        28.0,
        crate::render::theme::Rgba::rgb(12, 24, 48),
        crate::render::theme::Rgba::new(255, 255, 255, 160),
    );
    draw_circle(
        &mut mut_pm,
        16.0,
        16.0,
        7.0,
        crate::render::theme::Rgba::rgb(96, 165, 250),
    );
    draw_circle(
        &mut mut_pm,
        13.5,
        13.5,
        2.4,
        crate::render::theme::Rgba::new(255, 255, 255, 210),
    );

    let mut bgra = vec![0u8; (size * size * 4) as usize];
    for (s, d) in pm.data().chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }

    unsafe {
        let hdc = CreateCompatibleDC(None);
        let color_bmp = CreateBitmap(
            size as i32,
            size as i32,
            1,
            32,
            Some(bgra.as_ptr() as *const std::ffi::c_void),
        );
        let mask_buf = vec![0u8; (size * size / 8) as usize];
        let mask_bmp = CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_buf.as_ptr() as *const std::ffi::c_void),
        );
        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        let _ = DeleteDC(hdc);
        icon
    }
}
