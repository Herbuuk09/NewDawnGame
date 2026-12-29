//! Gunluk rutin: canli gunduz yuvasinin cevresinde otlar, oglen ve gece
//! dinlenir. Yakindaki (fiziksel) ve gizli haritadaki canli ayni rutini yasar.
use super::MobKind;
use crate::world::World;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

/// Otlarken ve dinlenirken yuvasindan en fazla bu kadar uzaklasir (blok)
const GRAZE_REACH: f32 = 28.0;
const REST_REACH: f32 = 8.0;

/// Dunyanin baslangicindan beri gecen oyun saati
pub fn clock(world: &World) -> f64 {
    world.day as f64 * crate::daytime::HOURS_PER_DAY as f64 + world.time_of_day as f64
}

/// Bir oyun saati kac gercek saniye
pub fn secs_per_hour() -> f64 {
    crate::tuning::get().day_minutes.max(1.0) as f64 * 60.0 / crate::daytime::HOURS_PER_DAY as f64
}

/// Bu saatte dinlenir mi? (zombi dinlenmez)
pub fn resting(kind: MobKind, hour: f32) -> bool {
    let h = hour.rem_euclid(crate::daytime::HOURS_PER_DAY);
    kind != MobKind::Zombie && ((10.5..19.0).contains(&h) || (4.6..5.4).contains(&h))
}

/// Yuvasindan ne kadar uzaklasabilir
pub fn reach(resting: bool) -> f32 {
    if resting {
        REST_REACH
    } else {
        GRAZE_REACH
    }
}

/// Yurunecek yon: yuvasina yakinsa rastgele, uzaksa yuvasina dogru. Donemedigi
/// yuvayi yavasca birakir (kapatilan hayvan duvara yuruyup durmasin).
pub fn heading(pos: Vec3, home: &mut Vec2, reach: f32, r: f32) -> f32 {
    let to = *home - vec2(pos.x, pos.z);
    if to.length() <= reach {
        return r * TAU - PI;
    }
    *home -= to * 0.2;
    to.y.atan2(to.x) + (r - 0.5) * 1.2
}
