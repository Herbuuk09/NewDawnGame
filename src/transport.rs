//! Oyunun ag tasima katmani: netcode (renetcode) + CGNAT asma.
//!
//! `renet_netcode`'un hazir transport'u soketi tek basina kullanir; biz ayni
//! soketten relay/delik acma paketlerini de gecirmek zorundayiz (CGNAT'taki UDP
//! eslemesi sokete baglidir). Bu yuzden netcode'u burada kendimiz suruyoruz.
//!
//! Host: dogrudan gelen oyuncular gercek adresleriyle, relay'den gelenler
//! `virtual_addr(session)` sahte adresiyle netcode'a verilir. Host ikisini ayni
//! anda kabul eder.
//!
//! Istemci (oda koduyla): relay'den host adresini ogrenir, once dogrudan delik
//! acmayi dener, olmazsa relay'e gecer. Netcode baglantisi yol belli olunca baslar.
use crate::relay_proto::*;
use renet::{RenetClient, RenetServer};
use renetcode::{
    ClientAuthentication, NetcodeClient, NetcodeServer, ServerConfig, ServerResult,
    NETCODE_MAX_PACKET_BYTES,
};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BUFFER_BYTES: usize = NETCODE_MAX_PACKET_BYTES + DATA_HEADER + 256;
/// Delik acma bu kadar surer; sonra relay'e gecilir
const PUNCH_WINDOW: Duration = Duration::from_millis(2500);
const PUNCH_INTERVAL: Duration = Duration::from_millis(100);
/// Relay bu surede oda bilgisini vermezse vazgec
const JOIN_TIMEOUT: Duration = Duration::from_secs(8);
const JOIN_RETRY: Duration = Duration::from_millis(500);

fn now_since_epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

enum Kind {
    Game,
    Data(u32),
    Ctrl(Ctrl),
}

/// Paketin turunu belirler (tampona borc tutmadan).
fn classify(buf: &mut [u8]) -> Option<Kind> {
    match parse(buf) {
        Packet::Game => Some(Kind::Game),
        Packet::Data { session, .. } => Some(Kind::Data(session)),
        Packet::Ctrl(msg) => Some(Kind::Ctrl(msg)),
        Packet::Invalid => None,
    }
}

/// Soket okuma hatasini yorumlar: None = okumaya devam, Some(Ok) = bitti.
fn recv_error(e: io::Error) -> Option<Result<(), String>> {
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => Some(Ok(())),
        // Windows: kapali porta giden paketin ICMP cevabi. Kopma degil.
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionRefused => None,
        _ => Some(Err(e.to_string())),
    }
}

// ============================== HOST ==============================

#[derive(Clone, Debug, PartialEq)]
pub enum RelayStatus {
    /// Relay sunucusu ayarlanmamis
    Disabled,
    Connecting,
    /// Oda acik: arkadas bu kodla katilir
    Ready { code: String },
    /// Relay cevap vermiyor
    Unreachable,
}

struct RelayLink {
    addr: SocketAddr,
    local: Option<SocketAddr>,
    code: Option<String>,
    next_send: Instant,
    started: Instant,
    last_heard: Option<Instant>,
}

struct PunchJob {
    session: u32,
    targets: Vec<SocketAddr>,
    until: Instant,
    next: Instant,
}

/// Netcode'un urettigi paketi hedefe yollar: sahte adresse giden relay'e sarilir.
fn host_send(socket: &UdpSocket, relay: Option<SocketAddr>, addr: SocketAddr, payload: &[u8]) {
    match virtual_session(addr) {
        Some(session) => {
            if let Some(relay) = relay {
                let _ = socket.send_to(&encode_data(session, payload), relay);
            }
        }
        None => {
            let _ = socket.send_to(payload, addr);
        }
    }
}

fn handle_server_result(
    result: ServerResult,
    socket: &UdpSocket,
    relay: Option<SocketAddr>,
    server: &mut RenetServer,
) {
    match result {
        ServerResult::None => {}
        ServerResult::PacketToSend { payload, addr } => host_send(socket, relay, addr, payload),
        ServerResult::Payload { client_id, payload } => {
            let _ = server.process_packet_from(payload, client_id);
        }
        ServerResult::ClientConnected {
            client_id,
            addr,
            payload,
            ..
        } => {
            server.add_connection(client_id);
            host_send(socket, relay, addr, payload);
        }
        ServerResult::ClientDisconnected {
            client_id,
            addr,
            payload,
        } => {
            server.remove_connection(client_id);
            if let Some(payload) = payload {
                host_send(socket, relay, addr, payload);
            }
        }
    }
}

