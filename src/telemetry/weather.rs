use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherIcon {
    Sun,
    PartlyCloudy,
    Cloud,
    Fog,
    Rain,
    Snow,
    Storm,
}

#[derive(Debug, Clone)]
pub struct WeatherSnapshot {
    pub city: String,
    pub temp_c: Option<f32>,
    pub min_c: Option<f32>,
    pub max_c: Option<f32>,
    pub condition: String,
    pub icon: WeatherIcon,
    pub ok: bool,
}

impl Default for WeatherSnapshot {
    fn default() -> Self {
        Self {
            city: "Milano".to_string(),
            temp_c: None,
            min_c: None,
            max_c: None,
            condition: "Caricamento…".to_string(),
            icon: WeatherIcon::PartlyCloudy,
            ok: false,
        }
    }
}

impl WeatherSnapshot {
    pub fn sample_demo() -> Self {
        Self {
            city: "Milano".to_string(),
            temp_c: Some(18.0),
            min_c: Some(11.0),
            max_c: Some(21.0),
            condition: "Sereno".to_string(),
            icon: WeatherIcon::Sun,
            ok: true,
        }
    }
}

pub struct WeatherTrigger {
    pub city: Mutex<String>,
    pub cvar: Condvar,
}

impl WeatherTrigger {
    pub fn new(initial_city: String) -> Arc<Self> {
        Arc::new(Self {
            city: Mutex::new(initial_city),
            cvar: Condvar::new(),
        })
    }

    pub fn set_city(&self, new_city: &str) {
        if let Ok(mut g) = self.city.lock() {
            *g = new_city.trim().to_string();
        }
        self.cvar.notify_all();
    }
}

pub fn spawn_weather_poller(
    trigger: Arc<WeatherTrigger>,
    shared: Arc<Mutex<WeatherSnapshot>>,
) {
    std::thread::Builder::new()
        .name("mars-weather".to_string())
        .spawn(move || {
            let mut last_city = String::new();
            loop {
                let city = trigger
                    .city
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "Milano".to_string());
                if !city.is_empty() {
                    if let Ok(snap) = fetch_weather_open_meteo(&city) {
                        if let Ok(mut out) = shared.lock() {
                            *out = snap;
                        }
                    } else if city != last_city {
                        if let Ok(mut out) = shared.lock() {
                            out.city = city.clone();
                            out.condition = "Offline".to_string();
                            out.ok = false;
                        }
                    }
                    last_city = city;
                }

                let guard = trigger.city.lock().unwrap();
                let _ = trigger.cvar.wait_timeout(guard, Duration::from_secs(15 * 60));
            }
        })
        .ok();
}

fn fetch_weather_open_meteo(city: &str) -> Result<WeatherSnapshot, String> {
    let encoded = url_encode(city.trim());
    let geo_path = format!(
        "/v1/search?name={encoded}&count=1&language=it&format=json"
    );
    let geo_body = winhttp_get("geocoding-api.open-meteo.com", 443, &geo_path, true, 5000)?;
    let geo_json: serde_json::Value =
        serde_json::from_str(&geo_body).map_err(|e| format!("geo json: {e}"))?;
    let first = geo_json
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| "città non trovata".to_string())?;

    let lat = first
        .get("latitude")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "lat mancante".to_string())?;
    let lon = first
        .get("longitude")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "lon mancante".to_string())?;
    let resolved_name = first
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(city)
        .to_string();

    let fc_path = format!(
        "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1"
    );
    let fc_body = winhttp_get("api.open-meteo.com", 443, &fc_path, true, 5000)?;
    parse_open_meteo_forecast_json(&resolved_name, &fc_body)
}

