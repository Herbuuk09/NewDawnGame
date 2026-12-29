//! Fiziksel canlilar ve gizli harita.
//!
//! Her canlinin tek kaydi vardir. Oyuncuya yakinken `Mobs::list`tedir: yapay
//! zeka, fizik ve cizim. Uzaklasinca (ya da oyuncunun goremedigi bir yerin
//! altinda kalinca) ayni canli GIZLI HARITADA yasar: bedeni yoktur, duz bir
//! arazide yuruyen bir noktadir. Kayit "nereden nereye, ne zaman" yurudugunu
//! tutar; konumu bakildigi an saatten hesaplanir, kimse her karede
//! guncellemez. Yurume bitince (`live`) siradaki secilir.
//!
//! MAP_RADIUS'tan uzaktakiler hic islenmez. Oyuncu donunce aradan gecen oyun
//! suresine gore rutinlerine devam etmis sayilirlar (`catch_up`).
//! En fazla ACTIVE_CAP canli fiziksel olur: oyunculara en yakinlar.
use super::{ai, routine, AiState, Mob, MobKind, Mobs};
use crate::blocks::is_plant;
use crate::world::{cell_of, light, solid_top, terrain_height, Terrain, World, LAYER};
use crate::{AIR, CH, DIRT, GRASS, SAND, SEA, SNOW, STONE};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::f32::consts::TAU;

/// Ayni anda fiziksel olan en fazla canli
pub const ACTIVE_CAP: usize = 256;
/// Fiziksel / haritada ayriminin yenilenme araligi (sn)
pub const REFRESH_INTERVAL: f32 = 0.25;
/// Haritada yasanan yaricap (blok): 512 chunk
pub const MAP_RADIUS: f32 = 8192.0;
/// Haritanin tamaminin gozden gecirilme suresi (sn; her karede bir parcasi)
const SWEEP_SECS: f32 = 2.0;
/// Haritada bir yuruyusun en uzunu (blok) ve hizi (blok / sn)
const LEG: f32 = 14.0;
const WALK: f64 = 1.1;
/// Bundan uzun ara (oyun saati) tek tek yurunmez, toptan telafi edilir
const GAP: f64 = 0.5;
/// Gecen surenin ne kadari yurumekle gecer
const WALKING_SHARE: f64 = 0.35;
/// Suru her gun en fazla bu kadar kayar (blok); telafide en fazla bu kadar gun
const DAILY_DRIFT: f32 = 16.0;
const MAX_DAYS: i64 = 12;
/// Ustu kapali yerdeki canli bu kadar yaklasmadan ya da gorulmeden belirmez
const HIDDEN_NEAR: f32 = 8.0;
const HIDDEN_HEIGHT: f32 = 4.0;
/// Bu kadar uzaga yuruyebilen canli kapatilmis degildir (blok)
const PEN: i32 = 10;

/// Gizli haritadaki canli
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoredMob {
    pub id: u64,
    pub kind: MobKind,
    /// Yuruyusun basi ve sonu (ayak); duruyorsa ayni
    pub pos: Vec3,
    pub to: Vec3,
    /// Yola cikis, varis ve sonraki karar (oyun saati)
    pub start: f64,
    pub arrive: f64,
    pub until: f64,
    pub yaw: f32,
    pub hp: i32,
    pub home: Vec2,
    /// Serbest mi? Agila ya da odaya kapatilan canli haritada yurumez
    pub roams: bool,
    /// Haritada yurudu: belirirken ayagina gercek zemin aranir
    pub moved: bool,
    pub night_born: bool,
}

/// 0..1 (xorshift)
fn next(rng: &mut u32) -> f32 {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 17;
    *rng ^= *rng << 5;
    (*rng % 10_000) as f32 / 10_000.0
}

fn ground(at: Vec2, terrain: Terrain) -> i32 {
    terrain_height(at.x.round() as i32, at.y.round() as i32, terrain)
}

fn stand_on(at: Vec2, terrain: Terrain) -> Vec3 {
    vec3(at.x, ground(at, terrain) as f32 + 0.5, at.y)
}

