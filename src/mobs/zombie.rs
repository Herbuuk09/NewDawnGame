//! Zombi (gecici tasarim): gece dogar, gordugu oyuncuyu kovalar ve vurur,
//! gun dogunca yigilip kalir. Uzaklasinca gizli haritada yasar; kaydedilmez.
use super::store::{horizontal_d2, nearest_d2, ACTIVE_CAP};
use super::{ai, AiState, Mob, MobKind, Mobs};
use crate::world::{cell_of, is_solid, World};
use crate::{AIR, CH, DIRT, GRASS, SAND, SNOW, STONE};
use macroquad::prelude::*;
use std::f32::consts::TAU;

/// Kovalama hizi (blok / sn): yuruyen oyuncudan yavas
pub const CHASE_SPEED: f32 = 2.3;
/// Bu kadar yakindaki oyuncuyu fark eder, bu kadar uzaklasinca birakir (blok)
const NOTICE: f32 = 20.0;
const LOSE: f32 = 30.0;
/// Vurus: yatay erim, en fazla yukseklik farki, hasar ve ara (sn)
const REACH: f32 = 1.4;
const REACH_Y: f32 = 1.6;
pub const DAMAGE: u8 = 2;
const ATTACK_INTERVAL: f32 = 1.2;
/// Gun isigi bunun altindayken dogar, ustundeyken gece dogan olur
const DARK: f32 = 0.2;
pub(super) const BRIGHT: f32 = 0.5;
/// Bir oyuncunun cevresindeki en fazla zombi ve sayilan alan (yatay blok)
const CAP: usize = 4;
const CAP_RADIUS: f32 = 60.0;
/// Oyuncudan dogma uzakligi
const SPAWN_MIN: f32 = 22.0;
const SPAWN_MAX: f32 = 44.0;
/// Bundan parlak mesale isiginda dogmaz
const LIT: u8 = 3;

/// Zombinin kovalayabilecegi oyuncu (olu ya da god modunda olmayan)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prey {
    /// Ag numarasi; None = bu bilgisayardaki oyuncu
    pub id: Option<u64>,
    pub feet: Vec3,
}

/// Bir vurus: kime ve hangi yone itilecek (yatay birim)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bite {
    pub target: Option<u64>,
    pub dir: Vec3,
}

/// Zombinin gozunden oyuncunun gozune arada kati blok var mi
pub(super) fn sees(world: &World, from: Vec3, to: Vec3) -> bool {
    let (a, b) = (from + vec3(0.0, 1.5, 0.0), to + vec3(0.0, 1.4, 0.0));
    let steps = (a.distance(b) / 0.25).ceil().max(1.0) as i32;
    (0..=steps).all(|i| {
        let c = cell_of(a.lerp(b, i as f32 / steps as f32));
        !is_solid(world.get(c.0, c.1, c.2))
    })
}

/// Hedefini secer ya da birakir: en yakin oyuncu. Yeni hedefi gormesi gerekir,
/// kovaladigini duvarin arkasinda da birakmaz.
pub(super) fn hunt(m: &mut Mob, world: &World, prey: &[Prey]) {
    let near = prey.iter().min_by(|a, b| a.feet.distance_squared(m.pos).total_cmp(&b.feet.distance_squared(m.pos)));
    let chasing = matches!(m.ai, AiState::Chase(_));
    let range = if chasing { LOSE } else { NOTICE };
    match near.filter(|p| p.feet.distance(m.pos) <= range && (chasing || sees(world, m.pos, p.feet))) {
        Some(p) => m.ai = AiState::Chase(p.feet),
        None if chasing => {
            m.ai = AiState::Idle;
            m.ai_timer = 1.0;
        }
        None => {}
    }
}

