//! Canlilar (inek, koyun, zombi): dogma, yapay zeka, fizik, cizim ve et dusurme.
//!
//! Tek oyunculu ve cok oyunculu host'ta hayvanlar burada simule edilir
//! (`tick`). Cok oyunculu istemci simule etmez: host'un listesini
//! (`apply_snapshot`) yumusatarak gosterir (`tick_mirror`).
//! Konum her zaman AYAK (kutunun alt ortasi); bloklar tamsayi koordinata
//! ortali oldugu icin y = h blogunun ustunde duran hayvanin ayagi h + 0.5.
use crate::protocol::{MobSnap, MOB_COW, MOB_CUSTOM_BASE, MOB_FLAG_DYING, MOB_FLAG_HURT, MOB_SHEEP, MOB_ZOMBIE};
use crate::world::World;
use macroquad::prelude::*;
use std::collections::HashMap;

pub mod ai;
pub mod builtin;
pub mod models;
pub mod render;
mod routine;
mod save;
mod spawn;
mod store;
mod voice;
mod zombie;

use store::REFRESH_INTERVAL;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_map;
#[cfg(test)]
mod tests_save;

pub use save::{decode as decode_saved, SavedMob, ANIMALS_FILE};
pub use store::{Dot, Life, MAP_RADIUS};
pub use voice::Voice;
pub use zombie::{Prey, DAMAGE as ZOMBIE_DAMAGE};

/// Vurulunca kizarma suresi (sn)
pub const HURT_TIME: f32 = 0.35;
/// Olunce yana devrilme suresi (sn); sonra kaybolur ve et duser
pub const DEATH_TIME: f32 = 0.6;
/// Tanri modunda tek vurusta oldurur
pub const GOD_DAMAGE: i32 = 100;
/// Varsayilan varlik mesafesi (blok): bundan yakindaki canlinin bedeni olur
pub const DEFAULT_ACTIVE_RADIUS: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobKind {
    Cow,
    Sheep,
    Zombie,
    /// .bbmodel modelli canli (models::registry sirasi)
    Custom(u8),
}

impl MobKind {
    pub fn max_hp(self) -> i32 {
        let base = match self {
            MobKind::Cow => 5,
            MobKind::Sheep => 4,
            MobKind::Zombie => 8,
            MobKind::Custom(_) => 4,
        };
        // Oyun degerlerindeki can carpani
        ((base as f32 * crate::tuning::get().mob_health).round() as i32).max(1)
    }

    /// Carpisma kutusunun yari genisligi
    pub fn half_width(self) -> f32 {
        match self {
            MobKind::Custom(i) => models::registry().get(i as usize).map_or(0.45, |m| m.half_width()),
            MobKind::Zombie => 0.3,
            _ => 0.45,
        }
    }

