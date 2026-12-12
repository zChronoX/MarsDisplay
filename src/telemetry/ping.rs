//! Ping ICMP ogni 2 secondi verso `ping_host` della configurazione (IP o nome host).

use crate::app::Shared;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY};

const FALLBACK: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);

pub fn spawn_ping_poller(shared: Arc<Shared>) {
    std::thread::Builder::new()
        .name("mars-ping".to_string())
        .spawn(move || {
            let Ok(icmp) = (unsafe { IcmpCreateFile() }) else {
                return;
            };
            let payload = *b"marsdisplay-ping";
            let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 32];
            let mut resolved: Option<(String, Ipv4Addr)> = None;
            loop {
                let host = shared.cfg.lock().ping_host.trim().to_string();
                if resolved.as_ref().is_none_or(|(h, _)| *h != host) {
                    resolved = resolve_v4(&host).map(|ip| (host.clone(), ip));
                }
                let target = resolved.as_ref().map_or(FALLBACK, |r| r.1);
                let rtt = ping(icmp, target, &payload, &mut reply);
                if let Ok(mut g) = shared.ping_ms.lock() {
                    *g = rtt;
                }
                // Nome host non risolto (rete assente all'avvio): si riprova al giro dopo
                if rtt.is_none() {
                    resolved = None;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        })
        .ok();
}

fn resolve_v4(host: &str) -> Option<Ipv4Addr> {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Some(ip);
    }
    (host, 0)
        .to_socket_addrs()
        .ok()?
        .find_map(|a| match a.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        })
}

fn ping(icmp: HANDLE, ip: Ipv4Addr, payload: &[u8], reply: &mut [u8]) -> Option<u32> {
    let count = unsafe {
        IcmpSendEcho(
            icmp,
            u32::from_ne_bytes(ip.octets()),
            payload.as_ptr().cast(),
            payload.len() as u16,
            None,
            reply.as_mut_ptr().cast(),
            reply.len() as u32,
            1000,
        )
    };
    if count == 0 {
        return None;
    }
    let r = unsafe { &*(reply.as_ptr() as *const ICMP_ECHO_REPLY) };
    (r.Status == 0).then_some(r.RoundTripTime)
}
