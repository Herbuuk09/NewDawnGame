//! Host tarafi: baglanan istemcileri dogrular, mesajlari isler ve dagitir.
use super::{known_block, known_item, NetEvent, HOST_ID};
use crate::protocol::*;
use crate::transport::HostTransport;
use renet::{DefaultChannel, RenetServer};
use std::collections::{HashMap, VecDeque};
use std::time::Instant;

pub(super) struct HostState {
    pub(super) server: RenetServer,
    pub(super) transport: HostTransport,
    pub(super) terrain: crate::world::Terrain,
    pub(super) spawn: [f32; 3],
    pub(super) host_name: String,
    pub(super) host_skin: SkinData,
    pub(super) names: HashMap<u64, String>,
    pub(super) skins: HashMap<u64, SkinData>,
    pub(super) positions: HashMap<u64, [f32; 3]>,
    /// Istemci basina sirali gonderim kuyrugu. Buyuk dunya aktarimi kanal
    /// bellegini tasirmasin diye parca parca gonderilir; bu sirada gelen blok
    /// degisiklikleri de AYNI kuyruga girer ki eski chunk verisi yenisini ezmesin.
    pub(super) queues: HashMap<u64, VecDeque<Vec<u8>>>,
    pub(super) items: ItemRegistry,
    /// Cesetlerin yeri (icerik istegi dogrulamasi)
    pub(super) corpse_at: HashMap<u64, [f32; 3]>,
    pub(super) drop_limits: HashMap<u64, RateLimiter>,
    pub(super) death_limits: HashMap<u64, RateLimiter>,
    /// Olum esyasi tasiyan Died mesajlari (satir sinirindan ayri, comert)
    pub(super) death_drop_limits: HashMap<u64, RateLimiter>,
    /// Istemcilerin son durumundaki "olu" bayragi (vurus dogrulamasi)
    pub(super) dead: HashMap<u64, bool>,
    /// Istemcilerin son durumundaki "god modu" bayragi (god modunda PvP yok)
    pub(super) gods: HashMap<u64, bool>,
    /// Ses karesi seli siniri (gonderen basina)
    pub(super) voice_limits: HashMap<u64, RateLimiter>,
    /// Host'un kendi son durumu (ayak konumu, olu mu, god mu): send_state yazar
    pub(super) own_state: Option<Fighter>,
    /// Oyuncular birbirine vurabilir mi (dunya ayari, /pvp)
    pub(super) pvp: bool,
    /// Saldiran basina kabul edilen son vurus (bekleme suresi)
    pub(super) last_attack: HashMap<u64, Instant>,
    /// Attack mesaji seli siniri
    pub(super) attack_limits: HashMap<u64, RateLimiter>,
    /// Vurulan -> (son vuran, an): olum satirindaki katil buradan dogrulanir
    pub(super) last_hurt_by: HashMap<u64, (u64, Instant)>,
    /// Saldiran basina kabul edilen son hayvan vurusu (bekleme suresi)
    pub(super) last_mob_attack: HashMap<u64, Instant>,
    /// send_mobs icin tekrar kullanilan tampon (her seferinde ayirma yok)
    pub(super) mob_buf: Vec<MobSnap>,
    /// Host'un kendi olaylari (tick_events'te dondurulur)
    pub(super) local_events: Vec<NetEvent>,
    pub(super) last_heartbeat: Instant,
    /// Host'un oyun saati (saat, gun): set_clock yazar, istemcilere gider
    pub(super) clock: (f32, u32),
    pub(super) last_time_sync: Instant,
    pub(super) last_expire: Instant,
    /// shutdown() cagrildi: artik hicbir sey gonderilmez
    pub(super) closed: bool,
}

impl HostState {
    pub(super) fn send_reliable(&mut self, client_id: u64, bytes: Vec<u8>) {
        let queue = self.queues.entry(client_id).or_default();
        if queue.is_empty()
            && self
                .server
                .can_send_message(client_id, DefaultChannel::ReliableOrdered, bytes.len())
        {
            self.server
                .send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        } else {
            queue.push_back(bytes);
        }
    }

