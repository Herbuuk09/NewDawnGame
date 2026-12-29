//! Hayvan dogurma: oyuncularin cevresinde, cimen ustunde, suru halinde.
//! Yogunluk siniri saklanan hayvanlari da sayar: geri donulen yere yeni suru
//! eklenip durmaz.
use super::store::{horizontal_d2, ACTIVE_CAP};
use super::{ai, MobKind, Mobs};
use crate::world::{World, LAYER};
use crate::blocks::is_plant;
use crate::{AIR, CH, GRASS};
use macroquad::prelude::*;
use std::f32::consts::TAU;

/// Bir oyuncunun cevresinde sayilan alan (yatay blok) ve oradaki en fazla
/// hayvan (etkin + saklanan)
pub const LOCAL_RADIUS: f32 = 48.0;
pub const LOCAL_CAP: usize = 10;
/// Oyuncudan dogma uzakligi (yatay blok)
const SPAWN_MIN: f32 = 20.0;
const SPAWN_MAX: f32 = 40.0;
/// Hicbir oyuncuya bundan yakin dogmaz (baska oyuncunun dibinde belirmesin)
const SPAWN_CLEAR: f32 = 16.0;

/// (x, z) sutununda hayvan dogabilecek cimen blogunun y'si: sutunun en ustteki
/// blogu CIMEN, ustunde 2 blok bos (hava ya da ot). Chunk'in blok verisi bellekte degilse
/// (yuklenmemis / uzak chunk) None: World::get orayi duvar sayar, kullanilmaz.
pub fn find_spawn_surface(world: &World, x: i32, z: i32) -> Option<i32> {
    let chunk = world.chunks.get(&(x.div_euclid(16), z.div_euclid(16)))?;
    if !chunk.is_full() {
        return None;
    }
    let open = |y: i32| {
        let b = world.get(x, y, z);
        b == AIR || is_plant(b)
    };
    let top = ((chunk.blocks.len() / LAYER) as i32 - 1).min(CH - 3);
    for y in (1..=top).rev() {
        let b = world.get(x, y, z);
        if b == AIR || is_plant(b) {
            continue;
        }
        // Su, yaprak, kum...: burada dogmaz
        return (b == GRASS && open(y + 1) && open(y + 2)).then_some(y);
    }
    None
}

/// Siradaki oyuncunun cevresinde hayvan azsa 1-3 hayvanlik bir suru dogurmayi dene
pub fn try_spawn(mobs: &mut Mobs, world: &World, players: &[Vec3]) {
    if players.is_empty() || mobs.list.len() >= ACTIVE_CAP {
        return;
    }
    mobs.spawn_turn = (mobs.spawn_turn + 1) % players.len();
    let center = players[mobs.spawn_turn];
    let local = mobs
        .list
        .iter()
        .filter(|m| m.kind != MobKind::Zombie && horizontal_d2(m.pos, center) <= LOCAL_RADIUS * LOCAL_RADIUS)
        .count()
        + mobs.stored_near(center, LOCAL_RADIUS).filter(|(kind, _)| *kind != MobKind::Zombie).count();
    if local >= LOCAL_CAP {
        return;
    }
    let angle = mobs.rand() * TAU;
    let dist = SPAWN_MIN + (SPAWN_MAX - SPAWN_MIN) * mobs.rand();
    let x = (center.x + angle.cos() * dist).round() as i32;
    let z = (center.z + angle.sin() * dist).round() as i32;
    let kind = if mobs.rand() < 0.5 { MobKind::Cow } else { MobKind::Sheep };
    let herd = 1 + (mobs.rand() * 3.0) as usize;
    let herd = herd.min(LOCAL_CAP - local).min(ACTIVE_CAP - mobs.list.len());
    for i in 0..herd {
        // Ilki secilen yerde, digerleri 2 blok cevresinde
        let (ox, oz) = if i == 0 {
            (0, 0)
        } else {
            ((mobs.rand() * 5.0) as i32 - 2, (mobs.rand() * 5.0) as i32 - 2)
        };
        let (sx, sz) = (x + ox, z + oz);
        let Some(y) = find_spawn_surface(world, sx, sz) else {
            continue;
        };
        let pos = vec3(sx as f32, y as f32 + 0.5, sz as f32);
        let near_player = players
            .iter()
            .any(|p| horizontal_d2(pos, *p) < SPAWN_CLEAR * SPAWN_CLEAR);
        let taken = mobs.list.iter().any(|m| m.pos.distance_squared(pos) < 1.0);
        if near_player || taken || ai::collides(world, pos, kind) {
            continue;
        }
        let yaw = mobs.rand() * TAU - std::f32::consts::PI;
        mobs.spawn(kind, pos, yaw);
    }
}
