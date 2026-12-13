//! Dati meteo e lettura delle risposte di Open-Meteo (senza dipendenze da Windows).

use std::sync::{Arc, Condvar, Mutex};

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
        1 | 2 => ("Poco nuvoloso", WeatherIcon::PartlyCloudy),
        3 => ("Nuvoloso", WeatherIcon::Cloud),
        45 | 48 => ("Nebbia", WeatherIcon::Fog),
        51..=67 | 80..=82 => ("Pioggia", WeatherIcon::Rain),
        71..=77 | 85 | 86 => ("Neve", WeatherIcon::Snow),
        95..=99 => ("Temporale", WeatherIcon::Storm),
        _ => ("Variabile", WeatherIcon::PartlyCloudy),
    }
}

pub fn url_encode(input: &str) -> String {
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
        assert_eq!(parsed.condition, "Poco nuvoloso");
        assert_eq!(parsed.icon, WeatherIcon::PartlyCloudy);
        assert!(parsed.ok);
    }
}
