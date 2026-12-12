pub mod hwinfo;
pub mod native;
pub mod nvml;
pub mod pawnio;
pub mod ping;
pub mod weather;

use crate::telemetry::hwinfo::read_hwinfo_shared_memory;
use crate::telemetry::native::NativeCollector;
use crate::telemetry::nvml::NvmlCollector;
use crate::telemetry::pawnio::{is_process_elevated, PawnIoCpuReader};
use crate::telemetry::weather::winhttp_get;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;

#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub cpu_usage_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub cpu_freq_mhz: Option<u32>,
    pub cpu_power_w: Option<f32>,
    pub gpu_name: String,
    pub gpu_usage_pct: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_vram_used_mb: Option<u64>,
    pub gpu_vram_total_mb: Option<u64>,
    pub gpu_fan_pct: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_usage_pct: f32,
    pub disk_label: String,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub disk_usage_pct: f32,
    pub fans: Vec<(String, u32)>,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub net_ping_ms: Option<u32>,
    pub hwinfo_active: bool,
    pub pawnio_active: bool,
    pub is_elevated: bool,
    pub nvml_active: bool,
    pub cpu_history: [f32; 60],
    pub gpu_history: [f32; 60],
    pub net_down_history: [f32; 60],
    pub net_up_history: [f32; 60],
    pub app_ram_mb: f32,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            cpu_usage_pct: 0.0,
            cpu_temp_c: None,
            cpu_freq_mhz: None,
            cpu_power_w: None,
            gpu_name: "GPU".to_string(),
            gpu_usage_pct: None,
            gpu_temp_c: None,
            gpu_vram_used_mb: None,
            gpu_vram_total_mb: None,
            gpu_fan_pct: None,
            gpu_fan_rpm: None,
            gpu_power_w: None,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_usage_pct: 0.0,
            disk_label: "C:".to_string(),
            disk_used_gb: 0.0,
            disk_total_gb: 0.0,
            disk_usage_pct: 0.0,
            fans: Vec::new(),
            net_down_kbps: 0.0,
            net_up_kbps: 0.0,
            net_ping_ms: None,
            hwinfo_active: false,
            pawnio_active: false,
            is_elevated: false,
            nvml_active: false,
            cpu_history: [0.0; 60],
            gpu_history: [0.0; 60],
            net_down_history: [0.0; 60],
            net_up_history: [0.0; 60],
            app_ram_mb: 0.0,
        }
    }
}

