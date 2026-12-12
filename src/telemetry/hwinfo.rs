use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ,
    MEMORY_BASIC_INFORMATION,
};

const HWINFO_SIG: [u8; 4] = *b"HWiS";
const HEADER_LEN: usize = 44;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingType {
    None = 0,
    Temp = 1,
    Volt = 2,
    Fan = 3,
    Current = 4,
    Power = 5,
    Clock = 6,
    Usage = 7,
    Other = 8,
}

impl ReadingType {
    fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Temp,
            2 => Self::Volt,
            3 => Self::Fan,
            4 => Self::Current,
            5 => Self::Power,
            6 => Self::Clock,
            7 => Self::Usage,
            8 => Self::Other,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HwInfoReading {
    pub kind: ReadingType,
    pub sensor_name: String,
    pub label: String,
    pub unit: String,
    pub value: f64,
}

#[derive(Debug, Clone, Default)]
pub struct HwInfoData {
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub cpu_clock_mhz: Option<u32>,
    pub gpu_name: Option<String>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_usage_pct: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_pct: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
    pub fans: Vec<(String, u32)>,
    pub raw_readings: Vec<HwInfoReading>,
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn read_f64_le(data: &[u8], offset: usize) -> Option<f64> {
    let bytes: [u8; 8] = data.get(offset..offset + 8)?.try_into().ok()?;
    Some(f64::from_le_bytes(bytes))
}

fn read_cstr(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).trim().to_string()
}

pub fn parse_hwinfo_bytes(data: &[u8]) -> Option<HwInfoData> {
    if data.len() < HEADER_LEN || data[0..4] != HWINFO_SIG {
        return None;
    }
    let sensor_offset = read_u32_le(data, 20)? as usize;
    let sensor_size = read_u32_le(data, 24)? as usize;
    let sensor_count = read_u32_le(data, 28)? as usize;
    let reading_offset = read_u32_le(data, 32)? as usize;
    let reading_size = read_u32_le(data, 36)? as usize;
    let reading_count = read_u32_le(data, 40)? as usize;

    if sensor_size < 264 || reading_size < 292 {
        return None;
    }
    let sensors_end = sensor_offset.checked_add(sensor_size.checked_mul(sensor_count)?)?;
    let readings_end = reading_offset.checked_add(reading_size.checked_mul(reading_count)?)?;
    if sensors_end > data.len() || readings_end > data.len() {
        return None;
    }

    let mut sensor_names = Vec::with_capacity(sensor_count);
    for i in 0..sensor_count {
        let base = sensor_offset + i * sensor_size;
        let elem = &data[base..base + sensor_size];
        let orig = read_cstr(&elem[8..136]);
        let user = read_cstr(&elem[136..264]);
        sensor_names.push(if !user.is_empty() { user } else { orig });
    }

    let mut out = HwInfoData::default();
    let mut best_cpu_temp_score = i32::MIN;
    let mut best_cpu_power_score = i32::MIN;
    let mut best_gpu_temp_score = i32::MIN;
    let mut cpu_clocks: Vec<f64> = Vec::new();

    for i in 0..reading_count {
        let base = reading_offset + i * reading_size;
        let elem = &data[base..base + reading_size];
        let kind = ReadingType::from_u32(read_u32_le(elem, 0)?);
        let sensor_idx = read_u32_le(elem, 4)? as usize;
        let label_orig = read_cstr(&elem[12..140]);
        let label_user = read_cstr(&elem[140..268]);
        let unit = read_cstr(&elem[268..284]);
        let value = read_f64_le(elem, 284)?;
        if !value.is_finite() {
            continue;
        }
        let sensor_name = sensor_names
            .get(sensor_idx)
            .cloned()
            .unwrap_or_else(|| "Sensor".to_string());
        let label = if !label_user.is_empty() {
            label_user
        } else {
            label_orig
        };

        let s_low = sensor_name.to_ascii_lowercase();
        let l_low = label.to_ascii_lowercase();
        let is_gpu_sensor = s_low.contains("gpu")
            || s_low.contains("geforce")
            || s_low.contains("radeon")
            || s_low.contains("rtx")
            || s_low.contains("gtx")
            || s_low.contains("rx ");
        let is_cpu_sensor = !is_gpu_sensor
            && (s_low.contains("cpu")
                || s_low.contains("ryzen")
                || s_low.contains("intel")
                || s_low.contains("core")
                || s_low.contains("enhanced")
                || s_low.contains("dts")
                || l_low.contains("cpu")
                || l_low.contains("tctl")
                || l_low.contains("core max")
                || l_low.contains("ccd"));

        match kind {
            ReadingType::Temp => {
                if is_cpu_sensor && (2.0..125.0).contains(&value) {
                    let score = if l_low.contains("cpu package") || l_low.contains("tctl/tdie") {
                        100
                    } else if l_low.contains("cpu (tctl") || l_low.contains("cpu die") {
                        90
                    } else if l_low.contains("package") || l_low.contains("core max") || l_low.contains("core temperatures") {
                        80
                    } else if l_low.contains("ccd1") || l_low.contains("cpu") {
                        60
                    } else {
                        15
                    };
                    if score > best_cpu_temp_score {
                        best_cpu_temp_score = score;
                        out.cpu_temp_c = Some(value as f32);
                    }
                } else if is_gpu_sensor && (2.0..120.0).contains(&value) {
                    let score = if l_low == "gpu temperature" || l_low == "gpu temp" {
                        100
                    } else if l_low.contains("hot spot") || l_low.contains("hotspot") {
                        20
                    } else if l_low.contains("gpu") || l_low.contains("temp") {
                        60
                    } else {
                        10
                    };
                    if score > best_gpu_temp_score {
                        best_gpu_temp_score = score;
                        out.gpu_temp_c = Some(value as f32);
                        if out.gpu_name.is_none() {
                            out.gpu_name = Some(clean_gpu_sensor_name(&sensor_name));
                        }
                    }
                }
            }
            ReadingType::Power => {
                if is_cpu_sensor && (0.0..1000.0).contains(&value) {
                    let score = if l_low.contains("cpu package power") || l_low.contains("cpu ppt") {
                        100
                    } else if l_low.contains("package power") || l_low.contains("package/ring power") {
                        85
                    } else if l_low.contains("ia cores power") {
                        60
                    } else if l_low.contains("cpu") {
                        40
                    } else {
                        10
                    };
                    if score > best_cpu_power_score {
                        best_cpu_power_score = score;
                        out.cpu_power_w = Some(value as f32);
                    }
                } else if is_gpu_sensor
                    && (l_low.contains("gpu power") || l_low.contains("total board power") || l_low.contains("ppt"))
                    && (0.0..1200.0).contains(&value)
                {
                    out.gpu_power_w = Some(value as f32);
                }
            }
            ReadingType::Clock => {
                if is_cpu_sensor && l_low.contains("core") && value > 200.0 && value < 9000.0 {
                    cpu_clocks.push(value);
                }
            }
            ReadingType::Usage => {
                if is_gpu_sensor && (l_low.contains("gpu core load") || l_low.contains("gpu utilization")) {
                    out.gpu_usage_pct = Some((value as f32).clamp(0.0, 100.0));
                } else if is_gpu_sensor && l_low.contains("fan") && unit == "%" {
                    out.gpu_fan_pct = Some(value.round().clamp(0.0, 100.0) as u32);
                }
            }
            ReadingType::Fan => {
                if value > 0.0 && value < 25000.0 {
                    let rpm = value.round() as u32;
                    if is_gpu_sensor && out.gpu_fan_rpm.is_none() {
                        out.gpu_fan_rpm = Some(rpm);
                    }
                    if out.fans.len() < 6 {
                        out.fans.push((shorten_fan_label(&label), rpm));
                    }
                }
            }
            ReadingType::Other => {
                if is_gpu_sensor && l_low.contains("fan") && unit == "%" && out.gpu_fan_pct.is_none() {
                    out.gpu_fan_pct = Some(value.round().clamp(0.0, 100.0) as u32);
                }
            }
            _ => {}
        }

        out.raw_readings.push(HwInfoReading {
            kind,
            sensor_name,
            label,
            unit,
            value,
        });
    }

    if !cpu_clocks.is_empty() {
        let sum: f64 = cpu_clocks.iter().sum();
        out.cpu_clock_mhz = Some((sum / cpu_clocks.len() as f64).round() as u32);
    }

    Some(out)
}

fn clean_gpu_sensor_name(name: &str) -> String {
    let trimmed = name
        .strip_prefix("GPU [#0]: ")
        .or_else(|| name.strip_prefix("GPU [#1]: "))
        .unwrap_or(name);
    trimmed.trim().to_string()
}

fn shorten_fan_label(label: &str) -> String {
    let cleaned = label
        .replace("Chassis", "Case")
        .replace("System", "Sys")
        .replace("Water Pump", "Pump");
    if cleaned.chars().count() > 14 {
        let mut s: String = cleaned.chars().take(13).collect();
        s.push('…');
        s
    } else {
        cleaned
    }
}

fn open_mapping(name: &str) -> Option<HANDLE> {
    let wide: Vec<u16> = OsStr::new(name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let h = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(wide.as_ptr())) }.ok()?;
    if h.is_invalid() {
        None
    } else {
        Some(h)
    }
}

