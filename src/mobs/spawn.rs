//! Suruler: gizli harita karelere bolunur, bir kare ilk kez MAP_RADIUS icine
//! girince uzerine cimene suru konur. Boylece uzaklar da doludur ve hicbir
//! hayvan oyuncunun gozunun onunde dogmaz. Hangi karelere bakildigi kaydedilir:
//! avlanan suru dunyaya her giriste geri gelmez, azalan yere gunler icinde
//! yenisi gelir.
use super::store::{horizontal_d2, StoredMob, MAP_RADIUS};
use super::{MobKind, Mobs};
use crate::world::{hash2, map_surface, terrain_height, World};
use crate::GRASS;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

/// Karenin kenari (blok)
pub const CELL: i32 = 64;
/// Yeni karede suru olma olasiligi
const HERD_CHANCE: f32 = 0.45;
/// Bosalan kareye bir gunde yeni suru gelme olasiligi
const RETURN_CHANCE: f32 = 0.2;
/// Cevrede (yatay blok) bundan cok hayvan varken yenisi gelmez
const CROWD_RADIUS: f32 = 160.0;
const CROWD: usize = 12;
/// Bir kerede bakilan en fazla yeni kare
const CELLS_AT_ONCE: usize = 150;
/// Yeni suru fiziksel alandan en az bu kadar uzakta belirir (blok)
const OUT_OF_SIGHT: f32 = 60.0;

fn middle(cell: (i32, i32)) -> Vec3 {
    vec3((cell.0 as f32 + 0.5) * CELL as f32, 0.0, (cell.1 as f32 + 0.5) * CELL as f32)
}

impl Mobs {
    /// Oyuncularin haritasina giren karelere suru yerlestirir
    pub(super) fn populate(&mut self, world: &World, players: &[Vec3]) {
        let around = (MAP_RADIUS / CELL as f32).ceil() as i32;
        let mut left = CELLS_AT_ONCE;
        for p in players {
            let center = ((p.x as i32).div_euclid(CELL), (p.z as i32).div_euclid(CELL));
            for z in center.1 - around..=center.1 + around {
                for x in center.0 - around..=center.0 + around {
                    let cell = (x, z);
                    if self.cells.get(&cell) == Some(&world.day) || horizontal_d2(middle(cell), *p) > MAP_RADIUS * MAP_RADIUS {
                        continue;
                    }
                    if left == 0 {
                        return;
                    }
                    left -= 1;
                    self.visit(cell, world, players);
                }
            }
        }
    }

    fn visit(&mut self, cell: (i32, i32), world: &World, players: &[Vec3]) {
        let known = self.cells.insert(cell, world.day).is_some();
        let chance = if known { RETURN_CHANCE } else { HERD_CHANCE };
        let day = if known { world.day } else { 0 };
        if hash2(cell.0, cell.1, world.seed ^ day.wrapping_mul(0x9E37_79B9) ^ 0x5EED) >= chance {
            return;
        }
        let at = middle(cell);
        if known {
            let clear = self.active_radius + OUT_OF_SIGHT;
            let bodies = self.list.iter().filter(|m| horizontal_d2(m.pos, at) < CROWD_RADIUS * CROWD_RADIUS).count();
            let seen = players.iter().any(|p| horizontal_d2(at, *p) < clear * clear);
            if seen || bodies + self.stored_near(at, CROWD_RADIUS).count() >= CROWD {
                return;
            }
        } else {
            // Eski kayitlarda kare bilgisi yok: hayvani olan kare dolu sayilir
            let half = CELL as f32 * 0.5;
            let inside = |p: Vec3| (p.x - at.x).abs() <= half && (p.z - at.z).abs() <= half;
            if self.list.iter().any(|m| inside(m.pos)) || self.stored_near(at, CELL as f32).any(|(_, p)| inside(p)) {
                return;
            }
        }
        self.settle(at, world);
    }

    /// Karenin icinde ayni turden 2-4 hayvanlik suru
    fn settle(&mut self, at: Vec3, world: &World) {
        let room = CELL as f32 * 0.7;
        let spot = at + vec3((self.rand() - 0.5) * room, 0.0, (self.rand() - 0.5) * room);
        let kind = if self.rand() < 0.5 { MobKind::Cow } else { MobKind::Sheep };
        let now = self.now();
        for _ in 0..2 + (self.rand() * 3.0) as usize {
            let (a, d) = (self.rand() * TAU, 1.0 + 5.0 * self.rand());
            let p = spot + vec3(a.cos() * d, 0.0, a.sin() * d);
            let (x, z) = (p.x.round() as i32, p.z.round() as i32);
            if map_surface(x, z, world.terrain(), 1) != GRASS {
                continue;
            }
            let pos = vec3(p.x, terrain_height(x, z, world.terrain()) as f32 + 0.5, p.z);
            let id = self.next_id;
            self.next_id += 1;
            // Hepsi ayni anda yurumeye baslamasin
            let until = now + (self.rand() * 0.3) as f64;
            let home = vec2(spot.x, spot.z);
            let yaw = a - PI;
            self.put(StoredMob {
                id,
                kind,
                pos,
                to: pos,
                start: now,
                arrive: now,
                until,
                yaw,
                hp: kind.max_hp(),
                home,
                roams: true,
                moved: true,
                night_born: false,
            });
            self.dirty = true;
        }
    }
}