    pub(super) fn broadcast_reliable(&mut self, except: Option<u64>, msg: &Msg) {
        let bytes = encode(msg);
        for client_id in self.server.clients_id() {
            if Some(client_id) != except {
                self.send_reliable(client_id, bytes.clone());
            }
        }
    }

    pub(super) fn flush_queues(&mut self) {
        for (&client_id, queue) in self.queues.iter_mut() {
            while let Some(front) = queue.front() {
                if !self
                    .server
                    .can_send_message(client_id, DefaultChannel::ReliableOrdered, front.len())
                {
                    break;
                }
                let bytes = queue.pop_front().unwrap_or_default();
                self.server
                    .send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
            }
        }
    }

    fn unique_name(&self, wanted: &str) -> String {
        let base = sanitize_name(wanted);
        let taken = |n: &str| n == self.host_name || self.names.values().any(|v| v == n);
        if !taken(&base) {
            return base;
        }
        (2..100)
            .map(|i| format!("{}{}", base, i))
            .find(|n| !taken(n))
            .unwrap_or(base)
    }

    /// Sistem satiri: host'a olay, herkese System
    pub(super) fn system_line(&mut self, text: String) {
        self.broadcast_reliable(None, &Msg::System { text: text.clone() });
        self.local_events.push(NetEvent::System { text });
    }

    pub(super) fn remove_item_everywhere(&mut self, eid: u64, except: Option<u64>) {
        self.broadcast_reliable(except, &Msg::ItemRemove { eid });
        self.local_events.push(NetEvent::ItemRemove { eid });
    }

    /// Dogrulanmis esyayi kaydeder ve herkese (host dahil) duyurur
    pub(super) fn spawn_item(&mut self, id: u8, count: u32, pos: [f32; 3], vel: [f32; 3], delay: f32) -> u64 {
        let (eid, evicted) = self.items.spawn(id, count, pos, Instant::now());
        for old in evicted {
            self.remove_item_everywhere(old, None);
        }
        self.broadcast_reliable(None, &Msg::ItemSpawn { eid, id, count, pos, vel, delay });
        self.local_events
            .push(NetEvent::ItemSpawn { eid, id, count, pos, vel, delay });
        eid
    }

    /// Oyuncunun adi (host dahil); bilinmiyorsa "Oyuncu"
    pub(super) fn name_of(&self, id: u64) -> String {
        if id == HOST_ID {
            return self.host_name.clone();
        }
        self.names.get(&id).cloned().unwrap_or_else(|| "Oyuncu".to_string())
    }

    /// Host'un tablosundaki oyuncu (ayak konumu, olu mu, god mu); bilinmiyorsa None
    fn fighter(&self, id: u64) -> Option<Fighter> {
        if id == HOST_ID {
            return self.own_state;
        }
        let p = *self.positions.get(&id)?;
        Some(Fighter {
            p,
            dead: self.dead.get(&id).copied().unwrap_or(false),
            god: self.gods.get(&id).copied().unwrap_or(false),
        })
    }

    /// Ayrilan oyuncunun vurus kayitlari
    pub(super) fn forget_fighter(&mut self, id: u64) {
        self.dead.remove(&id);
        self.gods.remove(&id);
        self.last_attack.remove(&id);
        self.attack_limits.remove(&id);
        self.last_hurt_by.remove(&id);
        self.last_mob_attack.remove(&id);
    }

    /// Istemcinin hayvan vurusu: sel siniri ve bekleme suresi burada, erim ve
    /// hasar oyunda (hayvan tablosu host'un oyununda). Gecerliyse olay.
    fn try_attack_mob(&mut self, attacker: u64, id: u64) {
        let now = Instant::now();
        let allowed = self
            .attack_limits
            .entry(attacker)
            .or_insert_with(|| RateLimiter::for_attacks(now))
            .allow(now);
        let last = self.last_mob_attack.get(&attacker).copied();
        if !allowed || !mob_attack_allowed(self.fighter(attacker), last, now) {
            return;
        }
        self.last_mob_attack.insert(attacker, now);
        self.local_events.push(NetEvent::MobAttacked { attacker, id });
    }