pub fn read_hwinfo_shared_memory() -> Option<HwInfoData> {
    let handle = open_mapping("Global\\HWiNFO_SENS_SM2")
        .or_else(|| open_mapping("Local\\HWiNFO_SENS_SM2"))?;

    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0) };
    if view.Value.is_null() {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return None;
    }

    let mut mbi = MEMORY_BASIC_INFORMATION::default();
    let queried = unsafe {
        VirtualQuery(
            Some(view.Value),
            &mut mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    let region_size = if queried > 0 { mbi.RegionSize } else { 0 };
    let parsed = if region_size >= HEADER_LEN {
        let slice = unsafe {
            std::slice::from_raw_parts(view.Value as *const u8, region_size)
        };
        parse_hwinfo_bytes(slice)
    } else {
        None
    };

    unsafe {
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_cstr(dst: &mut [u8], s: &str) {
        let bytes = s.as_bytes();
        let n = bytes.len().min(dst.len().saturating_sub(1));
        dst[..n].copy_from_slice(&bytes[..n]);
    }

    #[test]
    fn parses_synthetic_hwinfo_sm2() {
        let sensor_offset = 44usize;
        let sensor_size = 264usize;
        let sensor_count = 2usize;
        let reading_offset = sensor_offset + sensor_size * sensor_count;
        let reading_size = 312usize;
        let reading_count = 4usize;
        let mut buf = vec![0u8; reading_offset + reading_size * reading_count];

        buf[0..4].copy_from_slice(&HWINFO_SIG);
        buf[4..8].copy_from_slice(&1u32.to_le_bytes());
        buf[20..24].copy_from_slice(&(sensor_offset as u32).to_le_bytes());
        buf[24..28].copy_from_slice(&(sensor_size as u32).to_le_bytes());
        buf[28..32].copy_from_slice(&(sensor_count as u32).to_le_bytes());
        buf[32..36].copy_from_slice(&(reading_offset as u32).to_le_bytes());
        buf[36..40].copy_from_slice(&(reading_size as u32).to_le_bytes());
        buf[40..44].copy_from_slice(&(reading_count as u32).to_le_bytes());

        // Sensor 0: CPU
        write_cstr(&mut buf[sensor_offset + 8..sensor_offset + 136], "CPU [#0]: AMD Ryzen 7");
        // Sensor 1: GPU
        let s1 = sensor_offset + sensor_size;
        write_cstr(&mut buf[s1 + 8..s1 + 136], "GPU [#0]: NVIDIA RTX 4070");

        // Reading 0: CPU Package Temp = 54.5
        let r0 = reading_offset;
        buf[r0..r0 + 4].copy_from_slice(&1u32.to_le_bytes());
        buf[r0 + 4..r0 + 8].copy_from_slice(&0u32.to_le_bytes());
        write_cstr(&mut buf[r0 + 12..r0 + 140], "CPU (Tctl/Tdie)");
        write_cstr(&mut buf[r0 + 268..r0 + 284], "C");
        buf[r0 + 284..r0 + 292].copy_from_slice(&54.5f64.to_le_bytes());

        // Reading 1: CPU Package Power = 68.2
        let r1 = r0 + reading_size;
        buf[r1..r1 + 4].copy_from_slice(&5u32.to_le_bytes());
        buf[r1 + 4..r1 + 8].copy_from_slice(&0u32.to_le_bytes());
        write_cstr(&mut buf[r1 + 12..r1 + 140], "CPU Package Power");
        write_cstr(&mut buf[r1 + 268..r1 + 284], "W");
        buf[r1 + 284..r1 + 292].copy_from_slice(&68.2f64.to_le_bytes());

        // Reading 2: GPU Temp = 47.0
        let r2 = r1 + reading_size;
        buf[r2..r2 + 4].copy_from_slice(&1u32.to_le_bytes());
        buf[r2 + 4..r2 + 8].copy_from_slice(&1u32.to_le_bytes());
        write_cstr(&mut buf[r2 + 12..r2 + 140], "GPU Temperature");
        write_cstr(&mut buf[r2 + 268..r2 + 284], "C");
        buf[r2 + 284..r2 + 292].copy_from_slice(&47.0f64.to_le_bytes());

        // Reading 3: Fan = 1280 RPM
        let r3 = r2 + reading_size;
        buf[r3..r3 + 4].copy_from_slice(&3u32.to_le_bytes());
        buf[r3 + 4..r3 + 8].copy_from_slice(&0u32.to_le_bytes());
        write_cstr(&mut buf[r3 + 12..r3 + 140], "Chassis1");
        write_cstr(&mut buf[r3 + 268..r3 + 284], "RPM");
        buf[r3 + 284..r3 + 292].copy_from_slice(&1280.0f64.to_le_bytes());

        let parsed = parse_hwinfo_bytes(&buf).expect("valid HWiNFO SM2");
        assert_eq!(parsed.cpu_temp_c, Some(54.5));
        assert_eq!(parsed.cpu_power_w, Some(68.2));
        assert_eq!(parsed.gpu_temp_c, Some(47.0));
        assert_eq!(parsed.fans, vec![("Case1".to_string(), 1280)]);
    }
}