    /// Kutudan tasan parcalar (govdenin onu / arkasi, kafa), hayvanin baktigi
    /// yone gore: (ileri, yarim genislik, alt, ust). Ozel canlilarin kutusu
    /// zaten butun modeli kaplar.
    pub fn overhang(self) -> &'static [(f32, f32, f32, f32)] {
        match self {
            MobKind::Cow => &[(1.6, 0.45, 1.35, 2.15), (0.95, 0.45, 0.75, 1.8), (-1.0, 0.45, 0.75, 1.8)],
            MobKind::Sheep => &[(1.4, 0.4, 1.15, 1.85), (0.9, 0.5, 0.75, 1.8), (-1.0, 0.5, 0.75, 1.8)],
            MobKind::Zombie | MobKind::Custom(_) => &[],
        }
    }

    /// Carpisma kutusunun boyu
    pub fn height(self) -> f32 {
        match self {
            MobKind::Cow => 1.8,
            MobKind::Sheep => 1.8,
            MobKind::Zombie => 1.85,
            MobKind::Custom(i) => models::registry().get(i as usize).map_or(1.0, |m| m.height()),
        }
    }

    /// Oldugunde dusen etin turu
    pub fn meat(self) -> u8 {
        match self {
            MobKind::Sheep => crate::RAW_MUTTON,
            _ => crate::RAW_BEEF,
        }
    }

    /// Oldugunde dusen cig et: (en az, en fazla)
    pub fn meat_range(self) -> (u32, u32) {
        match self {
            MobKind::Cow => (3, 4),
            MobKind::Sheep => (2, 3),
            MobKind::Zombie => (0, 0),
            MobKind::Custom(_) => (1, 1),
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            MobKind::Cow => MOB_COW,
            MobKind::Sheep => MOB_SHEEP,
            MobKind::Zombie => MOB_ZOMBIE,
            MobKind::Custom(i) => MOB_CUSTOM_BASE + i,
        }
    }

    pub fn from_wire(kind: u8) -> Option<MobKind> {
        match kind {
            MOB_COW => Some(MobKind::Cow),
            MOB_SHEEP => Some(MobKind::Sheep),
            MOB_ZOMBIE => Some(MobKind::Zombie),
            k if k >= MOB_CUSTOM_BASE && ((k - MOB_CUSTOM_BASE) as usize) < models::registry().len() => {
                Some(MobKind::Custom(k - MOB_CUSTOM_BASE))
            }
            _ => None,
        }
    }
}

/// Yapay zeka durumu
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AiState {
    /// Duruyor (otluyor)
    Idle,
    /// Rastgele bir yone yuruyor
    Wander,
    /// Vuruldu: saldirandan uzaga kosuyor
    Flee,
    /// Zombi: bu konumdaki oyuncuyu kovaliyor
    Chase(Vec3),
}

pub struct Mob {
    pub id: u64,
    pub kind: MobKind,
    /// Ayak konumu
    pub pos: Vec3,
    /// Hiz (blok / sn): y yercekimi, xz yurume
    pub vel: Vec3,
    /// Vurulunca itilme (blok / sn, yatay), zamanla soner
    pub knock: Vec3,
    /// Bakis yonu: (cos yaw, sin yaw) xz duzleminde (oyuncu ile ayni olcu)
    pub yaw: f32,
    pub hp: i32,
    /// Kizarma suresi (sn)
    pub hurt_flash: f32,
    /// Oluyor: devrilme sayaci (sn). None = canli
    pub death_timer: Option<f32>,
    pub ai: AiState,
    /// Durumun bitmesine kalan sure (sn)
    pub ai_timer: f32,
    /// Donmek istedigi yon ve yurume hizi
    pub target_yaw: f32,
    pub speed: f32,
    /// Kacarken saldiranin konumu (ondan uzaga kosar)
    pub flee_from: Vec3,
    /// Zombi: sonraki vurusa kalan sure (sn)
    pub attack_timer: f32,
    /// Gece kendiliginden dogdu: gun dogunca olur
    pub night_born: bool,
    /// Olunce yigildi: kendisi degil `Mobs::bodies`teki govdesi cizilir
    limp: bool,
    /// Yuvasi (x, z): cevresinde otlar, gece doner
    pub home: Vec2,
    /// Serbest mi (bkz. store::can_leave)
    pub roams: bool,
    /// Uzaktaki canli seyrek islenir: islenmeyi bekleyen sure (sn)
    pub lag: f32,
    /// Duran canlinin zemini yeniden denenene kadar gecen sure (sn)
    still: f32,
    pub on_ground: bool,
    /// Bacak sallanma acisi ve miktari (cizim)
    pub walk_phase: f32,
    pub walk_amount: f32,
    /// Yerel oyuncu oldurdu mu (tecrube puani)
    pub killed_by_local: bool,
    /// Istemci: host'un bildirdigi son konum / yon (yumusatma hedefi)
    pub net_pos: Vec3,
    pub net_yaw: f32,
    /// Istemci: son listede gorulme sayaci (gorulmeyen silinir)
    seen: u32,
}