pub fn parse_open_meteo_forecast_json(
    city_name: &str,
    json_str: &str,
) -> Result<WeatherSnapshot, String> {
    let val: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("forecast json: {e}"))?;
    let current = val
        .get("current")
        .ok_or_else(|| "missing current".to_string())?;
    let temp_c = current
        .get("temperature_2m")
        .and_then(|v| v.as_f64())
        .map(|f| f as f32);
    let code = current
        .get("weather_code")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let daily = val.get("daily");
    let min_c = daily
        .and_then(|d| d.get("temperature_2m_min"))
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_f64())
        .map(|f| f as f32);
    let max_c = daily
        .and_then(|d| d.get("temperature_2m_max"))
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_f64())
        .map(|f| f as f32);

    let (condition, icon) = wmo_code_to_italian(code);
    Ok(WeatherSnapshot {
        city: city_name.to_string(),
        temp_c,
        min_c,
        max_c,
        condition: condition.to_string(),
        icon,
        ok: temp_c.is_some(),
    })
}

fn wmo_code_to_italian(code: u32) -> (&'static str, WeatherIcon) {
    match code {
        0 => ("Sereno", WeatherIcon::Sun),
        1 | 2 => ("Poco nuv.", WeatherIcon::PartlyCloudy),
        3 => ("Nuvoloso", WeatherIcon::Cloud),
        45 | 48 => ("Nebbia", WeatherIcon::Fog),
        51..=67 | 80..=82 => ("Pioggia", WeatherIcon::Rain),
        71..=77 | 85 | 86 => ("Neve", WeatherIcon::Snow),
        95..=99 => ("Temporale", WeatherIcon::Storm),
        _ => ("Variabile", WeatherIcon::PartlyCloudy),
    }
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn winhttp_get(
    host: &str,
    port: u16,
    path: &str,
    https: bool,
    timeout_ms: i32,
) -> Result<String, String> {
    let ua = wide("MarsDisplay/1.0");
    let h_host = wide(host);
    let h_path = wide(path);
    let h_get = wide("GET");

    unsafe {
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            None,
            None,
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".to_string());
        }
        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let conn = WinHttpConnect(session, PCWSTR(h_host.as_ptr()), port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".to_string());
        }

        let flags = if https { WINHTTP_FLAG_SECURE } else { Default::default() };
        let req = WinHttpOpenRequest(
            conn,
            PCWSTR(h_get.as_ptr()),
            PCWSTR(h_path.as_ptr()),
            None,
            None,
            std::ptr::null(),
            flags,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".to_string());
        }

        let ok = WinHttpSendRequest(req, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(req, std::ptr::null_mut()).is_ok();
        let mut bytes = Vec::new();
        if ok {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                    break;
                }
                let old_len = bytes.len();
                bytes.resize(old_len + avail as usize, 0);
                let mut read: u32 = 0;
                if WinHttpReadData(
                    req,
                    bytes[old_len..].as_mut_ptr() as *mut std::ffi::c_void,
                    avail,
                    &mut read,
                )
                .is_err()
                {
                    break;
                }
                bytes.truncate(old_len + read as usize);
                if bytes.len() > 2 * 1024 * 1024 {
                    break;
                }
            }
        }

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);

        if !ok {
            return Err("WinHttp request failed".to_string());
        }
        String::from_utf8(bytes).map_err(|e| format!("utf8: {e}"))
    }
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_meteo_forecast_json() {
        let sample = r#"{
            "current": { "temperature_2m": 19.4, "weather_code": 2 },
            "daily": { "temperature_2m_min": [10.8], "temperature_2m_max": [22.1] }
        }"#;
        let parsed = parse_open_meteo_forecast_json("Milano", sample).expect("parse weather");
        assert_eq!(parsed.city, "Milano");
        assert_eq!(parsed.temp_c, Some(19.4));
        assert_eq!(parsed.min_c, Some(10.8));
        assert_eq!(parsed.max_c, Some(22.1));
        assert_eq!(parsed.condition, "Poco nuv.");
        assert_eq!(parsed.icon, WeatherIcon::PartlyCloudy);
        assert!(parsed.ok);
    }
}
