//! Internetten baglanti icin modemde otomatik port acma (UPnP).
//!
//! Ev modemleri (NAT) disaridan gelen UDP paketlerini hangi bilgisayara
//! ileteceklerini bilmez. UPnP destekleyen modemden "UDP 5000'i bu bilgisayara
//! yonlendir" diye isteriz ve modemden internet (dis) IP adresini aliriz; bu adres
//! arkadasa verilir. Hicbir dis servise istek atilmaz, sadece yerel modemle konusulur.
//!
//! Dis IP ozel/paylasimli bir adresse (or. 100.64.x.x) internet saglayicisi CGNAT
//! kullaniyordur: port acmak ise yaramaz, tunel/VPN gerekir.
use igd_next::{search_gateway, PortMappingProtocol, SearchOptions};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum NatStatus {
    Searching,
    /// Port acildi; arkadas bu adrese baglanir
    Mapped(SocketAddr),
    /// Modem bulundu ama dis IP ozel/paylasimli: internet saglayicisi CGNAT kullaniyor
    CgNat(IpAddr),
    /// Modemde UPnP yok / kapali
    NoUpnp,
    /// UPnP var ama port acilamadi
    Failed(String),
}

impl NatStatus {
    /// Kullaniciya gosterilecek satirlar
    pub fn describe(&self) -> Vec<String> {
        match self {
            NatStatus::Searching => vec!["[Ağ] Modemde otomatik port açılıyor (UPnP)...".to_string()],
            NatStatus::Mapped(addr) => vec![
                format!("[Ağ] İNTERNET ADRESİ: {}", addr),
                "[Ağ] Modem UDP portu otomatik açtı (UPnP).".to_string(),
            ],
            NatStatus::CgNat(ip) => vec![
                format!("[Ağ] Modemin dış IP'si paylaşımlı ({}): sağlayıcı CGNAT kullanıyor.", ip),
                "[Ağ] Otomatik port açma başarısız.".to_string(),
            ],
            NatStatus::NoUpnp => vec!["[Ağ] Modemde UPnP kapalı/yok: otomatik port açılamadı.".to_string()],
            NatStatus::Failed(e) => vec![format!("[Ağ] Port açılamadı: {}", e)],
        }
    }

    pub fn public_address(&self) -> Option<SocketAddr> {
        match self {
            NatStatus::Mapped(addr) => Some(*addr),
            _ => None,
        }
    }
}

/// Internette yonlendirilemeyen (ozel, paylasimli, yerel) IPv4 adresleri
pub fn is_non_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || (o[0] == 100 && (64..=127).contains(&o[1])) // 100.64.0.0/10 CGNAT
}

pub struct PortMapper {
    status: Arc<Mutex<NatStatus>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl PortMapper {
    pub fn start(port: u16, local_ip: IpAddr) -> Self {
        let status = Arc::new(Mutex::new(NatStatus::Searching));
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_status, thread_stop) = (Arc::clone(&status), Arc::clone(&stop));
        let set = move |s: NatStatus| {
            if let Ok(mut guard) = thread_status.lock() {
                *guard = s;
            }
        };
        let thread = std::thread::Builder::new()
            .name("upnp".to_string())
            .spawn(move || {
                let mut options = SearchOptions::default();
                options.timeout = Some(Duration::from_secs(4));
                options.single_search_timeout = Some(Duration::from_secs(2));
                let Ok(gateway) = search_gateway(options) else {
                    set(NatStatus::NoUpnp);
                    return;
                };
                let external_ip = gateway.get_external_ip().ok();
                if let Some(IpAddr::V4(ip)) = external_ip {
                    if is_non_public_ipv4(ip) {
                        set(NatStatus::CgNat(IpAddr::V4(ip)));
                        return;
                    }
                }
                let local = SocketAddr::new(local_ip, port);
                const LEASE: u32 = 3600;
                // Bazi modemler sadece suresiz (0) kayit kabul eder.
                let add = |lease: u32| {
                    gateway.add_port(PortMappingProtocol::UDP, port, local, lease, "NewDawn")
                };
                let lease = match add(LEASE) {
                    Ok(()) => LEASE,
                    Err(_) => match add(0) {
                        Ok(()) => 0,
                        Err(e) => {
                            set(NatStatus::Failed(e.to_string()));
                            return;
                        }
                    },
                };
                match external_ip {
                    Some(ip) => set(NatStatus::Mapped(SocketAddr::new(ip, port))),
                    None => set(NatStatus::Failed("modem dis IP adresini vermedi".to_string())),
                }
                // Oyun acik oldukca kaydi yenile; kapaninca sil.
                let mut renewed = Instant::now();
                while !thread_stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                    if lease > 0 && renewed.elapsed() > Duration::from_secs((lease / 2) as u64) {
                        let _ = add(lease);
                        renewed = Instant::now();
                    }
                }
                let _ = gateway.remove_port(PortMappingProtocol::UDP, port);
            })
            .ok();
        PortMapper {
            status,
            stop,
            thread,
        }
    }

    pub fn status(&self) -> NatStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(NatStatus::NoUpnp)
    }

    /// Port kaydini sil ve bekle (oyundan cikarken; en fazla ~2 sn)
    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take() {
            let started = Instant::now();
            while !handle.is_finished() && started.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

impl Drop for PortMapper {
    fn drop(&mut self) {
        // Thread arka planda port kaydini siler.
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cgnat_and_private() {
        assert!(is_non_public_ipv4("100.72.1.5".parse().unwrap()));
        assert!(is_non_public_ipv4("192.168.1.1".parse().unwrap()));
        assert!(is_non_public_ipv4("10.0.0.1".parse().unwrap()));
        assert!(!is_non_public_ipv4("85.105.20.30".parse().unwrap()));
        assert!(!is_non_public_ipv4("100.128.0.1".parse().unwrap()));
    }
}
