//! Canli sesleri: oyuncunun duyabilecegi bir canli arada bir ses cikarir.
//! Bedeni olmayan (gizli haritadaki) canli da duyulur; kaya altindaki boguk.
use super::store::buried;
use super::{routine, MobKind, Mobs};
use crate::sound::Sound;
use crate::world::World;
use macroquad::prelude::*;

/// Bir canlinin cikardigi ses
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub sound: Sound,
    pub pos: Vec3,
    /// Yerin altindan gelir
    pub muffled: bool,
}

fn sound_of(kind: MobKind) -> Option<Sound> {
    match kind {
        MobKind::Cow => Some(Sound::Cow),
        MobKind::Sheep => Some(Sound::Sheep),
        MobKind::Zombie => Some(Sound::Zombie),
        MobKind::Custom(_) => None,
    }
}

impl Mobs {
    /// Yerel oyuncunun (`ear`) bu karede duydugu ses
    pub fn tick_voice(&mut self, world: &World, ear: Vec3, dt: f32) -> Option<Voice> {
        self.voice_timer -= dt;
        if self.voice_timer > 0.0 {
            return None;
        }
        self.voice_timer = self.rand_range(5.0, 12.0);
        let reach = Sound::Cow.reach().1;
        let bodies = self.list.iter().filter(|m| m.alive()).map(|m| (m.kind, m.pos));
        let near: Vec<(Sound, Vec3)> = bodies
            .chain(self.stored_near(ear, reach))
            .filter(|(_, p)| p.distance_squared(ear) < reach * reach)
            // Dinlenen canli sessizdir
            .filter(|(kind, _)| !routine::resting(*kind, world.time_of_day))
            .filter_map(|(kind, p)| Some((sound_of(kind)?, p)))
            .collect();
        if near.is_empty() {
            return None;
        }
        let (sound, pos) = near[(self.rand() * near.len() as f32) as usize];
        Some(Voice { sound, pos, muffled: buried(world, pos) && !buried(world, ear) })
    }
}