    /// Olum satiri: DEATH_PVP ise olduren host'un kaydiyla dogrulanir
    /// (credited_killer), isim istemciden degil host'un tablosundan gelir.
    pub(super) fn death_line(&mut self, victim: u64, cause: u8, killer: Option<u64>) -> String {
        let now = Instant::now();
        let last = self.last_hurt_by.remove(&victim);
        let victim_name = self.name_of(victim);
        match (cause, credited_killer(killer, last, now)) {
            (DEATH_PVP, Some(k)) => kill_text(&victim_name, &self.name_of(k)),
            _ => death_text(&victim_name, cause),
        }
    }

    /// Vurus istegi (istemciden Attack ya da host'un kendisi). Dogrulanirsa
    /// hedefe Hurt gider (hedef host ise kendine olay).
    pub(super) fn try_attack(&mut self, attacker: u64, target: u64) {
        let now = Instant::now();
        let allowed = self
            .attack_limits
            .entry(attacker)
            .or_insert_with(|| RateLimiter::for_attacks(now))
            .allow(now);
        if !allowed {
            return;
        }
        let last = self.last_attack.get(&attacker).copied();
        let Some(dir) =
            validate_attack(self.pvp, attacker, target, self.fighter(attacker), self.fighter(target), last, now)
        else {
            return;
        };
        self.last_attack.insert(attacker, now);
        self.last_hurt_by.insert(target, (attacker, now));
        let amount = PVP_DAMAGE;
        if target == HOST_ID {
            self.local_events.push(NetEvent::Hurt { amount, from: attacker, dir });
        } else {
            self.send_reliable(target, encode(&Msg::Hurt { amount, from: attacker, dir }));
        }
    }

    /// Olenin cesedi (dogrulanmis icerikle): herkese, host'un kendisine de.
    /// Ad ve gorunum istemciden degil host'un tablosundan.
    pub(super) fn spawn_corpse(&mut self, victim: u64, at: [f32; 3], yaw: f32, slots: Vec<ChestSlot>) {
        let skin = if victim == HOST_ID { self.host_skin } else { self.skins.get(&victim).copied().unwrap_or_default() };
        let corpse = CorpseData {
            id: new_corpse_id(),
            pos: at,
            yaw: if yaw.is_finite() { yaw } else { 0.0 },
            name: self.name_of(victim),
            skin,
            age: 0.0,
            slots,
        };
        self.corpse_at.insert(corpse.id, at);
        self.broadcast_reliable(None, &Msg::Corpse(corpse.clone()));
        self.local_events.push(NetEvent::Corpse(corpse));
    }

    /// Kapanis / atma: Disconnect'i hem guvenilir hem 3 kez guvenilmez kanaldan
    /// hemen gonder (kuyruk beklenmez), sonra netcode baglantisini kapat.
    pub(super) fn send_disconnect(&mut self, targets: &[u64], reason: &str) {
        let bytes = encode(&Msg::Disconnect {
            reason: reason.to_string(),
        });
        for &id in targets {
            if self
                .server
                .can_send_message(id, DefaultChannel::ReliableOrdered, bytes.len())
            {
                self.server
                    .send_message(id, DefaultChannel::ReliableOrdered, bytes.clone());
            }
        }
        for _ in 0..3 {
            for &id in targets {
                self.server
                    .send_message(id, DefaultChannel::Unreliable, bytes.clone());
            }
            self.transport.send_packets(&mut self.server);
        }
    }

