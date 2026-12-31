//! Cok oyunculu oturum (renet + netcode, UDP).
//!
//! Host (dunyasini acan oyuncu) ayni zamanda sunucudur; uzaktan gelen her seyi
//! dogrular ve digerlerine dagitir. Yeni gelen oyuncuya seed, isimler,
//! gorunumler, yerdeki esyalar ve kayitli dunyadaki TUM degistirilmis chunk'lar
//! gonderilir: herkes ayni dunyayi gorur.
//!
//! Baglanti (bkz. `transport.rs`): adresle dogrudan UDP.
//!
//! Olay API'si: `tick_events` -> `NetEvent` (oyuncu durumu, gorunum, sistem
//! satirlari, yerdeki esyalar, kopma).
//!
//! Yerdeki esyalar host-yetkili: herkes (host dahil) esyayi `ItemSpawn`
//! olayi gelince yaratir, `ItemRemove` / `PickupGranted` gelince siler. Host'un
//! kendi `spawn_item` / `request_pickup` cagrilari da olayi bir sonraki
//! `tick_events`'te kendine verir: host ve istemci AYNI kod yolunu kullanir.
use crate::protocol::*;
pub use crate::protocol::{PlayerStateData, SkinData};
use crate::transport::{ClientTransport, HostTransport};
use renet::{ConnectionConfig, DefaultChannel, RenetClient, RenetServer, ServerEvent};
use renetcode::{ServerAuthentication, ServerConfig};
use std::collections::{HashMap, VecDeque};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod client;
mod host;

use client::ClientState;
use host::HostState;

/// Host'un oyuncu numarasi. Istemcilerin numarasi rastgele ve asla 0 olmaz.
pub const HOST_ID: u64 = 0;

/// Olay listesi (`tick_events`). Gelen her sey dogrulanmistir.
#[derive(Clone, Debug, PartialEq)]
pub enum NetEvent {
    /// `pvp`: oyuncular birbirine vurabilir mi (host'un dunya ayari)
    World { seed: u32, rivers: bool, tall_trees: bool, wild_grass: bool, spawn: [f32; 3], pvp: bool },
    /// Oyuncu sohbeti ("Isim: metin", isim host tarafindan yazilir)
    Chat(String),
    /// Sistem satiri (olum, katildi / ayrildi). Oyuncular taklit edemez.
    System { text: String },
    /// Bir oyuncunun durumu (~20 Hz). `swing_seq` degisince vurus oynat.
    PlayerState { id: u64, state: PlayerStateData },
    /// Bir oyuncunun gorunumu (katilinca ve degisince; host'unki dahil)
    PlayerSkin { id: u64, skin: SkinData },
    Block { x: i32, y: i32, z: i32, id: u8 },
    /// Baskasi agac devirdi (bkz. Msg::Fell)
    Fell { at: (i32, i32, i32), dir: [f32; 2], cells: Vec<(i8, i8, i8)> },
    /// Host'un kayitli dunyasindan degistirilmis chunk (RLE)
    Chunk { cx: i32, cz: i32, data: Vec<u8> },
    Name { id: u64, name: String },
    Leave { id: u64 },
    /// Yerde esya belirdi (kendi attigin dahil): varligi yarat
    /// `delay`: toplanamama suresi (sn, MIN..MAX_PICKUP_DELAY)
    ItemSpawn { eid: u64, id: u8, count: u32, pos: [f32; 3], vel: [f32; 3], delay: f32 },
    /// Esya yerden kalkti (baskasi topladi / suresi doldu): varligi sil
    ItemRemove { eid: u64 },
    /// Toplama istegin kabul edildi: envantere ekle, varligi sil
    PickupGranted { eid: u64, id: u8, count: u32 },
    /// Istemci: host kapandi / atildin / host 5 sn sustu. Sonraki tick Err doner.
    Disconnected { reason: String },
    /// Bir oyuncu bize vurdu (host dogruladi): `amount` can puani hasar, `dir` yonunde itilme
    Hurt { amount: u8, from: u64, dir: [f32; 3] },
    /// Host PvP'yi acti / kapadi
    Pvp { on: bool },
    /// Bir oyuncunun ses karesi (boyutu dogrulanmis; bkz. voice::VoiceChat::receive)
    Voice { id: u64, seq: u32, data: Vec<u8> },
    /// Istemci: host'tan gelen yakindaki hayvanlar (dogrulanmis; listede
    /// olmayan hayvan silinir)
    Mobs(Vec<MobSnap>),
    /// Host: bir istemci hayvana vurdu (bekleme suresi dogrulandi). Erimi ve
    /// hasari oyun kendi hayvan tablosuyla uygular (app/mobs.rs).
    MobAttacked { attacker: u64, id: u64 },
    /// Blok yonleri (dogrulanmis): dunyaya uygulanir
    Facing(Vec<(i32, i32, i32, u8)>),
    /// Sandigin icerigi (dogrulanmis): yerel kopyanin yerine gecer
    Chest { pos: (i32, i32, i32), slots: Vec<crate::protocol::ChestSlot> },
    /// Yeni ceset (dogrulanmis; kendi olumumuz dahil)
    Corpse(CorpseData),
    /// Cesedin icerigi degisti (dogrulanmis)
    CorpseSlots { id: u64, slots: Vec<ChestSlot> },
    /// Istemci: sunucunun oyun saati (dogrulanmis). Yerel saat buna esitlenir.
    Time { hour: f32, day: u32 },
}

