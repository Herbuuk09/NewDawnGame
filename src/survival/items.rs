// Yere dusen esyalar: fizik, toplama ve cizim.
use super::{Inventory, Stack};
use crate::sight::{sight_id, Seen};
use crate::world::{cell_of, is_solid, solid_top, World};
use macroquad::prelude::*;
use std::collections::HashMap;

// ---------------------------------------------------------------- yerdeki esyalar
const ITEM_HALF: f32 = 0.125;
const MAX_ITEMS: usize = 600;
/// Yuzen esyanin suyun altinda kalan payi
const SUBMERGED: f32 = 0.6;
/// Ag esyasinin akintiyla gidebilecegi yol (blok). Sunucu toplama uzakligini
/// kendi bildigi yerden olcer (protocol::MAX_PICKUP_DISTANCE, 6 blok).
const DRIFT_MAX: f32 = 4.0;
/// Ag esyasi atilinca da en cok bu kadar uzaga gider (ucurumdan atilan esya)
const THROW_MAX: f32 = 5.0;

/// Ag esyasi: toplama istegine bu kadar sn cevap gelmezse yeniden istenir
pub const PICKUP_RETRY_SECS: f32 = 1.0;

pub struct DroppedItem {
    pub pos: Vec3,
    pub vel: Vec3,
    pub id: u8,
    pub count: u32,
    /// Aletin asinmasi (tek oyunculu; ag esyasinda 0)
    pub wear: u16,
    pub age: f32,
    pub pickup_delay: f32,
    /// Cok oyunculu: host'un verdigi esya numarasi. None = tek oyunculu
    /// (yerel) esya, dogrudan toplanir.
    pub eid: Option<u64>,
    /// Dogdugu yer: ag esyasi akintiyla buradan DRIFT_MAX'tan fazla uzaklasmaz
    from: Vec3,
    /// Suda yuzuyor mu
    afloat: bool,
    /// Ag esyasi: toplama istegi gonderileli kac sn oldu (None = istenmedi)
    pending: Option<f32>,
}

/// Ag esyasi icin toplama istegi simdi gonderilmeli mi? (hic istenmedi ya da
/// son istege PICKUP_RETRY_SECS icinde cevap gelmedi). Evet ise sayac sifirlanir.
fn pickup_request_due(pending: &mut Option<f32>) -> bool {
    if pending.is_none_or(|t| t >= PICKUP_RETRY_SECS) {
        *pending = Some(0.0);
        true
    } else {
        false
    }
}

pub struct DroppedItems {
    pub items: Vec<DroppedItem>,
    /// Bu karede suya dusenler: yer ve carpma kuvveti 0..1 (halka cikarir)
    pub splashes: Vec<(Vec3, f32)>,
    seed: u32,
}

