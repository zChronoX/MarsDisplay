//! Informazioni fisse sull'hardware, lette una volta all'avvio e senza privilegi:
//! modello della CPU, core/thread, scheda madre e chipset, tipo e velocità reale della RAM.
//!
//! - CPU e scheda madre: registro di Windows (`HKLM\HARDWARE\DESCRIPTION\System`).
//! - RAM: tabella SMBIOS (tipo 17, "Memory Device") letta con `GetSystemFirmwareTable`.
//! - Chipset: Windows non lo espone in modo semplice; si ricava dal nome della scheda madre,
//!   che quasi sempre lo contiene ("MAG B550 TOMAHAWK" → B550).

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RamInfo {
    /// "DDR4", "DDR5"…
    pub kind: &'static str,
    /// Velocità configurata (quella a cui gira davvero), in MT/s
    pub mts: Option<u32>,
    pub modules: u32,
    pub total_gb: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HardwareInfo {
    pub cpu_name: String,
    pub cpu_cores: u32,
    pub cpu_threads: u32,
    pub board: Option<String>,
    pub chipset: Option<String>,
    pub ram: Option<RamInfo>,
    /// Es. "PCIe 3.0 x16" (da NVML)
    pub gpu_bus: Option<String>,
}

impl HardwareInfo {
    pub fn sample_demo() -> Self {
        Self {
            cpu_name: "Ryzen 5 3600".into(),
            cpu_cores: 6,
            cpu_threads: 12,
            board: Some("MSI MAG B550 TOMAHAWK".into()),
            chipset: Some("B550".into()),
            ram: Some(RamInfo {
                kind: "DDR4",
                mts: Some(3200),
                modules: 2,
                total_gb: 16,
            }),
            gpu_bus: Some("PCIe 3.0 x16".into()),
        }
    }

    /// "6C / 12T"
    pub fn cores_label(&self) -> String {
        match (self.cpu_cores, self.cpu_threads) {
            (0, 0) => String::new(),
            (c, t) if c == t || t == 0 => format!("{c}C"),
            (c, t) => format!("{c}C / {t}T"),
        }
    }

    /// "DDR4 · 3200 MT/s"
    pub fn ram_label(&self) -> String {
        match &self.ram {
            Some(r) => match r.mts {
                Some(m) => format!("{} · {m} MT/s", r.kind),
                None => r.kind.to_string(),
            },
            None => String::new(),
        }
    }
}

// ------------------------------------------------------------------- nomi più leggibili

/// "AMD Ryzen 5 3600 6-Core Processor" → "Ryzen 5 3600";
/// "12th Gen Intel(R) Core(TM) i7-12700F" → "Core i7-12700F".
pub fn shorten_cpu_name(raw: &str) -> String {
    let mut s = raw
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "");
    if let Some(i) = s.find(" CPU @") {
        s.truncate(i);
    }
    if let Some(i) = s.find(" @ ") {
        s.truncate(i);
    }
    let mut words: Vec<&str> = s.split_whitespace().collect();
    // "6-Core Processor", "with Radeon Graphics", "Processor"
    if let Some(i) = words
        .iter()
        .position(|w| w.ends_with("-Core") || *w == "with" || *w == "Processor")
    {
        words.truncate(i);
    }
    let skip = words
        .iter()
        .take_while(|w| matches!(**w, "AMD" | "Intel" | "Gen") || w.ends_with("th") && w.len() <= 4)
        .count();
    let out = words[skip..].join(" ");
    if out.is_empty() {
        raw.trim().to_string()
    } else {
        out
    }
}

/// Produttore + modello della scheda madre, senza ragioni sociali e codici interni.
pub fn board_label(manufacturer: &str, product: &str) -> String {
    let m = manufacturer.to_ascii_lowercase();
    let brand = if m.contains("asus") {
        "ASUS"
    } else if m.contains("micro-star") || m.starts_with("msi") {
        "MSI"
    } else if m.contains("gigabyte") {
        "Gigabyte"
    } else if m.contains("asrock") {
        "ASRock"
    } else if m.contains("biostar") {
        "Biostar"
    } else if m.contains("nzxt") {
        "NZXT"
    } else {
        manufacturer.split_whitespace().next().unwrap_or("")
    };
    let mut p = product.trim().to_string();
    if let Some(i) = p.find(" (") {
        p.truncate(i); // "(MS-7C91)"
    }
    if p.to_ascii_lowercase()
        .starts_with(&brand.to_ascii_lowercase())
        || brand.is_empty()
    {
        p
    } else {
        format!("{brand} {p}")
    }
}

