use crate::config::Ms9132PixFmt;
use crate::display::DisplayBackend;
use libloading::{Library, Symbol};
use std::ffi::{c_char, c_int, c_uchar, c_ulong, c_ushort, c_void, CStr};
use std::path::PathBuf;
use std::time::Duration;

pub const VID: u16 = 0x345F;
pub const PIDS: [u16; 2] = [0x9132, 0x9133];
pub const ALT_VID: u16 = 0x374A;
pub const ALT_PIDS: [u16; 1] = [0xA101];

pub const INTERFACE_BULK: c_int = 3;
pub const EP_OUT: c_int = 0x04;
pub const PIXFMT_RGB888: u8 = 0x11;
pub const PIXFMT_YUV422: u8 = 0x22;
pub const CONTROL_TIMEOUT_MS: c_int = 1000;
pub const BULK_TIMEOUT_MS: c_int = 3000;
pub const COMMIT_EVERY: u64 = 30;
const USBI_MAXPATH: usize = 512;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UsbDeviceDescriptor {
    pub b_length: c_uchar,
    pub b_descriptor_type: c_uchar,
    pub bcd_usb: c_ushort,
    pub b_device_class: c_uchar,
    pub b_device_sub_class: c_uchar,
    pub b_device_protocol: c_uchar,
    pub b_max_packet_size0: c_uchar,
    pub id_vendor: c_ushort,
    pub id_product: c_ushort,
    pub bcd_device: c_ushort,
    pub i_manufacturer: c_uchar,
    pub i_product: c_uchar,
    pub i_serial_number: c_uchar,
    pub b_num_configurations: c_uchar,
}

#[repr(C)]
pub struct UsbDevice {
    pub next: *mut UsbDevice,
    pub prev: *mut UsbDevice,
    pub filename: [c_char; USBI_MAXPATH],
    pub bus: *mut UsbBus,
    pub descriptor: UsbDeviceDescriptor,
    pub config: *mut c_void,
    pub dev: *mut c_void,
    pub devnum: c_uchar,
    pub num_children: c_uchar,
    pub children: *mut *mut UsbDevice,
}

#[repr(C)]
pub struct UsbBus {
    pub next: *mut UsbBus,
    pub prev: *mut UsbBus,
    pub dirname: [c_char; USBI_MAXPATH],
    pub devices: *mut UsbDevice,
    pub location: c_ulong,
}

type FnUsbInit = unsafe extern "C" fn();
type FnUsbFindBusses = unsafe extern "C" fn() -> c_int;
type FnUsbFindDevices = unsafe extern "C" fn() -> c_int;
type FnUsbGetBusses = unsafe extern "C" fn() -> *mut UsbBus;
type FnUsbOpen = unsafe extern "C" fn(*mut UsbDevice) -> *mut c_void;
type FnUsbClose = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnUsbClaimInterface = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnUsbReleaseInterface = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnUsbBulkWrite =
    unsafe extern "C" fn(*mut c_void, c_int, *const c_char, c_int, c_int) -> c_int;
type FnUsbControlMsg = unsafe extern "C" fn(
    *mut c_void,
    c_int,
    c_int,
    c_int,
    c_int,
    *mut c_char,
    c_int,
    c_int,
) -> c_int;
type FnUsbStrerror = unsafe extern "C" fn() -> *const c_char;

#[derive(Debug, Clone)]
pub struct Ms9132DeviceInfo {
    pub bus: usize,
    pub address: usize,
    pub vendor: u16,
    pub product: u16,
    pub filename: String,
}

pub fn is_known_ms9132_id(vid: u16, pid: u16) -> bool {
    (vid == VID && PIDS.contains(&pid)) || (vid == ALT_VID && ALT_PIDS.contains(&pid))
}

pub fn public_vic_for(width: u32, height: u32) -> Option<u8> {
    match (width, height) {
        (480, 480) => Some(143),
        (240, 320) => Some(147),
        (320, 240) => Some(148),
        (240, 240) => Some(156),
        (480, 272) => Some(159),
        (360, 960) => Some(160),
        _ => None,
    }
}

pub fn ms9132_frame_header(width: u32, height: u32, yuv: bool) -> [u8; 8] {
    let marker = if yuv { 0x02 } else { 0x00 };
    [
        0xFF,
        marker,
        0x00,
        0x00,
        0x00,
        ((width >> 4) & 0xFF) as u8,
        (((width & 0x0F) << 4) | ((height >> 8) & 0x0F)) as u8,
        (height & 0xFF) as u8,
    ]
}

