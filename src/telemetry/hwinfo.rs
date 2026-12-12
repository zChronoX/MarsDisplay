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

/// Interpreta la memoria condivisa di HWiNFO. Con `with_raw = false` (uso normale, una volta al
/// secondo) non crea stringhe per le centinaia di letture: confronta direttamente i byte.
pub fn parse_hwinfo_bytes(data: &[u8], with_raw: bool) -> Option<HwInfoData> {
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

    // Nome del sensore (personalizzato se presente) e sue classificazioni, una volta per sensore
    let sensors: Vec<(&[u8], bool, bool)> = (0..sensor_count)
        .map(|i| {
            let elem = &data[sensor_offset + i * sensor_size..][..sensor_size];
            let user = cstr(&elem[136..264]);
            let name = if user.is_empty() {
                cstr(&elem[8..136])
            } else {
                user
            };
            let gpu = ["gpu", "geforce", "radeon", "rtx", "gtx", "rx "]
                .iter()
                .any(|k| has(name, k));
            let cpu = !gpu
                && ["cpu", "ryzen", "intel", "core", "enhanced", "dts"]
                    .iter()
                    .any(|k| has(name, k));
            (name, gpu, cpu)
        })
        .collect();

    let mut out = HwInfoData::default();
    let (mut best_temp, mut best_power, mut best_gpu_temp) = (i32::MIN, i32::MIN, i32::MIN);
    let (mut clock_sum, mut clock_n) = (0.0f64, 0u32);

    for i in 0..reading_count {
        let elem = &data[reading_offset + i * reading_size..][..reading_size];
        let kind = ReadingType::from_u32(read_u32_le(elem, 0)?);
        let sensor_idx = read_u32_le(elem, 4)? as usize;
        let value = read_f64_le(elem, 284)?;
        if !value.is_finite() {
            continue;
        }
        let user = cstr(&elem[140..268]);
        let label = if user.is_empty() {
            cstr(&elem[12..140])
        } else {
            user
        };
        let unit = cstr(&elem[268..284]);
        let (sensor_name, is_gpu, sensor_cpu) = sensors
            .get(sensor_idx)
            .copied()
            .unwrap_or((b"", false, false));
        let is_cpu = !is_gpu
            && (sensor_cpu
                || ["cpu", "tctl", "core max", "ccd"]
                    .iter()
                    .any(|k| has(label, k)));

        match kind {
            ReadingType::Temp if is_cpu && (2.0..125.0).contains(&value) => {
                let score = if has(label, "cpu package") || has(label, "tctl/tdie") {
                    100
                } else if has(label, "cpu (tctl") || has(label, "cpu die") {
                    90
                } else if has(label, "package") || has(label, "core max") {
                    80
                } else if has(label, "ccd1") || has(label, "cpu") {
                    60
                } else {
                    15
                };
                if score > best_temp {
                    best_temp = score;
                    out.cpu_temp_c = Some(value as f32);
                }
            }
            ReadingType::Temp if is_gpu && (2.0..120.0).contains(&value) => {
                let score = if eq_ci(label, "gpu temperature") || eq_ci(label, "gpu temp") {
                    100
                } else if has(label, "hot spot") || has(label, "hotspot") {
                    20
                } else if has(label, "gpu") || has(label, "temp") {
                    60
                } else {
                    10
                };
                if score > best_gpu_temp {
                    best_gpu_temp = score;
                    out.gpu_temp_c = Some(value as f32);
                    if out.gpu_name.is_none() {
                        out.gpu_name = Some(clean_gpu_sensor_name(&lossy(sensor_name)));
                    }
                }
            }
            ReadingType::Power if is_cpu && (0.0..1000.0).contains(&value) => {
                let score = if has(label, "cpu package power") || has(label, "cpu ppt") {
                    100
                } else if has(label, "package power") || has(label, "package/ring power") {
                    85
                } else if has(label, "ia cores power") {
                    60
                } else if has(label, "cpu") {
                    40
                } else {
                    10
                };
                if score > best_power {
                    best_power = score;
                    out.cpu_power_w = Some(value as f32);
                }
            }
            ReadingType::Power
                if is_gpu
                    && (has(label, "gpu power")
                        || has(label, "total board power")
                        || has(label, "ppt"))
                    && (0.0..1200.0).contains(&value) =>
            {
                out.gpu_power_w = Some(value as f32);
            }
            ReadingType::Clock
                if is_cpu && has(label, "core") && value > 200.0 && value < 9000.0 =>
            {
                clock_sum += value;
                clock_n += 1;
            }
            ReadingType::Usage
                if is_gpu && (has(label, "gpu core load") || has(label, "gpu utilization")) =>
            {
                out.gpu_usage_pct = Some((value as f32).clamp(0.0, 100.0));
            }
            ReadingType::Usage | ReadingType::Other
                if is_gpu && has(label, "fan") && unit == b"%" && out.gpu_fan_pct.is_none() =>
            {
                out.gpu_fan_pct = Some(value.round().clamp(0.0, 100.0) as u32);
            }
            ReadingType::Fan if value > 0.0 && value < 25000.0 => {
                let rpm = value.round() as u32;
                if is_gpu && out.gpu_fan_rpm.is_none() {
                    out.gpu_fan_rpm = Some(rpm);
                }
                if out.fans.len() < 6 {
                    out.fans.push((shorten_fan_label(&lossy(label)), rpm));
                }
            }
            _ => {}
        }

        if with_raw {
            out.raw_readings.push(HwInfoReading {
                kind,
                sensor_name: lossy(sensor_name),
                label: lossy(label),
                unit: lossy(unit),
                value,
            });
        }
    }

    if clock_n > 0 {
        out.cpu_clock_mhz = Some((clock_sum / clock_n as f64).round() as u32);
    }
    Some(out)
}

