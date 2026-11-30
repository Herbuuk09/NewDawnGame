//! New Dawn relay / bulusma sunucusu: CGNAT arkasindaki oyuncular birbirini bulsun.
//!
//! Herkesin ulasabildigi (public IP'li) bir makinede calisir: ucretsiz bir VPS
//! (Oracle Cloud Always Free vb.) ya da internet saglayicisi CGNAT kullanmayan
//! bir arkadasin bilgisayari. Oyun dunyasini BILMEZ; sadece:
//!   * host'lara oda kodu verir,
//!   * katilmak isteyenle host'u tanistirir (delik acma / hole punching),
//!   * delik acilamazsa oyun paketlerini iki taraf arasinda aktarir.
//!
//! Calistirici: `src/bin/new_dawn_relay.rs`. Oyunun testleri de bu dosyayi
//! kullanip gercek bir relay'le uctan uca deneme yapar.
#![allow(dead_code)]
use crate::relay_proto::*;
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_ROOMS: usize = 2000;
/// CGNAT'ta bircok ev ayni dis IP'yi paylasir: cok dusuk tutma
const MAX_ROOMS_PER_IP: usize = 32;
const MAX_SESSIONS: usize = 10_000;
const MAX_SESSIONS_PER_ROOM: usize = 32;

struct Room {
    host: SocketAddr,
    host_local: Option<SocketAddr>,
    protocol: u64,
    last: Instant,
}

struct Session {
    code: String,
    client: SocketAddr,
    last: Instant,
    relayed_bytes: u64,
}

fn random_u64() -> u64 {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(7),
    );
    h.finish()
}

fn random_code() -> String {
    let mut n = random_u64();
    (0..ROOM_CODE_LEN)
        .map(|_| {
            let c = ROOM_CODE_ALPHABET[(n % ROOM_CODE_ALPHABET.len() as u64) as usize];
            n /= ROOM_CODE_ALPHABET.len() as u64;
            c as char
        })
        .collect()
}

struct Relay {
    socket: UdpSocket,
    rooms: HashMap<String, Room>,
    sessions: HashMap<u32, Session>,
}

impl Relay {
    fn send(&self, to: SocketAddr, msg: &Ctrl) {
        let _ = self.socket.send_to(&encode_ctrl(msg), to);
    }

    fn rooms_of_ip(&self, ip: IpAddr) -> usize {
        self.rooms.values().filter(|r| r.host.ip() == ip).count()
    }

    fn on_host(&mut self, from: SocketAddr, protocol: u64, code: Option<String>, local: Option<SocketAddr>) {
        let now = Instant::now();
        // Ayni kodu korumaya calis (host yeniden baglandi ya da relay yeniden basladi)
        let wanted = code.and_then(|c| normalize_room_code(&c));
        let code = match wanted {
            Some(c) => match self.rooms.get(&c) {
                // Baskasinin odasi: ele gecirilmesin
                Some(room) if room.host.ip() != from.ip() => None,
                _ => Some(c),
            },
            None => None,
        };
        let code = match code {
            Some(c) => c,
            None => {
                if self.rooms.len() >= MAX_ROOMS || self.rooms_of_ip(from.ip()) >= MAX_ROOMS_PER_IP {
                    return;
                }
                let mut c = random_code();
                while self.rooms.contains_key(&c) {
                    c = random_code();
                }
                println!("Oda acildi: {} <- {}", pretty_room_code(&c), from);
                c
            }
        };
        let room = self.rooms.entry(code.clone()).or_insert(Room {
            host: from,
            host_local: local,
            protocol,
            last: now,
        });
        if room.host != from {
            println!("Oda {} host adresi degisti: {} -> {}", code, room.host, from);
        }
        room.host = from;
        room.host_local = local;
        room.protocol = protocol;
        room.last = now;
        self.send(from, &Ctrl::Registered { code, public: from });
    }