/// Arazide duz yurunebilir mi? (su ve dik yamac yok)
fn walkable(from: Vec2, to: Vec2, terrain: Terrain) -> bool {
    let steps = (from.distance(to) / 3.0).ceil().max(1.0) as i32;
    let mut last = ground(from, terrain);
    (1..=steps).all(|i| {
        let h = ground(from.lerp(to, i as f32 / steps as f32), terrain);
        let ok = h > SEA && (h - last).abs() <= 2;
        last = h;
        ok
    })
}

impl StoredMob {
    pub fn from_mob(m: &Mob, now: f64) -> StoredMob {
        StoredMob {
            id: m.id,
            kind: m.kind,
            pos: m.pos,
            to: m.pos,
            start: now,
            arrive: now,
            until: now + 4.0 / routine::secs_per_hour(),
            yaw: m.yaw,
            hp: m.hp,
            home: m.home,
            roams: m.roams,
            moved: false,
            night_born: m.night_born,
        }
    }

    /// `now` anindaki yeri
    pub fn pos_at(&self, now: f64) -> Vec3 {
        if now >= self.arrive {
            return self.to;
        }
        self.pos.lerp(self.to, ((now - self.start) / (self.arrive - self.start)).max(0.0) as f32)
    }

    fn to_mob(self, pos: Vec3, now: f64) -> Mob {
        let mut m = Mob::new(self.id, self.kind, pos, self.yaw);
        m.hp = self.hp.clamp(1, self.kind.max_hp());
        m.home = self.home;
        m.roams = self.roams;
        m.night_born = self.night_born;
        if now < self.arrive {
            // Haritada yuruyordu: yuruyerek belirir
            m.ai = AiState::Wander;
            m.speed = WALK as f32;
            m.ai_timer = ((self.arrive - now) * routine::secs_per_hour()) as f32;
        }
        m
    }

    /// Haritada yasar: yuruyusu ve molasi bittiyse siradakini secer. Gun
    /// isiginda olen zombi icin false.
    fn live(&mut self, now: f64, terrain: Terrain, rng: &mut u32) -> bool {
        let day = crate::daytime::HOURS_PER_DAY as f64;
        if self.night_born && (now - self.until > day * 0.5 || crate::daytime::daylight((now % day) as f32) > super::zombie::BRIGHT) {
            return false;
        }
        if now < self.until {
            return true;
        }
        let away = now - self.until;
        self.pos = self.to;
        let secs = |s: f64| s / routine::secs_per_hour();
        if !self.roams {
            (self.start, self.arrive, self.until) = (now, now, now + secs(60.0));
            return true;
        }
        for _ in 0..((now / day) as i64 - (self.until / day) as i64).min(MAX_DAYS) {
            self.drift(terrain, rng);
        }
        let resting = routine::resting(self.kind, (now % day) as f32);
        if away > GAP {
            self.catch_up(away, resting, terrain, rng);
        }
        let at = vec2(self.pos.x, self.pos.z);
        (self.start, self.arrive) = (now, now);
        let reach = routine::reach(resting);
        if resting && at.distance(self.home) <= reach {
            self.until = self.start + secs(20.0 + 40.0 * next(rng) as f64);
            return true;
        }
        for _ in 0..4 {
            let yaw = routine::heading(self.pos, &mut self.home, reach, next(rng));
            let to = at + vec2(yaw.cos(), yaw.sin()) * (4.0 + (LEG - 4.0) * next(rng));
            if walkable(at, to, terrain) {
                self.yaw = yaw;
                self.to = stand_on(to, terrain);
                self.moved = true;
                self.arrive = self.start + secs(at.distance(to) as f64 / WALK);
                break;
            }
        }
        self.until = self.arrive + secs(6.0 + 20.0 * next(rng) as f64);
        true
    }

    /// Yeni gun: suru yeni otlaga dogru biraz kayar
    fn drift(&mut self, terrain: Terrain, rng: &mut u32) {
        let (a, d) = (next(rng) * TAU, next(rng) * DAILY_DRIFT);
        let home = self.home + vec2(a.cos(), a.sin()) * d;
        if walkable(self.home, home, terrain) {
            self.home = home;
        }
    }