pub fn ms9132_frame_footer(yuv: bool) -> [u8; 8] {
    [0xFF, if yuv { 0xC2 } else { 0xC0 }, 0, 0, 0, 0, 0, 0]
}

pub fn build_ms9132_rgb_frame(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    write_ms9132_rgb_frame(&mut out, width, height, rgba)?;
    Ok(out)
}

pub fn build_ms9132_uyvy_frame(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    write_ms9132_uyvy_frame(&mut out, width, height, rgba)?;
    Ok(out)
}

fn pixel_count(width: u32, height: u32, rgba: &[u8]) -> Result<usize, String> {
    let count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "dimension overflow".to_string())?;
    if rgba.len() < count * 4 {
        return Err("rgba buffer too small".to_string());
    }
    Ok(count)
}

/// Scrive il frame RGB in `out` riusandone la memoria.
pub fn write_ms9132_rgb_frame(
    out: &mut Vec<u8>,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    let count = pixel_count(width, height, rgba)?;
    out.clear();
    out.reserve(16 + count * 3);
    out.extend_from_slice(&ms9132_frame_header(width, height, false));
    for px in rgba[..count * 4].chunks_exact(4) {
        // BGR byte order with 0xFF -> 0xFE escape (observed at 0x1FCA2 in vendor SDK)
        let b = if px[2] == 0xFF { 0xFE } else { px[2] };
        let g = if px[1] == 0xFF { 0xFE } else { px[1] };
        let r = if px[0] == 0xFF { 0xFE } else { px[0] };
        out.extend_from_slice(&[b, g, r]);
    }
    out.extend_from_slice(&ms9132_frame_footer(false));
    Ok(())
}

/// Scrive il frame UYVY 4:2:2 in `out` riusandone la memoria.
pub fn write_ms9132_uyvy_frame(
    out: &mut Vec<u8>,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    let count = pixel_count(width, height, rgba)?;
    out.clear();
    out.reserve(16 + count * 2);
    out.extend_from_slice(&ms9132_frame_header(width, height, true));
    let pixels = &rgba[..count * 4];
    for p in (0..count).step_by(2) {
        let i = p * 4;
        let (r0, g0, b0) = (pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32);
        let y0 = (((66 * r0 + 129 * g0 + 25 * b0 + 128) >> 8) + 16).clamp(0, 255) as u8;
        let u = (((-38 * r0 - 74 * g0 + 112 * b0 + 128) >> 8) + 128).clamp(0, 255) as u8;
        let v = (((112 * r0 - 94 * g0 - 18 * b0 + 128) >> 8) + 128).clamp(0, 255) as u8;
        let y1 = if p + 1 < count {
            let j = i + 4;
            let (r1, g1, b1) = (pixels[j] as i32, pixels[j + 1] as i32, pixels[j + 2] as i32);
            (((66 * r1 + 129 * g1 + 25 * b1 + 128) >> 8) + 16).clamp(0, 255) as u8
        } else {
            0
        };
        out.extend_from_slice(&[u, y0, v, y1]);
    }
    out.extend_from_slice(&ms9132_frame_footer(true));
    Ok(())
}

fn cmd_b5_read(addr: u16) -> [u8; 8] {
    [0xB5, (addr >> 8) as u8, addr as u8, 0, 0, 0, 0, 0]
}

fn cmd_b6_write(addr: u16, value: u8) -> [u8; 8] {
    [0xB6, (addr >> 8) as u8, addr as u8, value, 0, 0, 0, 0]
}

fn cmd_a6_01(width: u32, height: u32, pixfmt: u8) -> [u8; 8] {
    [
        0xA6,
        0x01,
        ((width >> 8) & 0xFF) as u8,
        (width & 0xFF) as u8,
        ((height >> 8) & 0xFF) as u8,
        (height & 0xFF) as u8,
        pixfmt,
        0x00,
    ]
}

fn cmd_a6_02(vic: u8, width: u32, height: u32) -> [u8; 8] {
    [
        0xA6,
        0x02,
        vic,
        0x00,
        ((width >> 8) & 0xFF) as u8,
        (width & 0xFF) as u8,
        ((height >> 8) & 0xFF) as u8,
        (height & 0xFF) as u8,
    ]
}

