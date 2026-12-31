//! Olen oyuncunun cesedi: esyalari icinde kalir, bir oyun gunu sonra iskelete
//! doner. Sandik gibi acilir (E); iskelet acilmaz, bir gun sonra icindekilerle tozlasir.
use super::{Chest, Stack};
use crate::character::{Pose, Ragdoll};
use crate::protocol::{corpse_to_evict, new_corpse_id, CorpseData, SkinData, CORPSE_GONE_SECS, CORPSE_SKELETON_SECS, CORPSE_SLOT_COUNT};
use crate::world::{cell_of, solid_top, World, REACH};
use macroquad::prelude::*;

/// Ayakta durumdan yere serilme suresi (sn)
const FALL_OVER_SECS: f32 = 0.6;
/// Kemiklerin tozlasip dagilma suresi (sn)
const CRUMBLE_SECS: f32 = 6.0;
/// Yatan govdenin ortasindan uclarina ve kalinliginin yarisi (blok)
const HALF_LEN: f32 = 0.75;
const RADIUS: f32 = 0.38;
/// Acmak icin oyuncuyla govde arasinda en cok bu kadar bosluk (blok)
const OPEN_GAP: f32 = 1.0;

pub struct Corpse {
    pub id: u64,
    /// Yatan govdenin ortasi (yerde)
    pub pos: Vec3,
    pub yaw: f32,
    pub name: String,
    pub skin: SkinData,
    pub age: f32,
    pub chest: Chest,
    fall_speed: f32,
    /// Yigilan govde (bkz. `go_limp`) ve olum anindaki ayak yeri, durus, hiz
    pub doll: Option<Ragdoll>,
    pub start: Option<(Vec3, Pose, Vec3)>,
    /// Suyun altinda mi (kemikler yosun tutar)
    under_water: bool,
}

impl Corpse {
    /// Yeni olen oyuncu. Sigmayan yiginlar (envanter + eldeki + uretim
    /// izgarasi) ikinci deger olarak doner.
    pub fn new(pos: Vec3, yaw: f32, name: &str, skin: SkinData, stacks: Vec<Stack>) -> (Corpse, Vec<Stack>) {
        let mut chest = Chest::sized(CORPSE_SLOT_COUNT);
        let rest = stacks.into_iter().filter_map(|s| chest.insert(s)).collect();
        let corpse = Corpse { id: new_corpse_id(), pos, yaw, name: name.to_string(), skin, age: 0.0, chest, fall_speed: 0.0, doll: None, start: None, under_water: false };
        (corpse, rest)
    }

    pub fn from_data(d: CorpseData) -> Corpse {
        Corpse {
            id: d.id,
            pos: Vec3::from_array(d.pos),
            yaw: d.yaw,
            name: d.name,
            skin: d.skin,
            age: d.age,
            chest: Chest::from_net_sized(&d.slots, CORPSE_SLOT_COUNT),
            fall_speed: 0.0,
            doll: None,
            start: None,
            under_water: false,
        }
    }

    pub fn to_data(&self) -> CorpseData {
        CorpseData {
            id: self.id,
            pos: self.pos.to_array(),
            yaw: self.yaw,
            name: self.name.clone(),
            skin: self.skin,
            age: self.age,
            slots: self.chest.to_net(),
        }
    }

    pub fn is_skeleton(&self) -> bool {
        self.age >= CORPSE_SKELETON_SECS
    }

    /// Su altindaki iskeletin yosunu (0 yok, 1 kapli): yok olana dek artar.
    /// Yasindan hesaplanir, kayda ve aga yazilmaz.
    pub fn moss(&self) -> f32 {
        if !self.under_water {
            return 0.0;
        }
        // Tozlasmaya baslarken tamam
        let secs = CORPSE_GONE_SECS - CORPSE_SKELETON_SECS - CRUMBLE_SECS;
        ((self.age - CORPSE_SKELETON_SECS) / secs).clamp(0.0, 1.0)
    }

    /// Tozlasma (0 saglam, 1 dagildi)
    pub fn crumble(&self) -> f32 {
        ((self.age - CORPSE_GONE_SECS) / CRUMBLE_SECS + 1.0).clamp(0.0, 1.0)
    }

    pub fn is_gone(&self) -> bool {
        self.age >= CORPSE_GONE_SECS
    }