impl Mob {
    pub fn new(id: u64, kind: MobKind, pos: Vec3, yaw: f32) -> Mob {
        Mob {
            id,
            kind,
            pos,
            vel: Vec3::ZERO,
            knock: Vec3::ZERO,
            yaw,
            hp: kind.max_hp(),
            hurt_flash: 0.0,
            death_timer: None,
            ai: AiState::Idle,
            ai_timer: 1.0,
            target_yaw: yaw,
            speed: 0.0,
            flee_from: pos,
            attack_timer: 0.0,
            night_born: false,
            limp: false,
            home: vec2(pos.x, pos.z),
            roams: false,
            lag: 0.0,
            still: 0.0,
            on_ground: false,
            walk_phase: 0.0,
            walk_amount: 0.0,
            killed_by_local: false,
            net_pos: pos,
            net_yaw: yaw,
            seen: 0,
        }
    }

    /// Cizilecegi yer: seyrek islenen canli iki adim arasinda da akar
    pub fn shown(&self) -> Vec3 {
        self.pos + vec3(self.vel.x, 0.0, self.vel.z) * self.lag
    }

    pub fn alive(&self) -> bool {
        self.death_timer.is_none()
    }

    /// Carpisma kutusu (en kucuk, en buyuk kose)
    pub fn aabb(&self) -> (Vec3, Vec3) {
        let hw = self.kind.half_width();
        (
            self.pos - vec3(hw, 0.0, hw),
            self.pos + vec3(hw, self.kind.height(), hw),
        )
    }

    /// Ag kaydi
    pub fn snap(&self) -> MobSnap {
        let mut flags = 0;
        if self.hurt_flash > 0.0 {
            flags |= MOB_FLAG_HURT;
        }
        if !self.alive() {
            flags |= MOB_FLAG_DYING;
        }
        MobSnap { id: self.id, kind: self.kind.wire(), p: self.pos.to_array(), yaw: self.yaw, flags }
    }
}

/// Devrilmesi biten hayvan: et dusurulecek yer
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corpse {
    pub kind: MobKind,
    pub pos: Vec3,
    pub killed_by_local: bool,
}

/// Canli kac saniyede bir islenir: yakinda her karede, uzakta saniyede 20 ve
/// 10 kez. Kovalayan, kacan, dusen ve olen hep her karede.
fn pace(m: &Mob, players: &[Vec3]) -> f32 {
    if !m.alive() || !m.on_ground || m.hurt_flash > 0.0 || matches!(m.ai, AiState::Flee | AiState::Chase(_)) {
        return 0.0;
    }
    let d2 = store::nearest_d2(m.pos, players);
    if d2 < 32.0 * 32.0 {
        0.0
    } else if d2 < 64.0 * 64.0 {
        0.05
    } else {
        0.1
    }
}