impl DroppedItems {
    pub fn new() -> DroppedItems {
        DroppedItems {
            items: Vec::new(),
            splashes: Vec::new(),
            seed: 0x9E37_79B9,
        }
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Dusen esyanin kucuk sicramasi (yanlara `spread` kadar rastgele).
    /// Esyayi yaratmaz: bkz. app::spawn_drop (tek oyunculu yerel, cok
    /// oyunculu ag uzerinden).
    pub fn roll_velocity(&mut self, spread: f32) -> Vec3 {
        let vx = (self.rand() - 0.5) * spread;
        let vz = (self.rand() - 0.5) * spread;
        let vy = 2.5 + self.rand() * 1.5;
        vec3(vx, vy, vz)
    }

    fn push(&mut self, item: DroppedItem) {
        if self.items.len() >= MAX_ITEMS {
            self.items.remove(0);
        }
        self.items.push(item);
    }

    /// Tek oyunculu esya: hemen dogar, dogrudan toplanir
    pub fn insert_local(&mut self, at: Vec3, vel: Vec3, id: u8, count: u32, delay: f32) {
        self.insert_local_stack(at, vel, Stack::new(id, count), delay);
    }

    /// Tek oyunculu yigin (aletin asinmasi korunur)
    pub fn insert_local_stack(&mut self, at: Vec3, vel: Vec3, stack: Stack, delay: f32) {
        self.push(DroppedItem {
            pos: at,
            from: at,
            afloat: false,
            vel,
            id: stack.id,
            count: stack.count,
            wear: stack.wear,
            age: 0.0,
            pickup_delay: delay,
            eid: None,
            pending: None,
        });
    }

    /// Kayit icin yerdeki butun esyalar (konum, id, adet; JSON). Oyundan
    /// cikinca yerdeki esyalar kaybolmasin.
    pub fn save_bytes(&self) -> Vec<u8> {
        let list: Vec<([f32; 3], u8, u32)> = self
            .items
            .iter()
            .filter(|i| i.count > 0)
            .map(|i| (i.pos.to_array(), i.id, Stack { id: i.id, count: i.count, wear: i.wear }.saved_count()))
            .collect();
        serde_json::to_vec(&list).unwrap_or_default()
    }

    /// Kayittan yerdeki esyalari geri koyar (bozuk / gecersiz kayit atlanir)
    pub fn load_saved(&mut self, bytes: &[u8]) {
        let list: Vec<([f32; 3], u8, u32)> = serde_json::from_slice(bytes).unwrap_or_default();
        for (p, id, saved) in list {
            let stack = Stack::from_saved_count(id, saved);
            if stack.count > 0 && p.iter().all(|v| v.is_finite()) {
                self.insert_local_stack(Vec3::from(p), Vec3::ZERO, stack, 0.0);
            }
        }
    }

    /// Ag esyasi (NetEvent::ItemSpawn). Ayni eid zaten varsa yok sayilir.
    /// `delay`: toplanamama suresi (host'un kirptigi, MIN..MAX_PICKUP_DELAY).
    pub fn insert_networked(&mut self, eid: u64, at: Vec3, vel: Vec3, id: u8, count: u32, delay: f32) {
        if self.items.iter().any(|i| i.eid == Some(eid)) {
            return;
        }
        self.push(DroppedItem {
            pos: at,
            from: at,
            afloat: false,
            vel,
            id,
            count,
            wear: 0,
            age: 0.0,
            pickup_delay: delay,
            eid: Some(eid),
            pending: None,
        });
    }

    /// Ag esyasini sil (ItemRemove / PickupGranted). Vardiysa true.
    pub fn remove_eid(&mut self, eid: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.eid != Some(eid));
        self.items.len() != before
    }

    /// Paylasim bitti (host tek oyunculu devam ediyor): ag esyalari yerel olur
    pub fn forget_network_ids(&mut self) {
        for item in self.items.iter_mut() {
            item.eid = None;
            item.pending = None;
        }
    }

    /// Paylasim basliyor: yerel esyalar yerden alinir (host'un ag kaydina
    /// yeniden atilmak uzere: boylece herkes gorur). (konum, id, adet)
    pub fn take_local(&mut self) -> Vec<(Vec3, u8, u32)> {
        let mut out = Vec::new();
        self.items.retain(|i| {
            if i.eid.is_none() {
                out.push((i.pos, i.id, i.count));
                false
            } else {
                true
            }
        });
        out
    }