    /// `away` oyun saati boyunca islenmedi: o surede yuruyebilecegi kadar
    /// uzakta, yuvasinin cevresinde ve bu saatte olacagi yerde
    fn catch_up(&mut self, away: f64, resting: bool, terrain: Terrain, rng: &mut u32) {
        let walked = (away * routine::secs_per_hour() * WALK * WALKING_SHARE) as f32;
        let at = vec2(self.pos.x, self.pos.z);
        const TRIES: usize = 12;
        for i in 0..TRIES {
            let (a, d) = (next(rng) * TAU, next(rng).sqrt() * routine::reach(resting));
            let spot = self.home + vec2(a.cos(), a.sin()) * d;
            // Yolu kapaliysa giderek daha yakini denenir
            let to = at + (spot - at).clamp_length_max(walked) * (1.0 - i as f32 / TRIES as f32);
            if walkable(at, to, terrain) {
                self.pos = stand_on(to, terrain);
                self.to = self.pos;
                self.moved = true;
                self.yaw = a;
                return;
            }
        }
        // Yolu kapali (araya su girdi): yeni yuvasi burasi
        self.home = at;
    }
}

/// Konumun chunk'i (saklama anahtari; ai::chunk_loaded ile ayni)
pub fn chunk_key(pos: Vec3) -> (i32, i32) {
    let c = cell_of(pos);
    (c.0.div_euclid(16), c.2.div_euclid(16))
}

/// Yatay uzaklik karesi
pub fn horizontal_d2(a: Vec3, b: Vec3) -> f32 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    dx * dx + dz * dz
}

/// En yakin oyuncuya yatay uzaklik karesi (oyuncu yoksa sonsuz)
pub fn nearest_d2(pos: Vec3, players: &[Vec3]) -> f32 {
    players.iter().fold(f32::INFINITY, |best, p| best.min(horizontal_d2(pos, *p)))
}

/// Chunk'in herhangi bir yeri bir oyuncunun `r2` (yatay uzaklik karesi) icinde mi?
fn chunk_near(key: (i32, i32), players: &[Vec3], r2: f32) -> bool {
    let cx = key.0 as f32 * 16.0 + 7.5;
    let cz = key.1 as f32 * 16.0 + 7.5;
    players.iter().any(|p| {
        let dx = ((p.x - cx).abs() - 8.5).max(0.0);
        let dz = ((p.z - cz).abs() - 8.5).max(0.0);
        dx * dx + dz * dz <= r2
    })
}

/// Ustu tamamen kapali mi? (magara, bodrum: gok isigi hic gelmez)
pub(super) fn buried(world: &World, pos: Vec3) -> bool {
    let c = cell_of(pos + vec3(0.0, 0.5, 0.0));
    light::sky_of(world.light_at(c.0, c.1, c.2)) == 0
}

/// Oyuncularin altinda / ustunde, arada kaya var: bedeni gereksiz
fn hidden(world: &World, pos: Vec3, players: &[Vec3]) -> bool {
    buried(world, pos)
        && players.iter().all(|p| {
            (p.y - pos.y).abs() >= HIDDEN_HEIGHT && p.distance(pos) > HIDDEN_NEAR && !super::zombie::sees(world, *p, pos)
        })
}

/// Haritada dolasabilir mi? Yer altindaki ve kapatilmis canli yerinde kalir
fn roams(world: &World, pos: Vec3) -> bool {
    !buried(world, pos) && can_leave(world, pos)
}