    /// Govdenin uzerinde bir nokta (`along`: -1 ayak, 1 bas; `side`: -1..1)
    pub fn body_point(&self, along: f32, side: f32) -> Vec3 {
        let (sin, cos) = self.yaw.sin_cos();
        self.pos + vec3(cos, 0.0, sin) * (along * HALF_LEN) + vec3(-sin, 0.12, cos) * vec3(side * 0.25, 1.0, side * 0.25)
    }

    /// Yere serilme (0 ayakta, 1 yatiyor)
    pub fn fallen(&self) -> f32 {
        let t = (self.age / FALL_OVER_SECS).clamp(0.0, 1.0);
        t * t
    }

    /// Govdeyi gevsetir. Yeni olen, olum anindaki durusundan ve hiziyla yigilir;
    /// kayittan ya da agdan gelen eski ceset yattigi yere birakilir.
    pub fn go_limp(&mut self, world: &World) {
        if self.doll.is_some() || !ground_loaded(world, self.pos) {
            return;
        }
        let fresh = self.age < 1.0;
        if !fresh {
            self.pos.y = floor_under(world, self.pos);
        }
        let (feet, pose, speed) = self.start.take().filter(|_| fresh).unwrap_or_else(|| {
            let pose = Pose { body_yaw: self.yaw, lying: if fresh { 0.0 } else { 1.0 }, ..Default::default() };
            (self.pos, pose, Vec3::ZERO)
        });
        self.doll = Ragdoll::player(feet, &pose);
        if let Some(d) = self.doll.as_mut().filter(|_| fresh) {
            // Dururken olen one dogru yigilir
            let ahead = vec3(pose.body_yaw.cos(), 0.0, pose.body_yaw.sin());
            let speed = speed.clamp_length_max(8.0);
            d.throw(speed * 0.7, speed + ahead * 0.9);
        }
    }

    /// Yaslanma ve dusme (altindaki blok kazilirsa iner; ustune blok konursa
    /// blogun ustune cikar). Yuklenmemis chunk'ta yerinde bekler.
    pub fn tick(&mut self, world: &World, dt: f32) {
        self.age = (self.age + dt).min(CORPSE_GONE_SECS);
        if !ground_loaded(world, self.pos) {
            return;
        }
        let c = cell_of(self.pos);
        self.under_water = world.get(c.0, c.1, c.2) == crate::WATER;
        if let Some(d) = &mut self.doll {
            // Acilma ve nisan yeri govdeyi izler
            d.tick(world, dt);
            self.pos = d.ground_center();
            self.yaw = d.yaw().unwrap_or(self.yaw);
            return;
        }
        self.fall_speed = (self.fall_speed + 24.0 * dt).min(30.0);
        // Karede en fazla yarim blok: blok atlanmaz
        let y = self.pos.y - (self.fall_speed * dt).clamp(0.001, 0.5);
        if let Some(top) = solid_top(world, vec3(self.pos.x, y, self.pos.z)) {
            self.pos.y = top;
            self.fall_speed = 0.0;
        } else {
            self.pos.y = y;
        }
    }

    /// Oyuncu (`feet` ayaklari) cesedi acacak kadar yakin mi: govdenin en yakin
    /// yerine en cok OPEN_GAP kadar bosluk. `slack`: ek pay. Iskelet acilmaz.
    pub fn within_open_range(&self, feet: Vec3, slack: f32) -> bool {
        if self.is_skeleton() {
            return false;
        }
        let to = feet - self.pos;
        let along = vec2(self.yaw.cos(), self.yaw.sin());
        let to_flat = vec2(to.x, to.z);
        let off = to_flat - along * to_flat.dot(along).clamp(-HALF_LEN, HALF_LEN);
        off.length() <= RADIUS + crate::player::HALF_W + OPEN_GAP + slack && to.y.abs() <= 2.0 + slack
    }

    /// Bakilan ceset mi: isinin govdeye uzakligi (erim icindeyse)
    pub fn hit(&self, eye: Vec3, dir: Vec3) -> Option<f32> {
        let dir = dir.normalize_or_zero();
        let along = vec3(self.yaw.cos(), 0.0, self.yaw.sin());
        (0..=6)
            .filter_map(|i| {
                let p = self.pos + vec3(0.0, 0.22, 0.0) + along * HALF_LEN * (i as f32 / 3.0 - 1.0) - eye;
                let t = p.dot(dir);
                let off2 = p.length_squared() - t * t;
                let depth2 = RADIUS * RADIUS - off2;
                (depth2 >= 0.0 && t > 0.0).then(|| (t - depth2.sqrt()).max(0.0))
            })
            .filter(|t| *t <= REACH)
            .min_by(f32::total_cmp)
    }
}

