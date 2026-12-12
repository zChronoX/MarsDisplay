//! Lettura in sola lettura della memoria condivisa di MSI Afterburner (`MAHMSharedMemory`).
//!
//! È la sorgente principale per temperatura e consumo della CPU: Afterburner li legge con il
//! proprio driver, quindi MarsDisplay non ha bisogno di privilegi di amministratore né di
//! driver propri (stessa scelta del DeskPanel MP157, verificata sul Ryzen 5 3600).
//!
//! Formato (verificato su una lettura reale):
//! - intestazione: firma `MAHM` (offset 0), versione (4), dimensione intestazione (8),
//!   numero voci (12), dimensione voce (16), `time` a 32 bit dell'ultimo aggiornamento (20);
//! - voci da `header_size`, ognuna lunga `entry_size`: nome sorgente inglese (260 byte ANSI,
//!   offset 0) e valore `f32` all'offset 1300.

#[cfg(windows)]
pub use reader::read;

const SIGNATURE: u32 = 0x4D41_484D; // 'MAHM' come costante multi-carattere MSVC
const MIN_HEADER: usize = 24;
const MAX_HEADER: usize = 4096;
const NAME_LEN: usize = 260;
const DATA_OFFSET: usize = 1300;
const MIN_ENTRY: usize = 1304;
const MAX_ENTRIES: usize = 512;
const MAX_TOTAL: usize = 2 * 1024 * 1024;
const STALE_SECS: u64 = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AfterburnerData {
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_usage_pct: Option<f32>,
}

fn u32_at(buf: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?))
}

fn f32_at(buf: &[u8], off: usize) -> Option<f32> {
    Some(f32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?))
}

/// Controlla l'intestazione e restituisce (header, voci, dimensione voce, time, byte totali).
fn header(buf: &[u8]) -> Option<(usize, usize, usize, u32, usize)> {
    if u32_at(buf, 0)? != SIGNATURE {
        return None;
    }
    let header_size = u32_at(buf, 8)? as usize;
    let entries = u32_at(buf, 12)? as usize;
    let entry_size = u32_at(buf, 16)? as usize;
    let time = u32_at(buf, 20)?;
    if !(MIN_HEADER..=MAX_HEADER).contains(&header_size)
        || entry_size < MIN_ENTRY
        || entries > MAX_ENTRIES
    {
        return None;
    }
    let total = header_size.checked_add(entries.checked_mul(entry_size)?)?;
    (total <= MAX_TOTAL).then_some((header_size, entries, entry_size, time, total))
}

/// Interpreta il buffer. Funzione pura, testabile senza Afterburner.
pub fn parse(buf: &[u8], now_unix_s: u64) -> Option<AfterburnerData> {
    let (header_size, entries, entry_size, time, _) = header(buf)?;
    // Afterburner chiuso o bloccato: i valori restano in memoria ma non sono più aggiornati
    if time == 0 || now_unix_s.saturating_sub(time as u64) > STALE_SECS {
        return None;
    }

    let mut out = AfterburnerData::default();
    for i in 0..entries {
        let base = header_size + i * entry_size;
        let Some(entry) = buf.get(base..base + MIN_ENTRY) else {
            break;
        };
        let raw = &entry[..NAME_LEN];
        let name = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(NAME_LEN)];
        let Some(v) = f32_at(entry, DATA_OFFSET).filter(|v| v.is_finite()) else {
            continue; // FLT_MAX / NaN = dato non disponibile
        };
        let round1 = (v * 10.0).round() / 10.0;
        match name {
            b"CPU temperature" if (1.0..=130.0).contains(&v) => out.cpu_temp_c = Some(round1),
            b"CPU power" if v > 0.0 && v <= 500.0 => out.cpu_power_w = Some(round1),
            b"GPU temperature" if (1.0..=130.0).contains(&v) => out.gpu_temp_c = Some(round1),
            b"GPU usage" if (0.0..=100.0).contains(&v) => out.gpu_usage_pct = Some(round1),
            _ => {}
        }
    }
    Some(out)
}

/// Accesso alla memoria condivisa (solo Windows; il resto del file è testabile ovunque).
#[cfg(windows)]
mod reader {
    use super::{header, parse, MIN_HEADER};
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::core::s;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Memory::{
        MapViewOfFile, OpenFileMappingA, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ,
        MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS,
    };

    struct View {
        handle: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
    }

