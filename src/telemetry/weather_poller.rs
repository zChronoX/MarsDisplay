//! Meteo da Open-Meteo (nessuna chiave API). Coordinate della città messe in cache, aggiornamento
//! ogni 15 minuti, nuovi tentativi rapidi se la rete non è ancora pronta (avvio con Windows).

use crate::app::Shared;
use crate::telemetry::http::https_get;
use crate::telemetry::weather::{
    parse_open_meteo_forecast_json, url_encode, WeatherSnapshot, WeatherTrigger,
};
use std::sync::Arc;
use std::time::Duration;

pub fn spawn_weather_poller(trigger: Arc<WeatherTrigger>, shared: Arc<Shared>) {
    std::thread::Builder::new()
        .name("mars-weather".to_string())
        .spawn(move || {
            // (città richiesta, nome risolto, lat, lon): la ricerca della città si fa una volta sola
            let mut geo: Option<(String, String, f64, f64)> = None;
            let mut failures = 0u32;
            loop {
                let city = trigger.city.lock().map(|g| g.clone()).unwrap_or_default();
                let mut wait = Duration::from_secs(15 * 60);
                if !city.is_empty() {
                    if geo.as_ref().is_none_or(|g| g.0 != city) {
                        geo = geocode(&city)
                            .ok()
                            .map(|(n, la, lo)| (city.clone(), n, la, lo));
                    }
                    let result = match &geo {
                        Some((_, name, lat, lon)) => fetch_forecast(name, *lat, *lon),
                        None => Err("città non trovata".to_string()),
                    };
                    match result {
                        Ok(snap) => {
                            failures = 0;
                            shared.weather.set(snap);
                            shared.wake();
                        }
                        Err(_) => {
                            failures += 1;
                            let mut w = shared.weather.get();
                            if w.city != city || !w.ok {
                                w.city = city.clone();
                                w.condition = "Offline".to_string();
                                w.ok = false;
                                shared.weather.set(w);
                                shared.wake();
                            }
                            // 30 s, 1, 2, 4… fino a 15 minuti
                            wait = Duration::from_secs((30u64 << failures.min(5)).min(15 * 60));
                        }
                    }
                }
                let guard = trigger.city.lock().unwrap_or_else(|e| e.into_inner());
                let _ = trigger.cvar.wait_timeout(guard, wait);
            }
        })
        .ok();
}

fn geocode(city: &str) -> Result<(String, f64, f64), String> {
    let path = format!(
        "/v1/search?name={}&count=1&language=it&format=json",
        url_encode(city.trim())
    );
    let body = https_get("geocoding-api.open-meteo.com", &path, 5000)?;
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("geo json: {e}"))?;
    let first = json
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .ok_or("città non trovata")?;
    let lat = first
        .get("latitude")
        .and_then(|v| v.as_f64())
        .ok_or("lat mancante")?;
    let lon = first
        .get("longitude")
        .and_then(|v| v.as_f64())
        .ok_or("lon mancante")?;
    let name = first
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(city)
        .to_string();
    Ok((name, lat, lon))
}

fn fetch_forecast(name: &str, lat: f64, lon: f64) -> Result<WeatherSnapshot, String> {
    let path = format!(
        "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1"
    );
    let body = https_get("api.open-meteo.com", &path, 5000)?;
    parse_open_meteo_forecast_json(name, &body)
}