/// Canli bulundugu yerden PEN blok uzaga yuruyebilir mi? (agil, oda, adacik: hayir)
pub(super) fn can_leave(world: &World, pos: Vec3) -> bool {
    let start = cell_of(pos + vec3(0.0, 0.1, 0.0));
    let solid = |x: i32, y: f32, z: i32| solid_top(world, vec3(x as f32, y, z as f32)).is_some();
    let stands = |x: i32, y: i32, z: i32| {
        let y = y as f32;
        !solid(x, y + 0.25, z) && !solid(x, y + 1.25, z) && (solid(x, y - 0.25, z) || solid(x, y - 0.75, z))
    };
    let side = (PEN * 2 + 1) as usize;
    let mut seen = vec![false; side * side];
    let mut open = vec![start];
    while let Some((x, y, z)) = open.pop() {
        let (dx, dz) = (x - start.0, z - start.2);
        if dx.abs() >= PEN || dz.abs() >= PEN || !world.is_full(x.div_euclid(16), z.div_euclid(16)) {
            return true;
        }
        let at = &mut seen[((dz + PEN) as usize) * side + (dx + PEN) as usize];
        if std::mem::replace(at, true) {
            continue;
        }
        for (nx, nz) in [(x + 1, z), (x, z + 1), (x - 1, z), (x, z - 1)] {
            if let Some(ny) = (y - 3..=y + 1).rev().find(|&ny| stands(nx, ny, nz)) {
                open.push((nx, ny, nz));
            }
        }
    }
    false
}

/// Haritada yuruyen canlinin belirecegi yer: `at`in cevresindeki ilk acik,
/// dogal zemin (dam ustu ve agac tepesi olmaz)
fn landing(world: &World, at: Vec3, kind: MobKind) -> Option<Vec3> {
    let c = cell_of(at);
    let mut cells: Vec<(i32, i32)> = (-3..=3).flat_map(|z| (-3..=3).map(move |x| (x, z))).collect();
    cells.sort_by_key(|(x, z)| x * x + z * z);
    cells.into_iter().find_map(|(dx, dz)| {
        let (x, z) = (c.0 + dx, c.2 + dz);
        let chunk = world.chunks.get(&(x.div_euclid(16), z.div_euclid(16))).filter(|c| c.is_full())?;
        let top = ((chunk.blocks.len() / LAYER) as i32).min(CH - 3);
        let y = (1..top).rev().find(|&y| {
            let b = world.get(x, y, z);
            b != AIR && !is_plant(b)
        })?;
        if !matches!(world.get(x, y, z), GRASS | DIRT | SAND | SNOW | STONE) {
            return None;
        }
        [0.5, 1.0].map(|up| vec3(x as f32, y as f32 + up, z as f32)).into_iter().find(|p| !ai::collides(world, *p, kind))
    })
}

/// Haritadaki bir nokta (F8)
pub struct Dot {
    pub kind: MobKind,
    pub pos: Vec3,
    pub life: Life,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Life {
    /// Bedeni var
    Physical,
    /// Yalnizca haritada
    Mapped,
    /// Haritanin disinda: donulunce telafi edilir
    Paused,
}

impl Mobs {
    pub(super) fn now(&self) -> f64 {
        self.clock.unwrap_or(0.0)
    }

    /// Canlinin bedenini kaldirir; haritada yasamaya devam eder
    pub(super) fn store(&mut self, m: &Mob, world: &World) {
        let mut s = StoredMob::from_mob(m, self.now());
        if ai::chunk_loaded(world, m.pos) {
            s.roams = roams(world, m.pos);
        }
        self.put(s);
    }

    pub(super) fn put(&mut self, s: StoredMob) {
        self.stored.entry(chunk_key(s.pos)).or_default().push(s);
        self.stored_count += 1;
    }

    /// Haritadaki canli sayisi
    pub fn stored_len(&self) -> usize {
        self.stored_count
    }

    /// Haritadakiler (kayit / test)
    pub fn stored_iter(&self) -> impl Iterator<Item = &StoredMob> + '_ {
        self.stored.values().flatten()
    }

    /// Butun canlilar, F8 haritasi icin
    pub fn dots<'a>(&'a self, players: &'a [Vec3]) -> impl Iterator<Item = Dot> + 'a {
        let now = self.now();
        let bodies = self.list.iter().filter(|m| m.alive()).map(|m| Dot { kind: m.kind, pos: m.pos, life: Life::Physical });
        bodies.chain(self.stored_iter().map(move |s| {
            let pos = s.pos_at(now);
            let near = nearest_d2(pos, players) <= MAP_RADIUS * MAP_RADIUS;
            Dot { kind: s.kind, pos, life: if near { Life::Mapped } else { Life::Paused } }
        }))
    }