pub fn find_libusb0_path(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = explicit.filter(|s| !s.trim().is_empty()) {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("libusb0.dll"));
            candidates.push(dir.join("dll").join("x64").join("libusb0.dll"));
            candidates.push(dir.join("libusb").join("amd64").join("libusb0.dll"));
        }
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    candidates.push(PathBuf::from(&windir).join("System32").join("libusb0.dll"));
    candidates.push(PathBuf::from(&windir).join("SysWOW64").join("libusb0.dll"));
    candidates.into_iter().find(|p| p.is_file())
}

struct Libusb0Api {
    _lib: Library,
    usb_init: FnUsbInit,
    usb_find_busses: FnUsbFindBusses,
    usb_find_devices: FnUsbFindDevices,
    usb_get_busses: FnUsbGetBusses,
    usb_open: FnUsbOpen,
    usb_close: FnUsbClose,
    usb_claim_interface: FnUsbClaimInterface,
    usb_release_interface: FnUsbReleaseInterface,
    usb_bulk_write: FnUsbBulkWrite,
    usb_control_msg: FnUsbControlMsg,
    usb_strerror: FnUsbStrerror,
}

impl Libusb0Api {
    fn load(explicit_dll: Option<&str>) -> Result<Self, String> {
        let path =
            find_libusb0_path(explicit_dll).ok_or_else(|| "libusb0.dll non trovata".to_string())?;
        unsafe {
            let lib = Library::new(&path)
                .map_err(|e| format!("Caricamento {} fallito: {e}", path.display()))?;
            let usb_init: Symbol<FnUsbInit> = lib.get(b"usb_init\0").map_err(|e| e.to_string())?;
            let usb_find_busses: Symbol<FnUsbFindBusses> =
                lib.get(b"usb_find_busses\0").map_err(|e| e.to_string())?;
            let usb_find_devices: Symbol<FnUsbFindDevices> =
                lib.get(b"usb_find_devices\0").map_err(|e| e.to_string())?;
            let usb_get_busses: Symbol<FnUsbGetBusses> =
                lib.get(b"usb_get_busses\0").map_err(|e| e.to_string())?;
            let usb_open: Symbol<FnUsbOpen> = lib.get(b"usb_open\0").map_err(|e| e.to_string())?;
            let usb_close: Symbol<FnUsbClose> =
                lib.get(b"usb_close\0").map_err(|e| e.to_string())?;
            let usb_claim_interface: Symbol<FnUsbClaimInterface> = lib
                .get(b"usb_claim_interface\0")
                .map_err(|e| e.to_string())?;
            let usb_release_interface: Symbol<FnUsbReleaseInterface> = lib
                .get(b"usb_release_interface\0")
                .map_err(|e| e.to_string())?;
            let usb_bulk_write: Symbol<FnUsbBulkWrite> =
                lib.get(b"usb_bulk_write\0").map_err(|e| e.to_string())?;
            let usb_control_msg: Symbol<FnUsbControlMsg> =
                lib.get(b"usb_control_msg\0").map_err(|e| e.to_string())?;
            let usb_strerror: Symbol<FnUsbStrerror> =
                lib.get(b"usb_strerror\0").map_err(|e| e.to_string())?;

            Ok(Self {
                usb_init: *usb_init,
                usb_find_busses: *usb_find_busses,
                usb_find_devices: *usb_find_devices,
                usb_get_busses: *usb_get_busses,
                usb_open: *usb_open,
                usb_close: *usb_close,
                usb_claim_interface: *usb_claim_interface,
                usb_release_interface: *usb_release_interface,
                usb_bulk_write: *usb_bulk_write,
                usb_control_msg: *usb_control_msg,
                usb_strerror: *usb_strerror,
                _lib: lib,
            })
        }
    }

    fn err_str(&self, rc: c_int) -> String {
        unsafe {
            let p = (self.usb_strerror)();
            if p.is_null() {
                format!("{rc}")
            } else {
                format!("{rc} ({})", CStr::from_ptr(p).to_string_lossy())
            }
        }
    }