fn cstr(slice: &[u8]) -> &[u8] {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    slice[..end].trim_ascii()
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `hay` contiene `needle` (ASCII, maiuscole/minuscole indifferenti). `needle` è già minuscolo.
fn has(hay: &[u8], needle: &str) -> bool {
    let n = needle.as_bytes();
    n.len() <= hay.len() && hay.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn eq_ci(a: &[u8], b: &str) -> bool {
    a.eq_ignore_ascii_case(b.as_bytes())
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

#[cfg(windows)]
pub use reader::read_hwinfo_shared_memory;

/// Accesso alla memoria condivisa (solo Windows; il parser sopra è testabile ovunque).
#[cfg(windows)]
mod reader {
    use super::{parse_hwinfo_bytes, HwInfoData, HEADER_LEN};
    use crate::util::wide;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Memory::{
        MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ,
        MEMORY_BASIC_INFORMATION,
    };

    fn open_mapping(name: &str) -> Option<HANDLE> {
        let name = wide(name);
        let h = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(name.as_ptr())) }.ok()?;
        if h.is_invalid() {
            None
        } else {
            Some(h)
        }
    }

    pub fn read_hwinfo_shared_memory(with_raw: bool) -> Option<HwInfoData> {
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
            let slice = unsafe { std::slice::from_raw_parts(view.Value as *const u8, region_size) };
            parse_hwinfo_bytes(slice, with_raw)
        } else {
            None
        };

        unsafe {
            let _ = UnmapViewOfFile(view);
            let _ = CloseHandle(handle);
        }
        parsed
    }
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
        write_cstr(
            &mut buf[sensor_offset + 8..sensor_offset + 136],
            "CPU [#0]: AMD Ryzen 7",
        );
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

        let parsed = parse_hwinfo_bytes(&buf, false).expect("valid HWiNFO SM2");
        assert_eq!(parsed.cpu_temp_c, Some(54.5));
        assert_eq!(parsed.cpu_power_w, Some(68.2));
        assert_eq!(parsed.gpu_temp_c, Some(47.0));
        assert_eq!(parsed.fans, vec![("Case1".to_string(), 1280)]);
    }
}