pub struct HostTransport {
    socket: UdpSocket,
    netcode: NetcodeServer,
    protocol_id: u64,
    relay: Option<RelayLink>,
    punches: Vec<PunchJob>,
    buffer: Box<[u8; BUFFER_BYTES]>,
}

impl HostTransport {
    /// `relay`: oda kodu almak icin relay sunucusu; `local`: ayni agdakiler icin
    /// bu bilgisayarin LAN adresi (relay bunu istemciye aday olarak verir).
    pub fn new(
        config: ServerConfig,
        socket: UdpSocket,
        relay: Option<SocketAddr>,
        local: Option<SocketAddr>,
    ) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        let protocol_id = config.protocol_id;
        let now = Instant::now();
        Ok(Self {
            socket,
            netcode: NetcodeServer::new(config),
            protocol_id,
            relay: relay.map(|addr| RelayLink {
                addr,
                local,
                code: None,
                next_send: now,
                started: now,
                last_heard: None,
            }),
            punches: Vec::new(),
            buffer: Box::new([0; BUFFER_BYTES]),
        })
    }

    pub fn relay_status(&self) -> RelayStatus {
        let Some(link) = &self.relay else {
            return RelayStatus::Disabled;
        };
        let fresh = link
            .last_heard
            .map_or(false, |t| t.elapsed() < Duration::from_secs(ROOM_TIMEOUT_SECS - 5));
        match (&link.code, fresh) {
            (Some(code), true) => RelayStatus::Ready { code: code.clone() },
            _ if link.started.elapsed() > Duration::from_secs(6) => RelayStatus::Unreachable,
            _ => RelayStatus::Connecting,
        }
    }

    pub fn update(&mut self, dt: Duration, server: &mut RenetServer) -> Result<(), String> {
        self.netcode.update(dt);
        let now = Instant::now();
        let relay_addr = self.relay.as_ref().map(|r| r.addr);

        loop {
            let (len, from) = match self.socket.recv_from(&mut self.buffer[..]) {
                Ok(v) => v,
                Err(e) => match recv_error(e) {
                    None => continue,
                    Some(result) => {
                        result?;
                        break;
                    }
                },
            };
            match classify(&mut self.buffer[..len]) {
                Some(Kind::Game) => {
                    let result = self.netcode.process_packet(from, &mut self.buffer[..len]);
                    handle_server_result(result, &self.socket, relay_addr, server);
                }
                Some(Kind::Data(session)) if Some(from) == relay_addr => {
                    let result = self
                        .netcode
                        .process_packet(virtual_addr(session), &mut self.buffer[DATA_HEADER..len]);
                    handle_server_result(result, &self.socket, relay_addr, server);
                }
                Some(Kind::Ctrl(msg)) => self.handle_ctrl(from, msg, now),
                _ => {}
            }
        }

        for client_id in self.netcode.clients_id() {
            let result = self.netcode.update_client(client_id);
            handle_server_result(result, &self.socket, relay_addr, server);
        }
        for client_id in server.disconnections_id() {
            let result = self.netcode.disconnect(client_id);
            handle_server_result(result, &self.socket, relay_addr, server);
        }

        // Relay'e "oda hala acik" de (CGNAT eslemesi de boylece kapanmaz)
        if let Some(link) = self.relay.as_mut() {
            if now >= link.next_send {
                let hello = Ctrl::Host {
                    protocol: self.protocol_id,
                    code: link.code.clone(),
                    local: link.local,
                };
                let _ = self.socket.send_to(&encode_ctrl(&hello), link.addr);
                link.next_send = now
                    + if link.code.is_some() {
                        Duration::from_secs(HOST_KEEPALIVE_SECS)
                    } else {
                        Duration::from_millis(800)
                    };
            }
        }

        // Gelmek isteyen oyunculara delik ac
        for job in &mut self.punches {
            if now >= job.next {
                let bytes = encode_ctrl(&Ctrl::Punch { session: job.session });
                for target in &job.targets {
                    let _ = self.socket.send_to(&bytes, target);
                }
                job.next = now + PUNCH_INTERVAL;
            }
        }
        self.punches.retain(|j| j.until > now);
        Ok(())
    }

    fn handle_ctrl(&mut self, from: SocketAddr, msg: Ctrl, now: Instant) {
        let from_relay = self.relay.as_ref().map_or(false, |r| r.addr == from);
        match msg {
            Ctrl::Registered { code, .. } if from_relay => {
                // Relay'den gelen kod da dogrulanir: bozuk kod gosterilmez / saklanmaz
                let Some(code) = normalize_room_code(&code) else {
                    return;
                };
                if let Some(link) = self.relay.as_mut() {
                    link.code = Some(code);
                    link.last_heard = Some(now);
                }
            }
            Ctrl::Peer {
                session,
                public,
                local,
            } if from_relay => {
                let mut targets = vec![public];
                targets.extend(local.filter(|l| *l != public));
                let until = now + PUNCH_WINDOW + Duration::from_millis(500);
                match self.punches.iter_mut().find(|j| j.session == session) {
                    Some(job) => job.until = until,
                    None => self.punches.push(PunchJob {
                        session,
                        targets,
                        until,
                        next: now,
                    }),
                }
            }
            Ctrl::Punch { session } => {
                let _ = self
                    .socket
                    .send_to(&encode_ctrl(&Ctrl::PunchAck { session }), from);
            }
            _ => {}
        }
    }

    pub fn send_packets(&mut self, server: &mut RenetServer) {
        let relay_addr = self.relay.as_ref().map(|r| r.addr);
        for client_id in server.clients_id() {
            let Ok(packets) = server.get_packets_to_send(client_id) else {
                continue;
            };
            for packet in packets {
                match self.netcode.generate_payload_packet(client_id, &packet) {
                    Ok((addr, payload)) => host_send(&self.socket, relay_addr, addr, payload),
                    Err(_) => break,
                }
            }
        }
    }

    pub fn disconnect_all(&mut self, server: &mut RenetServer) {
        let relay_addr = self.relay.as_ref().map(|r| r.addr);
        for client_id in self.netcode.clients_id() {
            let result = self.netcode.disconnect(client_id);
            handle_server_result(result, &self.socket, relay_addr, server);
        }
    }
}

