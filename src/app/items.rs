//! Yere esya birakma (spawn_drop) ve yerdeki esyalarin her kare islenmesi.
use super::*;
use crate::falling::TreeEvent;
use crate::sound::Sound;

/// Yere esya birakabilen ag oturumu (testte sahtesi kullanilir)
pub trait ItemSink {
    fn spawn_item(&mut self, id: u8, count: u32, pos: [f32; 3], vel: [f32; 3], delay: f32) -> Option<u64>;
}

impl ItemSink for MultiplayerSession {
    fn spawn_item(&mut self, id: u8, count: u32, pos: [f32; 3], vel: [f32; 3], delay: f32) -> Option<u64> {
        MultiplayerSession::spawn_item(self, id, count, pos, vel, delay)
    }
}

/// Q ile atilan esyanin hizi (blok / sn): bakis yonunde, biraz yukari
/// (Minecraft'taki gibi: 0.3 blok / tik ileri, 0.1 yukari)
const THROW_SPEED: f32 = 6.0;
const THROW_UP: f32 = 2.0;
/// Atilan esya bu kadar sn toplanamaz (atan hemen geri almasin; agda herkes icin)
pub const THROW_PICKUP_DELAY: f32 = 1.5;
/// Q basili tutulunca: ilk tekrardan once bekleme ve tekrar araligi (sn).
/// 8 / sn: host'un esya atma siniri (20 birden, 10 / sn) asla asilmaz.
pub const DROP_REPEAT_DELAY: f32 = 0.4;
pub const DROP_REPEAT_INTERVAL: f32 = 0.125;

/// Gozden ileri atilan esyanin dogdugu yer ve hizi
pub fn throw_from(eye: Vec3, front: Vec3) -> (Vec3, Vec3) {
    let dir = front.normalize_or_zero();
    (eye - vec3(0.0, 0.3, 0.0) + dir * 0.3, dir * THROW_SPEED + vec3(0.0, THROW_UP, 0.0))
}

/// Belirli hizla yere esya birak (Q ile atma, envanterden disari surukleme).
/// spawn_drop ile ayni yol: tek oyunculu yerel, cok oyunculu ag.
pub fn spawn_drop_with_velocity<S: ItemSink>(
    dropped: &mut DroppedItems,
    session: Option<&mut S>,
    at: Vec3,
    vel: Vec3,
    id: u8,
    count: u32,
    delay: f32,
) -> DropRoute {
    if count == 0 {
        return DropRoute::Local;
    }
    match session {
        Some(s) => {
            s.spawn_item(id, count, at.to_array(), vel.to_array(), delay);
            DropRoute::Network
        }
        None => {
            dropped.insert_local(at, vel, id, count, delay);
            DropRoute::Local
        }
    }
}

/// Yigini belirli hizla yere birakir; tek oyunculuda aletin asinmasi
/// korunur (agda esya mesajinda asinma yok: yeni alet olarak doner).
pub fn spawn_stack_with_velocity<S: ItemSink>(
    dropped: &mut DroppedItems,
    session: Option<&mut S>,
    at: Vec3,
    vel: Vec3,
    stack: Stack,
    delay: f32,
) -> DropRoute {
    match session {
        None if stack.count > 0 => {
            dropped.insert_local_stack(at, vel, stack, delay);
            DropRoute::Local
        }
        session => spawn_drop_with_velocity(dropped, session, at, vel, stack.id, stack.count, delay),
    }
}

/// `spawn_drop` esyayi nereye gonderdi
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropRoute {
    /// Tek oyunculu: hemen yerel olarak dogdu
    Local,
    /// Cok oyunculu: host'a gitti; esya herkeste (bizde de) ItemSpawn ile dogar
    Network,
}

/// Yere esya birakmanin TEK yolu (blok kirma, olum, firin, mod, envantere
/// sigmayan esyalar...). Tek oyunculu: esya hemen yerel olarak dogar.
/// Cok oyunculu (host ve istemci): yerelde HIC yaratilmaz, sadece aga gider;
/// varlik `NetEvent::ItemSpawn` gelince yaratilir (herkes ayni esyayi gorur).
/// `spread`: yanlara sicrama, `delay`: toplanamama suresi (agda host
/// MIN..MAX_PICKUP_DELAY'e kirpar).
pub fn spawn_drop<S: ItemSink>(
    dropped: &mut DroppedItems,
    session: Option<&mut S>,
    at: Vec3,
    id: u8,
    count: u32,
    spread: f32,
    delay: f32,
) -> DropRoute {
    if count == 0 {
        return DropRoute::Local;
    }
    let vel = dropped.roll_velocity(spread);
    spawn_drop_with_velocity(dropped, session, at, vel, id, count, delay)
}