    /// Ag esyalarinin yerel fizikle bulunan konumlari (host bunlari bildirir)
    pub fn networked_positions(&self) -> impl Iterator<Item = (u64, Vec3)> + '_ {
        self.items.iter().filter_map(|i| i.eid.map(|e| (e, i.pos)))
    }

    /// Fizik + toplama. Yerel esya dogrudan envantere girer (bir sey
    /// toplandiysa true doner). Ag esyasi envantere GIRMEZ: eid'i
    /// `pickup_requests`'e yazilir (istek basina bir kez, cevapsiz kalirsa
    /// PICKUP_RETRY_SECS sonra tekrar); esya PickupGranted gelince eklenir.
    pub fn update(
        &mut self,
        world: &World,
        dt: f32,
        player_feet: Vec3,
        alive: bool,
        inventory: &mut Inventory,
        pickup_requests: &mut Vec<u64>,
    ) -> bool {
        let mut picked_any = false;
        let player_center = player_feet + vec3(0.0, 0.9, 0.0);
        for item in self.items.iter_mut() {
            item.age += dt;
            item.pickup_delay = (item.pickup_delay - dt).max(0.0);
            if let Some(t) = item.pending.as_mut() {
                *t += dt;
            }

            // Yuklenmemis chunk tas sayilir: esya orada durur. Yoksa host'ta
            // her karede yukari itilir, toplamak isteyen istemci uzak sanilir
            let c = cell_of(item.pos);
            if !world.is_full(c.0.div_euclid(16), c.2.div_euclid(16)) {
                continue;
            }

            // Blogun icinde kaldiysa (ustune blok kondu) yukari it
            if let Some(top) = solid_top(world, item.pos) {
                item.pos.y = top + ITEM_HALF + 0.01;
                item.vel = Vec3::ZERO;
            }
            // Suyun kaldirma kuvveti: batan pay kadar iter; SUBMERGED'de
            // agirligi dengeler, esya yuzeyde dalgayla inip kalkar
            let surface = world.water_surface(item.pos).or_else(|| world.water_surface(item.pos - vec3(0.0, ITEM_HALF, 0.0)));
            if let Some(surface) = surface {
                if !item.afloat && item.vel.y < -1.0 {
                    self.splashes.push((item.pos, item.vel.y * -0.12));
                }
                let step = dt.min(0.05);
                let under = ((surface - item.pos.y + ITEM_HALF) / (2.0 * ITEM_HALF)).clamp(0.0, 1.0);
                item.vel.y = (item.vel.y + 20.0 * (under / SUBMERGED - 1.0) * step) * (-5.0 * step).exp();
                let mut flow = world.flow_at(vec3(item.pos.x, surface - 0.5, item.pos.z));
                if item.eid.is_some() {
                    let away = vec3(item.pos.x - item.from.x, 0.0, item.pos.z - item.from.z);
                    if away.dot(flow) > 0.0 {
                        flow *= (1.0 - away.length() / DRIFT_MAX).max(0.0);
                    }
                }
                let follow = 1.0 - (-3.0 * dt).exp();
                item.vel.x += (flow.x - item.vel.x) * follow;
                item.vel.z += (flow.z - item.vel.z) * follow;
            } else {
                item.vel.y -= 20.0 * dt;
            }
            item.afloat = surface.is_some();

            // Toplanabilir esya oyuncuya dogru cekilir
            let to_player = player_center - item.pos;
            let dist = to_player.length();
            let attract = alive
                && item.pickup_delay <= 0.0
                && dist < 2.2
                && inventory.can_accept(item.id);
            if attract && dist > 0.01 {
                item.pos += to_player / dist * (6.0 * dt).min(dist);
            }

            if item.eid.is_some() {
                let away = vec2(item.pos.x - item.from.x, item.pos.z - item.from.z);
                if away.length() > THROW_MAX && away.dot(vec2(item.vel.x, item.vel.z)) > 0.0 {
                    (item.vel.x, item.vel.z) = (0.0, 0.0);
                }
            }
            // X / Z
            for axis in [0usize, 2] {
                let mut np = item.pos;
                np[axis] += item.vel[axis] * dt;
                if solid_top(world, np).is_some() {
                    item.vel[axis] = 0.0;
                } else {
                    item.pos = np;
                }
            }
            // Y
            let mut np = item.pos;
            np.y += item.vel.y * dt;
            let floor = solid_top(world, np - vec3(0.0, ITEM_HALF, 0.0)).filter(|_| item.vel.y < 0.0);
            if let Some(top) = floor {
                item.pos.y = top + ITEM_HALF;
                item.vel = Vec3::ZERO; // yere degince kaymaz
            } else if item.afloat && item.vel.y > 0.0 && {
                let above = cell_of(np + vec3(0.0, ITEM_HALF, 0.0));
                is_solid(world.get(above.0, above.1, above.2))
            } {
                item.vel.y = 0.0; // ustu kapali suda tavana dayanir
            } else {
                item.pos = np;
            }

            if attract && dist < 1.0 {
                if let Some(eid) = item.eid {
                    if pickup_request_due(&mut item.pending) {
                        pickup_requests.push(eid);
                    }
                    continue;
                }
                let stack = Stack { id: item.id, count: item.count, wear: item.wear };
                let left = inventory.add_stack(stack).map_or(0, |s| s.count);
                if left < item.count {
                    picked_any = true;
                }
                item.count = left;
            }
        }
        self.items
            .retain(|i| i.count > 0 && i.age < crate::tuning::get().item_lifetime && i.pos.y > -40.0);
        picked_any
    }

    /// `eye`: bakilan yer; golge haritasinda None
    pub(crate) fn draw(&self, textures: &HashMap<(u8, u8), Texture2D>, camera: Vec3, eye: Option<Vec3>, time: f32, tint: &dyn Fn(Vec3) -> Color, seen: Seen) {
        // Butun esyalar tek biriktiricide: doku basina tek cizim (bkz. CubeBatch)
        let mut batch = crate::character::CubeBatch::new();
        let mut fire = crate::character::CubeBatch::new();
        for (i, item) in self.items.iter().enumerate() {
            if !seen(sight_id(3, i as u64), item.pos - 0.3, item.pos + 0.4) {
                continue;
            }
            let tex = crate::character::block_cube_textures(textures, item.id);
            let bob = ((time * 2.5 + i as f32 * 0.7).sin() * 0.5 + 0.5) * 0.12;
            // Sudaki esyayi dalga oynatir
            let bob = if item.afloat { 0.0 } else { bob };
            let angle = time * 1.6 + i as f32 * 1.3;
            let center = item.pos + vec3(0.0, bob, 0.0);
            let copies = if item.count > 16 { 3 } else if item.count > 1 { 2 } else { 1 };
            let m = Mat4::from_rotation_translation(Quat::from_rotation_y(angle), center);
            crate::character::set_light_tint(tint(item.pos));
            let near = crate::item_models::level_at(item.pos.distance(camera));
            for k in 0..copies {
                let off = vec3(k as f32 * 0.07, k as f32 * 0.06, k as f32 * -0.05);
                // Alttaki kopyalar biraz daha kaba
                let level = (near + usize::from(k > 0)).min(2);
                let place = m * Mat4::from_translation(off) * crate::character::lying_item(item.id);
                if crate::character::add_item(&mut batch, &place, item.id, level, eye) {
                    // Suya dusen mesale soner
                    if !item.afloat {
                        crate::character::add_item_flame(&mut fire, &place, item.id, level);
                    }
                    continue;
                }
                let size = Vec3::splat(ITEM_HALF * 2.0);
                match tex {
                    // Her yuz kendi dokusuyla, dunyadaki gibi (bkz. draw_block_cube_faces)
                    Some(t) => batch.block_cube(&m, off, size, t, WHITE),
                    None => batch.color_cube(&m, off, size, crate::world::face_color(item.id, 1, 1.0, 1.0)),
                }
            }
        }
        batch.flush();
        crate::render::flush_flames(&mut fire);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{STONE, WOOD};

    /// 5 blok derin havuz (yuzey y = 14.4)
    fn pool() -> World {
        let mut world = World::new(0);
        world.accept_generated(0, 0, vec![crate::AIR; crate::world::gen_chunk_data(0, 0, 0.into()).blocks.len()]);
        for x in 0..16 {
            for z in 0..16 {
                world.set(x, 9, z, STONE);
                (10..15).for_each(|y| world.set(x, y, z, crate::WATER));
            }
        }
        world
    }

    /// Dipten de birakilsa, yukaridan da dusse: esya yuzeyde, bir kismi suda durur
    #[test]
    fn items_float_partly_submerged() {
        let world = pool();
        for (y, id) in [(10.2, STONE), (20.0, WOOD), (12.0, crate::IRON_INGOT)] {
            let mut dropped = DroppedItems::new();
            dropped.insert_local(vec3(8.0, y, 8.0), Vec3::ZERO, id, 1, 99.0);
            for _ in 0..600 {
                dropped.update(&world, 1.0 / 60.0, vec3(0.0, 300.0, 0.0), true, &mut Inventory::new(), &mut Vec::new());
            }
            let p = dropped.items[0].pos;
            let surface = world.water_surface(p).unwrap();
            let under = (surface - (p.y - ITEM_HALF)) / (2.0 * ITEM_HALF);
            assert!((under - SUBMERGED).abs() < 0.08, "{under}");
            assert_eq!(dropped.splashes.len(), usize::from(y > 15.0));
        }
        // Tavana dayali suda tavanin altinda kalir
        let mut covered = pool();
        covered.set(8, 15, 8, STONE);
        let mut dropped = DroppedItems::new();
        dropped.insert_local(vec3(8.0, 11.0, 8.0), Vec3::ZERO, STONE, 1, 99.0);
        for _ in 0..600 {
            dropped.update(&covered, 0.05, vec3(0.0, 300.0, 0.0), true, &mut Inventory::new(), &mut Vec::new());
        }
        assert!((14.0..14.5).contains(&dropped.items[0].pos.y), "{}", dropped.items[0].pos.y);
    }

    /// Ag esyasi: yakindaki esya icin tek istek, cevap gelmezse ~1 sn sonra tekrar
    #[test]
    fn networked_pickup_requests_once_then_retries() {
        let world = pool();
        let mut dropped = DroppedItems::new();
        let mut inv = Inventory::new();
        let feet = vec3(8.0, crate::CH as f32 + 100.0, 8.0);
        let at = feet + vec3(0.0, 0.9, 0.0);
        dropped.insert_networked(7, at, Vec3::ZERO, STONE, 3, 0.5);
        dropped.insert_networked(7, at, Vec3::ZERO, STONE, 3, 0.5); // ayni eid ikinci kez gelmez
        assert_eq!(dropped.items.len(), 1);
        let step = |dropped: &mut DroppedItems, inv: &mut Inventory, secs: f32| {
            let mut requests = Vec::new();
            let mut t = 0.0;
            while t < secs {
                // Oyuncu esyanin ustunde kalsin (yercekimi esyayi asagi ceker)
                let feet = dropped.items.first().map_or(feet, |i| i.pos - vec3(0.0, 0.9, 0.0));
                assert!(!dropped.update(&world, 0.05, feet, true, inv, &mut requests));
                t += 0.05;
            }
            requests
        };
        // gecikme (0.5 sn) + istek
        assert_eq!(step(&mut dropped, &mut inv, 0.6), vec![7], "bekleyen esya icin tek istek");
        assert_eq!(inv.count_of(STONE), 0, "ag esyasi envantere kendiliginden girmez");
        assert!(step(&mut dropped, &mut inv, 0.5).is_empty(), "cevap beklenirken tekrar sorulmaz");
        assert_eq!(step(&mut dropped, &mut inv, 0.6), vec![7], "cevap gelmeyince yeniden istenir");
        assert!(dropped.remove_eid(7));
        assert!(!dropped.remove_eid(7));
        assert!(dropped.items.is_empty());
    }

    /// Host'un yuklemedigi yerde esya kimildamaz: toplama uzakligi dogru olculur
    #[test]
    fn items_wait_where_the_world_is_not_loaded() {
        let mut dropped = DroppedItems::new();
        let at = vec3(3.0, 30.0, 4.0);
        dropped.insert_networked(1, at, vec3(2.0, 3.0, 0.0), STONE, 1, 0.5);
        for _ in 0..100 {
            dropped.update(&World::new(0), 0.05, vec3(0.0, 300.0, 0.0), true, &mut Inventory::new(), &mut Vec::new());
        }
        assert_eq!(dropped.items[0].pos, at);
    }

    #[test]
    fn hosting_moves_local_items_and_stopping_forgets_ids() {
        let mut dropped = DroppedItems::new();
        dropped.insert_local(vec3(1.0, 2.0, 3.0), Vec3::ZERO, STONE, 4, 0.0);
        dropped.insert_networked(9, Vec3::ZERO, Vec3::ZERO, WOOD, 1, 0.5);
        assert_eq!(dropped.take_local(), vec![(vec3(1.0, 2.0, 3.0), STONE, 4)]);
        // Kayit: yerdeki esyalar geri gelir
        let mut a = DroppedItems::new();
        a.insert_local(vec3(1.0, 2.0, 3.0), Vec3::ZERO, STONE, 7, 1.0);
        let mut b = DroppedItems::new();
        b.load_saved(&a.save_bytes());
        b.load_saved(b"bozuk");
        assert_eq!(b.take_local(), vec![(vec3(1.0, 2.0, 3.0), STONE, 7)]);
        assert_eq!(dropped.items.len(), 1);
        assert_eq!(dropped.networked_positions().count(), 1);
        dropped.forget_network_ids();
        assert!(dropped.items.iter().all(|i| i.eid.is_none()));
        assert_eq!(dropped.networked_positions().count(), 0);
    }

    #[test]
    fn pickup_request_due_waits_for_retry() {
        let mut pending = None;
        assert!(pickup_request_due(&mut pending));
        assert_eq!(pending, Some(0.0));
        assert!(!pickup_request_due(&mut pending));
        pending = Some(PICKUP_RETRY_SECS - 0.01);
        assert!(!pickup_request_due(&mut pending));
        pending = Some(PICKUP_RETRY_SECS);
        assert!(pickup_request_due(&mut pending));
        assert_eq!(pending, Some(0.0));
    }

    #[test]
    fn local_items_still_picked_up_directly() {
        let world = pool();
        let mut dropped = DroppedItems::new();
        let mut inv = Inventory::new();
        let feet = vec3(8.0, crate::CH as f32 + 100.0, 8.0);
        let vel = Vec3::ZERO;
        dropped.insert_local(feet + vec3(0.0, 0.9, 0.0), vel, STONE, 2, 0.0);
        let mut requests = Vec::new();
        let mut picked = false;
        for _ in 0..10 {
            let feet = dropped.items.first().map_or(feet, |i| i.pos - vec3(0.0, 0.9, 0.0));
            picked |= dropped.update(&world, 0.05, feet, true, &mut inv, &mut requests);
        }
        assert!(picked && requests.is_empty());
        assert_eq!(inv.count_of(STONE), 2);
        assert!(dropped.items.is_empty());
    }
}