pub struct Mobs {
    /// Bedeni olan (simule edilen, cizilen) canlilar; host'ta yakindan uzaga sirali
    pub list: Vec<Mob>,
    /// Gizli haritadakiler (chunk'a gore), bkz. store.rs
    stored: HashMap<(i32, i32), Vec<store::StoredMob>>,
    stored_count: usize,
    /// Dunyanin son bilinen saati (bkz. routine::clock); None = yeni yuklendi
    clock: Option<f64>,
    /// Haritanin bu turunda bakilacak chunk'lar ve saniyede bakilan sayi
    sweep: Vec<(i32, i32)>,
    sweep_rate: f32,
    /// `roams` bilgisi tazelenecek sira
    pen_turn: usize,
    /// Sonraki sese kalan sure (sn)
    voice_timer: f32,
    /// Varlik mesafesi (blok, yatay): hayvanlar oyunculara bu kadar yakinsa
    /// etkin, kameraya bu kadar yakinsa cizilir (Settings.mob_radius)
    pub active_radius: f32,
    /// Etkin / saklanan ayriminin yenilenmesine kalan sure (sn)
    refresh_timer: f32,
    /// Kayitta yazilacak bir degisiklik oldu (dogma, olum, vurulma)
    dirty: bool,
    next_id: u64,
    rng: u32,
    /// Sonraki dogurma denemesine kalan sure (sn)
    spawn_timer: f32,
    /// Suru konmus kareler ve bakildiklari son gun (bkz. spawn.rs)
    cells: HashMap<(i32, i32), u32>,
    /// Host: hayvan listesini gonderme zamanlayicisi
    pub snap_timer: f32,
    /// Hayvanlarin ait oldugu dunya (World::id); dunya degisince silinir
    world_id: Option<u32>,
    /// Istemci: son vurdugumuz hayvan ve kalan sure (olurse tecrube puani)
    pending_kill: Option<(u64, f32)>,
    /// Istemci: liste sayaci
    snap_gen: u32,
    /// Tekrar kullanilan tamponlar (her karede ayirma yok)
    pub players_buf: Vec<Vec3>,
    pub snaps_buf: Vec<MobSnap>,
    corpses: Vec<Corpse>,
    /// Olen zombilerin yerde kalan govdeleri (bkz. render.rs)
    bodies: Vec<render::Body>,
    /// Zombilerin kovalayabilecegi oyuncular (her karede oyun doldurur)
    pub prey: Vec<Prey>,
    bites: Vec<zombie::Bite>,
    /// refresh_active tamponlari
    cand_buf: Vec<(f32, (i32, i32), usize)>,
    d2_buf: Vec<f32>,
}

impl Mobs {
    pub fn new() -> Mobs {
        Mobs {
            list: Vec::new(),
            stored: HashMap::new(),
            stored_count: 0,
            clock: None,
            sweep: Vec::new(),
            sweep_rate: 0.0,
            pen_turn: 0,
            voice_timer: 4.0,
            active_radius: DEFAULT_ACTIVE_RADIUS,
            refresh_timer: 0.0,
            dirty: false,
            next_id: 1,
            rng: 0x2545_F491,
            spawn_timer: 1.0,
            cells: HashMap::new(),
            snap_timer: 0.0,
            world_id: None,
            pending_kill: None,
            snap_gen: 0,
            players_buf: Vec::new(),
            snaps_buf: Vec::new(),
            corpses: Vec::new(),
            bodies: Vec::new(),
            prey: Vec::new(),
            bites: Vec::new(),
            cand_buf: Vec::new(),
            d2_buf: Vec::new(),
        }
    }

    /// Dunyadan cikis / yeni dunya: tum hayvanlar (saklananlar dahil) silinir
    pub fn clear(&mut self) {
        self.list.clear();
        self.stored.clear();
        self.stored_count = 0;
        self.clock = None;
        self.sweep.clear();
        self.cells.clear();
        self.refresh_timer = 0.0;
        self.dirty = false;
        self.corpses.clear();
        self.bodies.clear();
        self.bites.clear();
        self.pending_kill = None;
        self.spawn_timer = 1.0;
        self.snap_timer = 0.0;
    }

