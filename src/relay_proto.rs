//! CGNAT asma: oda kodu + UDP delik acma (hole punching) + relay protokolu.
//!
//! Hem oyun (`src/transport.rs`) hem relay sunucusu (`src/bin/new_dawn_relay.rs`)
//! bu dosyayi kullanir.
//!
//! Akis:
//!  1. Host, oyun soketinden relay'e `Host` gonderir; relay ona 6 harfli bir oda
//!     kodu verir (`Registered`). Host bunu 3 sn'de bir tekrarlar: hem oda canli
//!     kalir hem de CGNAT'taki UDP eslemesi kapanmaz.
//!  2. Istemci relay'e `Join { code }` gonderir. Relay istemciye host'un dis
//!     adresini (`Joined`), host'a da istemcinin dis adresini (`Peer`) yollar.
//!  3. Iki taraf ayni anda birbirine `Punch` atar. NAT'larin cogu bunu "giden
//!     baglantinin cevabi" sanip kapiyi acar: dogrudan (P2P) baglanti kurulur.
//!  4. ~2.5 sn icinde cevap gelmezse (simetrik NAT / katı CGNAT) oyun paketleri
//!     relay uzerinden `Data` olarak aktarilir. Her durumda calisir.
//!
//! Paketler `RELAY_MAGIC` ile baslar. Ilk baytin alt 4 biti 0xE oldugu icin
//! netcode paketleriyle (tip 0..6) asla karismaz; ayni sokette birlikte akarlar.
#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

pub const RELAY_MAGIC: [u8; 4] = [0xFE, b'N', b'D', b'R'];
pub const DEFAULT_RELAY_PORT: u16 = 5100;
const KIND_CTRL: u8 = 0;
const KIND_DATA: u8 = 1;
/// MAGIC + tur + oturum numarasi
pub const DATA_HEADER: usize = 4 + 1 + 4;
/// Relay'in aktaracagi en buyuk oyun paketi (netcode en fazla 1400 bayt uretir)
pub const MAX_RELAY_PAYLOAD: usize = 1400;
/// Host bu siklikla relay'e "buradayim" der
pub const HOST_KEEPALIVE_SECS: u64 = 3;
/// Relay, bu kadar sessiz kalan odayi siler
pub const ROOM_TIMEOUT_SECS: u64 = 20;
/// Relay, bu kadar sessiz kalan oturumu siler
pub const SESSION_TIMEOUT_SECS: u64 = 60;
pub const ROOM_CODE_LEN: usize = 6;
/// Karisan harfler (0/O, 1/I) yok: sesli soylerken / yazarken hata olmasin
pub const ROOM_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Ctrl {
    /// Host -> relay: oda ac / odayi canli tut. `code` varsa ayni kod korunur
    /// (relay yeniden baslasa bile kod degismez).
    Host {
        protocol: u64,
        code: Option<String>,
        local: Option<SocketAddr>,
    },
    /// Relay -> host
    Registered { code: String, public: SocketAddr },
    /// Istemci -> relay
    Join {
        code: String,
        protocol: u64,
        local: Option<SocketAddr>,
    },
    /// Relay -> istemci: host'un adayi adresleri ve oturum numarasi
    Joined {
        session: u32,
        host_public: SocketAddr,
        host_local: Option<SocketAddr>,
    },
    /// Relay -> istemci
    JoinFailed { reason: String },
    /// Relay -> host: bir oyuncu gelmek istiyor, ona delik ac
    Peer {
        session: u32,
        public: SocketAddr,
        local: Option<SocketAddr>,
    },
    /// Oyuncular arasi (dogrudan): delik acma denemesi ve cevabi
    Punch { session: u32 },
    PunchAck { session: u32 },
    /// Relay uzerinden giden oturumu canli tut
    Ping { session: u32 },
}

pub fn encode_ctrl(msg: &Ctrl) -> Vec<u8> {
    let mut out = RELAY_MAGIC.to_vec();
    out.push(KIND_CTRL);
    out.extend(serde_json::to_vec(msg).unwrap_or_default());
    out
}