    pub(super) fn handle_message(&mut self, sender: u64, msg: Msg) {
        match msg {
            Msg::PlayerState { state, .. } => {
                let Some(state) = validate_player_state(&state, known_item) else {
                    return;
                };
                self.positions.insert(sender, state.p);
                self.dead.insert(sender, state.dead);
                self.gods.insert(sender, state.god);
                self.local_events
                    .push(NetEvent::PlayerState { id: sender, state });
                self.server.broadcast_message_except(
                    sender,
                    DefaultChannel::Unreliable,
                    encode(&Msg::PlayerState { id: sender, state }),
                );
            }
            Msg::Block { x, y, z, id } => {
                // Gecersiz blok, dunya yuksekligi disi ya da oyuncunun
                // erisemeyecegi uzaklik: reddet.
                let ok = known_block(id)
                    && valid_block_y(y)
                    && self
                        .positions
                        .get(&sender)
                        .is_some_and(|p| within_reach(*p, x, y, z));
                if ok {
                    self.local_events.push(NetEvent::Block { x, y, z, id });
                    self.broadcast_reliable(Some(sender), &Msg::Block { x, y, z, id });
                }
            }
            Msg::Fell { at, dir, cells } => {
                if self.positions.get(&sender).is_some_and(|p| valid_fell(*p, at, dir, &cells)) {
                    self.broadcast_reliable(Some(sender), &Msg::Fell { at, dir, cells: cells.clone() });
                    self.local_events.push(NetEvent::Fell { at, dir, cells });
                }
            }
            Msg::Chest { pos, slots } => {
                let Some(p) = self.positions.get(&sender).copied() else {
                    return;
                };
                if !crate::protocol::valid_block_y(pos.1) || !within_reach(p, pos.0, pos.1, pos.2) {
                    return;
                }
                let slots = crate::protocol::sanitize_chest(slots, crate::survival::known_item);
                self.local_events.push(NetEvent::Chest { pos, slots: slots.clone() });
                self.broadcast_reliable(Some(sender), &Msg::Chest { pos, slots });
            }
            Msg::CorpseSlots { id, slots } => {
                let near = match (self.positions.get(&sender), self.corpse_at.get(&id)) {
                    (Some(p), Some(c)) => corpse_in_reach(*p, *c),
                    _ => false,
                };
                if near {
                    let slots = sanitize_slots(slots, CORPSE_SLOT_COUNT, known_item);
                    self.local_events.push(NetEvent::CorpseSlots { id, slots: slots.clone() });
                    self.broadcast_reliable(Some(sender), &Msg::CorpseSlots { id, slots });
                }
            }
            Msg::Facing(list) => {
                let Some(p) = self.positions.get(&sender).copied() else {
                    return;
                };
                let ok: Vec<_> = sanitize_facings(list)
                    .into_iter()
                    .filter(|&(x, y, z, _)| within_reach(p, x, y, z))
                    .collect();
                if !ok.is_empty() {
                    self.local_events.push(NetEvent::Facing(ok.clone()));
                    self.broadcast_reliable(Some(sender), &Msg::Facing(ok));
                }
            }
            Msg::Chat { text } => {
                let text = sanitize_chat(&text);
                if text.is_empty() {
                    return;
                }
                // Ismi istemci degil host yazar: kimse baskasi gibi konusamaz.
                let name = self
                    .names
                    .get(&sender)
                    .cloned()
                    .unwrap_or_else(|| "Oyuncu".to_string());
                let line = format!("{}: {}", name, text);
                self.local_events.push(NetEvent::Chat(line.clone()));
                self.broadcast_reliable(Some(sender), &Msg::Chat { text: line });
            }
            Msg::Hello { name, skin } => {
                if self.names.contains_key(&sender) {
                    return;
                }
                let name = self.unique_name(&name);
                self.names.insert(sender, name.clone());
                self.skins.insert(sender, skin);
                self.local_events.push(NetEvent::Name {
                    id: sender,
                    name: name.clone(),
                });
                self.local_events
                    .push(NetEvent::PlayerSkin { id: sender, skin });
                self.broadcast_reliable(
                    None,
                    &Msg::Name {
                        id: sender,
                        name: name.clone(),
                        skin,
                    },
                );
                self.system_line(format!("[Ağ] {} oyuna katıldı", name));
            }
            Msg::Skin { skin, .. } => {
                // Once Hello: isimsiz oyuncunun gorunumu yok
                if !self.names.contains_key(&sender) || self.skins.get(&sender) == Some(&skin) {
                    return;
                }
                self.skins.insert(sender, skin);
                self.local_events
                    .push(NetEvent::PlayerSkin { id: sender, skin });
                self.broadcast_reliable(Some(sender), &Msg::Skin { id: sender, skin });
            }
            Msg::Died { cause, at, yaw, stacks, killer } => {
                // Olu sayilir (durum gelmeden de vurulamaz)
                self.dead.insert(sender, true);
                // Ceset once (kendi comert siniri var); satir sinirlansa da dogar
                let now = Instant::now();
                let sender_pos = self.positions.get(&sender).copied();
                let limit = self.death_drop_limits.entry(sender).or_insert_with(|| RateLimiter::for_death_drops(now));
                if let Some(slots) = validate_death_drop(cause, at, &stacks, sender_pos, self.spawn, known_item) {
                    if limit.allow(now) {
                        self.spawn_corpse(sender, at, yaw, slots);
                    }
                }
                // Olum satiri seli sinirlanir (sadece satir susar)
                let allowed = self
                    .death_limits
                    .entry(sender)
                    .or_insert_with(|| RateLimiter::for_deaths(now))
                    .allow(now);
                if !allowed {
                    return;
                }
                let text = self.death_line(sender, cause, killer);
                self.system_line(text);
            }
            Msg::Attack { target } => self.try_attack(sender, target),
            Msg::AttackMob { id } => self.try_attack_mob(sender, id),
            Msg::Voice { seq, data, .. } => {
                // Ismi olmayan (Hello'suz) oyuncunun sesi yok; sel sinirli
                let now = Instant::now();
                if !self.names.contains_key(&sender)
                    || !self
                        .voice_limits
                        .entry(sender)
                        .or_insert_with(|| RateLimiter::for_voice(now))
                        .allow(now)
                {
                    return;
                }
                let Some(msg) = forward_voice(sender, seq, data) else {
                    return;
                };
                // Digerlerine (gonderene geri degil) ve host'un kendisine
                self.server
                    .broadcast_message_except(sender, DefaultChannel::Unreliable, encode(&msg));
                if let Msg::Voice { id, seq, data } = msg {
                    self.local_events.push(NetEvent::Voice { id, seq, data });
                }
            }
            Msg::DropRequest { id, count, pos, vel, delay } => {
                let now = Instant::now();
                let allowed = self
                    .drop_limits
                    .entry(sender)
                    .or_insert_with(|| RateLimiter::for_drops(now))
                    .allow(now);
                let sender_pos = self.positions.get(&sender).copied();
                if let (true, Some(vel)) =
                    (allowed, validate_drop(id, count, pos, vel, sender_pos, known_item))
                {
                    self.spawn_item(id, count, pos, vel, clamp_pickup_delay(delay));
                }
            }
            Msg::PickupRequest { eid } => {
                let Some(player) = self.positions.get(&sender).copied() else {
                    return;
                };
                // Ilk gelen kazanir: kayittan silinen esya ikinci kez verilmez
                if let Some(item) = self.items.take(eid, Some(player)) {
                    self.send_reliable(
                        sender,
                        encode(&Msg::PickupGranted {
                            eid,
                            id: item.id,
                            count: item.count,
                        }),
                    );
                    self.remove_item_everywhere(eid, Some(sender));
                }
            }
            // Istemciden gelmemesi gerekenler (System, Name, ItemSpawn...): yok say
            _ => {}
        }
    }
}
