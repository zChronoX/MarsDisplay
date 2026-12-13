//! Testi dell'interfaccia in italiano e inglese.
//!
//! La lingua si sceglie nella finestra delle impostazioni; finché non la si sceglie segue la
//! lingua di Windows (italiano se Windows è in italiano, inglese negli altri casi).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    It,
    En,
}

impl Lang {
    /// Lingua dell'interfaccia di Windows.
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
            // LANG_ITALIAN = 0x10 (lingua primaria nei 10 bit bassi)
            if id & 0x3FF == 0x10 {
                Lang::It
            } else {
                Lang::En
            }
        }
        #[cfg(not(windows))]
        {
            Lang::It
        }
    }

    pub fn tr(self) -> &'static Tr {
        match self {
            Lang::It => &IT,
            Lang::En => &EN,
        }
    }

    /// Numero con i decimali: "4,15" in italiano, "4.15" in inglese.
    pub fn dec(self, v: f32, decimals: usize) -> String {
        let s = format!("{v:.decimals$}");
        match self {
            Lang::It => s.replace('.', ","),
            Lang::En => s,
        }
    }

    /// `day_of_week`: 0 = domenica. "Sabato 12 dicembre" / "Saturday, December 12".
    pub fn date(self, day_of_week: u16, day: u16, month: u16) -> String {
        let t = self.tr();
        let dow = t.days[(day_of_week as usize) % 7];
        let mon = t.months[(month.clamp(1, 12) - 1) as usize];
        match self {
            Lang::It => format!("{dow} {day} {mon}"),
            Lang::En => format!("{dow}, {mon} {day}"),
        }
    }
}

/// Condizione meteo, tradotta al momento del disegno.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Loading,
    Offline,
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
    Variable,
}