    fn enumerate(&self) -> Vec<(Ms9132DeviceInfo, *mut UsbDevice)> {
        let mut out = Vec::new();
        unsafe {
            (self.usb_init)();
            (self.usb_find_busses)();
            (self.usb_find_devices)();
            let mut bus = (self.usb_get_busses)();
            let mut bus_idx = 0usize;
            while !bus.is_null() {
                let mut dev = (*bus).devices;
                let mut addr = 1usize;
                while !dev.is_null() {
                    let desc = (*dev).descriptor;
                    if is_known_ms9132_id(desc.id_vendor, desc.id_product) {
                        let fname = CStr::from_ptr((*dev).filename.as_ptr())
                            .to_string_lossy()
                            .to_string();
                        out.push((
                            Ms9132DeviceInfo {
                                bus: bus_idx,
                                address: addr,
                                vendor: desc.id_vendor,
                                product: desc.id_product,
                                filename: fname,
                            },
                            dev,
                        ));
                    }
                    dev = (*dev).next;
                    addr += 1;
                }
                bus = (*bus).next;
                bus_idx += 1;
            }
        }
        out
    }
}

pub fn list_ms9132_devices(explicit_dll: Option<&str>) -> Vec<Ms9132DeviceInfo> {
    let Ok(api) = Libusb0Api::load(explicit_dll) else {
        return Vec::new();
    };
    api.enumerate().into_iter().map(|(i, _)| i).collect()
}

pub struct Ms9132Backend {
    api: Libusb0Api,
    handle: *mut c_void,
    pid: u16,
    width: u32,
    height: u32,
    pixfmt: Ms9132PixFmt,
    vic: u8,
    report_id: u8,
    frames: u64,
    tx: Vec<u8>,
}

unsafe impl Send for Ms9132Backend {}

impl Ms9132Backend {
    pub fn connect(
        explicit_dll: Option<&str>,
        width: u32,
        height: u32,
        pixfmt: Ms9132PixFmt,
        vic: u8,
    ) -> Result<Self, String> {
        let api = Libusb0Api::load(explicit_dll)?;
        let found = api.enumerate();
        let (info, dev) = found
            .into_iter()
            .next()
            .ok_or_else(|| "Nessun dispositivo MS9132 (345F:9132) trovato".to_string())?;

        // NOTE: Never call usb_set_configuration or usb_reset on MS9132 (can brick firmware)
        let handle = unsafe { (api.usb_open)(dev) };
        if handle.is_null() {
            return Err(format!("usb_open fallito: {}", api.err_str(0)));
        }
        let rc = unsafe { (api.usb_claim_interface)(handle, INTERFACE_BULK) };
        if rc < 0 {
            unsafe {
                (api.usb_close)(handle);
            }
            return Err(format!(
                "usb_claim_interface(3) fallito: {}",
                api.err_str(rc)
            ));
        }

        let mut backend = Self {
            api,
            handle,
            pid: info.product,
            width,
            height,
            pixfmt,
            vic,
            report_id: 0,
            frames: 0,
            tx: Vec::new(),
        };
        backend.init_sdk()?;
        backend.apply_video()?;
        Ok(backend)
    }

    fn send_feature(&self, payload: &[u8; 8], expect_read: bool) -> Result<[u8; 8], String> {
        let mut wire = Vec::with_capacity(9);
        if self.report_id != 0 {
            wire.push(self.report_id);
        }
        wire.extend_from_slice(payload);
        let rc = unsafe {
            (self.api.usb_control_msg)(
                self.handle,
                0x21,
                0x09,
                0x0300 | self.report_id as c_int,
                0,
                wire.as_mut_ptr() as *mut c_char,
                wire.len() as c_int,
                CONTROL_TIMEOUT_MS,
            )
        };
        if rc < 0 {
            return Err(format!("SET_REPORT fallito: {}", self.api.err_str(rc)));
        }
        if expect_read {
            self.get_feature()
        } else {
            Ok([0u8; 8])
        }
    }

    fn get_feature(&self) -> Result<[u8; 8], String> {
        let offset = if self.report_id == 0 { 0 } else { 1 };
        let mut buf = [0u8; 9];
        let size = 8 + offset;
        let rc = unsafe {
            (self.api.usb_control_msg)(
                self.handle,
                0xA1,
                0x01,
                0x0300 | self.report_id as c_int,
                0,
                buf.as_mut_ptr() as *mut c_char,
                size as c_int,
                CONTROL_TIMEOUT_MS,
            )
        };
        if rc < 0 {
            return Err(format!("GET_REPORT fallito: {}", self.api.err_str(rc)));
        }
        let mut out = [0u8; 8];
        out.copy_from_slice(&buf[offset..offset + 8]);
        Ok(out)
    }

