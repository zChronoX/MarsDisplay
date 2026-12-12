//! Raccolta dei dati mostrati sul pannello.
//!
//! Sorgenti, in ordine di priorità:
//! - CPU temperatura e consumo: MSI Afterburner (`MAHMSharedMemory`), poi HWiNFO (`HWiNFO_SENS_SM2`).
//!   Nessuna delle due richiede privilegi di amministratore o driver di MarsDisplay.
//! - GPU: NVML (driver NVIDIA), poi Afterburner, poi HWiNFO.
//! - Carico/frequenza CPU, RAM, disco, rete: API di Windows (`system.rs`).
//! - Ventole: HWiNFO.

pub mod afterburner;
pub mod http;
pub mod hwinfo;
pub mod nvml;
pub mod ping;
pub mod snapshot;
pub mod system;
pub mod weather;
pub mod weather_poller;

use crate::telemetry::hwinfo::read_hwinfo_shared_memory;
use crate::telemetry::nvml::NvmlCollector;
use crate::telemetry::system::SystemCollector;
use crate::util::process_ram_mb;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub use snapshot::{CpuSensorSource, TelemetrySnapshot};
use snapshot::{History, HISTORY_LEN};

fn push(buf: &mut History, val: f32) {
    buf.copy_within(1.., 0);
    buf[HISTORY_LEN - 1] = val;
}

pub struct TelemetryCollector {
    system: SystemCollector,
    nvml: Option<NvmlCollector>,
    nvml_retry: Instant,
    ping: Option<Arc<Mutex<Option<u32>>>>,
    cpu_history: History,
    gpu_history: History,
    net_down_history: History,
    net_up_history: History,
}

impl TelemetryCollector {
    pub fn new(ping: Option<Arc<Mutex<Option<u32>>>>) -> Self {
        Self {
            system: SystemCollector::new(),
            nvml: NvmlCollector::try_new(),
            nvml_retry: Instant::now(),
            ping,
            cpu_history: [0.0; HISTORY_LEN],
            gpu_history: [0.0; HISTORY_LEN],
            net_down_history: [0.0; HISTORY_LEN],
            net_up_history: [0.0; HISTORY_LEN],
        }
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let sys = self.system.sample();

        // All'avvio di Windows il driver NVIDIA può non essere ancora pronto: si riprova ogni 30 s
        if self.nvml.is_none() && self.nvml_retry.elapsed().as_secs() >= 30 {
            self.nvml_retry = Instant::now();
            self.nvml = NvmlCollector::try_new();
        }
        let nv = self.nvml.as_ref().map(|n| n.sample());
        let ab = afterburner::read();
        let hw = read_hwinfo_shared_memory(false);

        let (cpu_temp_c, cpu_power_w, cpu_source) = pick_cpu(ab.as_ref(), hw.as_ref());

        let gpu_usage_pct = nv
            .as_ref()
            .and_then(|n| n.usage_pct)
            .or_else(|| ab.and_then(|a| a.gpu_usage_pct))
            .or_else(|| hw.as_ref().and_then(|h| h.gpu_usage_pct));
        let gpu_temp_c = nv
            .as_ref()
            .and_then(|n| n.temp_c)
            .or_else(|| ab.and_then(|a| a.gpu_temp_c))
            .or_else(|| hw.as_ref().and_then(|h| h.gpu_temp_c));
        let gpu_name = nv
            .as_ref()
            .map(|n| shorten_gpu_name(&n.name))
            .or_else(|| {
                hw.as_ref()
                    .and_then(|h| h.gpu_name.as_deref())
                    .map(shorten_gpu_name)
            })
            .unwrap_or_else(|| "GPU".to_string());

        push(&mut self.cpu_history, sys.cpu_usage_pct);
        push(&mut self.gpu_history, gpu_usage_pct.unwrap_or(0.0));
        push(&mut self.net_down_history, sys.net_down_kbps);
        push(&mut self.net_up_history, sys.net_up_kbps);

        TelemetrySnapshot {
            cpu_usage_pct: sys.cpu_usage_pct,
            cpu_temp_c,
            cpu_freq_mhz: sys
                .cpu_freq_mhz
                .or_else(|| hw.as_ref().and_then(|h| h.cpu_clock_mhz)),
            cpu_power_w,
            cpu_source,
            gpu_name,
            gpu_usage_pct,
            gpu_temp_c,
            gpu_vram_used_mb: nv.as_ref().and_then(|n| n.vram_used_mb),
            gpu_vram_total_mb: nv.as_ref().and_then(|n| n.vram_total_mb),
            gpu_fan_pct: nv
                .as_ref()
                .and_then(|n| n.fan_pct)
                .or_else(|| hw.as_ref().and_then(|h| h.gpu_fan_pct)),
            gpu_fan_rpm: hw.as_ref().and_then(|h| h.gpu_fan_rpm),
            gpu_power_w: nv
                .as_ref()
                .and_then(|n| n.power_w)
                .or_else(|| hw.as_ref().and_then(|h| h.gpu_power_w)),
            ram_used_gb: sys.ram_used_gb,
            ram_total_gb: sys.ram_total_gb,
            ram_usage_pct: sys.ram_usage_pct,
            disk_used_gb: sys.disk_used_gb,
            disk_total_gb: sys.disk_total_gb,
            disk_usage_pct: sys.disk_usage_pct,
            fans: hw.as_ref().map(|h| h.fans.clone()).unwrap_or_default(),
            net_down_kbps: sys.net_down_kbps,
            net_up_kbps: sys.net_up_kbps,
            net_ping_ms: self
                .ping
                .as_ref()
                .and_then(|p| p.lock().ok().and_then(|g| *g)),
            nvml_active: self.nvml.is_some(),
            cpu_history: self.cpu_history,
            gpu_history: self.gpu_history,
            net_down_history: self.net_down_history,
            net_up_history: self.net_up_history,
            app_ram_mb: process_ram_mb(),
        }
    }
}

/// Afterburner prima, HWiNFO dopo; temperatura e consumo possono venire da sorgenti diverse.
fn pick_cpu(
    ab: Option<&afterburner::AfterburnerData>,
    hw: Option<&hwinfo::HwInfoData>,
) -> (Option<f32>, Option<f32>, CpuSensorSource) {
    let ab_temp = ab.and_then(|a| a.cpu_temp_c);
    let ab_pow = ab.and_then(|a| a.cpu_power_w);
    let temp = ab_temp.or_else(|| hw.and_then(|h| h.cpu_temp_c));
    let power = ab_pow.or_else(|| hw.and_then(|h| h.cpu_power_w));
    let source = if ab_temp.is_some() || ab_pow.is_some() {
        CpuSensorSource::Afterburner
    } else if temp.is_some() || power.is_some() {
        CpuSensorSource::HwInfo
    } else {
        CpuSensorSource::None
    };
    (temp, power, source)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_sources_are_prioritised_and_mixed() {
        let ab = afterburner::AfterburnerData {
            cpu_temp_c: Some(40.0),
            ..Default::default()
        };
        let hw = hwinfo::HwInfoData {
            cpu_temp_c: Some(55.0),
            cpu_power_w: Some(60.0),
            ..Default::default()
        };
        assert_eq!(
            pick_cpu(Some(&ab), Some(&hw)),
            (Some(40.0), Some(60.0), CpuSensorSource::Afterburner)
        );
        assert_eq!(
            pick_cpu(None, Some(&hw)),
            (Some(55.0), Some(60.0), CpuSensorSource::HwInfo)
        );
        assert_eq!(pick_cpu(None, None), (None, None, CpuSensorSource::None));
    }
}
