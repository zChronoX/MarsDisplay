use image::imageops::FilterType;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamWithContentType};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaPlatform {
    Spotify,
    YouTubeMusic,
    YouTube,
    AppleMusic,
    #[default]
    Other,
}

#[derive(Debug, Clone)]
pub struct CoverArt {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct MediaSnapshot {
    pub active: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub platform: MediaPlatform,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub cover_rgba: Option<Arc<CoverArt>>,
}

impl MediaSnapshot {
    pub fn sample_demo() -> Self {
        let size = 128u32;
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let fx = x as f32 / size as f32;
                let fy = y as f32 / size as f32;
                let dx = fx - 0.5;
                let dy = fy - 0.45;
                let glow = (1.0 - ((dx * dx + dy * dy).sqrt() * 1.9).min(1.0)).powf(1.8);
                let r = (18.0 + fx * 38.0 + glow * 95.0).clamp(0.0, 255.0) as u8;
                let g = (48.0 + (1.0 - fy) * 85.0 + glow * 130.0).clamp(0.0, 255.0) as u8;
                let b = (62.0 + fy * 70.0 + glow * 115.0).clamp(0.0, 255.0) as u8;
                let idx = ((y * size + x) * 4) as usize;
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            }
        }
        Self {
            active: true,
            is_playing: true,
            title: "Midnight City (Liquid Glass Mix)".to_string(),
            artist: "M83".to_string(),
            source_app: "Spotify".to_string(),
            platform: MediaPlatform::Spotify,
            position_secs: 118.0,
            duration_secs: 244.0,
            cover_rgba: Some(Arc::new(CoverArt {
                width: size,
                height: size,
                rgba,
            })),
        }
    }
}

pub fn spawn_media_poller(shared: Arc<Mutex<MediaSnapshot>>) {
    std::thread::Builder::new()
        .name("mars-media-gsmtc".to_string())
        .spawn(move || {
            let _hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let mut cached_key = String::new();
            let mut cached_cover: Option<Arc<CoverArt>> = None;

            let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.get().ok());

            loop {
                if let Some(ref mgr) = manager {
                    let next = poll_current_session(mgr, &mut cached_key, &mut cached_cover);
                    if let Ok(mut guard) = shared.lock() {
                        *guard = next;
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })
        .ok();
}

fn poll_current_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
    cached_key: &mut String,
    cached_cover: &mut Option<Arc<CoverArt>>,
) -> MediaSnapshot {
    let Ok(session) = mgr.GetCurrentSession() else {
        return MediaSnapshot::default();
    };

    let source_raw = session
        .SourceAppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let playback_info = session.GetPlaybackInfo().ok();
    let is_playing = playback_info
        .as_ref()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);

    let props = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok());

    let (title, artist, album) = if let Some(ref p) = props {
        (
            p.Title().map(|s| s.to_string_lossy()).unwrap_or_default(),
            p.Artist().map(|s| s.to_string_lossy()).unwrap_or_default(),
            p.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default(),
        )
    } else {
        (String::new(), String::new(), String::new())
    };

    let (platform, source_app) = detect_platform(&source_raw, &title, &artist);

    let track_key = format!("{title}\0{artist}\0{album}");
    if track_key != *cached_key {
        *cached_key = track_key;
        *cached_cover = props
            .as_ref()
            .and_then(|p| p.Thumbnail().ok())
            .and_then(|thumb| {
                let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
                read_cover_stream(&stream)
            });
    }

    let (position_secs, duration_secs) = if let Ok(tl) = session.GetTimelineProperties() {
        let pos = tl
            .Position()
            .map(|d| d.Duration as f64 / 10_000_000.0)
            .unwrap_or(0.0);
        let end = tl
            .EndTime()
            .map(|d| d.Duration as f64 / 10_000_000.0)
            .unwrap_or(0.0);
        let start = tl
            .StartTime()
            .map(|d| d.Duration as f64 / 10_000_000.0)
            .unwrap_or(0.0);
        let dur = (end - start).max(0.0);
        ((pos - start).clamp(0.0, dur.max(0.0)), dur)
    } else {
        (0.0, 0.0)
    };

    let active = !title.is_empty() || !artist.is_empty();

    MediaSnapshot {
        active,
        is_playing,
        title,
        artist,
        source_app,
        platform,
        position_secs,
        duration_secs,
        cover_rgba: cached_cover.clone(),
    }
}