impl TelemetrySnapshot {
    pub fn sample_demo() -> Self {
        let mut s = Self {
            cpu_usage_pct: 34.0,
            cpu_temp_c: Some(52.0),
            cpu_freq_mhz: Some(4650),
            cpu_power_w: Some(42.6),
            gpu_name: "RTX 2070".to_string(),
            gpu_usage_pct: Some(61.0),
            gpu_temp_c: Some(48.0),
            gpu_vram_used_mb: Some(4280),
            gpu_vram_total_mb: Some(8192),
            gpu_fan_pct: Some(42),
            gpu_fan_rpm: Some(1180),
            gpu_power_w: Some(132.0),
            ram_used_gb: 9.8,
            ram_total_gb: 16.0,
            ram_usage_pct: 61.2,
            disk_label: "C:".to_string(),
            disk_used_gb: 540.0,
            disk_total_gb: 930.0,
            disk_usage_pct: 58.1,
            fans: vec![
                ("CPU Fan".to_string(), 1120),
                ("Case Front".to_string(), 940),
            ],
            net_down_kbps: 12_690.0,
            net_up_kbps: 1_840.0,
            net_ping_ms: Some(14),
            hwinfo_active: false,
            pawnio_active: true,
            is_elevated: true,
            nvml_active: true,
            app_ram_mb: 11.2,
            ..Default::default()
        };
        for i in 0..60 {
            let t = i as f32 / 60.0;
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

fn push_ring(buf: &mut [f32; 60], val: f32) {
    buf.copy_within(1.., 0);
    buf[59] = val;
}

pub fn current_process_ram_mb() -> f32 {
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    if ok.is_ok() {
        pmc.PagefileUsage as f32 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

pub struct HybridTelemetryCollector {
    native: NativeCollector,
    nvml: Option<NvmlCollector>,
    pawnio: Option<PawnIoCpuReader>,
    is_elevated: bool,
    last_pawnio_retry: Instant,
    ping_shared: Option<Arc<Mutex<Option<u32>>>>,
    last_lhm_check: Instant,
    lhm_cache: Option<(Option<f32>, Option<f32>)>,
    cpu_history: [f32; 60],
    gpu_history: [f32; 60],
    net_down_history: [f32; 60],
    net_up_history: [f32; 60],
}

impl HybridTelemetryCollector {
    pub fn new() -> Self {
        let native = NativeCollector::new();
        let is_elevated = is_process_elevated();
        let pawnio = PawnIoCpuReader::try_new(native.cpu_brand());
        Self {
            native,
            nvml: NvmlCollector::try_new(),
            pawnio,
            is_elevated,
            last_pawnio_retry: Instant::now(),
            ping_shared: None,
            last_lhm_check: Instant::now() - std::time::Duration::from_secs(10),
            lhm_cache: None,
            cpu_history: [0.0; 60],
            gpu_history: [0.0; 60],
            net_down_history: [0.0; 60],
            net_up_history: [0.0; 60],
        }
    }

    pub fn with_ping(mut self, ping_shared: Arc<Mutex<Option<u32>>>) -> Self {
        self.ping_shared = Some(ping_shared);
        self
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let nat = self.native.sample();
        let nv = self.nvml.as_ref().map(|n| n.sample());
        let hw = read_hwinfo_shared_memory();

        let mut cpu_temp_c = hw.as_ref().and_then(|h| h.cpu_temp_c);
        let mut cpu_power_w = hw.as_ref().and_then(|h| h.cpu_power_w);

        // Native PawnIO direct hardware sensor reading (AMD SMN/RAPL & Intel MSR/RAPL)
        if self.pawnio.is_none()
            && self.is_elevated
            && self.last_pawnio_retry.elapsed().as_secs() >= 10
        {
            self.last_pawnio_retry = Instant::now();
            self.pawnio = PawnIoCpuReader::try_new(self.native.cpu_brand());
        }
        if cpu_temp_c.is_none() || cpu_power_w.is_none() {
            if let Some(pio) = self.pawnio.as_mut() {
                let ps = pio.sample();
                if cpu_temp_c.is_none() {
                    cpu_temp_c = ps.temp_c;
                }
                if cpu_power_w.is_none() {
                    cpu_power_w = ps.power_w;
                }
            }
        }

        // Optional LibreHardwareMonitor HTTP fallback when neither HWiNFO nor PawnIO is active
        if (cpu_temp_c.is_none() || cpu_power_w.is_none())
            && self.last_lhm_check.elapsed().as_secs() >= 2
        {
            self.last_lhm_check = Instant::now();
            self.lhm_cache = query_lhm_cpu_sensors();
        }
        if let Some((lhm_temp, lhm_pow)) = self.lhm_cache {
            if cpu_temp_c.is_none() {
                cpu_temp_c = lhm_temp;
            }
            if cpu_power_w.is_none() {
                cpu_power_w = lhm_pow;
            }
        }
        if cpu_temp_c.is_none() {
            cpu_temp_c = nat.pdh_temp_c;
        }

        let gpu_usage_pct = nv
            .as_ref()
            .and_then(|n| n.usage_pct)
            .or_else(|| hw.as_ref().and_then(|h| h.gpu_usage_pct));
        let gpu_temp_c = hw
            .as_ref()
            .and_then(|h| h.gpu_temp_c)
            .or_else(|| nv.as_ref().and_then(|n| n.temp_c));
        let gpu_name = nv
            .as_ref()
            .map(|n| shorten_gpu_name(&n.name))
            .or_else(|| {
                hw.as_ref()
                    .and_then(|h| h.gpu_name.as_deref())
                    .map(shorten_gpu_name)
            })
            .unwrap_or_else(|| "GPU".to_string());

        let cpu_freq_mhz = hw
            .as_ref()
            .and_then(|h| h.cpu_clock_mhz)
            .or(nat.cpu_freq_mhz);

        let gpu_power_w = nv
            .as_ref()
            .and_then(|n| n.power_w)
            .or_else(|| hw.as_ref().and_then(|h| h.gpu_power_w));
        let gpu_fan_pct = nv
            .as_ref()
            .and_then(|n| n.fan_pct)
            .or_else(|| hw.as_ref().and_then(|h| h.gpu_fan_pct));
        let gpu_fan_rpm = hw.as_ref().and_then(|h| h.gpu_fan_rpm);

        let fans = hw.as_ref().map(|h| h.fans.clone()).unwrap_or_default();
        let net_ping_ms = self
            .ping_shared
            .as_ref()
            .and_then(|p| p.lock().ok().and_then(|g| *g));

        push_ring(&mut self.cpu_history, nat.cpu_usage_pct);
        push_ring(&mut self.gpu_history, gpu_usage_pct.unwrap_or(0.0));
        push_ring(&mut self.net_down_history, nat.net_down_kbps);
        push_ring(&mut self.net_up_history, nat.net_up_kbps);

        let hwinfo_active = hw.is_some();
        let pawnio_active = self.pawnio.is_some();
        let nvml_active = self.nvml.is_some();

        TelemetrySnapshot {
            cpu_usage_pct: nat.cpu_usage_pct,
            cpu_temp_c,
            cpu_freq_mhz,
            cpu_power_w,
            gpu_name,
            gpu_usage_pct,
            gpu_temp_c,
            gpu_vram_used_mb: nv.as_ref().and_then(|n| n.vram_used_mb),
            gpu_vram_total_mb: nv.as_ref().and_then(|n| n.vram_total_mb),
            gpu_fan_pct,
            gpu_fan_rpm,
            gpu_power_w,
            ram_used_gb: nat.ram_used_gb,
            ram_total_gb: nat.ram_total_gb,
            ram_usage_pct: nat.ram_usage_pct,
            disk_label: nat.disk_label,
            disk_used_gb: nat.disk_used_gb,
            disk_total_gb: nat.disk_total_gb,
            disk_usage_pct: nat.disk_usage_pct,
            fans,
            net_down_kbps: nat.net_down_kbps,
            net_up_kbps: nat.net_up_kbps,
            net_ping_ms,
            hwinfo_active,
            pawnio_active,
            is_elevated: self.is_elevated,
            nvml_active,
            cpu_history: self.cpu_history,
            gpu_history: self.gpu_history,
            net_down_history: self.net_down_history,
            net_up_history: self.net_up_history,
            app_ram_mb: current_process_ram_mb(),
        }
    }
}

fn query_lhm_cpu_sensors() -> Option<(Option<f32>, Option<f32>)> {
    let body = winhttp_get("127.0.0.1", 8085, "/data.json", false, 200).ok()?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    let mut temp: Option<f32> = None;
    let mut power: Option<f32> = None;
    walk_lhm_node(&val, &mut temp, &mut power);
    if temp.is_some() || power.is_some() {
        Some((temp, power))
    } else {
        None
    }
}

fn walk_lhm_node(node: &serde_json::Value, temp: &mut Option<f32>, power: &mut Option<f32>) {
    let text = node
        .get("Text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let val_str = node.get("Value").and_then(|v| v.as_str()).unwrap_or("");
    if !val_str.is_empty() {
        if (text.contains("cpu package") || text.contains("core (tctl/tdie)") || text == "core max")
            && val_str.contains("°C")
        {
            if let Ok(num) = val_str.replace("°C", "").trim().replace(',', ".").parse::<f32>() {
                *temp = Some(num);
            }
        } else if (text == "cpu package" || text == "package") && val_str.ends_with("W") {
            if let Ok(num) = val_str.replace('W', "").trim().replace(',', ".").parse::<f32>() {
                *power = Some(num);
            }
        }
    }
    if let Some(children) = node.get("Children").and_then(|c| c.as_array()) {
        for ch in children {
            walk_lhm_node(ch, temp, power);
        }
    }
}

fn shorten_gpu_name(name: &str) -> String {
    let s = name
        .replace("NVIDIA GeForce ", "")
        .replace("AMD Radeon ", "")
        .replace("Intel(R) Arc(TM) ", "Arc ");
    if s.chars().count() > 18 {
        let mut out: String = s.chars().take(17).collect();
        out.push('…');
        out
    } else {
        s
    }
}
