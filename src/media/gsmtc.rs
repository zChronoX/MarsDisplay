//! Lettura del brano da Windows (GSMTC): Spotify, YouTube Music, YouTube nel browser, ecc.

use crate::app::Shared;
use crate::media::{CoverArt, MediaPlatform, MediaSnapshot};
use image::imageops::FilterType;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamWithContentType};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};

/// Differenza tra l'epoca FILETIME (1601) e quella Unix (1970), in unità da 100 ns.
const FILETIME_UNIX_DIFF_100NS: i64 = 116_444_736_000_000_000;

/// Brano corrente: titolo, piattaforma e copertina vengono ricalcolati solo al cambio brano.
#[derive(Default)]
struct TrackCache {
    key: String,
    cover: Option<Arc<CoverArt>>,
    platform: (MediaPlatform, String),
}

pub fn spawn_media_poller(shared: Arc<Shared>) {
    std::thread::Builder::new()
        .name("mars-media".to_string())
        .spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let mut cache = TrackCache::default();
            let mut manager = None;
            let mut last = MediaSnapshot::default();
            loop {
                // All'avvio con Windows il servizio può non essere ancora pronto: si riprova
                if manager.is_none() {
                    manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                        .ok()
                        .and_then(|op| op.get().ok());
                }
                if let Some(mgr) = &manager {
                    let next = poll_current_session(mgr, &mut cache);
                    // Aggiorna (e sveglia il pannello) solo se qualcosa di visibile è cambiato
                    if !next.same_display(&last) {
                        last = next.clone();
                        shared.media.set(next);
                        shared.wake();
                    }
                }
                std::thread::sleep(Duration::from_millis(if manager.is_some() {
                    1000
                } else {
                    5000
                }));
            }
        })
        .ok();
}

fn poll_current_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
    cache: &mut TrackCache,
) -> MediaSnapshot {
    let Ok(session) = mgr.GetCurrentSession() else {
        return MediaSnapshot::default();
    };
    let source_raw = session
        .SourceAppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|p| p.PlaybackStatus())
        .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    let props = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok());
    let text =
        |f: Option<windows::core::HSTRING>| f.map(|s| s.to_string_lossy()).unwrap_or_default();
    let (title, artist, album) = match &props {
        Some(p) => (
            text(p.Title().ok()),
            text(p.Artist().ok()),
            text(p.AlbumTitle().ok()),
        ),
        None => Default::default(),
    };

    let key = format!("{source_raw}\0{title}\0{artist}\0{album}");
    if key != cache.key {
        cache.key = key;
        cache.platform = detect_platform(&source_raw, &title, &artist);
        cache.cover = props
            .as_ref()
            .and_then(|p| p.Thumbnail().ok())
            .and_then(|thumb| read_cover_stream(&thumb.OpenReadAsync().ok()?.get().ok()?));
    }

    let (mut position_secs, mut duration_secs) = (0.0, 0.0);
    if let Ok(tl) = session.GetTimelineProperties() {
        let secs = |d: windows::core::Result<windows::Foundation::TimeSpan>| {
            d.map(|d| d.Duration as f64 / 1e7).unwrap_or(0.0)
        };
        let start = secs(tl.StartTime());
        duration_secs = (secs(tl.EndTime()) - start).max(0.0);
        position_secs = secs(tl.Position()) - start;
        // Spotify e i browser aggiornano la posizione di rado: si aggiunge il tempo trascorso
        // dall'ultimo aggiornamento, come fa il DeskPanel
        if is_playing && duration_secs > 0.0 {
            if let Ok(lu) = tl.LastUpdatedTime() {
                let now_100ns = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos() as i64 / 100)
                    .unwrap_or(0);
                let elapsed =
                    (now_100ns - (lu.UniversalTime - FILETIME_UNIX_DIFF_100NS)) as f64 / 1e7;
                if (0.0..=duration_secs + 5.0).contains(&elapsed) {
                    position_secs += elapsed;
                }
            }
        }
        position_secs = position_secs.clamp(0.0, duration_secs);
    }

    MediaSnapshot {
        active: !title.is_empty() || !artist.is_empty(),
        is_playing,
        title,
        artist,
        source_app: cache.platform.1.clone(),
        platform: cache.platform.0,
        position_secs,
        duration_secs,
        cover_rgba: cache.cover.clone(),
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
    let resized = img
        .resize_to_fill(128, 128, FilterType::Triangle)
        .to_rgba8();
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