/// character.rs `Look` -> ag gorunumu
pub fn skin_from_look(look: &crate::character::Look) -> SkinData {
    let c = |c: macroquad::prelude::Color| color_to_u8(c.r, c.g, c.b);
    SkinData {
        skin: c(look.skin),
        hair: c(look.hair),
        shirt: c(look.shirt),
        pants: c(look.pants),
        shoes: c(look.shoes),
        eyes: c(look.eyes),
    }
}

/// Ag gorunumu -> character.rs `Look`. `Look::local()` de bundan uretilir
/// (SkinData::default), boylece yerel model ile baskalarinin gordugu ayni.
pub fn look_from_skin(skin: &SkinData) -> crate::character::Look {
    let c = |v: [u8; 3]| {
        macroquad::prelude::Color::new(v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, 1.0)
    };
    crate::character::Look {
        skin: c(skin.skin),
        hair: c(skin.hair),
        shirt: c(skin.shirt),
        pants: c(skin.pants),
        shoes: c(skin.shoes),
        eyes: c(skin.eyes),
    }
}

// Windows'ta UDP'de, kapali bir porta paket gidince "ICMP port unreachable" doner ve
// bir sonraki recv/send "10054 (connection reset)" hatasi verir. Bu bir baglanti
// kopmasi DEGILDIR, sadece karsi taraf henuz dinlemiyor demektir; yok sayilmali.
fn is_ignorable_network_error(message: &str) -> bool {
    let m = message.to_lowercase();
    m.contains("10054")
        || m.contains("10061")
        || m.contains("forcibly closed")
        || m.contains("connection reset")
        || m.contains("connection refused")
}

// Protokoldeki dunya yuksekligi ve esya id'leri oyunla ayni olmali (sunucu
// blocks.rs'i bilmez)
const _: () = assert!(WORLD_HEIGHT == crate::blocks::CH);
const _: () = assert!(ITEM_COAL == crate::blocks::COAL);
const _: () = assert!(ITEM_WOODEN_PICKAXE == crate::blocks::WOODEN_PICKAXE);
const _: () = assert!(ITEM_RAW_BEEF == crate::blocks::RAW_BEEF);
const _: () = assert!(ITEM_COOKED_BEEF == crate::blocks::COOKED_BEEF);
const _: () = assert!(ITEM_WOODEN_AXE == crate::blocks::WOODEN_AXE);
const _: () = assert!(ITEM_WOODEN_SHOVEL == crate::blocks::WOODEN_SHOVEL);
const _: () = assert!(ITEM_LAST == crate::blocks::IRON_HOE);
const _: () = assert!(crate::protocol::CROP_YOUNG == crate::blocks::WHEAT_YOUNG && crate::protocol::CROP_RIPE == crate::blocks::WHEAT_RIPE);
const _: () = assert!(CORPSE_SLOT_COUNT > crate::survival::INVENTORY_SLOTS);
const _: () = assert!(MAX_STACK_COUNT == crate::survival::STACK_SIZE);

/// Oyunda gercekten var olan blok mu? (mod bloklari sadece kayitliysa)
fn known_block(id: u8) -> bool {
    valid_block_id_with(id, crate::mods::is_mod_block)
}

/// Envantere girebilen, bu oyunda kayitli esya mi? (survival::known_item ile ayni)
fn known_item(id: u8) -> bool {
    valid_item_id_with(id, crate::mods::is_mod_block, crate::mods::is_mod_item)
}

fn random_client_id() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1),
    );
    match hasher.finish() {
        HOST_ID => 1,
        id => id,
    }
}

fn now_since_epoch() -> Result<std::time::Duration, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())
}