/// Yetistiyse vurur
fn try_bite(m: &mut Mob, world: &World, prey: &[Prey], dt: f32) -> Option<Bite> {
    m.attack_timer = (m.attack_timer - dt).max(0.0);
    if m.attack_timer > 0.0 || !m.alive() {
        return None;
    }
    let hit = prey.iter().find(|p| {
        horizontal_d2(p.feet, m.pos) <= REACH * REACH && (p.feet.y - m.pos.y).abs() <= REACH_Y && sees(world, m.pos, p.feet)
    })?;
    m.attack_timer = ATTACK_INTERVAL;
    let away = vec3(hit.feet.x - m.pos.x, 0.0, hit.feet.z - m.pos.z).normalize_or_zero();
    Some(Bite { target: hit.id, dir: away })
}

impl Mobs {
    /// Zombilerin ortak karesi: vuruslar, gun dogunca olme, ust uste binmeme
    pub(super) fn tick_zombies(&mut self, world: &World, dt: f32) {
        let day = crate::daytime::daylight(world.time_of_day) > BRIGHT;
        for i in 0..self.list.len() {
            if self.list[i].kind != MobKind::Zombie {
                continue;
            }
            let sun = day && self.list[i].night_born && self.rand() < dt * 0.5;
            let pos = self.list[i].pos;
            let push = self
                .list
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != i && o.kind == MobKind::Zombie && o.alive() && o.pos.distance_squared(pos) < 0.64)
                .fold(Vec3::ZERO, |sum, (j, o)| {
                    let away = vec3(pos.x - o.pos.x, 0.0, pos.z - o.pos.z).normalize_or_zero();
                    // Tam ust uste: numaraya gore ayri yonlere
                    sum + if away == Vec3::ZERO { vec3(if i < j { 1.0 } else { -1.0 }, 0.0, 0.0) } else { away }
                });
            let m = &mut self.list[i];
            m.knock += push * 6.0 * dt;
            if sun && m.alive() {
                m.death_timer = Some(0.0);
            }
            if let Some(bite) = try_bite(m, world, &self.prey, dt) {
                self.bites.push(bite);
            }
        }
    }

    /// Siradaki vurus; kalmadiysa None
    pub fn pop_bite(&mut self) -> Option<Bite> {
        self.bites.pop()
    }

    /// Geceyse rastgele bir oyuncunun cevresinde bir zombi dogurmayi dener
    pub(super) fn try_spawn_zombie(&mut self, world: &World, players: &[Vec3]) {
        let dark = crate::daytime::daylight(world.time_of_day) < DARK;
        if !dark || self.prey.is_empty() || self.list.len() >= ACTIVE_CAP || super::models::find(super::models::ZOMBIE_NAME).is_none() {
            return;
        }
        let turn = (self.rand() * self.prey.len() as f32) as usize;
        let center = self.prey[turn.min(self.prey.len() - 1)].feet;
        let near = |m: &&Mob| m.kind == MobKind::Zombie && horizontal_d2(m.pos, center) <= CAP_RADIUS * CAP_RADIUS;
        let mapped = self.stored_near(center, CAP_RADIUS).filter(|(kind, _)| *kind == MobKind::Zombie).count();
        if self.list.iter().filter(near).count() + mapped >= CAP {
            return;
        }
        let (angle, dist) = (self.rand() * TAU, self.rand_range(SPAWN_MIN, SPAWN_MAX));
        let (x, z) = ((center.x + angle.cos() * dist).round() as i32, (center.z + angle.sin() * dist).round() as i32);
        let Some(y) = surface(world, x, z) else {
            return;
        };
        let pos = vec3(x as f32, y as f32 + 0.5, z as f32);
        if nearest_d2(pos, players) < SPAWN_MIN * SPAWN_MIN * 0.8 || ai::collides(world, pos, MobKind::Zombie) {
            return;
        }
        let yaw = self.rand() * TAU - std::f32::consts::PI;
        self.spawn(MobKind::Zombie, pos, yaw);
        if let Some(m) = self.list.last_mut() {
            m.night_born = true;
        }
    }
}

