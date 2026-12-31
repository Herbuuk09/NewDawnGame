//! Istemci tarafi: host'tan gelen mesajlari dogrulayip olaylara cevirir.
use super::{known_block, known_item, NetEvent};
use crate::protocol::*;
use crate::transport::ClientTransport;
use renet::{DefaultChannel, RenetClient};
use std::time::{Duration, Instant};

pub(super) struct ClientState {
    pub(super) client: RenetClient,
    pub(super) transport: ClientTransport,
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) skin: SkinData,
    pub(super) said_hello: bool,
    /// Sunucudan en az bir mesaj geldi mi? (renet baglantiyi tamamlayan paketle
    /// gelen ilk mesaji "baglandi" durumundan once isleyebilir.)
    pub(super) heard_server: bool,
    /// Sunucudan son mesajin islendigi an (kopma bekcisi)
    pub(super) last_heard: Instant,
    /// Bu kadar sure hic mesaj gelmezse baglanti kopmus sayilir
    pub(super) silence_timeout: Duration,
    /// Baglanti kapandi (Disconnect geldi / host sustu): sebep
    pub(super) closed: Option<String>,
    /// "Sende olmayan bloklar var" uyarisi bir kez gosterildi mi?
    pub(super) warned_unknown_blocks: bool,
}

impl ClientState {
    /// "Sende olmayan bloklar var" uyarisi (baglanti basina bir kez)
    fn warn_unknown_blocks(&mut self, events: &mut Vec<NetEvent>) {
        if !self.warned_unknown_blocks {
            self.warned_unknown_blocks = true;
            events.push(NetEvent::Chat(
                "[Ağ] Host'un dünyasında sende olmayan bloklar var (eksik mod?). Bunlar taş olarak gösteriliyor.".to_string(),
            ));
        }
    }

    /// Host'tan gelen blok id'si: bilinmiyorsa TAS (ve bir kez uyari)
    fn client_block(&mut self, id: u8, events: &mut Vec<NetEvent>) -> u8 {
        if known_block(id) {
            id
        } else {
            self.warn_unknown_blocks(events);
            crate::blocks::STONE
        }
    }

    /// Isim (Hello) her zaman diger mesajlardan ONCE gitsin; yoksa host ilk
    /// sohbeti/blogu isimsiz gorur.
    pub(super) fn ensure_hello(&mut self) {
        if !self.said_hello && (self.heard_server || self.client.is_connected()) {
            self.said_hello = true;
            self.client.send_message(
                DefaultChannel::ReliableOrdered,
                encode(&Msg::Hello {
                    name: self.name.clone(),
                    skin: self.skin,
                }),
            );
        }
    }

    pub(super) fn send_reliable(&mut self, msg: &Msg) {
        self.ensure_hello();
        self.client
            .send_message(DefaultChannel::ReliableOrdered, encode(msg));
    }

    pub(super) fn close(&mut self, reason: String, events: &mut Vec<NetEvent>) {
        if self.closed.is_none() {
            self.closed = Some(reason.clone());
            events.push(NetEvent::Disconnected { reason });
        }
    }