pub struct MultiplayerSession {
    host: Option<HostState>,
    client: Option<ClientState>,
    last_update: Instant,
}

impl MultiplayerSession {
    pub fn host(
        bind: SocketAddr,
        public_addrs: Vec<SocketAddr>,
        terrain: crate::world::Terrain,
        spawn: [f32; 3],
        host_name: &str,
    ) -> Result<Self, String> {
        let socket = UdpSocket::bind(bind).map_err(|e| format!("{} ({})", e, bind))?;
        let config = ServerConfig {
            current_time: now_since_epoch()?,
            max_clients: MAX_CLIENTS,
            protocol_id: PROTOCOL_ID,
            // Unsecure modda netcode bu listeyi kontrol etmez; bu sayede istemci
            // internet IP'si, LAN IP'si ya da bir tunel adresiyle baglanabilir.
            public_addresses: public_addrs,
            authentication: ServerAuthentication::Unsecure,
        };
        let transport = HostTransport::new(config, socket).map_err(|e| e.to_string())?;
        let now = Instant::now();
        Ok(Self {
            host: Some(HostState {
                server: RenetServer::new(ConnectionConfig::default()),
                transport,
                terrain,
                spawn,
                host_name: sanitize_name(host_name),
                host_skin: SkinData::default(),
                names: HashMap::new(),
                skins: HashMap::new(),
                positions: HashMap::new(),
                queues: HashMap::new(),
                items: ItemRegistry::new(),
                drop_limits: HashMap::new(),
                death_limits: HashMap::new(),
                corpse_at: HashMap::new(),
                death_drop_limits: HashMap::new(),
                dead: HashMap::new(),
                gods: HashMap::new(),
                voice_limits: HashMap::new(),
                own_state: None,
                pvp: true,
                last_attack: HashMap::new(),
                attack_limits: HashMap::new(),
                last_hurt_by: HashMap::new(),
                last_mob_attack: HashMap::new(),
                mob_buf: Vec::new(),
                local_events: Vec::new(),
                last_heartbeat: now,
                clock: (crate::daytime::START_HOUR, 1),
                last_time_sync: now,
                last_expire: now,
                closed: false,
            }),
            client: None,
            last_update: now,
        })
    }

    pub fn local_lan_address(port: u16) -> Result<SocketAddr, String> {
        let probe = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
        probe.connect("8.8.8.8:80").map_err(|e| e.to_string())?;
        let ip = probe.local_addr().map_err(|e| e.to_string())?.ip();
        Ok(SocketAddr::new(ip, port))
    }

    /// Adresle dogrudan baglan (LAN, acik port, playit.gg...)
    pub fn join(server_addr: SocketAddr, name: &str) -> Result<Self, String> {
        let bind = if server_addr.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
        let socket = UdpSocket::bind(bind).map_err(|e| e.to_string())?;
        let id = random_client_id();
        let transport = ClientTransport::direct(server_addr, id, PROTOCOL_ID, socket)?;
        Ok(Self {
            host: None,
            client: Some(ClientState {
                client: RenetClient::new(ConnectionConfig::default()),
                transport,
                id,
                name: sanitize_name(name),
                skin: SkinData::default(),
                said_hello: false,
                heard_server: false,
                last_heard: Instant::now(),
                silence_timeout: Duration::from_secs(HOST_SILENCE_TIMEOUT_SECS),
                closed: None,
                warned_unknown_blocks: false,
            }),
            last_update: Instant::now(),
        })
    }