    fn read_byte(&self, addr: u16) -> Result<u8, String> {
        let resp = self.send_feature(&cmd_b5_read(addr), true)?;
        Ok(resp[3])
    }

    fn write_byte(&self, addr: u16, value: u8) -> Result<(), String> {
        self.send_feature(&cmd_b6_write(addr, value), false)?;
        Ok(())
    }

    fn read_modify_write(&self, addr: u16, and_mask: u8, or_mask: u8) -> Result<(), String> {
        let v = self.read_byte(addr)?;
        self.write_byte(addr, (v & and_mask) | or_mask)
    }

    fn read_block_f5(&self, mut addr: u32, len: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(len + 8);
        while out.len() < len {
            let payload = [
                0xF5,
                ((addr >> 16) & 0xFF) as u8,
                ((addr >> 8) & 0xFF) as u8,
                (addr & 0xFF) as u8,
                0,
                0,
                0,
                0,
            ];
            let resp = self.send_feature(&payload, true)?;
            out.extend_from_slice(&resp);
            addr += 8;
        }
        out.truncate(len);
        Ok(out)
    }

    fn read_timing_vic(&self) -> Result<u8, String> {
        let addr = if self.pid == 0x9132 { 0xFC60 } else { 0x1C10 };
        let rec = self.read_block_f5(addr, 22)?;
        if rec.iter().all(|&b| b == 0xFF) {
            return Err("timing record cancellato".to_string());
        }
        Ok(rec[0])
    }

    fn mem_freeze(&self, start: bool) {
        let addr = if self.pid == 0x9132 { 0xF037 } else { 0xF004 };
        let bit = 0x01;
        let _ = if start {
            self.read_modify_write(addr, 0xFF, bit)
        } else {
            self.read_modify_write(addr, !bit, 0)
        };
    }

    fn panel_power(&self) -> Result<(), String> {
        if self.pid == 0x9132 {
            self.read_modify_write(0xB0, !0x04, 0)?;
            self.read_modify_write(0xA0, 0xFF, 0x04)?;
            self.write_byte(0xC7, 0xD1)?;
            self.write_byte(0xC8, 0xC0)?;
            self.write_byte(0xCA, 0x00)?;
            self.read_modify_write(0xF01F, 0x6F, 0x10)?;
        } else {
            self.read_modify_write(0xB0, 0xFF, 0xDC)?;
            self.read_modify_write(0xA0, 0xE7, 0)?;
            self.read_modify_write(0xA0, !0x04, 0)?;
            self.read_modify_write(0xF016, !0x04, 0)?;
        }
        Ok(())
    }