// ============================== ISTEMCI ==============================

enum Phase {
    /// Adresle dogrudan baglanti (LAN, acik port, playit...)
    Direct,
    /// Relay'e oda soruluyor
    Joining {
        code: String,
        next: Instant,
        until: Instant,
    },
    /// Host'a dogrudan delik aciliyor
    Punching {
        session: u32,
        targets: Vec<SocketAddr>,
        next: Instant,
        until: Instant,
    },
    /// Delik acildi: dogrudan baglanti
    P2P { session: u32, peer: SocketAddr },
    /// Paketler relay uzerinden
    Relayed { session: u32 },
}

fn client_send(
    socket: &UdpSocket,
    phase: &Phase,
    relay: Option<SocketAddr>,
    addr: SocketAddr,
    payload: &[u8],
) {
    match (phase, relay) {
        (Phase::Relayed { session }, Some(relay)) => {
            let _ = socket.send_to(&encode_data(*session, payload), relay);
        }
        _ => {
            let _ = socket.send_to(payload, addr);
        }
    }
}

pub struct ClientTransport {
    socket: UdpSocket,
    relay: Option<SocketAddr>,
    local: Option<SocketAddr>,
    phase: Phase,
    netcode: Option<NetcodeClient>,
    client_id: u64,
    protocol_id: u64,
    /// Test icin: delik acmayi atla, hep relay kullan
    force_relay: bool,
    buffer: Box<[u8; BUFFER_BYTES]>,
}