/// Sutunun en ustteki dogal, karanlik zemini (evlerin catisinda dogmaz)
fn surface(world: &World, x: i32, z: i32) -> Option<i32> {
    if !world.is_full(x.div_euclid(16), z.div_euclid(16)) {
        return None;
    }
    let y = (1..CH - 3).rev().find(|&y| {
        let b = world.get(x, y, z);
        b != AIR && !crate::blocks::is_plant(b)
    })?;
    let natural = matches!(world.get(x, y, z), GRASS | DIRT | SAND | SNOW | STONE);
    (natural && world.light_at(x, y + 1, z) & 15 <= LIT).then_some(y)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{flat_world, run, GROUND};
    use super::*;
    use crate::PLANKS;

    const NIGHT: f32 = 14.0;

    fn prey(x: f32) -> Vec<Prey> {
        vec![Prey { id: None, feet: vec3(x, GROUND, 0.0) }]
    }

    #[test]
    fn zombie_chases_and_bites() {
        let world = flat_world();
        let mut mobs = Mobs::new();
        mobs.prey = prey(0.0);
        let id = mobs.spawn(MobKind::Zombie, vec3(10.0, GROUND, 0.0), 0.0);
        run(&mut mobs, &world, 6.0, &[Vec3::ZERO], false);
        assert!(mobs.get(id).unwrap().pos.x < 2.5, "yaklasir");
        let bite = mobs.pop_bite().expect("vurur");
        assert!(bite.target.is_none() && bite.dir.x < -0.9, "zombiden uzaga iter: {bite:?}");
        // Vurulunca kacmaz
        mobs.hurt(id, 1, Vec3::ZERO, true);
        assert!(mobs.get(id).unwrap().ai != AiState::Flee);
        // Kovalanacak kimse kalmayinca birakir
        mobs.prey.clear();
        run(&mut mobs, &world, 0.1, &[Vec3::ZERO], false);
        assert_eq!(mobs.get(id).unwrap().ai, AiState::Idle);
    }

    #[test]
    fn walls_stop_bites() {
        let mut world = flat_world();
        for z in -12..=12 {
            for y in 11..=13 {
                world.set(2, y, z, PLANKS);
            }
        }
        let mut mobs = Mobs::new();
        mobs.prey = prey(1.0);
        mobs.spawn(MobKind::Zombie, vec3(3.0, GROUND, 0.0), 0.0);
        run(&mut mobs, &world, 4.0, &[Vec3::ZERO], false);
        assert_eq!(mobs.pop_bite(), None);
    }

    #[test]
    fn born_at_night_gone_by_day_and_never_saved() {
        let mut world = flat_world();
        let mut mobs = Mobs::new();
        mobs.prey = prey(0.0);
        let players = [vec3(0.0, GROUND, 0.0)];
        // Yuklu alanin disina yuruyen haritada sayilir
        let count = |m: &Mobs| m.dots(&players).filter(|d| d.kind == MobKind::Zombie).count();
        world.time_of_day = crate::daytime::START_HOUR;
        run(&mut mobs, &world, 60.0, &players, true);
        assert_eq!(count(&mobs), 0, "gunduz dogmaz");
        world.time_of_day = NIGHT;
        run(&mut mobs, &world, 90.0, &players, true);
        // CAP yalnizca oyuncunun yakinini sayar: uzaga yuruyenler fazladandir
        assert!((1..=2 * CAP).contains(&count(&mobs)), "{}", count(&mobs));
        assert!(mobs.saved().iter().all(|m| m.kind != MobKind::Zombie));
        world.time_of_day = crate::daytime::START_HOUR;
        // Elle cagrilan gunduz de kalir
        let called = mobs.spawn(MobKind::Zombie, vec3(5.0, GROUND, 0.0), 0.0);
        run(&mut mobs, &world, 25.0, &players, false);
        assert_eq!(count(&mobs), 1);
        assert!(mobs.get(called).is_some());
    }

    #[test]
    fn torch_light_keeps_them_away() {
        let mut world = flat_world();
        assert_eq!(surface(&world, 5, 5), Some(10));
        let chunk = world.chunks.get_mut(&(0, 0)).unwrap();
        chunk.light = vec![crate::world::light::pack(15, 10); chunk.blocks.len()];
        assert_eq!(surface(&world, 5, 5), None);
    }
}