fn read_cover_stream(stream: &IRandomAccessStreamWithContentType) -> Option<Arc<CoverArt>> {
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 12 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(stream).ok()?;
    let loaded = reader.LoadAsync(size).ok()?.get().ok()?;
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let _ = reader.Close();

    let img = image::load_from_memory(&bytes).ok()?;
    let resized = img.resize_to_fill(128, 128, FilterType::Triangle).to_rgba8();
    let (w, h) = resized.dimensions();
    Some(Arc::new(CoverArt {
        width: w,
        height: h,
        rgba: resized.into_raw(),
    }))
}

fn detect_platform(raw_id: &str, title: &str, artist: &str) -> (MediaPlatform, String) {
    let low = raw_id.to_ascii_lowercase();
    if low.contains("spotify") {
        return (MediaPlatform::Spotify, "Spotify".to_string());
    }
    if low.contains("youtubemusic") || low.contains("music.youtube") {
        return (MediaPlatform::YouTubeMusic, "YouTube Music".to_string());
    }
    if low.contains("youtube") {
        return (MediaPlatform::YouTube, "YouTube".to_string());
    }
    if low.contains("applemusic") || low.contains("itunes") {
        return (MediaPlatform::AppleMusic, "Apple Music".to_string());
    }

    let is_browser = low.contains("chrome")
        || low.contains("msedge")
        || low.contains("firefox")
        || low.contains("brave")
        || low.contains("opera")
        || low.contains("vivaldi");

    if is_browser {
        if let Some((plat, name)) = detect_browser_web_player(title, artist) {
            return (plat, name);
        }
    }

    let fallback = if low.contains("chrome") {
        "Chrome".to_string()
    } else if low.contains("msedge") {
        "Edge".to_string()
    } else if low.contains("firefox") {
        "Firefox".to_string()
    } else if low.contains("brave") {
        "Brave".to_string()
    } else if let Some(stem) = raw_id.split('.').next() {
        let s = stem.trim();
        if s.is_empty() {
            "Media".to_string()
        } else {
            s.chars().take(16).collect()
        }
    } else {
        "Media".to_string()
    };
    (MediaPlatform::Other, fallback)
}

fn detect_browser_web_player(title: &str, artist: &str) -> Option<(MediaPlatform, String)> {
    let titles = collect_visible_window_titles();
    let t_low = title.to_ascii_lowercase();
    let a_low = artist.to_ascii_lowercase();

    // Prefer window matching the active track/artist
    for pass in 0..2 {
        for wt in &titles {
            let w_low = wt.to_ascii_lowercase();
            let track_match = pass == 1
                || (!t_low.is_empty() && w_low.contains(&t_low))
                || (!a_low.is_empty() && w_low.contains(&a_low));
            if !track_match {
                continue;
            }
            if w_low.contains("youtube music") {
                return Some((MediaPlatform::YouTubeMusic, "YouTube Music".to_string()));
            }
            if w_low.contains("youtube") {
                return Some((MediaPlatform::YouTube, "YouTube".to_string()));
            }
            if w_low.contains("spotify") {
                return Some((MediaPlatform::Spotify, "Spotify".to_string()));
            }
        }
    }
    None
}

fn collect_visible_window_titles() -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    let ptr = &mut titles as *mut Vec<String>;
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() {
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let s = String::from_utf16_lossy(&buf[..len as usize]);
                let vec = &mut *(lparam.0 as *mut Vec<String>);
                vec.push(s);
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(ptr as isize));
    }
    titles
}