impl ClientTransport {
    pub fn direct(
        server_addr: SocketAddr,
        client_id: u64,
        protocol_id: u64,
        socket: UdpSocket,
    ) -> Result<Self, String> {
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        let netcode = Self::make_netcode(server_addr, client_id, protocol_id)?;
        Ok(Self {
            socket,
            relay: None,
            local: None,
            phase: Phase::Direct,
            netcode: Some(netcode),
            client_id,
            protocol_id,
            force_relay: false,
            buffer: Box::new([0; BUFFER_BYTES]),
        })
    }

    pub fn room(
        relay: SocketAddr,
        code: String,
        local: Option<SocketAddr>,
        client_id: u64,
        protocol_id: u64,
        socket: UdpSocket,
        force_relay: bool,
    ) -> Result<Self, String> {
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        let now = Instant::now();
        Ok(Self {
            socket,
            relay: Some(relay),
            local,
            phase: Phase::Joining {
                code,
                next: now,
                until: now + JOIN_TIMEOUT,
            },
            netcode: None,
            client_id,
            protocol_id,
            force_relay,
            buffer: Box::new([0; BUFFER_BYTES]),
        })
    }

    fn make_netcode(
        server_addr: SocketAddr,
        client_id: u64,
        protocol_id: u64,
    ) -> Result<NetcodeClient, String> {
        NetcodeClient::new(
            now_since_epoch(),
            ClientAuthentication::Unsecure {
                server_addr,
                client_id,
                user_data: None,
                protocol_id,
            },
        )
        .map_err(|e| e.to_string())
    }

