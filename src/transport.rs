//! Oyunun ag tasima katmani: netcode (renetcode) uzerinden dogrudan UDP.
//!
//! Host: oyuncular gercek adresleriyle netcode'a verilir.
//! Istemci: verilen adrese dogrudan baglanir (LAN, acik port, UPnP, playit...).
use renet::{RenetClient, RenetServer};
use renetcode::{
    ClientAuthentication, NetcodeClient, NetcodeServer, ServerConfig, ServerResult,
    NETCODE_MAX_PACKET_BYTES,
};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BUFFER_BYTES: usize = NETCODE_MAX_PACKET_BYTES + 256;

fn now_since_epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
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

fn handle_server_result(result: ServerResult, socket: &UdpSocket, server: &mut RenetServer) {
    match result {
        ServerResult::None => {}
        ServerResult::PacketToSend { payload, addr } => {
            let _ = socket.send_to(payload, addr);
        }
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
            let _ = socket.send_to(payload, addr);
        }
        ServerResult::ClientDisconnected {
            client_id,
            addr,
            payload,
        } => {
            server.remove_connection(client_id);
            if let Some(payload) = payload {
                let _ = socket.send_to(payload, addr);
            }
        }
    }
}

pub struct HostTransport {
    socket: UdpSocket,
    netcode: NetcodeServer,
    buffer: Box<[u8; BUFFER_BYTES]>,
}

impl HostTransport {
    pub fn new(config: ServerConfig, socket: UdpSocket) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            netcode: NetcodeServer::new(config),
            buffer: Box::new([0; BUFFER_BYTES]),
        })
    }

    pub fn update(&mut self, dt: Duration, server: &mut RenetServer) -> Result<(), String> {
        self.netcode.update(dt);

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
            let result = self.netcode.process_packet(from, &mut self.buffer[..len]);
            handle_server_result(result, &self.socket, server);
        }

        for client_id in self.netcode.clients_id() {
            let result = self.netcode.update_client(client_id);
            handle_server_result(result, &self.socket, server);
        }
        for client_id in server.disconnections_id() {
            let result = self.netcode.disconnect(client_id);
            handle_server_result(result, &self.socket, server);
        }
        Ok(())
    }

    pub fn send_packets(&mut self, server: &mut RenetServer) {
        for client_id in server.clients_id() {
            let Ok(packets) = server.get_packets_to_send(client_id) else {
                continue;
            };
            for packet in packets {
                match self.netcode.generate_payload_packet(client_id, &packet) {
                    Ok((addr, payload)) => {
                        let _ = self.socket.send_to(payload, addr);
                    }
                    Err(_) => break,
                }
            }
        }
    }

    pub fn disconnect_all(&mut self, server: &mut RenetServer) {
        for client_id in self.netcode.clients_id() {
            let result = self.netcode.disconnect(client_id);
            handle_server_result(result, &self.socket, server);
        }
    }
}

// ============================== ISTEMCI ==============================

pub struct ClientTransport {
    socket: UdpSocket,
    netcode: NetcodeClient,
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
        let netcode = NetcodeClient::new(
            now_since_epoch(),
            ClientAuthentication::Unsecure {
                server_addr,
                client_id,
                user_data: None,
                protocol_id,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            socket,
            netcode,
            buffer: Box::new([0; BUFFER_BYTES]),
        })
    }

    pub fn update(&mut self, dt: Duration, client: &mut RenetClient) -> Result<(), String> {
        let nc = &mut self.netcode;
        if let Some(reason) = nc.disconnect_reason() {
            client.disconnect_due_to_transport();
            return Err(reason.to_string());
        }
        if let Some(reason) = client.disconnect_reason() {
            if let Ok((addr, packet)) = nc.disconnect() {
                let _ = self.socket.send_to(packet, addr);
            }
            return Err(reason.to_string());
        }
        if nc.is_connected() {
            client.set_connected();
        } else if nc.is_connecting() {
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
            if from == self.netcode.server_addr() {
                if let Some(payload) = self.netcode.process_packet(&mut self.buffer[..len]) {
                    client.process_packet(payload);
                }
            }
        }

        if let Some((packet, addr)) = self.netcode.update(dt) {
            let _ = self.socket.send_to(packet, addr);
        }
        Ok(())
    }

    pub fn send_packets(&mut self, client: &mut RenetClient) -> Result<(), String> {
        let nc = &mut self.netcode;
        if let Some(reason) = nc.disconnect_reason() {
            return Err(reason.to_string());
        }
        for packet in client.get_packets_to_send() {
            let (addr, payload) = nc
                .generate_payload_packet(&packet)
                .map_err(|e| e.to_string())?;
            let _ = self.socket.send_to(payload, addr);
        }
        Ok(())
    }

    pub fn disconnect(&mut self) {
        if self.netcode.is_disconnected() {
            return;
        }
        if let Ok((addr, packet)) = self.netcode.disconnect() {
            let _ = self.socket.send_to(packet, addr);
        }
    }
}
