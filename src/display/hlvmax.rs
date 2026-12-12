use crate::display::DisplayBackend;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use serialport::{SerialPort, SerialPortType};
use std::io::Write;
use std::time::Duration;

pub const HLVMAX_VID: u16 = 0x33C3;
pub const HLVMAX_PID: u16 = 0xF101;
pub const HLVMAX_BAUD: u32 = 2_000_000;

pub fn build_hlvmax_header(jpeg_len: usize, is_first_frame: bool) -> [u8; 60] {
    let mut header = [0u8; 60];
    header[0] = if is_first_frame { 0x03 } else { 0x00 };
    header[1] = 0x3C;
    header[5] = 0x06;
    let total_len = (60usize + jpeg_len) as u32;
    header[8..12].copy_from_slice(&total_len.to_le_bytes());
    header[17..20].copy_from_slice(&[0x4F, 0x54, 0x06]);
    header
}

pub fn encode_jpeg_420_into(
    width: u32,
    height: u32,
    rgba: &[u8],
    quality: u8,
    rgb_scratch: &mut Vec<u8>,
    jpeg_out: &mut Vec<u8>,
) -> Result<(), String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| "dimension overflow".to_string())?;
    if rgba.len() < expected {
        return Err(format!(
            "rgba buffer too small: {} < {}",
            rgba.len(),
            expected
        ));
    }
    let pixel_count = (width * height) as usize;
    rgb_scratch.resize(pixel_count * 3, 0);
    for (src, dst) in rgba[..expected]
        .chunks_exact(4)
        .zip(rgb_scratch.chunks_exact_mut(3))
    {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
    }

    jpeg_out.clear();
    let mut encoder = Encoder::new(&mut *jpeg_out, quality.clamp(1, 100));
    encoder.set_sampling_factor(SamplingFactor::R_4_2_0);
    encoder
        .encode(rgb_scratch, width as u16, height as u16, ColorType::Rgb)
        .map_err(|e| format!("jpeg encode failed: {e}"))?;
    Ok(())
}

pub fn build_hlvmax_packet(
    width: u32,
    height: u32,
    rgba: &[u8],
    quality: u8,
    is_first_frame: bool,
) -> Result<Vec<u8>, String> {
    let mut rgb = Vec::new();
    let mut jpeg = Vec::new();
    encode_jpeg_420_into(width, height, rgba, quality, &mut rgb, &mut jpeg)?;
    let header = build_hlvmax_header(jpeg.len(), is_first_frame);
    let mut packet = Vec::with_capacity(60 + jpeg.len());
    packet.extend_from_slice(&header);
    packet.extend_from_slice(&jpeg);
    Ok(packet)
}

#[derive(Debug, Clone)]
pub struct HlvmaxPortInfo {
    pub port_name: String,
    pub vid: u16,
    pub pid: u16,
    pub product: String,
}

pub fn list_hlvmax_ports() -> Vec<HlvmaxPortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in ports {
        if let SerialPortType::UsbPort(usb) = p.port_type {
            if usb.vid == HLVMAX_VID && usb.pid == HLVMAX_PID {
                out.push(HlvmaxPortInfo {
                    port_name: p.port_name,
                    vid: usb.vid,
                    pid: usb.pid,
                    product: usb
                        .product
                        .unwrap_or_else(|| "HLVMAX USB Display".to_string()),
                });
            }
        }
    }
    out
}

pub struct HlvmaxSerialBackend {
    port_name: String,
    port: Option<Box<dyn SerialPort>>,
    quality: u8,
    first_frame: bool,
    rgb_buf: Vec<u8>,
    jpeg_buf: Vec<u8>,
    tx_buf: Vec<u8>,
}

impl HlvmaxSerialBackend {
    pub fn connect(explicit_port: Option<&str>, quality: u8) -> Result<Self, String> {
        let port_name = if let Some(name) = explicit_port.filter(|s| !s.trim().is_empty()) {
            name.trim().to_string()
        } else {
            list_hlvmax_ports()
                .into_iter()
                .next()
                .map(|p| p.port_name)
                .ok_or_else(|| "Nessuna porta HLVMAX (33C3:F101) trovata".to_string())?
        };

        let port = serialport::new(&port_name, HLVMAX_BAUD)
            .timeout(Duration::from_millis(1000))
            .open()
            .map_err(|e| format!("Impossibile aprire {port_name}: {e}"))?;

        Ok(Self {
            port_name,
            port: Some(port),
            quality,
            first_frame: true,
            rgb_buf: Vec::new(),
            jpeg_buf: Vec::new(),
            tx_buf: Vec::new(),
        })
    }

    pub fn set_quality(&mut self, quality: u8) {
        self.quality = quality.clamp(50, 95);
    }
}

impl DisplayBackend for HlvmaxSerialBackend {
    fn status_text(&self) -> String {
        if self.port.is_some() {
            format!("HLVMAX ({})", self.port_name)
        } else {
            "HLVMAX disconnesso".to_string()
        }
    }

    fn update_runtime_config(&mut self, cfg: &crate::config::AppConfig) {
        self.set_quality(cfg.jpeg_quality);
    }

    fn send_frame(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        encode_jpeg_420_into(
            width,
            height,
            rgba,
            self.quality,
            &mut self.rgb_buf,
            &mut self.jpeg_buf,
        )?;
        let header = build_hlvmax_header(self.jpeg_buf.len(), self.first_frame);
        self.tx_buf.clear();
        self.tx_buf.reserve(60 + self.jpeg_buf.len());
        self.tx_buf.extend_from_slice(&header);
        self.tx_buf.extend_from_slice(&self.jpeg_buf);

        let port = self
            .port
            .as_mut()
            .ok_or_else(|| "Porta seriale non aperta".to_string())?;
        if let Err(e) = port.write_all(&self.tx_buf) {
            self.port = None;
            return Err(format!("Errore scrittura seriale: {e}"));
        }
        self.first_frame = false;
        Ok(())
    }

    fn disconnect(&mut self) {
        self.port = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_60_byte_header_and_jpeg() {
        let w = 360u32;
        let h = 960u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
            px[0] = (i % 255) as u8;
            px[1] = ((i / 3) % 255) as u8;
            px[2] = 180;
            px[3] = 255;
        }
        let pkt = build_hlvmax_packet(w, h, &rgba, 85, true).expect("build packet");
        assert!(pkt.len() > 64);
        assert_eq!(pkt[0], 0x03);
        assert_eq!(pkt[1], 0x3C);
        assert_eq!(pkt[5], 0x06);
        assert_eq!(&pkt[17..20], b"OT\x06");
        let len_le = u32::from_le_bytes(pkt[8..12].try_into().unwrap()) as usize;
        assert_eq!(len_le, pkt.len());
        assert_eq!(&pkt[60..62], &[0xFF, 0xD8]);
        assert_eq!(&pkt[pkt.len() - 2..], &[0xFF, 0xD9]);

        let pkt2 = build_hlvmax_packet(w, h, &rgba, 85, false).expect("build packet 2");
        assert_eq!(pkt2[0], 0x00);
    }
}