    /// Ag olaylari. `snapshot`: yeni baglanan oyuncuya gonderilecek
    /// degistirilmis chunk'lar; sadece biri baglandiginda cagrilir.
    /// Hata (Err) = tasima katmani koptu. Host kapandiysa / sustuysa once bir
    /// kez `NetEvent::Disconnected` gelir, sonraki cagrilar Err(sebep) doner.
    pub fn tick_events(
        &mut self,
        mut snapshot: impl FnMut() -> Vec<((i32, i32), Vec<u8>)>,
    ) -> Result<Vec<NetEvent>, String> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_update);
        self.last_update = now;
        let mut events = Vec::new();

        if let Some(host) = self.host.as_mut() {
            if host.closed {
                events.append(&mut host.local_events);
                return Ok(events);
            }
            host.server.update(dt);
            if let Err(msg) = host.transport.update(dt, &mut host.server) {
                if !is_ignorable_network_error(&msg) {
                    return Err(msg);
                }
            }

            while let Some(event) = host.server.get_event() {
                match event {
                    ServerEvent::ClientConnected { client_id } => {
                        host.queues.insert(client_id, VecDeque::new());
                        let welcome = encode(&Msg::Welcome {
                            seed: host.terrain.seed,
                            rivers: host.terrain.rivers,
                            tall_trees: host.terrain.tall_trees,
                            wild_grass: host.terrain.wild_grass,
                            spawn: host.spawn,
                            pvp: host.pvp,
                        });
                        host.send_reliable(client_id, welcome);
                        let (hour, day) = host.clock;
                        host.send_reliable(client_id, encode(&Msg::Time { hour, day }));
                        let host_name = encode(&Msg::Name {
                            id: HOST_ID,
                            name: host.host_name.clone(),
                            skin: host.host_skin,
                        });
                        host.send_reliable(client_id, host_name);
                        let names: Vec<(u64, String, SkinData)> = host
                            .names
                            .iter()
                            .map(|(k, v)| (*k, v.clone(), host.skins.get(k).copied().unwrap_or_default()))
                            .collect();
                        for (id, name, skin) in names {
                            host.send_reliable(client_id, encode(&Msg::Name { id, name, skin }));
                        }
                        for ((cx, cz), data) in snapshot() {
                            let msg = Msg::Chunk {
                                cx,
                                cz,
                                data: base64_encode(&data),
                            };
                            host.send_reliable(client_id, encode(&msg));
                        }
                        for msg in host.items.spawn_messages() {
                            host.send_reliable(client_id, encode(&msg));
                        }
                    }
                    ServerEvent::ClientDisconnected { client_id, .. } => {
                        host.queues.remove(&client_id);
                        host.positions.remove(&client_id);
                        host.skins.remove(&client_id);
                        host.drop_limits.remove(&client_id);
                        host.death_limits.remove(&client_id);
                        host.death_drop_limits.remove(&client_id);
                        host.voice_limits.remove(&client_id);
                        host.forget_fighter(client_id);
                        if let Some(name) = host.names.remove(&client_id) {
                            host.system_line(format!("[Ağ] {} oyundan ayrıldı", name));
                        }
                        host.broadcast_reliable(None, &Msg::Leave { id: client_id });
                        host.local_events.push(NetEvent::Leave { id: client_id });
                    }
                }
            }

            let mut received = Vec::new();
            for client_id in host.server.clients_id() {
                // Once durumlar: ayni pakette gelen blok degisikligi / esya
                // istegi guncel konuma gore dogrulansin.
                while let Some(m) = host.server.receive_message(client_id, DefaultChannel::Unreliable)
                {
                    received.push((client_id, m.to_vec()));
                }
                while let Some(m) =
                    host.server.receive_message(client_id, DefaultChannel::ReliableOrdered)
                {
                    received.push((client_id, m.to_vec()));
                }
            }
            for (sender, bytes) in received {
                if let Some(msg) = decode(&bytes) {
                    host.handle_message(sender, msg);
                }
            }

            // Suresi dolan esyalar (saniyede bir bakilir)
            if now.duration_since(host.last_expire) >= Duration::from_secs(1) {
                host.last_expire = now;
                for eid in host.items.expire(now) {
                    host.remove_item_everywhere(eid, None);
                }
            }
            // Istemciler host'un yasadigini bilsin (oyuncu durumu gelmese de)
            if now.duration_since(host.last_heartbeat) >= Duration::from_millis(HEARTBEAT_INTERVAL_MS) {
                host.last_heartbeat = now;
                host.server
                    .broadcast_message(DefaultChannel::Unreliable, encode(&Msg::Heartbeat));
            }
            // Herkesin saati host'unkine esit kalsin
            if now.duration_since(host.last_time_sync) >= Duration::from_millis(TIME_SYNC_INTERVAL_MS) {
                host.last_time_sync = now;
                let (hour, day) = host.clock;
                host.server
                    .broadcast_message(DefaultChannel::Unreliable, encode(&Msg::Time { hour, day }));
            }
            host.flush_queues();
            host.transport.send_packets(&mut host.server);
            events.append(&mut host.local_events);
        }

        if let Some(state) = self.client.as_mut() {
            if let Some(reason) = &state.closed {
                return Err(reason.clone());
            }
            state.client.update(dt);
            if let Err(msg) = state.transport.update(dt, &mut state.client) {
                if !is_ignorable_network_error(&msg) {
                    return Err(msg);
                }
            }
            if state.client.is_disconnected() {
                return Err(match state.client.disconnect_reason() {
                    Some(reason) => format!("{:?}", reason),
                    None => "bağlantı kapandı".to_string(),
                });
            }
            state.ensure_hello();
            'read: for channel in [DefaultChannel::ReliableOrdered, DefaultChannel::Unreliable] {
                let channel: u8 = channel.into();
                while let Some(message) = state.client.receive_message(channel) {
                    state.heard_server = true;
                    state.last_heard = Instant::now();
                    if let Some(msg) = decode(&message) {
                        state.handle_message(msg, &mut events);
                    }
                    if state.closed.is_some() {
                        break 'read;
                    }
                }
            }
            // Kopma bekcisi: mesajlar okunduktan SONRA bakilir (bu oyuncunun
            // kendi takilmasi, tamponda bekleyen paketlerle sifirlanir).
            if state.closed.is_none()
                && state.heard_server
                && state.last_heard.elapsed() > state.silence_timeout
            {
                state.close(LOST_CONNECTION_TEXT.to_string(), &mut events);
                state.transport.disconnect();
            }
            if state.closed.is_some() {
                // Netcode de kapanmis olabilir: olaylari hata ile kaybetme
                return Ok(events);
            }
            state.ensure_hello();
            if let Err(msg) = state.transport.send_packets(&mut state.client) {
                if !is_ignorable_network_error(&msg) {
                    return Err(msg);
                }
            }
        }
        Ok(events)
    }

    /// Sohbet mesaji gonderir; ekranda gosterilecek satiri dondurur.
    pub fn send_chat(&mut self, text: &str) -> String {
        let text = sanitize_chat(text);
        if let Some(state) = self.client.as_mut() {
            state.send_reliable(&Msg::Chat { text: text.clone() });
            format!("{}: {}", state.name, text)
        } else if let Some(host) = self.host.as_mut() {
            let line = format!("{}: {}", host.host_name, text);
            host.broadcast_reliable(None, &Msg::Chat { text: line.clone() });
            line
        } else {
            text
        }
    }

    /// Hem host hem istemci kendi durumunu ~20 Hz gonderir (unreliable).
    /// Yerel yaw sinirsiz buyuyebilir: sarili gonderilir; NaN ise hic gonderilmez.
    pub fn send_state(&mut self, state: &PlayerStateData) {
        let Some((yaw, pitch)) = sanitize_look(state.yaw, state.pitch) else {
            return;
        };
        if !valid_position(state.p) {
            return;
        }
        let state = PlayerStateData { yaw, pitch, ..*state };
        if let Some(c) = self.client.as_mut() {
            c.client.send_message(
                DefaultChannel::Unreliable,
                encode(&Msg::PlayerState { id: 0, state }),
            );
        } else if let Some(host) = self.host.as_mut() {
            if host.closed {
                return;
            }
            // Host'un kendi konumu: vuruslar host'un tablosundan dogrulanir
            host.own_state = Some(Fighter { p: state.p, dead: state.dead, god: state.god });
            host.server.broadcast_message(
                DefaultChannel::Unreliable,
                encode(&Msg::PlayerState { id: HOST_ID, state }),
            );
        }
    }

    /// Kendi mikrofonumuzdan bir ses karesi (guvenilmez kanal). Istemci:
    /// host'a gider, host digerlerine dagitir. Host: butun istemcilere.
    /// Gecersiz kare gonderilmez.
    pub fn send_voice(&mut self, seq: u32, data: Vec<u8>) {
        if !valid_voice_frame(&data) {
            return;
        }
        if let Some(c) = self.client.as_mut() {
            if c.said_hello {
                c.client
                    .send_message(DefaultChannel::Unreliable, encode(&Msg::Voice { id: 0, seq, data }));
            }
        } else if let Some(host) = self.host.as_mut() {
            if !host.closed {
                host.server.broadcast_message(
                    DefaultChannel::Unreliable,
                    encode(&Msg::Voice { id: HOST_ID, seq, data }),
                );
            }
        }
    }

    /// Bu oyuncunun yaptigi blok degisikligini herkese duyurur.
    pub fn send_block(&mut self, x: i32, y: i32, z: i32, id: u8) {
        let msg = Msg::Block { x, y, z, id };
        if let Some(state) = self.client.as_mut() {
            state.send_reliable(&msg);
        } else if let Some(host) = self.host.as_mut() {
            host.broadcast_reliable(None, &msg);
        }
    }

    /// Bu oyuncunun devirdigi agac (herkese)
    pub fn send_fell(&mut self, at: (i32, i32, i32), dir: [f32; 2], cells: Vec<(i8, i8, i8)>) {
        let msg = Msg::Fell { at, dir, cells };
        if let Some(state) = self.client.as_mut() {
            state.send_reliable(&msg);
        } else if let Some(host) = self.host.as_mut() {
            host.broadcast_reliable(None, &msg);
        }
    }

    /// Koydugun yonlu blogun yonu (herkese)
    pub fn send_facing(&mut self, x: i32, y: i32, z: i32, rot: u8) {
        let msg = Msg::Facing(vec![(x, y, z, rot)]);
        if let Some(state) = self.client.as_mut() {
            state.send_reliable(&msg);
        } else if let Some(host) = self.host.as_mut() {
            host.broadcast_reliable(None, &msg);
        }
    }

    /// Degistirdigin sandigin icerigi (herkese)
    pub fn send_chest(&mut self, pos: (i32, i32, i32), slots: Vec<crate::protocol::ChestSlot>) {
        let msg = Msg::Chest { pos, slots };
        if let Some(state) = self.client.as_mut() {
            state.send_reliable(&msg);
        } else if let Some(host) = self.host.as_mut() {
            host.broadcast_reliable(None, &msg);
        }
    }

    /// Degistirdigin cesedin icerigi (herkese)
    pub fn send_corpse_slots(&mut self, id: u64, slots: Vec<ChestSlot>) {
        let msg = Msg::CorpseSlots { id, slots };
        if let Some(state) = self.client.as_mut() {
            state.send_reliable(&msg);
        } else if let Some(host) = self.host.as_mut() {
            host.broadcast_reliable(None, &msg);
        }
    }

    /// Host: kayitli dunyadaki ceset (istemcilerin erisimi buna gore olculur)
    pub fn register_corpse(&mut self, id: u64, pos: [f32; 3]) {
        if let Some(host) = self.host.as_mut() {
            host.corpse_at.insert(id, pos);
        }
    }

    /// Host: yeni gelen oyuncuya bir ceset
    pub fn send_corpse_to(&mut self, client: u64, corpse: CorpseData) {
        if let Some(host) = self.host.as_mut() {
            host.send_reliable(client, encode(&Msg::Corpse(corpse)));
        }
    }

    /// Host: yeni gelen oyuncuya bir sandigin icerigi
    pub fn send_chest_to(&mut self, id: u64, pos: (i32, i32, i32), slots: Vec<crate::protocol::ChestSlot>) {
        if let Some(host) = self.host.as_mut() {
            host.send_reliable(id, encode(&Msg::Chest { pos, slots }));
        }
    }

    /// Host: yeni gelen oyuncuya dunyadaki butun blok yonleri
    pub fn send_facings_to(&mut self, id: u64, list: &[(i32, i32, i32, u8)]) {
        if let Some(host) = self.host.as_mut() {
            for part in list.chunks(500) {
                host.send_reliable(id, encode(&Msg::Facing(part.to_vec())));
            }
        }
    }

    /// Host: kendi oyun saati (her kare). Istemcilere saniyede bir gider.
    pub fn set_clock(&mut self, hour: f32, day: u32) {
        if let Some(host) = self.host.as_mut() {
            host.clock = (hour, day);
        }
    }

    pub fn is_host(&self) -> bool {
        self.host.is_some()
    }

    /// Host dahil oyundaki kisi sayisi
    pub fn player_count(&self) -> usize {
        match &self.host {
            Some(host) => host.server.connected_clients() + 1,
            None => 0,
        }
    }
}