/// Cesedin uzandigi butun chunk'larin bloklari bellekte mi. Bloklari olmayan
/// (yalnizca uzak goruntusu duran) chunk duvar sayilir: ceset onun tepesine
/// itilir, oyuncu yaklasinca gokten duserdi.
fn ground_loaded(world: &World, pos: Vec3) -> bool {
    let reach = HALF_LEN + 1.0;
    let (a, b) = (cell_of(pos - reach), cell_of(pos + reach));
    (a.0.div_euclid(16)..=b.0.div_euclid(16)).all(|cx| (a.2.div_euclid(16)..=b.2.div_euclid(16)).all(|cz| world.is_full(cx, cz)))
}

/// `pos`un altindaki zeminin yuksekligi: havada kalmis eski ceset dogrudan yerine iner
fn floor_under(world: &World, pos: Vec3) -> f32 {
    let x_z = |y: f32| vec3(pos.x, y, pos.z);
    let down = (0..).map(|i| pos.y - i as f32 * 0.5).take_while(|y| *y > 0.0);
    down.filter_map(|y| solid_top(world, x_z(y - 0.01))).next().unwrap_or(pos.y)
}

/// Listeye ekler (ayni numara varsa yerine gecer); liste doluysa eskisi gider
pub fn push_corpse(list: &mut Vec<Corpse>, corpse: Corpse) {
    if let Some(c) = list.iter_mut().find(|c| c.id == corpse.id) {
        *c = corpse;
        return;
    }
    if let Some(old) = corpse_to_evict(list.iter().map(|c| c.chest.is_empty())) {
        list.remove(old);
    }
    list.push(corpse);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IRON_PICKAXE, STONE};

    #[test]
    fn opens_only_from_one_block_away() {
        let (c, _) = Corpse::new(vec3(0.0, 20.5, 0.0), 0.0, "Ali", SkinData::default(), Vec::new());
        let near = |x: f32, y: f32, z: f32| c.within_open_range(vec3(x, 20.5 + y, z), 0.0);
        assert!(near(0.0, 0.0, 0.0) && near(0.0, 0.0, 1.5) && near(2.2, 0.0, 0.0) && near(0.0, 1.0, 1.0));
        assert!(!near(0.0, 0.0, 2.0) && !near(3.0, 0.0, 0.0) && !near(0.0, 3.0, 0.0));
        let bones = Corpse { age: CORPSE_SKELETON_SECS, ..c };
        assert!(!bones.within_open_range(bones.pos, 1.0), "iskelet acilmaz");
    }

    #[test]
    fn full_inventory_and_wear_survive_roundtrip() {
        let mut stacks = vec![Stack::new(STONE, 64); 37];
        stacks[0] = Stack { id: IRON_PICKAXE, count: 1, wear: 9 };
        let (c, rest) = Corpse::new(vec3(1.0, 20.5, 2.0), 0.4, "Ali", SkinData::default(), stacks);
        assert!(rest.is_empty());
        let back = Corpse::from_data(serde_json::from_slice(&serde_json::to_vec(&c.to_data()).unwrap()).unwrap());
        assert_eq!(back.to_data(), c.to_data());
        assert_eq!(back.chest.slots[0].unwrap().wear, 9);
        // Uretim izgarasi da doluysa sigmayan kaybolmaz
        let (_, rest) = Corpse::new(Vec3::ZERO, 0.0, "Ali", SkinData::default(), vec![Stack::new(STONE, 64); 43]);
        assert_eq!(rest.iter().map(|s| s.count).sum::<u32>(), 3 * 64);
    }

    #[test]
    fn rests_on_ground_follows_digging_and_turns_to_bones() {
        let mut world = World::new(3);
        let data = crate::world::gen_chunk_data(0, 0, 3.into());
        world.accept_generated(0, 0, data.blocks);
        for y in 0..200 {
            world.set(4, y, 4, if y <= 20 { STONE } else { crate::AIR });
        }
        let (mut c, _) = Corpse::new(vec3(4.0, 24.0, 4.0), 0.0, "Ali", SkinData::default(), vec![]);
        let run = |c: &mut Corpse, w: &World| (0..200).for_each(|_| c.tick(w, 0.02));
        run(&mut c, &world);
        assert_eq!(c.pos.y, 20.5);
        world.set(4, 20, 4, crate::AIR);
        run(&mut c, &world);
        assert_eq!(c.pos.y, 19.5, "altindaki kazilinca iner");
        assert!(!c.is_skeleton() && c.fallen() == 1.0);
        c.tick(&world, CORPSE_SKELETON_SECS);
        assert!(c.is_skeleton() && !c.is_gone() && c.crumble() == 0.0);
        // Bir gun daha: once tozlasir, sonra yok olur
        c.age = crate::protocol::CORPSE_GONE_SECS - 1.0;
        assert!((0.5..1.0).contains(&c.crumble()) && !c.is_gone());
        c.tick(&world, 2.0);
        assert!(c.is_gone() && c.crumble() == 1.0);
        // Yuklenmemis chunk'ta dusmez
        let (mut far, _) = Corpse::new(vec3(900.0, 50.0, 900.0), 0.0, "Ali", SkinData::default(), vec![]);
        run(&mut far, &world);
        assert_eq!(far.pos.y, 50.0);
    }

    /// Bloklari bosaltilan chunk duvar sayilir: ceset onun tepesine cikmaz;
    /// havada kalmis eski ceset de dusmeden yerine iner
    #[test]
    fn stays_on_the_ground_while_the_chunk_is_far() {
        let mut world = World::new(3);
        let data = crate::world::gen_chunk_data(0, 0, 3.into());
        world.accept_generated(0, 0, data.blocks);
        for (x, y, z) in (0..16 * 16 * 80).map(|i| (i % 16, i / 256, i / 16 % 16)) {
            world.set(x, y, z, if y <= 20 { STONE } else { crate::AIR });
        }
        let (mut c, _) = Corpse::new(vec3(8.0, 20.5, 8.0), 0.0, "Ali", SkinData::default(), vec![]);
        c.age = 5.0;
        let blocks = std::mem::take(&mut world.chunks.get_mut(&(0, 0)).unwrap().blocks);
        for _ in 0..100 {
            c.go_limp(&world);
            c.tick(&world, 0.02);
        }
        assert!(c.pos.y == 20.5 && c.doll.is_none(), "{}", c.pos);
        world.chunks.get_mut(&(0, 0)).unwrap().blocks = blocks;
        c.pos.y = 63.5;
        c.go_limp(&world);
        assert_eq!(c.pos.y, 20.5);
    }

    /// Yalnizca su altindaki iskelet yosunlanir, zamanla artar
    #[test]
    fn bones_grow_moss_only_under_water() {
        let mut world = World::new(3);
        let data = crate::world::gen_chunk_data(0, 0, 3.into());
        world.accept_generated(0, 0, data.blocks);
        for (x, above) in [(4, crate::WATER), (10, crate::AIR)] {
            for y in 0..200 {
                world.set(x, y, 4, if y <= 20 { STONE } else if y <= 24 { above } else { crate::AIR });
            }
        }
        let moss = |x: f32, days: f32| {
            let (mut c, _) = Corpse::new(vec3(x, 20.6, 4.0), 0.0, "Ali", SkinData::default(), vec![]);
            c.age = CORPSE_SKELETON_SECS * days;
            c.tick(&world, 0.02);
            c.moss()
        };
        assert!(moss(4.0, 0.9) == 0.0 && moss(4.0, 1.25) > 0.2 && moss(4.0, 1.75) > moss(4.0, 1.25));
        assert_eq!(moss(4.0, 2.0), 1.0);
        assert_eq!(moss(10.0, 1.75), 0.0, "karada yosun olmaz");
    }

    #[test]
    fn aiming_hits_whole_body_only_in_reach() {
        let (c, _) = Corpse::new(vec3(2.0, 0.5, 0.0), 0.0, "Ali", SkinData::default(), vec![]);
        let eye = vec3(0.0, 2.1, 0.0);
        for x in [1.3, 2.0, 2.7] {
            assert!(c.hit(eye, vec3(x, 0.7, 0.0) - eye).is_some(), "{x}");
        }
        assert!(c.hit(eye, vec3(2.0, 0.7, 1.5) - eye).is_none());
        assert!(c.hit(eye, eye - c.pos).is_none(), "arkada");
        assert!(c.hit(vec3(-9.0, 0.7, 0.0), Vec3::X).is_none(), "uzak");
    }
}