/// Primo nome di chipset nel modello: B450, X570, B650E, Z790, H610…
pub fn chipset_from_board(product: &str) -> Option<String> {
    product
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/' || c == '(' || c == ')')
        .find_map(|tok| {
            let b = tok.as_bytes();
            let ok = b.len() >= 4
                && b"ABHXZQW".contains(&b[0].to_ascii_uppercase())
                && b[1..4].iter().all(u8::is_ascii_digit)
                && b[4..].iter().all(u8::is_ascii_alphabetic)
                && b.len() <= 6;
            ok.then(|| tok[..4].to_ascii_uppercase())
        })
}

// ------------------------------------------------------------------------------ SMBIOS

/// Legge i moduli di memoria dalla tabella SMBIOS grezza (senza l'intestazione Windows).
pub fn parse_smbios_memory(table: &[u8]) -> Option<RamInfo> {
    let (mut i, mut out) = (0usize, RamInfo::default());
    let mut speeds = Vec::new();
    while i + 4 <= table.len() {
        let (typ, len) = (table[i], table[i + 1] as usize);
        if len < 4 || i + len > table.len() {
            break;
        }
        let s = &table[i..i + len];
        if typ == 17 && len >= 0x15 {
            let w = |o: usize| s.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
            let d = |o: usize| {
                s.get(o..o + 4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            };
            let size_mb = match w(0x0C) {
                Some(0) | Some(0xFFFF) | None => 0,
                Some(0x7FFF) => d(0x1C).unwrap_or(0),
                Some(v) if v & 0x8000 != 0 => (v & 0x7FFF) as u32 / 1024,
                Some(v) => v as u32,
            };
            if size_mb > 0 {
                out.modules += 1;
                out.total_gb += size_mb / 1024;
                if out.kind.is_empty() {
                    out.kind = match s[0x12] {
                        0x12 => "DDR",
                        0x13 => "DDR2",
                        0x18 => "DDR3",
                        0x1A => "DDR4",
                        0x1E => "LPDDR4",
                        0x22 => "DDR5",
                        0x23 => "LPDDR5",
                        _ => "",
                    };
                }
                // Velocità configurata (0x20), con l'estensione a 32 bit (0x58) se serve
                let speed = match w(0x20) {
                    Some(0xFFFF) => d(0x58),
                    Some(v) if v > 0 => Some(v as u32),
                    _ => w(0x15).filter(|v| *v > 0 && *v != 0xFFFF).map(u32::from),
                };
                speeds.extend(speed);
            }
        }
        if typ == 127 {
            break;
        }
        // Dopo l'area formattata ci sono le stringhe, chiuse da un doppio zero
        let mut j = i + len;
        while j + 1 < table.len() && !(table[j] == 0 && table[j + 1] == 0) {
            j += 1;
        }
        i = j + 2;
    }
    if out.modules == 0 {
        return None;
    }
    out.mts = speeds.into_iter().min();
    Some(out)
}

#[cfg(windows)]
pub use reader::read_hardware;

#[cfg(windows)]
mod reader {
    use super::*;
    use crate::util::wide;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformation, GetSystemFirmwareTable, RelationProcessorCore,
        FIRMWARE_TABLE_PROVIDER, SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
    };

    fn reg_string(subkey: &str, value: &str) -> Option<String> {
        let (k, v) = (wide(subkey), wide(value));
        let mut buf = [0u16; 256];
        let mut size = std::mem::size_of_val(&buf) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(k.as_ptr()),
                PCWSTR(v.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]).trim().to_string();
        (!s.is_empty() && s != "Default string" && s != "To be filled by O.E.M.").then_some(s)
    }

    fn core_counts() -> (u32, u32) {
        let mut len = 0u32;
        unsafe {
            let _ = GetLogicalProcessorInformation(None, &mut len);
        }
        let n = len as usize / std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        if n == 0 {
            return (0, 0);
        }
        let mut v = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); n];
        if unsafe { GetLogicalProcessorInformation(Some(v.as_mut_ptr()), &mut len) }.is_err() {
            return (0, 0);
        }
        v.iter()
            .filter(|i| i.Relationship == RelationProcessorCore)
            .fold((0, 0), |(c, t), i| {
                (c + 1, t + i.ProcessorMask.count_ones())
            })
    }

    fn smbios() -> Option<RamInfo> {
        let rsmb = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
        let size = unsafe { GetSystemFirmwareTable(rsmb, 0, None) };
        if size < 8 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let got = unsafe { GetSystemFirmwareTable(rsmb, 0, Some(&mut buf)) };
        // RawSMBIOSData: 4 byte di versione, 4 di lunghezza, poi la tabella
        let len = u32::from_le_bytes(buf.get(4..8)?.try_into().ok()?) as usize;
        let end = (8 + len).min(got as usize);
        parse_smbios_memory(buf.get(8..end)?)
    }

    pub fn read_hardware() -> HardwareInfo {
        const CPU: &str = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0";
        const BIOS: &str = "HARDWARE\\DESCRIPTION\\System\\BIOS";
        let cpu_name = reg_string(CPU, "ProcessorNameString")
            .map(|s| shorten_cpu_name(&s))
            .unwrap_or_else(|| "CPU".into());
        let (cpu_cores, cpu_threads) = core_counts();
        let product = reg_string(BIOS, "BaseBoardProduct");
        let maker = reg_string(BIOS, "BaseBoardManufacturer").unwrap_or_default();
        HardwareInfo {
            cpu_name,
            cpu_cores,
            cpu_threads,
            chipset: product.as_deref().and_then(chipset_from_board),
            board: product.map(|p| board_label(&maker, &p)),
            ram: smbios(),
            gpu_bus: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_names_are_shortened() {
        assert_eq!(
            shorten_cpu_name("AMD Ryzen 5 3600 6-Core Processor             "),
            "Ryzen 5 3600"
        );
        assert_eq!(
            shorten_cpu_name("12th Gen Intel(R) Core(TM) i7-12700F"),
            "Core i7-12700F"
        );
        assert_eq!(
            shorten_cpu_name("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz"),
            "Core i7-8700K"
        );
        assert_eq!(
            shorten_cpu_name("AMD Ryzen 7 7840HS with Radeon 780M Graphics"),
            "Ryzen 7 7840HS"
        );
    }

    #[test]
    fn boards_and_chipsets() {
        assert_eq!(
            board_label(
                "Micro-Star International Co., Ltd.",
                "MAG B550 TOMAHAWK (MS-7C91)"
            ),
            "MSI MAG B550 TOMAHAWK"
        );
        assert_eq!(
            board_label("ASUSTeK COMPUTER INC.", "ROG STRIX X570-E GAMING"),
            "ASUS ROG STRIX X570-E GAMING"
        );
        assert_eq!(
            chipset_from_board("ROG STRIX X570-E GAMING").as_deref(),
            Some("X570")
        );
        assert_eq!(
            chipset_from_board("B450 AORUS ELITE").as_deref(),
            Some("B450")
        );
        assert_eq!(
            chipset_from_board("PRO B650M-A WIFI").as_deref(),
            Some("B650")
        );
        assert_eq!(chipset_from_board("Z690 UD").as_deref(), Some("Z690"));
        assert_eq!(chipset_from_board("PRIME A520M-K").as_deref(), Some("A520"));
        assert_eq!(chipset_from_board("TUF GAMING"), None);
    }

    fn mem_device(size_mb: u16, kind: u8, speed: u16, configured: u16) -> Vec<u8> {
        let mut s = vec![0u8; 0x28];
        s[0] = 17;
        s[1] = 0x28;
        s[0x0C..0x0E].copy_from_slice(&size_mb.to_le_bytes());
        s[0x12] = kind;
        s[0x15..0x17].copy_from_slice(&speed.to_le_bytes());
        s[0x20..0x22].copy_from_slice(&configured.to_le_bytes());
        s.extend_from_slice(b"DIMM_A1\0\0");
        s
    }

    #[test]
    fn smbios_memory_devices() {
        let mut t = Vec::new();
        t.extend(mem_device(8192, 0x1A, 3600, 3200));
        t.extend(mem_device(0, 0x02, 0, 0)); // slot vuoto
        t.extend(mem_device(8192, 0x1A, 3600, 3200));
        t.extend([127, 4, 0, 0, 0, 0]);
        let r = parse_smbios_memory(&t).unwrap();
        assert_eq!(
            r,
            RamInfo {
                kind: "DDR4",
                mts: Some(3200),
                modules: 2,
                total_gb: 16
            }
        );
        assert!(parse_smbios_memory(&[1, 2]).is_none());
    }
}
