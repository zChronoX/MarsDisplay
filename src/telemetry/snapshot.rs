//! Dati mostrati sul pannello (senza dipendenze da Windows: usati anche dall'anteprima).

use super::hardware::HardwareInfo;
use std::sync::Arc;

pub const HISTORY_LEN: usize = 60;
pub type History = [f32; HISTORY_LEN];

/// Da dove arrivano temperatura e consumo della CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CpuSensorSource {
    #[default]
    None,
    Afterburner,
    HwInfo,
}

impl CpuSensorSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "non disponibile",
            Self::Afterburner => "MSI Afterburner",
            Self::HwInfo => "HWiNFO",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub cpu_usage_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub cpu_freq_mhz: Option<u32>,
    pub cpu_power_w: Option<f32>,
    pub cpu_source: CpuSensorSource,
    pub gpu_name: String,
    pub gpu_usage_pct: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_vram_used_mb: Option<u64>,
    pub gpu_vram_total_mb: Option<u64>,
    pub gpu_clock_mhz: Option<u32>,
    pub gpu_mem_clock_mhz: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_usage_pct: f32,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub disk_usage_pct: f32,
    /// Processi in esecuzione
    pub processes: Option<u32>,
    /// Modelli e caratteristiche fisse (CPU, scheda madre, RAM, bus GPU)
    pub hw: Arc<HardwareInfo>,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub net_ping_ms: Option<u32>,
    pub nvml_active: bool,
    pub cpu_history: History,
    pub gpu_history: History,
    pub net_down_history: History,
    pub net_up_history: History,
    pub app_ram_mb: f32,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            cpu_usage_pct: 0.0,
            cpu_temp_c: None,
            cpu_freq_mhz: None,
            cpu_power_w: None,
            cpu_source: CpuSensorSource::None,
            gpu_name: "GPU".to_string(),
            gpu_usage_pct: None,
            gpu_temp_c: None,
            gpu_vram_used_mb: None,
            gpu_vram_total_mb: None,
            gpu_clock_mhz: None,
            gpu_mem_clock_mhz: None,
            gpu_power_w: None,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_usage_pct: 0.0,
            disk_used_gb: 0.0,
            disk_total_gb: 0.0,
            disk_usage_pct: 0.0,
            processes: None,
            hw: Arc::default(),
            net_down_kbps: 0.0,
            net_up_kbps: 0.0,
            net_ping_ms: None,
            nvml_active: false,
            cpu_history: [0.0; HISTORY_LEN],
            gpu_history: [0.0; HISTORY_LEN],
            net_down_history: [0.0; HISTORY_LEN],
            net_up_history: [0.0; HISTORY_LEN],
            app_ram_mb: 0.0,
        }
    }
}

impl TelemetrySnapshot {
    /// Dati finti e realistici per anteprime, snapshot e test (PC dell'utente: R5 3600 + RTX 2070).
    pub fn sample_demo() -> Self {
        let mut s = Self {
            cpu_usage_pct: 34.0,
            cpu_temp_c: Some(52.0),
            cpu_freq_mhz: Some(4150),
            cpu_power_w: Some(42.6),
            cpu_source: CpuSensorSource::Afterburner,
            gpu_name: "GeForce RTX 2070".to_string(),
            gpu_usage_pct: Some(61.0),
            gpu_temp_c: Some(48.0),
            gpu_vram_used_mb: Some(4280),
            gpu_vram_total_mb: Some(8192),
            gpu_clock_mhz: Some(1905),
            gpu_mem_clock_mhz: Some(7000),
            gpu_power_w: Some(132.0),
            ram_used_gb: 9.8,
            ram_total_gb: 16.0,
            ram_usage_pct: 61.2,
            disk_used_gb: 540.0,
            disk_total_gb: 930.0,
            disk_usage_pct: 58.1,
            processes: Some(214),
            hw: Arc::new(HardwareInfo::sample_demo()),
            net_down_kbps: 12_690.0,
            net_up_kbps: 1_840.0,
            net_ping_ms: Some(14),
            nvml_active: true,
            app_ram_mb: 11.2,
            ..Default::default()
        };
        for i in 0..HISTORY_LEN {
            let t = i as f32 / HISTORY_LEN as f32;
            s.cpu_history[i] =
                (24.0 + 14.0 * (t * 9.0).sin() + 6.0 * (t * 17.0).cos()).clamp(5.0, 95.0);
            s.gpu_history[i] =
                (52.0 + 16.0 * (t * 6.5).sin() + 5.0 * (t * 13.0).cos()).clamp(5.0, 95.0);
            s.net_down_history[i] = (6500.0 + 5500.0 * (t * 8.0).sin()).max(200.0);
            s.net_up_history[i] = (1200.0 + 700.0 * (t * 11.0).cos()).max(50.0);
        }
        s
    }
}