impl MultiplayerSession {
    /// Bu oyuncunun ag numarasi (host: HOST_ID)
    pub fn local_id(&self) -> u64 {
        self.client.as_ref().map_or(HOST_ID, |c| c.id)
    }

    /// Kendi gorunumun. Baglanmadan once (join'den hemen sonra) cagrilirsa
    /// Hello ile gider; sonra cagrilirsa herkese guncelleme olarak gider.
    /// Varsayilan: `SkinData::default()` (= Look::local()).
    pub fn set_skin(&mut self, skin: SkinData) {
        if let Some(c) = self.client.as_mut() {
            if c.skin == skin {
                return;
            }
            c.skin = skin;
            if c.said_hello {
                c.send_reliable(&Msg::Skin { id: 0, skin });
            }
        } else if let Some(host) = self.host.as_mut() {
            if host.host_skin == skin {
                return;
            }
            host.host_skin = skin;
            host.broadcast_reliable(None, &Msg::Skin { id: HOST_ID, skin });
        }
    }

    /// (Oyun kendi gorunumunu Look::local'dan bilir; sadece testler soruyor)
    #[cfg(test)]
    pub fn local_skin(&self) -> SkinData {
        match (&self.client, &self.host) {
            (Some(c), _) => c.skin,
            (None, Some(h)) => h.host_skin,
            _ => SkinData::default(),
        }
    }