    /// Baglanti yolu (menude gosterilir)
    pub fn route_text(&self) -> &'static str {
        match self.phase {
            Phase::Direct => "Doğrudan",
            Phase::Joining { .. } => "Oda aranıyor...",
            Phase::Punching { .. } => "Doğrudan bağlantı (P2P) deneniyor...",
            Phase::P2P { .. } => "Doğrudan bağlantı (P2P)",
            Phase::Relayed { .. } => "Relay üzerinden",
        }
    }

    fn start_netcode(&mut self, phase: Phase) -> Result<(), String> {
        let server_addr = match &phase {
            Phase::P2P { peer, .. } => *peer,
            // Relay'de netcode'un adresi onemsiz: paketleri biz sariyoruz
            _ => self.relay.ok_or("relay yok")?,
        };
        self.netcode = Some(Self::make_netcode(server_addr, self.client_id, self.protocol_id)?);
        self.phase = phase;
        Ok(())
    }

    fn handle_ctrl(&mut self, from: SocketAddr, msg: Ctrl, now: Instant) -> Result<(), String> {
        let from_relay = Some(from) == self.relay;
        let joining = matches!(self.phase, Phase::Joining { .. });
        let punching = match self.phase {
            Phase::Punching { session, .. } => Some(session),
            _ => None,
        };
        let p2p = match self.phase {
            Phase::P2P { session, peer } => Some((session, peer)),
            _ => None,
        };
        match msg {
            Ctrl::Joined {
                session,
                host_public,
                host_local,
            } if from_relay && joining => {
                if self.force_relay {
                    return self.start_netcode(Phase::Relayed { session });
                }
                let mut targets = vec![host_public];
                targets.extend(host_local.filter(|l| *l != host_public));
                self.phase = Phase::Punching {
                    session,
                    targets,
                    next: now,
                    until: now + PUNCH_WINDOW,
                };
            }
            Ctrl::JoinFailed { reason } if from_relay && joining => {
                return Err(reason);
            }
            // Ilk cevap gelen aday adres kazanir (LAN ya da dis adres)
            Ctrl::Punch { session } | Ctrl::PunchAck { session }
                if punching == Some(session) && !self.force_relay =>
            {
                let _ = self
                    .socket
                    .send_to(&encode_ctrl(&Ctrl::PunchAck { session }), from);
                return self.start_netcode(Phase::P2P {
                    session,
                    peer: from,
                });
            }
            // Host bir sure daha delik atmaya devam eder: cevapla
            Ctrl::Punch { session } if p2p == Some((session, from)) => {
                let _ = self
                    .socket
                    .send_to(&encode_ctrl(&Ctrl::PunchAck { session }), from);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn update(&mut self, dt: Duration, client: &mut RenetClient) -> Result<(), String> {
        let now = Instant::now();

        if let Some(nc) = self.netcode.as_mut() {
            if let Some(reason) = nc.disconnect_reason() {
                client.disconnect_due_to_transport();
                return Err(reason.to_string());
            }
            if let Some(reason) = client.disconnect_reason() {
                if let Ok((addr, packet)) = nc.disconnect() {
                    client_send(&self.socket, &self.phase, self.relay, addr, packet);
                }
                return Err(reason.to_string());
            }
            if nc.is_connected() {
                client.set_connected();
            } else if nc.is_connecting() {
                client.set_connecting();
            }
        } else {
            client.set_connecting();
        }

        loop {
            let (len, from) = match self.socket.recv_from(&mut self.buffer[..]) {
                Ok(v) => v,
                Err(e) => match recv_error(e) {
                    None => continue,
                    Some(result) => {
                        result?;
                        break;
                    }
                },
            };
            match classify(&mut self.buffer[..len]) {
                Some(Kind::Game) => {
                    let Some(nc) = self.netcode.as_mut() else { continue };
                    let expected = match &self.phase {
                        Phase::Direct => nc.server_addr(),
                        Phase::P2P { peer, .. } => *peer,
                        _ => continue,
                    };
                    if from == expected {
                        if let Some(payload) = nc.process_packet(&mut self.buffer[..len]) {
                            client.process_packet(payload);
                        }
                    }
                }
                Some(Kind::Data(s)) => {
                    let ok = Some(from) == self.relay
                        && matches!(self.phase, Phase::Relayed { session } if session == s);
                    if let (true, Some(nc)) = (ok, self.netcode.as_mut()) {
                        if let Some(payload) = nc.process_packet(&mut self.buffer[DATA_HEADER..len])
                        {
                            client.process_packet(payload);
                        }
                    }
                }
                Some(Kind::Ctrl(msg)) => self.handle_ctrl(from, msg, now)?,
                None => {}
            }
        }

        // Asama zamanlayicilari
        let relay = self.relay;
        let mut fall_back_to_relay = None;
        match &mut self.phase {
            Phase::Joining { code, next, until } => {
                if now > *until {
                    return Err(
                        "Relay sunucusu cevap vermedi (adres yanlis ya da sunucu kapali)".to_string(),
                    );
                }
                if now >= *next {
                    if let Some(relay) = relay {
                        let join = Ctrl::Join {
                            code: code.clone(),
                            protocol: self.protocol_id,
                            local: self.local,
                        };
                        let _ = self.socket.send_to(&encode_ctrl(&join), relay);
                    }
                    *next = now + JOIN_RETRY;
                }
            }
            Phase::Punching {
                session,
                targets,
                next,
                until,
            } => {
                if now > *until {
                    // NAT izin vermedi: relay'e gec
                    fall_back_to_relay = Some(*session);
                } else if now >= *next {
                    let bytes = encode_ctrl(&Ctrl::Punch { session: *session });
                    for target in targets.iter() {
                        let _ = self.socket.send_to(&bytes, target);
                    }
                    *next = now + PUNCH_INTERVAL;
                }
            }
            _ => {}
        }
        if let Some(session) = fall_back_to_relay {
            self.start_netcode(Phase::Relayed { session })?;
        }

        if let Some(nc) = self.netcode.as_mut() {
            if let Some((packet, addr)) = nc.update(dt) {
                client_send(&self.socket, &self.phase, self.relay, addr, packet);
            }
        }
        Ok(())
    }

    pub fn send_packets(&mut self, client: &mut RenetClient) -> Result<(), String> {
        let Some(nc) = self.netcode.as_mut() else {
            return Ok(());
        };
        if let Some(reason) = nc.disconnect_reason() {
            return Err(reason.to_string());
        }
        for packet in client.get_packets_to_send() {
            let (addr, payload) = nc
                .generate_payload_packet(&packet)
                .map_err(|e| e.to_string())?;
            client_send(&self.socket, &self.phase, self.relay, addr, payload);
        }
        Ok(())
    }

    pub fn disconnect(&mut self) {
        if let Some(nc) = self.netcode.as_mut() {
            if nc.is_disconnected() {
                return;
            }
            if let Ok((addr, packet)) = nc.disconnect() {
                client_send(&self.socket, &self.phase, self.relay, addr, packet);
            }
        }
    }
}