    /// Kayitta yazilacak degisiklik olduysa true doner ve bayragi sifirlar
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }


    /// Dunya degistiyse (baska World nesnesi) eski hayvanlari sil
    pub fn bind_world(&mut self, world_id: u32) {
        if self.world_id != Some(world_id) {
            self.clear();
            self.world_id = Some(world_id);
            self.rng ^= world_id.wrapping_mul(0x9E37_79B9) | 1;
        }
    }

    /// 0..1 sozde rastgele sayi (xorshift)
    pub fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng % 10_000) as f32 / 10_000.0
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand()
    }

    pub fn get(&self, id: u64) -> Option<&Mob> {
        self.list.iter().find(|m| m.id == id)
    }

    /// Yeni hayvan (host / tek oyunculu); numarasini dondurur
    pub fn spawn(&mut self, kind: MobKind, pos: Vec3, yaw: f32) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut mob = Mob::new(id, kind, pos, yaw);
        mob.ai_timer = self.rand_range(0.5, 3.0);
        self.list.push(mob);
        self.dirty = true;
        id
    }

    /// Hayvana vur: `damage` can, `from` (vuranin ayagi) yonunden itilir ve
    /// kacar. Olduyse devrilmeye baslar (DEATH_TIME sonra et duser).
    /// Canli hayvan bulunduysa true.
    pub fn hurt(&mut self, id: u64, damage: i32, from: Vec3, by_local: bool) -> bool {
        let flee_time = self.rand_range(3.0, 5.0);
        let Some(m) = self.list.iter_mut().find(|m| m.id == id && m.alive()) else {
            return false;
        };
        m.hp -= damage.max(1);
        m.hurt_flash = HURT_TIME;
        self.dirty = true;
        let mut away = m.pos - from;
        away.y = 0.0;
        let away = away.normalize_or_zero();
        m.knock = away * 4.0;
        if m.on_ground {
            m.vel.y = 4.0;
        }
        if m.hp <= 0 {
            m.death_timer = Some(0.0);
            m.killed_by_local = by_local;
            m.speed = 0.0;
        } else if m.kind != MobKind::Zombie {
            m.ai = AiState::Flee;
            m.ai_timer = flee_time;
            m.flee_from = from;
            m.target_yaw = away.z.atan2(away.x);
        }
        true
    }

    /// Istemci: vurdugumuz hayvan hemen kizarsin; host'tan olum gelirse puan
    pub fn predict_hit(&mut self, id: u64) {
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id && m.alive()) {
            m.hurt_flash = HURT_TIME;
            self.pending_kill = Some((id, 3.0));
        }
    }

    /// Nisan alinabilecek canli hayvanlar: (numara, kutu en kucuk, en buyuk)
    pub fn hit_boxes(&self) -> impl Iterator<Item = (u64, Vec3, Vec3)> + '_ {
        self.list.iter().filter(|m| m.alive()).map(|m| {
            let (lo, hi) = m.aabb();
            (m.id, lo, hi)
        })
    }

    /// Oldurulen hayvanin et miktari (tur araliginda)
    pub fn roll_meat(&mut self, kind: MobKind) -> u32 {
        let (lo, hi) = kind.meat_range();
        let span = (hi - lo + 1) as f32;
        lo + ((self.rand() * span) as u32).min(hi - lo)
    }

    /// Devrilmesi biten bir hayvan (et dusurulecek); kalmadiysa None
    pub fn pop_corpse(&mut self) -> Option<Corpse> {
        self.corpses.pop()
    }

    /// Host / tek oyunculu: yapay zeka, fizik, dogma ve gizli haritadaki hayat.
    /// `players`: oyuncularin ayak konumlari (yerel oyuncu dahil).
    pub fn tick(&mut self, world: &World, dt: f32, players: &[Vec3], allow_spawn: bool) {
        let dt = dt.min(0.1);
        for i in 0..self.list.len() {
            let r = [self.rand(), self.rand(), self.rand()];
            let m = &mut self.list[i];
            // Uzaktaki canli seyrek islenir; arada cizim onu ilerletir (bkz. shown)
            m.lag += dt;
            if m.lag < pace(m, players) {
                continue;
            }
            let dt = std::mem::take(&mut m.lag);
            if m.kind == MobKind::Zombie {
                zombie::hunt(m, world, &self.prey);
            }
            ai::step(m, world, dt, r);
        }
        self.tick_zombies(world, dt);
        // Devrilmesi biten: listeden cikar, et dusurulsun
        let corpses = &mut self.corpses;
        let before = corpses.len();
        self.list.retain(|m| match m.death_timer {
            Some(t) if t >= DEATH_TIME => {
                corpses.push(Corpse { kind: m.kind, pos: m.pos, killed_by_local: m.killed_by_local });
                false
            }
            _ => true,
        });
        if self.corpses.len() != before {
            self.dirty = true;
        }
        self.live_on_map(world, dt, players);
        self.refresh_timer -= dt;
        if self.refresh_timer <= 0.0 {
            self.refresh_timer = REFRESH_INTERVAL;
            if allow_spawn {
                self.populate(world, players);
            }
            self.refresh_active(world, players);
        }
        if allow_spawn {
            self.spawn_timer -= dt;
            if self.spawn_timer <= 0.0 {
                self.spawn_timer = self.rand_range(2.0, 3.0);
                self.try_spawn_zombie(world, players);
            }
        }
    }

    /// Host: gonderilecek liste (snaps_buf'a yazilir)
    pub fn fill_snapshots(&mut self) {
        self.snaps_buf.clear();
        self.snaps_buf.extend(self.list.iter().map(Mob::snap));
    }

    /// Istemci: host'tan gelen liste. Yeni hayvanlar eklenir, bilinenlerin
    /// hedefi guncellenir, listede olmayanlar silinir (devrilen hayvan
    /// animasyonunu bitirir). Bizim vurdugumuz hayvan olmeye basladiysa true
    /// (tecrube puani).
    pub fn apply_snapshot(&mut self, snaps: &[MobSnap]) -> bool {
        self.snap_gen = self.snap_gen.wrapping_add(1);
        let gen = self.snap_gen;
        let mut killed = false;
        for s in snaps {
            let Some(kind) = MobKind::from_wire(s.kind) else {
                continue;
            };
            let p = Vec3::from_array(s.p);
            let i = match self.list.iter().position(|m| m.id == s.id) {
                Some(i) => i,
                None => {
                    self.list.push(Mob::new(s.id, kind, p, s.yaw));
                    self.list.len() - 1
                }
            };
            let mob = &mut self.list[i];
            mob.seen = gen;
            mob.net_pos = p;
            mob.net_yaw = s.yaw;
            if s.flags & MOB_FLAG_HURT != 0 {
                mob.hurt_flash = mob.hurt_flash.max(0.12);
            }
            if s.flags & MOB_FLAG_DYING != 0 && mob.alive() {
                mob.death_timer = Some(0.0);
                if self.pending_kill.is_some_and(|(id, _)| id == s.id) {
                    self.pending_kill = None;
                    killed = true;
                }
            }
        }
        self.list.retain(|m| m.seen == gen || !m.alive());
        killed
    }

    /// Istemci: konumlari host'un bildirdigine yumusakca yaklastir, yurume
    /// animasyonu ve kizarma / devrilme sayaclari
    pub fn tick_mirror(&mut self, dt: f32) {
        let dt = dt.min(0.1);
        if let Some((_, t)) = self.pending_kill.as_mut() {
            *t -= dt;
            if *t <= 0.0 {
                self.pending_kill = None;
            }
        }
        let k = 1.0 - (-dt * 10.0).exp();
        for m in &mut self.list {
            let before = m.pos;
            if m.pos.distance_squared(m.net_pos) > 64.0 {
                m.pos = m.net_pos;
            } else {
                m.pos += (m.net_pos - m.pos) * k;
            }
            m.yaw = ai::turn_towards(m.yaw, m.net_yaw, 10.0 * dt);
            let moved = vec2(m.pos.x - before.x, m.pos.z - before.z).length() / dt.max(1e-4);
            ai::animate(m, moved, dt);
            m.hurt_flash = (m.hurt_flash - dt).max(0.0);
            if let Some(t) = m.death_timer.as_mut() {
                *t += dt;
            }
        }
        // Listeden cikmis ve devrilmesi bitmis hayvan silinir
        let gen = self.snap_gen;
        self.list.retain(|m| m.seen == gen || m.death_timer.is_none_or(|t| t < DEATH_TIME));
    }
}
