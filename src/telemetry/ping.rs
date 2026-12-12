use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{
    IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
};

pub fn spawn_ping_poller(
    host: Arc<Mutex<String>>,
    result: Arc<Mutex<Option<u32>>>,
) {
    std::thread::Builder::new()
        .name("mars-ping".to_string())
        .spawn(move || {
            let Ok(icmp) = (unsafe { IcmpCreateFile() }) else {
                return;
            };
            if icmp.is_invalid() {
                return;
            }

            let payload = *b"marsdisplay-ping";
            let mut reply_buf =
                vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 32];

            loop {
                let target_str = host
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "1.1.1.1".to_string());
                let primary_ip = target_str
                    .trim()
                    .parse::<Ipv4Addr>()
                    .unwrap_or(Ipv4Addr::new(1, 1, 1, 1));

                let rtt = ping_ipv4(icmp, primary_ip, &payload, &mut reply_buf).or_else(|| {
                    if primary_ip != Ipv4Addr::new(8, 8, 8, 8) {
                        ping_ipv4(icmp, Ipv4Addr::new(8, 8, 8, 8), &payload, &mut reply_buf)
                    } else {
                        None
                    }
                });

                if let Ok(mut guard) = result.lock() {
                    *guard = rtt;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            #[allow(unreachable_code)]
            unsafe {
                let _ = IcmpCloseHandle(icmp);
            }
        })
        .ok();
}

fn ping_ipv4(
    icmp: HANDLE,
    ip: Ipv4Addr,
    payload: &[u8],
    reply_buf: &mut [u8],
) -> Option<u32> {
    let addr = u32::from_ne_bytes(ip.octets());
    let count = unsafe {
        IcmpSendEcho(
            icmp,
            addr,
            payload.as_ptr() as *const std::ffi::c_void,
            payload.len() as u16,
            None,
            reply_buf.as_mut_ptr() as *mut std::ffi::c_void,
            reply_buf.len() as u32,
            1000,
        )
    };
    if count == 0 {
        return None;
    }
    let reply = unsafe { &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY) };
    if reply.Status == 0 {
        Some(reply.RoundTripTime)
    } else {
        None
    }
}