    fn init_sdk(&mut self) -> Result<(), String> {
        self.send_feature(&[0xA6, 0x07, 0x01, 0x02, 0, 0, 0, 0], false)?;
        std::thread::sleep(Duration::from_millis(100));
        for _ in 0..100 {
            match self.read_byte(0xC454) {
                Ok(0) | Err(_) => break,
                Ok(_) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        self.send_feature(&[0xA6, 0x05, 0x00, 0, 0, 0, 0, 0], false)?;
        self.mem_freeze(false);
        self.panel_power()?;
        if self.vic == 0 {
            if let Ok(vic) = self.read_timing_vic() {
                if vic != 0 {
                    self.vic = vic;
                }
            }
            if self.vic == 0 {
                self.vic = public_vic_for(self.width, self.height).unwrap_or(0);
            }
        }
        Ok(())
    }

    fn apply_video(&self) -> Result<(), String> {
        let fmt = match self.pixfmt {
            Ms9132PixFmt::Rgb888 => PIXFMT_RGB888,
            Ms9132PixFmt::Uyvy => PIXFMT_YUV422,
        };
        self.send_feature(&[0xA6, 0x03, 0x03, 0, 0, 0, 0, 0], false)?;
        self.send_feature(&cmd_a6_01(self.width, self.height, fmt), false)?;
        self.send_feature(&cmd_a6_02(self.vic, self.width, self.height), false)?;
        self.send_feature(&[0xA6, 0x04, 0x01, 0, 0, 0, 0, 0], false)?;
        Ok(())
    }

    fn health_check(&self) {
        let addr = if self.pid == 0x9132 { 0xF7E9 } else { 0xF439 };
        if let Ok(val) = self.read_byte(addr) {
            if (val & 0x01) == 0 {
                let _ = self.send_feature(&[0xA6, 0x05, 0x00, 0, 0, 0, 0, 0], false);
                self.mem_freeze(false);
                let _ = self.send_feature(&[0xA6, 0x06, 0x00, 0, 0, 0, 0, 0], false);
                let _ = self.apply_video();
            } else {
                let _ = self.send_feature(&cmd_b5_read(0x0032), true);
            }
        }
    }
}

impl Drop for Ms9132Backend {
    fn drop(&mut self) {
        self.close();
    }
}

impl DisplayBackend for Ms9132Backend {
    fn status_text(&self) -> String {
        if self.handle.is_null() {
            "MS9132 disconnesso".to_string()
        } else {
            format!("MS9132 (PID {:04X})", self.pid)
        }
    }

    fn send_frame(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        if self.handle.is_null() {
            return Err("Handle MS9132 chiuso".to_string());
        }
        if width != self.width || height != self.height {
            self.width = width;
            self.height = height;
            self.apply_video()?;
        }
        let mut pkt = std::mem::take(&mut self.tx);
        match self.pixfmt {
            Ms9132PixFmt::Rgb888 => write_ms9132_rgb_frame(&mut pkt, width, height, rgba)?,
            Ms9132PixFmt::Uyvy => write_ms9132_uyvy_frame(&mut pkt, width, height, rgba)?,
        }
        let result = self.write_packet(&pkt);
        self.tx = pkt;
        result
    }

    fn disconnect(&mut self) {
        self.close();
    }
}

impl Ms9132Backend {
    fn write_packet(&mut self, pkt: &[u8]) -> Result<(), String> {
        let rc = unsafe {
            (self.api.usb_bulk_write)(
                self.handle,
                EP_OUT,
                pkt.as_ptr() as *const c_char,
                pkt.len() as c_int,
                BULK_TIMEOUT_MS,
            )
        };
        if rc < 0 || rc as usize != pkt.len() {
            return Err(format!("bulk write fallito: {}", self.api.err_str(rc)));
        }
        // ZLP terminator
        let zlp_rc = unsafe {
            (self.api.usb_bulk_write)(self.handle, EP_OUT, std::ptr::null(), 0, BULK_TIMEOUT_MS)
        };
        if zlp_rc < 0 {
            return Err(format!("bulk ZLP fallito: {}", self.api.err_str(zlp_rc)));
        }
        self.frames += 1;
        if self.frames.is_multiple_of(COMMIT_EVERY) {
            self.health_check();
        }
        Ok(())
    }

    fn close(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                let _ = (self.api.usb_release_interface)(self.handle, INTERFACE_BULK);
                let _ = (self.api.usb_close)(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ms9132_320x1480_frames_match_protocol_md() {
        let mut rgba = vec![0u8; 320 * 1480 * 4];
        rgba[0] = 0xFF; // R
        rgba[1] = 0x10; // G
        rgba[2] = 0xFF; // B
        rgba[3] = 0xFF;

        let rgb = build_ms9132_rgb_frame(320, 1480, &rgba).expect("rgb");
        assert_eq!(rgb.len(), 1_420_816);
        assert_eq!(&rgb[..8], &[0xFF, 0x00, 0x00, 0x00, 0x00, 0x14, 0x05, 0xC8]);
        assert_eq!(&rgb[rgb.len() - 8..], &[0xFF, 0xC0, 0, 0, 0, 0, 0, 0]);
        // Pixel 0 BGR with 0xFF -> 0xFE escape
        assert_eq!(&rgb[8..11], &[0xFE, 0x10, 0xFE]);

        let uyvy = build_ms9132_uyvy_frame(320, 1480, &rgba).expect("uyvy");
        assert_eq!(uyvy.len(), 947_216);
        assert_eq!(
            &uyvy[..8],
            &[0xFF, 0x02, 0x00, 0x00, 0x00, 0x14, 0x05, 0xC8]
        );
        assert_eq!(&uyvy[uyvy.len() - 8..], &[0xFF, 0xC2, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn ms9132_360x960_rgb_frame_size() {
        let rgba = vec![128u8; 360 * 960 * 4];
        let rgb = build_ms9132_rgb_frame(360, 960, &rgba).expect("rgb 360x960");
        assert_eq!(rgb.len(), 1_036_816);
    }
}