    /// `center`in `radius` (yatay) icindeki, haritada yasayan canlilar
    pub(super) fn stored_near(&self, center: Vec3, radius: f32) -> impl Iterator<Item = (MobKind, Vec3)> + '_ {
        let now = self.now();
        // Anahtar yuruyusun basina gore: bir yuruyus kadar genis bakilir
        let r = radius + LEG;
        let lo = chunk_key(center - vec3(r, 0.0, r));
        let hi = chunk_key(center + vec3(r, 0.0, r));
        (lo.1..=hi.1)
            .flat_map(move |cz| (lo.0..=hi.0).map(move |cx| (cx, cz)))
            .filter_map(|key| self.stored.get(&key))
            .flatten()
            .map(move |s| (s.kind, s.pos_at(now)))
            .filter(move |(_, p)| horizontal_d2(*p, center) <= radius * radius)
    }

    /// Haritadaki hayat: MAP_RADIUS icindeki chunk'larin bu karedeki payi
    pub(super) fn live_on_map(&mut self, world: &World, dt: f32, players: &[Vec3]) {
        let now = routine::clock(world);
        let shift = match self.clock {
            // Yeni yuklendi: kayittaki sureler "su andan once" olarak yazilidir
            None => now,
            // Saat geri alindi (/time)
            Some(last) if now < last => now - last,
            _ => 0.0,
        };
        self.clock = Some(now);
        if shift != 0.0 {
            for s in self.stored.values_mut().flatten() {
                s.start += shift;
                s.arrive += shift;
                s.until += shift;
            }
        }
        if self.sweep.is_empty() {
            let r = MAP_RADIUS + LEG;
            self.sweep.extend(self.stored.keys().filter(|k| chunk_near(**k, players, r * r)));
            self.sweep_rate = self.sweep.len() as f32 / SWEEP_SECS;
        }
        let share = (self.sweep_rate * dt).ceil() as usize;
        for _ in 0..share {
            let Some(key) = self.sweep.pop() else {
                break;
            };
            self.live_chunk(key, world.terrain(), now);
        }
    }

    /// Bir chunk'taki canlilarin siradaki kararlari
    fn live_chunk(&mut self, key: (i32, i32), terrain: Terrain, now: f64) {
        let Some(mut list) = self.stored.remove(&key) else {
            return;
        };
        self.stored_count -= list.len();
        let mut rng = self.rng;
        let mut i = 0;
        while i < list.len() {
            if !list[i].live(now, terrain, &mut rng) {
                list.swap_remove(i);
            } else if chunk_key(list[i].pos) != key {
                let s = list.swap_remove(i);
                self.put(s);
            } else {
                i += 1;
            }
        }
        self.rng = rng;
        self.stored_count += list.len();
        if !list.is_empty() {
            self.stored.entry(key).or_default().append(&mut list);
        }
    }

    /// Beden / harita ayrimini yenile: menzil disina cikan, chunk'i bosaltilan
    /// ya da gomulu kalan canli haritaya gecer; menzile giren (chunk'i yuklu)
    /// beden kazanir. En fazla ACTIVE_CAP beden: en yakinlar secilir.
    /// Liste en yakindan uzaga siralanir (ag listesi once yakinlari yollar).
    pub(super) fn refresh_active(&mut self, world: &World, players: &[Vec3]) {
        let r2 = self.active_radius * self.active_radius;
        // 1) Bedenini birakanlar
        let mut i = 0;
        while i < self.list.len() {
            let m = &self.list[i];
            let loaded = ai::chunk_loaded(world, m.pos);
            if !m.alive() {
                // Devrilen hayvan animasyonunu bitirir; chunk'i gittiyse silinir
                if loaded {
                    i += 1;
                } else {
                    self.list.swap_remove(i);
                }
                continue;
            }
            let busy = matches!(m.ai, AiState::Chase(_) | AiState::Flee);
            if loaded && nearest_d2(m.pos, players) <= r2 && (busy || !hidden(world, m.pos, players)) {
                i += 1;
                continue;
            }
            let m = self.list.swap_remove(i);
            self.store(&m, world);
        }
        // Chunk'i bosalirken bakilamaz: serbest mi bilgisi sirayla tazelenir
        for _ in 0..self.list.len().min(8) {
            self.pen_turn = (self.pen_turn + 1) % self.list.len();
            let m = &mut self.list[self.pen_turn];
            m.roams = roams(world, m.pos);
        }
        // 2) Beden kazanabilecekler: (uzaklik karesi, chunk, sira)
        let now = self.now();
        let near = (self.active_radius + LEG).powi(2);
        let around = |stored: &HashMap<(i32, i32), Vec<StoredMob>>| -> Vec<(i32, i32)> {
            stored.keys().copied().filter(|k| chunk_near(*k, players, near)).collect()
        };
        // Uzun aradan sonra donulduyse once aradaki sure telafi edilir;
        // telafi canliyi baska chunk'a tasiyabilir, liste sonra yeniden alinir
        for key in around(&self.stored) {
            self.live_chunk(key, world.terrain(), now);
        }
        let keys = around(&self.stored);
        let mut cand = std::mem::take(&mut self.cand_buf);
        cand.clear();
        for key in &keys {
            let Some(v) = self.stored.get(key) else {
                continue;
            };
            for (j, s) in v.iter().enumerate() {
                let pos = s.pos_at(now);
                let d2 = nearest_d2(pos, players);
                if d2 <= r2 && ai::chunk_loaded(world, pos) && !hidden(world, pos, players) {
                    cand.push((d2, *key, j));
                }
            }
        }
        // 3) Sinir: beden + aday ACTIVE_CAP'i asarsa en yakin ACTIVE_CAP kalir
        let mut limit = f32::INFINITY;
        if self.list.len() + cand.len() > ACTIVE_CAP {
            let mut d = std::mem::take(&mut self.d2_buf);
            d.clear();
            d.extend(self.list.iter().filter(|m| m.alive()).map(|m| nearest_d2(m.pos, players)));
            d.extend(cand.iter().map(|c| c.0));
            let keep = ACTIVE_CAP.saturating_sub(self.list.iter().filter(|m| !m.alive()).count());
            if keep == 0 {
                limit = -1.0;
            } else if keep < d.len() {
                let (_, nth, _) = d.select_nth_unstable_by(keep - 1, f32::total_cmp);
                limit = *nth;
            }
            self.d2_buf = d;
            let mut i = 0;
            while i < self.list.len() {
                let m = &self.list[i];
                if m.alive() && nearest_d2(m.pos, players) > limit {
                    let m = self.list.swap_remove(i);
                    self.store(&m, world);
                } else {
                    i += 1;
                }
            }
        }
        // 4) Adaylara beden: ayni chunk'ta buyuk siradan kucuge
        //    (swap_remove diger adaylarin sirasini bozmasin)
        cand.retain(|c| c.0 <= limit);
        // Sinirda esit uzaklikta birkac canli olabilir: yakinlar yer bulsun
        cand.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        cand.truncate(ACTIVE_CAP.saturating_sub(self.list.len()));
        cand.sort_unstable_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
        for &(_, key, j) in &cand {
            let Some(v) = self.stored.get_mut(&key) else {
                continue;
            };
            let at = v[j].pos_at(now);
            let Some(pos) = (if v[j].moved { landing(world, at, v[j].kind) } else { Some(at) }) else {
                continue;
            };
            let s = v.swap_remove(j);
            self.stored_count -= 1;
            let mut m = s.to_mob(pos, now);
            if m.ai == AiState::Idle {
                m.ai_timer = 0.5 + 2.5 * self.rand();
            }
            self.list.push(m);
        }
        self.cand_buf = cand;
        self.stored.retain(|_, v| !v.is_empty());
        // Yakindan uzaga (ayirma yapmayan siralama)
        self.list.sort_unstable_by(|a, b| nearest_d2(a.pos, players).total_cmp(&nearest_d2(b.pos, players)));
    }
}