    /// Oldum. Satiri her zaman host yazar ve HERKESE (sana da) System olarak
    /// gelir: kendin ayrica sohbete yazma. `stacks`: envanterin tamami
    /// (`at`'taki cesedin icinde; herkese, sana da, Corpse olarak gelir).
    /// Tek guvenilir mesaj: esya atma siniri ve paket sirasi esya kaybettirmez.
    pub fn send_died(&mut self, cause: crate::survival::DeathCause, at: [f32; 3], yaw: f32, stacks: Vec<ChestSlot>) {
        let killer = cause.killer();
        let cause = cause.wire();
        if let Some(c) = self.client.as_mut() {
            c.send_reliable(&Msg::Died { cause, at, yaw, stacks, killer });
        } else if let Some(host) = self.host.as_mut() {
            if !host.closed {
                // Host'un kendisi: konum kontrolu yok, yiginlar yine dogrulanir
                if valid_position(at) {
                    let slots = sanitize_slots(stacks, CORPSE_SLOT_COUNT, known_item);
                    host.spawn_corpse(HOST_ID, at, yaw, slots);
                }
                if let Some(me) = host.own_state.as_mut() {
                    me.dead = true;
                }
                let text = host.death_line(HOST_ID, cause, killer);
                host.system_line(text);
            }
        }
    }

