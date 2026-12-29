//! Kenara tutunup cikma: havadayken ziplama tusuna yeniden basilinca, oyuncunun
//! onunde ellerinin yetistigi bir kenar varsa tutunup asili kalir. Bir basis
//! daha yukari ceker, Ctrl ya da egilme tusu birakir. Kenar yoksa hicbir sey olmaz (havada
//! ikinci ziplama degildir). Yalnizca ziplayisin
//! basladigi yerin iki blok ustune kadar olan kenarlar tutulur.
use crate::player::{HALF_W, TICK};
use crate::world::{collides, solid_top, World};
use macroquad::prelude::*;

/// Tutulan kenar ayaktan en az / en cok bu kadar yukarida
const LOW: f32 = 0.5;
const REACH: f32 = 2.05;
/// Kenar, ayagin son bastigi yerden en cok bu kadar yukarida
const HIGHEST: f32 = 2.05;
/// Normal ziplamayla zaten cikilan yukseklik: yukselirken tutunmaya gerek yok
const JUMPED: f32 = 1.05;
/// Asiliyken ayaklar kenarin bu kadar altinda; daha az yer varsa tutunmaz
const HANG_DEPTH: f32 = 1.85;
const MIN_DEPTH: f32 = 1.2;
/// Tutunduktan sonra asili duruma gecis (sn)
const SETTLE_SECS: f32 = 0.18;
/// Cekilme (dikey) ve ustune gecme (yatay) bu anlarda biter / baslar (0..1)
const HANG: f32 = 0.10;
const UP: f32 = 0.74;

/// Tutulan bir kenar
#[derive(Clone, Copy)]
pub struct Ledge {
    from: Vec3,
    /// Asili kaldigi ve ustunde durdugu yer
    hang: Vec3,
    to: Vec3,
    /// Ellerin tuttugu kenar noktasi
    pub grip: Vec3,
    /// Yukari cekiliyor (degilse asili)
    climbing: bool,
    /// Tutunmanin ya da cikisin gecen kismi (0..1) ve butun suresi (sn)
    t: f32,
    secs: f32,
}

fn smooth(a: f32, b: f32, t: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

impl Ledge {
    /// `pos`ta havada duran oyuncunun baktigi yonde tutabilecegi kenar.
    /// `ground`: son bastigi yerin yuksekligi, `rising`: hala yukseliyor
    pub fn find(world: &World, pos: Vec3, yaw: f32, ground: f32, rising: bool) -> Option<Ledge> {
        let dir = vec3(yaw.cos(), 0.0, yaw.sin());
        let highest = ((pos.y + REACH).min(ground + HIGHEST) * 2.0).floor() as i32;
        let lowest = ((pos.y + LOW) * 2.0).ceil() as i32;
        // En yakin sutun; onun da en yuksek bos ustu
        let to = (4..=19).find_map(|i| {
            let at = pos + dir * (i as f32 * 0.05);
            (lowest..=highest).rev().map(|h| vec3(at.x, h as f32 * 0.5, at.z)).find(|&p| {
                solid_top(world, p - Vec3::Y * 0.04) == Some(p.y) && !collides(world, p)
            })
        })?;
        if rising && to.y <= ground + JUMPED {
            return None;
        }
        let near = (0..=10).map(|i| pos.lerp(vec3(to.x, pos.y, to.z), 1.0 - i as f32 * 0.1)).find(|&p| !collides(world, p))?;
        // Bas yukari cikarken ve kenarin ustune gecerken bir yere carpmasin
        let rise = to.y - pos.y;
        let above = vec3(near.x, to.y, near.z);
        let clear = (1..=8).all(|i| !collides(world, near + Vec3::Y * (rise * i as f32 / 8.0)))
            && (0..=5).all(|i| !collides(world, above.lerp(to, i as f32 / 5.0)));
        if !clear {
            return None;
        }
        // Asili kalacagi yere iner (ayagi bir yere degene kadar) ya da cekilir
        let low = to.y - HANG_DEPTH;
        let mut hang = near;
        while hang.y > low && !collides(world, hang - Vec3::Y * 0.05) {
            hang.y -= 0.05;
        }
        hang.y = hang.y.max(low);
        if to.y - hang.y < MIN_DEPTH {
            return None;
        }
        Some(Ledge { from: pos, hang, to, grip: above + dir * (HALF_W + 0.06), climbing: false, t: 0.0, secs: SETTLE_SECS })
    }

    /// `pos`tan yukari cekilmeye baslar
    pub fn climb(&mut self, pos: Vec3) {
        if !self.climbing {
            *self = Ledge { from: pos, climbing: true, t: 0.0, secs: 0.34 + 0.17 * (self.to.y - pos.y), ..*self };
        }
    }

    /// Cikisin gecen kismi (asiliyken 0)
    pub fn progress(&self) -> f32 {
        if self.climbing { self.t } else { 0.0 }
    }

    /// Bir fizik tiki ilerler; ayaklarin yeni yeri. Kenar yok olduysa None.
    pub fn advance(&mut self, world: &World) -> Option<Vec3> {
        if solid_top(world, self.to - Vec3::Y * 0.04) != Some(self.to.y) {
            return None;
        }
        self.t = (self.t + TICK / self.secs).min(1.0);
        if !self.climbing {
            return Some(self.from.lerp(self.hang, smooth(0.0, 1.0, self.t)));
        }
        let side = self.from.lerp(self.hang, smooth(0.0, 0.35, self.t)).lerp(self.to, smooth(UP - 0.02, 1.0, self.t));
        Some(vec3(side.x, self.from.y + (self.to.y - self.from.y) * smooth(HANG, UP, self.t), side.z))
    }

    /// Ustune cikti
    pub fn done(&self) -> bool {
        self.climbing && self.t >= 1.0
    }
}