    impl Drop for View {
        fn drop(&mut self) {
            unsafe {
                let _ = UnmapViewOfFile(self.view);
                let _ = CloseHandle(self.handle);
            }
        }
    }

    /// Legge i sensori dalla memoria condivisa, senza copiarla. `None` se Afterburner non è
    /// aperto, se il monitoraggio è fermo da più di 10 s o se la memoria non è valida.
    pub fn read() -> Option<super::AfterburnerData> {
        unsafe {
            let handle = OpenFileMappingA(FILE_MAP_READ.0, false, s!("MAHMSharedMemory")).ok()?;
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0);
            if view.Value.is_null() {
                let _ = CloseHandle(handle);
                return None;
            }
            let v = View { handle, view };

            let mut mbi = MEMORY_BASIC_INFORMATION::default();
            if VirtualQuery(Some(v.view.Value), &mut mbi, std::mem::size_of_val(&mbi)) == 0
                || mbi.RegionSize < MIN_HEADER
            {
                return None;
            }
            let hdr = std::slice::from_raw_parts(v.view.Value as *const u8, MIN_HEADER);
            let (_, _, _, _, total) = header(hdr)?;
            if total > mbi.RegionSize {
                return None;
            }
            let buf = std::slice::from_raw_parts(v.view.Value as *const u8, total);
            parse(buf, unix_now())
        }
    }

    fn unix_now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HDR: usize = 32;
    const ENTRY: usize = 1324;
    const NOW: u64 = 1_765_100_000;

    fn buffer(entries: &[(&[u8], f32)], time: u32, sig: u32) -> Vec<u8> {
        let mut b = vec![0u8; HDR];
        b[0..4].copy_from_slice(&sig.to_le_bytes());
        b[8..12].copy_from_slice(&(HDR as u32).to_le_bytes());
        b[12..16].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        b[16..20].copy_from_slice(&(ENTRY as u32).to_le_bytes());
        b[20..24].copy_from_slice(&time.to_le_bytes());
        for (name, val) in entries {
            let base = b.len();
            b.resize(base + ENTRY, 0);
            b[base..base + name.len()].copy_from_slice(name);
            b[base + DATA_OFFSET..base + DATA_OFFSET + 4].copy_from_slice(&val.to_le_bytes());
        }
        b
    }

    #[test]
    fn reads_cpu_temperature_and_power() {
        let b = buffer(
            &[
                (b"GPU temperature", 47.0),
                (b"CPU temperature", 39.94),
                (b"CPU power", 25.4),
                (b"CPU1 temperature", 99.0),
            ],
            NOW as u32,
            SIGNATURE,
        );
        let d = parse(&b, NOW).unwrap();
        assert_eq!(d.cpu_temp_c, Some(39.9));
        assert_eq!(d.cpu_power_w, Some(25.4));
        assert_eq!(d.gpu_temp_c, Some(47.0));
    }

    #[test]
    fn rejects_missing_values_stale_data_and_bad_headers() {
        let b = buffer(&[(b"CPU temperature", f32::MAX)], NOW as u32, SIGNATURE);
        assert_eq!(parse(&b, NOW).unwrap().cpu_temp_c, None);

        let b = buffer(&[(b"CPU power", 0.0)], NOW as u32, SIGNATURE);
        assert_eq!(parse(&b, NOW).unwrap().cpu_power_w, None);

        let b = buffer(&[(b"CPU temperature", 40.0)], (NOW - 11) as u32, SIGNATURE);
        assert!(parse(&b, NOW).is_none());

        let b = buffer(&[(b"CPU temperature", 40.0)], NOW as u32, 0xDEAD_BEEF);
        assert!(parse(&b, NOW).is_none());

        let mut b = buffer(&[(b"CPU temperature", 40.0)], NOW as u32, SIGNATURE);
        b[12..16].copy_from_slice(&100_000u32.to_le_bytes());
        assert!(parse(&b, NOW).is_none());
    }

    #[test]
    fn truncated_buffer_never_reads_out_of_bounds() {
        let b = buffer(
            &[(b"CPU temperature", 40.0), (b"CPU power", 30.0)],
            NOW as u32,
            SIGNATURE,
        );
        let cut = &b[..HDR + ENTRY + 100];
        let d = parse(cut, NOW).unwrap();
        assert_eq!(d.cpu_temp_c, Some(40.0));
        assert_eq!(d.cpu_power_w, None);
    }
}