    /// Bu oyuncuya vurdum (sol tik). Istemci: host'a Attack gider. Host: ayni
    /// dogrulamadan gecer (kendi konum tablosu, bekleme suresi). Kabul edilirse
    /// hedefe `NetEvent::Hurt` gelir.
    pub fn attack(&mut self, target: u64) {
        if let Some(c) = self.client.as_mut() {
            c.send_reliable(&Msg::Attack { target });
        } else if let Some(host) = self.host.as_mut() {
            if !host.closed {
                host.try_attack(HOST_ID, target);
            }
        }
    }

    /// Bu hayvana vurdum. Istemci: host'a AttackMob gider (hasari host
    /// uygular). Host kendi vurusunu yerelde uygular: burada bir sey yapmaz.
    pub fn attack_mob(&mut self, id: u64) {
        if let Some(c) = self.client.as_mut() {
            c.send_reliable(&Msg::AttackMob { id });
        }
    }

    /// Sadece host: zombi bu istemciye vurdu
    pub fn send_zombie_hit(&mut self, target: u64, amount: u8, dir: [f32; 3]) {
        if let Some(host) = self.host.as_mut().filter(|h| !h.closed) {
            host.send_reliable(target, encode(&Msg::Hurt { amount, from: ZOMBIE_ATTACKER, dir }));
        }
    }

    /// Sadece host: hayvan listesi (~10 Hz, guvenilmez kanal). Her istemciye
    /// sadece kendi konumunun MOB_VIEW_RANGE'indeki hayvanlar gider (en fazla
    /// MAX_MOB_SNAPS); gecersiz kayit gonderilmez. Konumu bilinmeyen istemciye
    /// liste gitmez.
    pub fn send_mobs(&mut self, mobs: &[MobSnap]) {
        let Some(host) = self.host.as_mut() else {
            return;
        };
        if host.closed {
            return;
        }
        let mut buf = std::mem::take(&mut host.mob_buf);
        for client_id in host.server.clients_id() {
            let Some(p) = host.positions.get(&client_id).copied() else {
                continue;
            };
            buf.clear();
            buf.extend(
                mobs.iter()
                    .filter(|m| valid_mob_snap(m) && mob_in_view(p, m.p))
                    .take(MAX_MOB_SNAPS)
                    .map(|m| quantize_mob_snap(*m)),
            );
            let msg = Msg::Mobs(std::mem::take(&mut buf));
            host.server.send_message(client_id, DefaultChannel::Unreliable, encode(&msg));
            if let Msg::Mobs(back) = msg {
                buf = back;
            }
        }
        host.mob_buf = buf;
    }

    /// Sadece host: PvP ac / kapa. `announce`: herkese System satiri.
    /// Istemcilere `Pvp` mesaji gider (yeni gelenler Welcome'da ogrenir).
    pub fn set_pvp(&mut self, on: bool, announce: bool) {
        if let Some(host) = self.host.as_mut() {
            if host.closed {
                return;
            }
            if host.pvp == on {
                // Degismedi: sadece host'a durum satiri
                if announce {
                    host.local_events.push(NetEvent::System { text: pvp_text(on) });
                }
                return;
            }
            host.pvp = on;
            host.broadcast_reliable(None, &Msg::Pvp { on });
            if announce {
                host.system_line(pvp_text(on));
            }
        }
    }

