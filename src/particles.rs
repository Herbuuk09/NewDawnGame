//! Blok kirilinca sacilan kucuk parcaciklar (Ayarlar > Detay > Parcaciklar).
use super::blocks::face_color;
use super::world::{cell_of, is_solid, World};
use macroquad::prelude::*;

/// Ayni anda en fazla parcacik (eski olanlar atilir)
const MAX_PARTICLES: usize = 400;
/// Kirilan blok basina parcacik
const PER_BLOCK: usize = 14;
const LIFETIME: f32 = 0.9;
const SIZE: f32 = 0.11;

struct Particle {
    pos: Vec3,
    vel: Vec3,
    color: Color,
    age: f32,
}

pub struct Particles {
    items: Vec<Particle>,
    seed: u32,
}

impl Particles {
    pub fn new() -> Particles {
        Particles {
            items: Vec::new(),
            seed: 0x2545_F491,
        }
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Kirilan blogun icinden, blogun renginde parcaciklar
    pub fn burst(&mut self, cell: (i32, i32, i32), block: u8) {
        self.throw(vec3(cell.0 as f32, cell.1 as f32, cell.2 as f32), 0.8, PER_BLOCK, block);
    }

    /// Balta vurdukca odundan sicrayan yongalar
    pub fn chips(&mut self, at: Vec3, block: u8) {
        self.throw(at, 0.15, 5, block);
    }

    fn throw(&mut self, center: Vec3, size: f32, count: usize, block: u8) {
        for _ in 0..count {
            if self.items.len() >= MAX_PARTICLES {
                self.items.remove(0);
            }
            let offset = vec3(self.rand() - 0.5, self.rand() - 0.5, self.rand() - 0.5) * size;
            let vel = vec3(
                (self.rand() - 0.5) * 3.0,
                1.5 + self.rand() * 2.5,
                (self.rand() - 0.5) * 3.0,
            );
            let shade = 0.75 + self.rand() * 0.35;
            let age = self.rand() * 0.2;
            self.items.push(Particle {
                pos: center + offset,
                vel,
                color: face_color(block, 1, shade, 1.0),
                age,
            });
        }
    }

    /// Dagilan kemiklerin tozu: `at` govdede bir nokta (uzunlugu ve eni -1..1)
    pub fn dust(&mut self, dt: f32, at: impl Fn(f32, f32) -> Vec3) {
        if self.rand() > dt * 45.0 || self.items.len() >= MAX_PARTICLES {
            return;
        }
        let pos = at(self.rand() * 2.0 - 1.0, self.rand() * 2.0 - 1.0);
        let vel = vec3((self.rand() - 0.5) * 0.9, 1.2 + self.rand() * 1.6, (self.rand() - 0.5) * 0.9);
        let shade = 0.62 + self.rand() * 0.25;
        let age = 0.15 + self.rand() * 0.35;
        self.items.push(Particle { pos, vel, color: Color::new(shade, shade * 0.96, shade * 0.86, 1.0), age });
    }

    pub fn update(&mut self, world: &World, dt: f32) {
        for p in &mut self.items {
            p.age += dt;
            p.vel.y -= 18.0 * dt;
            let next = p.pos + p.vel * dt;
            let c = cell_of(next);
            if is_solid(world.get(c.0, c.1, c.2)) {
                // Zemine degince sekmeden dur
                p.vel = Vec3::ZERO;
            } else {
                p.pos = next;
            }
        }
        self.items.retain(|p| p.age < LIFETIME);
    }

    pub fn draw(&self) {
        for p in &self.items {
            // Omrunun sonunda kuculerek kaybolur
            let s = SIZE * (1.0 - (p.age / LIFETIME).powi(2)).max(0.2);
            draw_cube(p.pos, Vec3::splat(s), None, p.color);
        }
    }
}