    fn on_join(&mut self, from: SocketAddr, code: String, protocol: u64, local: Option<SocketAddr>) {
        let Some(code) = normalize_room_code(&code) else {
            self.send(from, &Ctrl::JoinFailed { reason: "Geçersiz oda kodu".to_string() });
            return;
        };
        let Some(room) = self.rooms.get(&code) else {
            self.send(
                from,
                &Ctrl::JoinFailed {
                    reason: format!("{} kodlu oda yok (host oyunu kapatmış olabilir)", pretty_room_code(&code)),
                },
            );
            return;
        };
        if room.protocol != protocol {
            self.send(
                from,
                &Ctrl::JoinFailed { reason: "Oyun sürümleri farklı: ikiniz de aynı sürümü kullanın".to_string() },
            );
            return;
        }
        let (host, host_local) = (room.host, room.host_local);
        // Ayni istemcinin tekrar denemesi: ayni oturum
        let existing = self
            .sessions
            .iter()
            .find(|(_, s)| s.client == from && s.code == code)
            .map(|(id, _)| *id);
        let session = match existing {
            Some(id) => id,
            None => {
                let in_room = self.sessions.values().filter(|s| s.code == code).count();
                if self.sessions.len() >= MAX_SESSIONS || in_room >= MAX_SESSIONS_PER_ROOM {
                    self.send(from, &Ctrl::JoinFailed { reason: "Relay dolu, biraz sonra dene".to_string() });
                    return;
                }
                let mut id = random_u64() as u32;
                while id == 0 || self.sessions.contains_key(&id) {
                    id = random_u64() as u32;
                }
                println!("Katilim: {} -> oda {} (oturum {})", from, pretty_room_code(&code), id);
                self.sessions.insert(
                    id,
                    Session {
                        code: code.clone(),
                        client: from,
                        last: Instant::now(),
                        relayed_bytes: 0,
                    },
                );
                id
            }
        };
        self.send(
            from,
            &Ctrl::Joined {
                session,
                host_public: host,
                host_local,
            },
        );
        self.send(
            host,
            &Ctrl::Peer {
                session,
                public: from,
                local,
            },
        );
    }

    /// Oyun paketini oturumun diger ucuna aktar. Sadece oturumun iki ucundan
    /// gelen paketler kabul edilir: baskasi araya giremez.
    fn on_data(&mut self, from: SocketAddr, session: u32, packet: &[u8]) {
        if packet.len() > DATA_HEADER + MAX_RELAY_PAYLOAD {
            return;
        }
        let Some(s) = self.sessions.get_mut(&session) else { return };
        let Some(room) = self.rooms.get(&s.code) else { return };
        let to = if from == s.client {
            room.host
        } else if from == room.host {
            s.client
        } else {
            return;
        };
        s.last = Instant::now();
        s.relayed_bytes += packet.len() as u64;
        let _ = self.socket.send_to(packet, to);
    }

    fn on_ping(&mut self, from: SocketAddr, session: u32) {
        if let Some(s) = self.sessions.get_mut(&session) {
            if s.client == from {
                s.last = Instant::now();
            }
        }
    }

    fn expire(&mut self) {
        let now = Instant::now();
        self.rooms.retain(|code, r| {
            let alive = now.duration_since(r.last) < Duration::from_secs(ROOM_TIMEOUT_SECS);
            if !alive {
                println!("Oda kapandi: {}", pretty_room_code(code));
            }
            alive
        });
        self.sessions.retain(|id, s| {
            let alive = now.duration_since(s.last) < Duration::from_secs(SESSION_TIMEOUT_SECS);
            if !alive && s.relayed_bytes > 0 {
                println!("Oturum bitti: {} ({} KB aktarildi)", id, s.relayed_bytes / 1024);
            }
            alive
        });
    }
}

/// Relay'i bu sokette sonsuza kadar calistirir.
pub fn serve(socket: UdpSocket) -> std::io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut relay = Relay {
        socket,
        rooms: HashMap::new(),
        sessions: HashMap::new(),
    };
    let mut buffer = vec![0u8; DATA_HEADER + MAX_RELAY_PAYLOAD + 512];
    let mut last_sweep = Instant::now();
    loop {
        match relay.socket.recv_from(&mut buffer) {
            Ok((len, from)) => {
                let parsed = match parse(&mut buffer[..len]) {
                    Packet::Ctrl(msg) => Some(Ok(msg)),
                    Packet::Data { session, .. } => Some(Err(session)),
                    _ => None,
                };
                match parsed {
                    Some(Ok(Ctrl::Host { protocol, code, local })) => {
                        relay.on_host(from, protocol, code, local)
                    }
                    Some(Ok(Ctrl::Join { code, protocol, local })) => {
                        relay.on_join(from, code, protocol, local)
                    }
                    Some(Ok(Ctrl::Ping { session })) => relay.on_ping(from, session),
                    Some(Err(session)) => relay.on_data(from, session, &buffer[..len]),
                    _ => {}
                }
            }
            Err(e) => match e.kind() {
                std::io::ErrorKind::WouldBlock
                | std::io::ErrorKind::TimedOut
                | std::io::ErrorKind::Interrupted
                | std::io::ErrorKind::ConnectionReset => {}
                _ => eprintln!("Soket hatasi: {e}"),
            },
        }
        if last_sweep.elapsed() > Duration::from_secs(2) {
            relay.expire();
            last_sweep = Instant::now();
        }
    }
}