    /// Esya at. Esya HEMEN yaratilmaz: herkese (sana da) `NetEvent::ItemSpawn`
    /// olarak gelir. Host: dogrudan kaydeder, eid dondurur (olay bir sonraki
    /// tick_events'te). Istemci: DropRequest gonderir, None dondurur (host
    /// reddederse esya hic gelmez: envanterden cikarmayi ItemSpawn'a gore
    /// yapmak istersen eid gelince yap; basitlik icin hemen cikarmak da olur).
    /// `delay`: toplanamama suresi (sn), MIN..MAX_PICKUP_DELAY'e kirpilir.
    pub fn spawn_item(&mut self, id: u8, count: u32, pos: [f32; 3], vel: [f32; 3], delay: f32) -> Option<u64> {
        if let Some(c) = self.client.as_mut() {
            // NaN JSON'da null olur ve mesaj hic cozulmez: once kirp
            let delay = clamp_pickup_delay(delay);
            c.send_reliable(&Msg::DropRequest { id, count, pos, vel, delay });
            None
        } else if let Some(host) = self.host.as_mut() {
            if host.closed
                || !known_item(id)
                || !(1..=MAX_DROP_COUNT).contains(&count)
                || !valid_position(pos)
            {
                return None;
            }
            Some(host.spawn_item(id, count, pos, clamp_velocity(vel), clamp_pickup_delay(delay)))
        } else {
            None
        }
    }

    /// Toplama istegi (host ve istemci ayni yol): kabul edilirse
    /// `NetEvent::PickupGranted` gelir (host'ta bir sonraki tick_events'te).
    pub fn request_pickup(&mut self, eid: u64) {
        if let Some(c) = self.client.as_mut() {
            c.send_reliable(&Msg::PickupRequest { eid });
        } else if let Some((id, count)) = self.pickup_local(eid) {
            if let Some(host) = self.host.as_mut() {
                host.local_events
                    .push(NetEvent::PickupGranted { eid, id, count });
            }
        }
    }

    /// Sadece host: esyayi hemen al (uzaklik kontrolu yok), digerlerine
    /// ItemRemove gider. Olay URETMEZ: Some ise envantere ekle + varligi sil.
    /// Istemcide hep None (istemci `request_pickup` kullanir).
    pub fn pickup_local(&mut self, eid: u64) -> Option<(u8, u32)> {
        let host = self.host.as_mut()?;
        if host.closed {
            return None;
        }
        let item = host.items.take(eid, None)?;
        host.broadcast_reliable(None, &Msg::ItemRemove { eid });
        Some((item.id, item.count))
    }

    /// Sadece host: esyanin yerel fizikle bulunan konumunu bildir (toplama
    /// uzakligi buna gore olculur; cagrilmazsa dogdugu yer kullanilir).
    pub fn update_item_position(&mut self, eid: u64, pos: [f32; 3]) {
        if let Some(host) = self.host.as_mut() {
            host.items.set_pos(eid, pos);
        }
    }

    /// Sadece host: bir oyuncuyu at (ona Disconnected{reason} gider).
    /// Oyunda henuz atma arayuzu yok (dedicated sunucunun kendi kodu var).
    #[cfg(test)]
    pub fn kick(&mut self, id: u64, reason: &str) {
        if let Some(host) = self.host.as_mut() {
            if host.server.is_connected(id) {
                host.send_disconnect(&[id], reason);
                host.server.disconnect(id);
            }
        }
    }

    /// Temiz kapanis. Host: herkese Disconnect{reason} (hemen, birkac kopya),
    /// sonra netcode baglantilari kapanir. Istemci: host'a ayrildigini bildirir.
    /// Drop da bunu cagirir; iki kez cagirmak zararsiz.
    pub fn shutdown(&mut self, reason: &str) {
        if let Some(host) = self.host.as_mut() {
            if !host.closed {
                host.closed = true;
                let clients = host.server.clients_id();
                host.send_disconnect(&clients, reason);
                host.transport.disconnect_all(&mut host.server);
            }
        }
        if let Some(state) = self.client.as_mut() {
            state.transport.disconnect();
        }
    }
}

impl Drop for MultiplayerSession {
    /// Kapanirken karsi tarafa haber ver: 15 sn zaman asimi beklenmesin.
    fn drop(&mut self) {
        self.shutdown(HOST_CLOSED_TEXT);
    }
}

#[cfg(test)]
mod tests;