impl App {
    /// Devrilen agactan dusen esya
    pub(super) fn drop_felled(&mut self, at: Vec3, id: u8, count: u32) {
        let g = &mut self.game;
        if g.god_mode {
            return;
        }
        // Host esyayi yalniz oyuncunun eriminde kabul eder
        let at = if self.net.session.is_some() { g.player.pos + (at - g.player.pos).clamp_length_max(protocol::MAX_DROP_DISTANCE - 2.5) } else { at };
        spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, id, count, 1.5, 0.4);
    }

    /// Yerdeki esyalar (fizik ve toplama) ve parcaciklar
    pub(super) fn tick_items(&mut self, f: &Frame) {
        if !self.world_ticking(f) {
            return;
        }
        let g = &mut self.game;
        g.particles.update(&g.world, f.dt);
        // Devrilen agaclar: sesleri, parcaciklari ve (kesen oyuncuda) kutukleri
        let dust = self.settings.particles.then_some(&mut g.particles);
        let events = g.falling.update(&g.world, f.dt, dust);
        let ear = g.player.pos;
        for e in events {
            match e {
                TreeEvent::Creak(at) => self.block_sounds.play(Sound::Creak, at.distance(ear)),
                TreeEvent::Rustle(at) => self.block_sounds.play(Sound::Leaves, at.distance(ear)),
                TreeEvent::Crash(at) => self.block_sounds.play(Sound::Crash, at.distance(ear)),
                TreeEvent::Drop(at, id, count) => self.drop_felled(at, id, count),
            }
        }
        let g = &mut self.game;
        let mut requests = Vec::new();
        if g.dropped.update(&g.world, f.dt, g.player.pos, !g.health.dead, &mut g.inventory, &mut requests) {
            g.name_timer = g.name_timer.max(1.2);
        }
        // Ag esyalari: toplama host'a sorulur; esya PickupGranted gelince
        // envantere girer (net.rs). Iki oyuncu ayni esyayi alamaz.
        if let Some(session) = self.net.session.as_mut() {
            for eid in requests {
                session.request_pickup(eid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sahte ag oturumu: gonderilen esya isteklerini biriktirir
    #[derive(Default)]
    struct FakeSink {
        sent: Vec<(u8, u32, [f32; 3])>,
    }

    impl ItemSink for FakeSink {
        fn spawn_item(&mut self, id: u8, count: u32, pos: [f32; 3], _vel: [f32; 3], _delay: f32) -> Option<u64> {
            self.sent.push((id, count, pos));
            None
        }
    }

    #[test]
    fn single_player_drop_spawns_locally() {
        let mut dropped = DroppedItems::new();
        let route = spawn_drop::<FakeSink>(&mut dropped, None, vec3(1.0, 5.0, 2.0), STONE, 3, 2.0, 0.4);
        assert_eq!(route, DropRoute::Local);
        assert_eq!(dropped.items.len(), 1);
        let item = &dropped.items[0];
        assert_eq!((item.id, item.count, item.eid), (STONE, 3, None));
        assert!(item.pickup_delay > 0.0);
    }

    #[test]
    fn multiplayer_drop_goes_to_network_only() {
        let mut dropped = DroppedItems::new();
        let mut sink = FakeSink::default();
        let route = spawn_drop(&mut dropped, Some(&mut sink), vec3(1.0, 5.0, 2.0), WOOD, 4, 2.0, 0.4);
        assert_eq!(route, DropRoute::Network);
        assert!(dropped.items.is_empty(), "esya ItemSpawn gelmeden yerelde dogmamali");
        assert_eq!(sink.sent, vec![(WOOD, 4, [1.0, 5.0, 2.0])]);
        // 0 adet hic gonderilmez
        spawn_drop(&mut dropped, Some(&mut sink), Vec3::ZERO, WOOD, 0, 2.0, 0.4);
        assert_eq!(sink.sent.len(), 1);
    }

    #[test]
    fn death_drop_scatters_whole_inventory_single_player() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(STONE, 10), 0);
        assert_eq!(inv.add(WOOD, 3), 0);
        inv.cursor = Some(Stack::new(DIRT, 2));
        let mut dropped = DroppedItems::new();
        for s in inv.drain_all() {
            spawn_drop::<FakeSink>(&mut dropped, None, vec3(1.0, 5.0, 2.0), s.id, s.count, 6.0, 2.0);
        }
        let total = |id: u8| dropped.items.iter().filter(|d| d.id == id).map(|d| d.count).sum::<u32>();
        assert_eq!((total(STONE), total(WOOD), total(DIRT)), (10, 3, 2));
        assert!(dropped.items.iter().all(|d| d.pickup_delay > 0.0), "hemen geri toplanmasin");
    }
}
