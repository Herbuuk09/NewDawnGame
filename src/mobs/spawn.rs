//! Hayvan dogurma (oyuncularin cevresinde, cimen ustunde, suru halinde) ve
//! oyunculardan cok uzaklasan hayvanlari silme.
use super::{ai, Mob, MobKind, Mobs};
use crate::world::{World, LAYER};
use crate::{AIR, CH, GRASS};
use macroquad::prelude::*;
use std::f32::consts::TAU;

/// Bir oyuncunun cevresinde sayilan alan (yatay blok) ve oradaki en fazla hayvan
pub const LOCAL_RADIUS: f32 = 48.0;
pub const LOCAL_CAP: usize = 10;
/// Dunyadaki en fazla hayvan
pub const GLOBAL_CAP: usize = 40;
/// Her oyuncudan bu kadar uzaktaki hayvan silinir (yatay blok)
pub const DESPAWN_DISTANCE: f32 = 96.0;
/// Oyuncudan dogma uzakligi (yatay blok)
const SPAWN_MIN: f32 = 20.0;
const SPAWN_MAX: f32 = 40.0;
/// Hicbir oyuncuya bundan yakin dogmaz (baska oyuncunun dibinde belirmesin)
const SPAWN_CLEAR: f32 = 16.0;

fn horizontal_d2(a: Vec3, b: Vec3) -> f32 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    dx * dx + dz * dz
}

/// (x, z) sutununda hayvan dogabilecek cimen blogunun y'si: sutunun en ustteki
/// blogu CIMEN, ustunde 2 blok hava. Chunk'in blok verisi bellekte degilse
/// (yuklenmemis / uzak chunk) None: World::get orayi duvar sayar, kullanilmaz.
pub fn find_spawn_surface(world: &World, x: i32, z: i32) -> Option<i32> {
    let chunk = world.chunks.get(&(x.div_euclid(16), z.div_euclid(16)))?;
    if !chunk.is_full() {
        return None;
    }
    let top = ((chunk.blocks.len() / LAYER) as i32 - 1).min(CH - 3);
    for y in (1..=top).rev() {
        let b = world.get(x, y, z);
        if b == AIR {
            continue;
        }
        // Su, yaprak, kum...: burada dogmaz
        return (b == GRASS && world.get(x, y + 1, z) == AIR && world.get(x, y + 2, z) == AIR).then_some(y);
    }
    None
}

/// Hicbir oyuncunun DESPAWN_DISTANCE'inda olmayan hayvanlari sil
pub fn despawn_far(list: &mut Vec<Mob>, players: &[Vec3]) {
    let d2 = DESPAWN_DISTANCE * DESPAWN_DISTANCE;
    list.retain(|m| players.iter().any(|p| horizontal_d2(m.pos, *p) <= d2));
}

/// Siradaki oyuncunun cevresinde hayvan azsa 1-3 hayvanlik bir suru dogurmayi dene
pub fn try_spawn(mobs: &mut Mobs, world: &World, players: &[Vec3]) {
    if players.is_empty() || mobs.list.len() >= GLOBAL_CAP {
        return;
    }
    mobs.spawn_turn = (mobs.spawn_turn + 1) % players.len();
    let center = players[mobs.spawn_turn];
    let local = mobs
        .list
        .iter()
        .filter(|m| horizontal_d2(m.pos, center) <= LOCAL_RADIUS * LOCAL_RADIUS)
        .count();
    if local >= LOCAL_CAP {
        return;
    }
    let angle = mobs.rand() * TAU;
    let dist = SPAWN_MIN + (SPAWN_MAX - SPAWN_MIN) * mobs.rand();
    let x = (center.x + angle.cos() * dist).round() as i32;
    let z = (center.z + angle.sin() * dist).round() as i32;
    let kind = if mobs.rand() < 0.5 { MobKind::Cow } else { MobKind::Sheep };
    let herd = 1 + (mobs.rand() * 3.0) as usize;
    let herd = herd.min(LOCAL_CAP - local).min(GLOBAL_CAP - mobs.list.len());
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