pub struct Tr {
    pub days: [&'static str; 7],
    pub months: [&'static str; 12],
    pub sky: [&'static str; 10],

    // Pannello
    pub load: &'static str,
    pub power: &'static str,
    pub clock: &'static str,
    pub vram: &'static str,
    pub board: &'static str,
    pub chipset: &'static str,
    pub gpu_bus: &'static str,
    pub processes: &'static str,
    pub memory: &'static str,
    pub disk_c: &'static str,
    pub nothing_playing: &'static str,
    pub playing: &'static str,

    // Finestra: sezioni e righe
    pub sec_panel: &'static str,
    pub sec_weather: &'static str,
    pub sec_link: &'static str,
    pub sec_system: &'static str,
    pub theme: &'static str,
    pub dark: &'static str,
    pub light: &'static str,
    pub language: &'static str,
    pub orientation: &'static str,
    pub background: &'static str,
    pub bg_none: &'static str,
    pub choose: &'static str,
    pub remove: &'static str,
    pub dim: &'static str,
    pub location: &'static str,
    pub apply: &'static str,
    pub city_hint: &'static str,
    pub controller: &'static str,
    pub preview_only: &'static str,
    pub animations: &'static str,
    pub jpeg: &'static str,
    pub sensors: &'static str,
    pub cpu_missing: &'static str,
    pub gpu_missing: &'static str,
    pub app_ram: &'static str,
    pub startup: &'static str,
    pub with_windows: &'static str,
    pub to_tray: &'static str,
    pub reconnect: &'static str,
    pub save_png: &'static str,
    pub open_config: &'static str,
    pub quit: &'static str,
    pub preview_at: &'static str,
    pub rotated: &'static str,

    // Stato del collegamento
    pub paused: &'static str,
    pub usb_waiting: &'static str,
    pub usb_lost: &'static str,

    // Tray, avvisi e finestre di sistema
    pub menu_open: &'static str,
    pub menu_weather: &'static str,
    pub menu_resume: &'static str,
    pub menu_pause: &'static str,
    pub png_saved: &'static str,
    pub weather_set: &'static str,
    pub reconnecting: &'static str,
    pub autostart_err: &'static str,
    pub bg_updated: &'static str,
    pub pick_title: &'static str,
    pub pick_images: &'static str,
    pub pick_all: &'static str,
}

impl Tr {
    pub fn sky(&self, s: Sky) -> &'static str {
        self.sky[s as usize]
    }
}

static IT: Tr = Tr {
    days: [
        "Domenica",
        "Lunedì",
        "Martedì",
        "Mercoledì",
        "Giovedì",
        "Venerdì",
        "Sabato",
    ],
    months: [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ],
    sky: [
        "Caricamento…",
        "Offline",
        "Sereno",
        "Poco nuvoloso",
        "Nuvoloso",
        "Nebbia",
        "Pioggia",
        "Neve",
        "Temporale",
        "Variabile",
    ],
    load: "Carico",
    power: "Potenza",
    clock: "Clock",
    vram: "VRAM",
    board: "Scheda madre",
    chipset: "Chipset",
    gpu_bus: "Bus GPU",
    processes: "Processi",
    memory: "Memoria",
    disk_c: "Disco C:",
    nothing_playing: "Nessun brano in riproduzione",
    playing: "In riproduzione",
    sec_panel: "PANNELLO",
    sec_weather: "METEO",
    sec_link: "COLLEGAMENTO",
    sec_system: "SISTEMA",
    theme: "Tema",
    dark: "Scuro",
    light: "Chiaro",
    language: "Lingua",
    orientation: "Orientamento",
    background: "Sfondo",
    bg_none: "Tinta del tema",
    choose: "Scegli…",
    remove: "Rimuovi",
    dim: "Velo sullo sfondo",
    location: "Località",
    apply: "Applica",
    city_hint: "Città, per esempio Milano",
    controller: "Controller USB",
    preview_only: "Solo anteprima",
    animations: "Animazioni",
    jpeg: "Qualità JPEG",
    sensors: "Sensori",
    cpu_missing: "CPU · apri MSI Afterburner",
    gpu_missing: "GPU · non rilevata",
    app_ram: "RAM dell'app",
    startup: "Avvio",
    with_windows: "Con Windows",
    to_tray: "Ridotto nella tray",
    reconnect: "Riconnetti USB",
    save_png: "Salva PNG",
    open_config: "Apri config.toml",
    quit: "Esci",
    preview_at: "anteprima al",
    rotated: "ruotato",
    paused: "In pausa",
    usb_waiting: "Anteprima · USB in attesa",
    usb_lost: "USB disconnesso · riconnessione…",
    menu_open: "Apri anteprima e impostazioni",
    menu_weather: "Località meteo",
    menu_resume: "Riprendi l'invio al pannello",
    menu_pause: "Metti in pausa",
    png_saved: "PNG salvato sul Desktop",
    weather_set: "Meteo",
    reconnecting: "Riconnessione USB…",
    autostart_err: "Avvio con Windows",
    bg_updated: "Sfondo aggiornato",
    pick_title: "Scegli un'immagine o una GIF di sfondo",
    pick_images: "Immagini e GIF",
    pick_all: "Tutti i file",
};

static EN: Tr = Tr {
    days: [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ],
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    sky: [
        "Loading…",
        "Offline",
        "Clear",
        "Partly cloudy",
        "Cloudy",
        "Fog",
        "Rain",
        "Snow",
        "Thunderstorm",
        "Variable",
    ],
    load: "Load",
    power: "Power",
    clock: "Clock",
    vram: "VRAM",
    board: "Motherboard",
    chipset: "Chipset",
    gpu_bus: "GPU bus",
    processes: "Processes",
    memory: "Memory",
    disk_c: "Disk C:",
    nothing_playing: "Nothing playing",
    playing: "Now playing",
    sec_panel: "PANEL",
    sec_weather: "WEATHER",
    sec_link: "CONNECTION",
    sec_system: "SYSTEM",
    theme: "Theme",
    dark: "Dark",
    light: "Light",
    language: "Language",
    orientation: "Orientation",
    background: "Background",
    bg_none: "Theme color",
    choose: "Choose…",
    remove: "Remove",
    dim: "Background dim",
    location: "Location",
    apply: "Apply",
    city_hint: "City, for example London",
    controller: "USB controller",
    preview_only: "Preview only",
    animations: "Animations",
    jpeg: "JPEG quality",
    sensors: "Sensors",
    cpu_missing: "CPU · open MSI Afterburner",
    gpu_missing: "GPU · not detected",
    app_ram: "App RAM",
    startup: "Startup",
    with_windows: "With Windows",
    to_tray: "Minimized to tray",
    reconnect: "Reconnect USB",
    save_png: "Save PNG",
    open_config: "Open config.toml",
    quit: "Quit",
    preview_at: "preview at",
    rotated: "rotated",
    paused: "Paused",
    usb_waiting: "Preview · waiting for USB",
    usb_lost: "USB disconnected · reconnecting…",
    menu_open: "Open preview and settings",
    menu_weather: "Weather location",
    menu_resume: "Resume sending to the panel",
    menu_pause: "Pause",
    png_saved: "PNG saved to the Desktop",
    weather_set: "Weather",
    reconnecting: "Reconnecting USB…",
    autostart_err: "Start with Windows",
    bg_updated: "Background updated",
    pick_title: "Choose a background image or GIF",
    pick_images: "Images and GIFs",
    pick_all: "All files",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(Lang::It.dec(4.149, 2), "4,15");
        assert_eq!(Lang::En.dec(4.149, 2), "4.15");
        assert_eq!(Lang::It.date(6, 12, 12), "Sabato 12 dicembre");
        assert_eq!(Lang::En.date(6, 12, 12), "Saturday, December 12");
        assert_eq!(Lang::En.tr().sky(Sky::PartlyCloudy), "Partly cloudy");
        assert_eq!(Lang::It.tr().sky(Sky::Storm), "Temporale");
    }
}