pub fn encode_data(session: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(DATA_HEADER + payload.len());
    out.extend_from_slice(&RELAY_MAGIC);
    out.push(KIND_DATA);
    out.extend_from_slice(&session.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

pub enum Packet<'a> {
    /// Relay/punch kontrol mesaji
    Ctrl(Ctrl),
    /// Relay uzerinden gelen oyun paketi
    Data { session: u32, payload: &'a mut [u8] },
    /// MAGIC ile basliyor ama bozuk
    Invalid,
    /// Bizim degil: netcode paketi
    Game,
}

pub fn parse(buf: &mut [u8]) -> Packet<'_> {
    if buf.len() < 5 || buf[..4] != RELAY_MAGIC {
        return Packet::Game;
    }
    match buf[4] {
        KIND_CTRL => match serde_json::from_slice(&buf[5..]) {
            Ok(msg) => Packet::Ctrl(msg),
            Err(_) => Packet::Invalid,
        },
        KIND_DATA if buf.len() >= DATA_HEADER => {
            let session = u32::from_be_bytes([buf[5], buf[6], buf[7], buf[8]]);
            Packet::Data {
                session,
                payload: &mut buf[DATA_HEADER..],
            }
        }
        _ => Packet::Invalid,
    }
}

/// "k7p-2qx", " K7P2QX " -> "K7P2QX". Oda kodu degilse None.
pub fn normalize_room_code(input: &str) -> Option<String> {
    let code: String = input
        .trim()
        .chars()
        .filter(|c| *c != '-' && *c != ' ')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let ok = code.len() == ROOM_CODE_LEN && code.bytes().all(|b| ROOM_CODE_ALPHABET.contains(&b));
    ok.then_some(code)
}

/// Kullaniciya gosterim: "K7P-2QX". Tire sadece ROOM_CODE_LEN ASCII
/// karakterlik kodlara eklenir (cok baytli karakterde dilimleme panik olmasin).
pub fn pretty_room_code(code: &str) -> String {
    if code.len() == ROOM_CODE_LEN && code.is_ascii() {
        format!("{}-{}", &code[..3], &code[3..])
    } else {
        code.to_string()
    }
}

/// Relay'den gelen oyuncular host'ta bu sahte IPv6 adresleriyle gorunur
/// (fd4e:4452::/32). Netcode her istemciyi adresiyle tanidigi icin her relay
/// oturumuna ayri, gercekte var olmayan bir adres verilir.
pub fn virtual_addr(session: u32) -> SocketAddr {
    let ip = std::net::Ipv6Addr::new(
        0xfd4e,
        0x4452,
        0,
        0,
        0,
        0,
        (session >> 16) as u16,
        session as u16,
    );
    SocketAddr::new(ip.into(), 1)
}

pub fn virtual_session(addr: SocketAddr) -> Option<u32> {
    match addr {
        SocketAddr::V6(a) if a.ip().segments()[..2] == [0xfd4e, 0x4452] && a.port() == 1 => {
            let s = a.ip().segments();
            Some(((s[6] as u32) << 16) | s[7] as u32)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_roundtrip() {
        let msg = Ctrl::Punch { session: 42 };
        let mut bytes = encode_ctrl(&msg);
        assert!(matches!(parse(&mut bytes), Packet::Ctrl(m) if m == msg));
        let mut data = encode_data(7, b"abc");
        match parse(&mut data) {
            Packet::Data { session, payload } => {
                assert_eq!(session, 7);
                assert_eq!(payload, b"abc");
            }
            _ => panic!(),
        }
        // Netcode paketlerinin ilk baytinin alt 4 biti 0..6: bizimkiyle karismaz
        assert!(matches!(parse(&mut [0x11, 2, 3, 4, 5, 6]), Packet::Game));
        assert_eq!(RELAY_MAGIC[0] & 0x0F, 0x0E);
    }

    #[test]
    fn room_codes_and_virtual_addrs() {
        assert_eq!(normalize_room_code(" k7p-2qx ").as_deref(), Some("K7P2QX"));
        assert_eq!(normalize_room_code("85.1.2.3"), None);
        assert_eq!(normalize_room_code("K0P2QX"), None); // 0 alfabede yok
        assert_eq!(pretty_room_code("K7P2QX"), "K7P-2QX");
        // 6 bayt ama 3 karakter: panik olmamali, tire de eklenmez
        assert_eq!(pretty_room_code("\u{e9}\u{e9}\u{e9}"), "\u{e9}\u{e9}\u{e9}");
        assert_eq!(pretty_room_code("AB"), "AB");
        for s in [0u32, 1, 0xABCD_1234, u32::MAX] {
            assert_eq!(virtual_session(virtual_addr(s)), Some(s));
        }
        assert_eq!(virtual_session("1.2.3.4:5".parse().unwrap()), None);
    }
}