    pub(super) fn handle_message(&mut self, msg: Msg, events: &mut Vec<NetEvent>) {
        match msg {
            Msg::Welcome { seed, rivers, tall_trees, wild_grass, spawn, pvp } => events.push(NetEvent::World { seed, rivers, tall_trees, wild_grass, spawn, pvp }),
            // Host'tan gelen bilinmeyen bloklar atilmaz, TAS olur (atilsa
            // host'un degisiklikleri bu oyuncuda kaybolur, dunyalar ayrisirdi).
            Msg::Edits(list) => {
                for (x, y, z, id) in list {
                    let id = self.client_block(id, events);
                    events.push(NetEvent::Block { x, y, z, id });
                }
            }
            Msg::Chunk { cx, cz, data } => {
                // RLE kosularindaki her blok id'si dogrulanir (kosu basina
                // 1 kontrol, ucuz). Bilinmeyen bloklar TAS olur; chunk yine
                // uygulanir.
                if let Some(mut data) = base64_decode(&data) {
                    let replaced = sanitize_rle_blocks(&mut data, known_block, crate::blocks::STONE);
                    if replaced > 0 {
                        self.warn_unknown_blocks(events);
                    }
                    events.push(NetEvent::Chunk { cx, cz, data });
                }
            }
            Msg::Block { x, y, z, id } => {
                let id = self.client_block(id, events);
                events.push(NetEvent::Block { x, y, z, id })
            }
            Msg::Fell { at, dir, cells } => {
                // Sunucu dogruladi: yalniz bicimi denetlenir
                if valid_fell([at.0 as f32, at.1 as f32, at.2 as f32], at, dir, &cells) {
                    events.push(NetEvent::Fell { at, dir, cells });
                }
            }
            Msg::PlayerState { id, state } => {
                if let Some(state) = validate_player_state(&state, known_item) {
                    events.push(NetEvent::PlayerState { id, state })
                }
            }
            Msg::Chat { text } => events.push(NetEvent::Chat(sanitize_chat(&text))),
            Msg::System { text } => events.push(NetEvent::System {
                text: sanitize_chat(&text),
            }),
            Msg::Name { id, name, skin } => {
                events.push(NetEvent::Name {
                    id,
                    name: sanitize_name(&name),
                });
                events.push(NetEvent::PlayerSkin { id, skin });
            }
            Msg::Skin { id, skin } => events.push(NetEvent::PlayerSkin { id, skin }),
            Msg::Leave { id } => events.push(NetEvent::Leave { id }),
            // Bu oyunda olmayan (eksik mod) esya gosterilemez: atlanir
            Msg::ItemSpawn { eid, id, count, pos, vel, delay } => {
                if known_item(id) && (1..=MAX_DROP_COUNT).contains(&count) && valid_position(pos) {
                    events.push(NetEvent::ItemSpawn {
                        eid,
                        id,
                        count,
                        pos,
                        vel: clamp_velocity(vel),
                        delay: clamp_pickup_delay(delay),
                    });
                }
            }
            Msg::ItemRemove { eid } => events.push(NetEvent::ItemRemove { eid }),
            Msg::PickupGranted { eid, id, count } => {
                if known_item(id) && (1..=MAX_DROP_COUNT).contains(&count) {
                    events.push(NetEvent::PickupGranted { eid, id, count });
                }
            }
            Msg::Disconnect { reason } => {
                let reason = sanitize_chat(&reason);
                let reason = if reason.is_empty() {
                    HOST_CLOSED_TEXT.to_string()
                } else {
                    reason
                };
                self.close(reason, events);
            }
            Msg::Heartbeat => {}
            Msg::Facing(list) => events.push(NetEvent::Facing(sanitize_facings(list))),
            Msg::Chest { pos, slots } if crate::protocol::valid_block_y(pos.1) => {
                let slots = crate::protocol::sanitize_chest(slots, crate::survival::known_item);
                events.push(NetEvent::Chest { pos, slots });
            }
            Msg::Corpse(c) => events.extend(sanitize_corpse(c, known_item).map(NetEvent::Corpse)),
            Msg::CorpseSlots { id, slots } => {
                let slots = sanitize_slots(slots, CORPSE_SLOT_COUNT, known_item);
                events.push(NetEvent::CorpseSlots { id, slots });
            }
            Msg::Time { hour, day } => {
                if valid_clock(hour) {
                    events.push(NetEvent::Time { hour, day });
                }
            }
            // Hasar PVP_DAMAGE ile sinirli (bozuk sayi tek vurusta oldurmesin)
            Msg::Hurt { amount, from, dir } => events.push(NetEvent::Hurt {
                amount: amount.clamp(1, PVP_DAMAGE),
                from,
                dir: sanitize_knockback(dir),
            }),
            Msg::Pvp { on } => events.push(NetEvent::Pvp { on }),
            // Hayvanlar: bozuk kayitlar atilir, liste kirpilir
            Msg::Mobs(list) => events.push(NetEvent::Mobs(sanitize_mob_snaps(list))),
            // Ses: boyutu / basligi bozuk kare ve kendi sesimiz atilir
            Msg::Voice { id, seq, data } if id != self.id && valid_voice_frame(&data) => {
                events.push(NetEvent::Voice { id, seq, data });
            }
            // Istemciye gelmemesi gerekenler (Hello, Died, istekler): yok say
            _ => {}
        }
    }
}
