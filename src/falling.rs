//! Devrilen agaclar: en altindan kesilen agac (dallari ve yapraklariyla birlikte)
//! gicirdayarak agir agir yatar, yere carpip seker, sonra ucundan dibine dogru
//! dagilarak kutuklerini birakir.
use crate::blocks::{is_branch, AIR, LEAVES, STICK, WOOD};
use crate::character::CubeBatch;
use crate::particles::Particles;
use crate::sight::{sight_id, Seen};
use crate::world::{cell_of, is_solid, tree_parts, TreePart, World};
use crate::Cell;
use macroquad::prelude::*;
use std::collections::HashMap;

/// Baslangictaki egiklik (radyan) ve acisal hiz: agac once neredeyse kimildamaz
const LEAN: f32 = 0.02;
const PUSH: f32 = 0.035;
/// Yercekimi (blok / sn^2) ve yapraklarin hava direnci
const GRAVITY: f32 = 11.0;
const DRAG: f32 = 0.10;
/// Bosluga devrilen agac bu acida durur
const MAX_ANGLE: f32 = 2.0;
/// Bir adimda en fazla gecen sure: hizli duserken yerin icinden gecmesin
const STEP: f32 = 1.0 / 60.0;
/// Carpinca hizin geri donen payi; bundan yavas carpan agac artik sekmez
const BOUNCE: f32 = 0.16;
const SETTLED: f32 = 0.30;
/// Yerde yattigi sure, dagilmanin uctan dibe varmasi, bir blogun kuculmesi (sn)
const LIE: f32 = 0.8;
const SPREAD: f32 = 1.7;
const SHRINK: f32 = 0.35;
/// Yere sacilan esya yiginlari (govde boyunca)
const PILES: usize = 4;

struct FallingTree {
    /// Uzerinde dondugu nokta (kesilen blogun ustu, devrildigi kenar)
    pivot: Vec3,
    /// Devrildigi yatay yon
    dir: Vec3,
    /// Kesilen yerin altindaki bosluk (blok): govde altindaki kutuge oturur
    gap: f32,
    blocks: Vec<(Cell, u8)>,
    parts: Vec<TreePart>,
    /// En yuksek blogun donme noktasina uzakligi
    length: f32,
    angle: f32,
    speed: f32,
    age: f32,
    /// Govdenin yaylanmasi (radyan): ucu hizlanirken geride kalir
    flex: f32,
    flex_speed: f32,
    rustled: bool,
    crashed: bool,
    /// Yerde gecen sure; None: hala dusuyor
    down: Option<f32>,
    /// Bu oyuncu kesti (esyalari o sacar): dal basina cubuk
    sticks: Option<u32>,
    /// Dagilirken dusecekler: (yerde gecen sure, yer, esya, adet)
    loot: Vec<(f32, Vec3, u8, u32)>,
}

/// Bu karede olan
#[derive(Debug, PartialEq)]
pub enum TreeEvent {
    /// Kesildi, gicirdamaya basladi
    Creak(Vec3),
    /// Yapraklar hisirdar (havada ya da dagilirken)
    Rustle(Vec3),
    /// Yere carpti
    Crash(Vec3),
    /// Esya biraktigi yer, esya, adet (yalniz kesen oyuncuda)
    Drop(Vec3, u8, u32),
}

impl FallingTree {
    /// Kesilen bosluga iner: govde, altindaki kutugun ustune oturur
    fn sink(&self) -> f32 {
        (GRAVITY * 0.5 * self.age * self.age).min(self.gap)
    }

    fn matrix(&self) -> Mat4 {
        // Kopmak uzereyken titrer
        let shiver = 0.004 * (self.age * 27.0).sin() * (-self.age * 1.2).exp();
        Mat4::from_translation(self.pivot - Vec3::Y * self.sink()) * Mat4::from_axis_angle(Vec3::Y.cross(self.dir), self.angle + shiver)
    }

    /// Govdeye gore yerin egilmis hali: uca dogru artarak geride kalir
    fn bent(&self, p: Vec3) -> Vec3 {
        p - self.dir * (self.flex * p.y.max(0.0).powi(2) / self.length)
    }

    fn local(&self, c: Cell) -> Vec3 {
        vec3(c.0 as f32, c.1 as f32, c.2 as f32) - self.pivot
    }

    /// Govde kati bir seye degdi mi (yapraklari ezer gecer)
    fn touches(&self, world: &World) -> bool {
        let m = self.matrix();
        let under = m.transform_vector3(self.dir) * 0.45;
        self.blocks.iter().filter(|b| b.1 == WOOD).map(|b| self.local(b.0)).filter(|p| p.y > 1.5).any(|p| {
            let at = cell_of(m.transform_point3(p) + under);
            let b = world.get(at.0, at.1, at.2);
            is_solid(b) && b != LEAVES
        })
    }

    /// Blogun kuculmeye basladigi an (`down` ile ayni saat): uctan dibe
    fn fades_at(&self, p: Vec3) -> f32 {
        let c = self.pivot + p;
        let turn = (c.x * 12.9898 + c.y * 78.233 + c.z * 37.719).sin().abs() * 437.585 % 1.0;
        LIE + SPREAD * (0.85 * (1.0 - p.y / self.length).clamp(0.0, 1.0) + 0.15 * turn)
    }

    /// Blogun kalan boyu (1 butun, 0 yok oldu)
    fn left(&self, p: Vec3) -> f32 {
        let k = self.down.map_or(0.0, |d| ((d - self.fades_at(p)) / SHRINK).clamp(0.0, 1.0));
        1.0 - k * k * (3.0 - 2.0 * k)
    }

    /// Dagilirken birakacagi kutukler ve cubuklar
    fn find_loot(&self) -> Vec<(f32, Vec3, u8, u32)> {
        let m = self.matrix();
        let logs: (u8, u32, fn(u8) -> bool) = (WOOD, 1, |b| b == WOOD);
        let mut loot = Vec::new();
        for (item, each, from) in self.sticks.iter().flat_map(|&sticks| [logs, (STICK, sticks, is_branch)]).filter(|k| k.1 > 0) {
            let spots: Vec<Vec3> = self.blocks.iter().filter(|b| from(b.1)).map(|b| self.local(b.0)).collect();
            for pile in spots.chunks(spots.len().div_ceil(PILES).max(1)) {
                let at = pile[pile.len() / 2];
                loot.push((self.fades_at(at) + SHRINK * 0.5, m.transform_point3(at), item, pile.len() as u32 * each));
            }
        }
        loot
    }

    /// Hepsinden gorunur parcacik cikmasin: yapraklarin on altida biri
    fn puff(&self, particles: &mut Particles, chosen: impl Fn(Vec3, u8) -> bool) {
        let m = self.matrix();
        let each = (self.blocks.len() / 16).max(1);
        for (i, &(c, b)) in self.blocks.iter().enumerate() {
            let p = self.local(c);
            if (b == WOOD || i % each == 0) && chosen(p, b) {
                particles.burst(cell_of(m.transform_point3(p)), b);
            }
        }
    }

    /// Yatar, carpar, seker; durunca `down` baslar
    fn fall(&mut self, world: &World, dt: f32, mut particles: Option<&mut Particles>, events: &mut Vec<TreeEvent>) {
        let mut left = dt;
        while left > 0.0 && self.down.is_none() {
            let dt = left.min(STEP);
            left -= dt;
            self.age += dt;
            self.speed += (1.5 * GRAVITY / self.length * self.angle.sin() - DRAG * self.speed * self.speed.abs()) * dt;
            let before = self.angle;
            self.angle += self.speed * dt;
            if self.angle >= MAX_ANGLE {
                self.down = Some(0.0);
            } else if self.speed > 0.0 && self.touches(world) {
                self.angle = before;
                self.down = (self.speed < SETTLED).then_some(0.0);
                self.speed *= -BOUNCE;
                if !std::mem::replace(&mut self.crashed, true) {
                    events.push(TreeEvent::Crash(self.middle()));
                    if let Some(p) = particles.as_deref_mut() {
                        self.puff(p, |_, b| b != WOOD);
                    }
                }
            }
        }
        if self.angle > 0.45 && !std::mem::replace(&mut self.rustled, true) {
            events.push(TreeEvent::Rustle(self.middle()));
        }
        if self.down.is_some() {
            self.speed = 0.0;
            self.loot = self.find_loot();
            self.parts = local_parts(&self.blocks, true, self.pivot);
        }
    }

    fn middle(&self) -> Vec3 {
        self.matrix().transform_point3(Vec3::Y * self.length * 0.6)
    }

    /// Yok olduysa false
    fn update(&mut self, world: &World, dt: f32, particles: Option<&mut Particles>, events: &mut Vec<TreeEvent>) -> bool {
        if self.age == 0.0 {
            events.push(TreeEvent::Creak(self.pivot));
        }
        let dt = dt.min(0.25);
        let Some(before) = self.down else {
            self.fall(world, dt, particles, events);
            self.spring(dt);
            return true;
        };
        self.spring(dt);
        let now = before + dt;
        self.down = Some(now);
        let passed = |t: f32| (before..now).contains(&t);
        if let Some(p) = particles {
            self.puff(p, |at, _| passed(self.fades_at(at) + SHRINK * 0.4));
        }
        if passed(LIE) || passed(LIE + SPREAD * 0.55) {
            events.push(TreeEvent::Rustle(self.middle()));
        }
        self.loot.retain(|&(t, at, item, count)| {
            let falls = t < now;
            if falls {
                events.push(TreeEvent::Drop(at, item, count));
            }
            !falls
        });
        now < LIE + SPREAD + SHRINK
    }

    fn spring(&mut self, dt: f32) {
        let mut left = dt;
        while left > 0.0 {
            let dt = left.min(STEP);
            left -= dt;
            self.flex_speed += ((0.055 * self.speed - self.flex) * 90.0 - self.flex_speed * 4.0) * dt;
            // Ucu yerin altina girmesin
            self.flex = (self.flex + self.flex_speed * dt).max(-0.012);
        }
    }
}

/// Agacin yuzleri, donme noktasina gore
fn local_parts(blocks: &[(Cell, u8)], hidden: bool, pivot: Vec3) -> Vec<TreePart> {
    let mut parts = tree_parts(blocks, hidden);
    for p in &mut parts {
        p.cell -= pivot;
        p.corners.iter_mut().for_each(|c| *c -= pivot);
    }
    parts
}

#[derive(Default)]
pub struct FallingTrees {
    items: Vec<FallingTree>,
}

impl FallingTrees {
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// `cut`in ustundeki `cells` dunyadan kalkar ve `dir` yonune devrilmeye
    /// baslar. `sticks`: bu oyuncu kestiyse dal basina cubuk.
    pub fn fell(&mut self, world: &mut World, cut: Cell, dir: Vec2, cells: &[Cell], sticks: Option<u32>) {
        let blocks: Vec<(Cell, u8)> = cells
            .iter()
            .map(|&c| (c, world.get(c.0, c.1, c.2)))
            .filter(|&(_, b)| matches!(b, WOOD | LEAVES) || is_branch(b))
            .collect();
        for &(c, _) in &blocks {
            world.set(c.0, c.1, c.2, AIR);
        }
        if blocks.is_empty() {
            return;
        }
        let dir = Vec2::normalize_or(dir, Vec2::X).extend(0.0).xzy();
        let pivot = vec3(cut.0 as f32, cut.1 as f32 + 0.5, cut.2 as f32) + dir * 0.5;
        let below = (1..8).take_while(|d| !is_solid(world.get(cut.0, cut.1 - d, cut.2))).count();
        self.items.push(FallingTree {
            pivot,
            dir,
            gap: 1.0 + below as f32,
            parts: local_parts(&blocks, false, pivot),
            length: blocks.iter().map(|b| b.0 .1 as f32 - pivot.y).fold(3.0, f32::max),
            blocks,
            angle: LEAN,
            speed: PUSH,
            age: 0.0,
            flex: 0.0,
            flex_speed: 0.0,
            rustled: false,
            crashed: false,
            down: None,
            sticks,
            loot: Vec::new(),
        });
    }

    pub fn update(&mut self, world: &World, dt: f32, mut particles: Option<&mut Particles>) -> Vec<TreeEvent> {
        let mut events = Vec::new();
        self.items.retain_mut(|t| t.update(world, dt, particles.as_deref_mut(), &mut events));
        events
    }

    /// Dunyadan cikiliyor: agaclar kalkar, henuz dusmemis esyalari doner
    pub fn finish(&mut self) -> Vec<(Vec3, u8, u32)> {
        let loot = |t: FallingTree| if t.down.is_some() { t.loot } else { t.find_loot() };
        self.items.drain(..).flat_map(loot).map(|(_, at, item, count)| (at, item, count)).collect()
    }

    pub(crate) fn draw(&self, textures: &HashMap<(u8, u8), Texture2D>, tint: impl Fn(Vec3) -> Color, seen: Seen) {
        if self.items.is_empty() {
            return;
        }
        // Yapraklarin saydam pikselleri arkalarini kapatmasin
        let cutout = cutout_material();
        if let Some(m) = &cutout {
            gl_use_material(m);
        }
        for (i, t) in self.items.iter().enumerate() {
            let m = t.matrix();
            let (foot, top) = (m.transform_point3(Vec3::ZERO), m.transform_point3(Vec3::Y * t.length));
            if !seen(sight_id(4, i as u64), foot.min(top) - 3.0, foot.max(top) + 3.0) {
                continue;
            }
            crate::character::set_light_tint(tint(m.transform_point3(vec3(0.0, 4.0, 0.0))));
            let mut batch = CubeBatch::new();
            for p in &t.parts {
                let left = t.left(p.cell);
                if left > 0.0 {
                    batch.shaded_quad(textures.get(&p.tex), &m, p.corners.map(|c| t.bent(p.cell + (c - p.cell) * left)), p.uv);
                }
            }
        }
        crate::character::clear_light_tint();
        if cutout.is_some() {
            gl_use_default_material();
        }
    }
}

fn cutout_material() -> Option<Material> {
    thread_local! {
        static MATERIAL: Option<Material> = load_material(
            ShaderSource::Glsl { vertex: &crate::render::portable(CUTOUT_VERTEX), fragment: &crate::render::portable(CUTOUT_FRAGMENT) },
            MaterialParams {
                pipeline_params: PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() },
                ..Default::default()
            },
        )
        .map_err(|e| eprintln!("Devrilen agac shader'i derlenemedi: {e}"))
        .ok();
    }
    MATERIAL.with(|m| m.clone())
}

const CUTOUT_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const CUTOUT_FRAGMENT: &str = r#"#version 100
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
    if (gl_FragColor.a < 0.5) discard;
}"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{cut_tree, find_tree};

    /// Bir agac kesilir: dunyadan bir seyi kalmaz, yatar ve butun kutukleri verir
    #[test]
    fn cut_tree_falls_and_gives_its_logs() {
        let mut world = World::new(7);
        let (x, h, z) = find_tree(0, 0, world.terrain(), 0).unwrap();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let (cx, cz) = (x.div_euclid(16) + dx, z.div_euclid(16) + dz);
                let blocks = crate::world::gen_chunk_data(cx, cz, world.terrain()).blocks;
                world.accept_generated(cx, cz, blocks);
            }
        }
        let cut = (x, h + 1, z);
        // Baska yerdeki odun agac sayilmaz
        world.set(x + 1, h + 1, z, WOOD);
        assert!(cut_tree(&world, (x + 1, h + 1, z)).is_empty());
        world.set(x + 1, h + 1, z, AIR);

        let trunk = (h + 2..h + 40).take_while(|&y| world.get(x, y, z) == WOOD).count() as u32;
        // Yukaridan kesilince devrilmez; araya bosluk acilinca altta kalan
        // kutugu kesmek de devirmez, boslugun ustundeki ilk blok devirir
        world.set(x, h + 3, z, AIR);
        assert!(cut_tree(&world, (x, h + 3, z)).is_empty());
        for y in [h + 1, h + 2] {
            assert!(cut_tree(&world, (x, y, z)).is_empty(), "{y}");
        }
        world.set(x, h + 4, z, AIR);
        let upper = cut_tree(&world, (x, h + 4, z));
        assert!(upper.len() > 60 && !upper.contains(&(x, h + 1, z)) && !upper.contains(&(x, h + 2, z)));
        world.set(x, h + 3, z, WOOD);
        world.set(x, h + 4, z, WOOD);
        world.set(cut.0, cut.1, cut.2, AIR);
        let cells = cut_tree(&world, cut);
        assert!(cells.len() > 60 && trunk >= 7, "{} {trunk}", cells.len());
        let before: Vec<(Cell, u8)> = cells.iter().map(|&c| (c, world.get(c.0, c.1, c.2))).collect();
        let mut trees = FallingTrees::default();
        trees.fell(&mut world, cut, vec2(0.3, -1.0), &cells, Some(2));
        assert!(cells.iter().all(|c| world.get(c.0, c.1, c.2) == AIR));
        assert_eq!(world.get(x, h, z), WOOD, "kok yerinde kalir");
        assert!(cut_tree(&world, cut).is_empty());
        let (mut secs, mut crash, mut drops) = (0.0, 0.0, Vec::new());
        while !trees.items.is_empty() {
            secs += 0.02;
            assert!(secs < 12.0);
            for e in trees.update(&world, 0.02, None) {
                match e {
                    TreeEvent::Drop(at, id, count) => drops.push((secs, at, id, count)),
                    TreeEvent::Crash(_) => crash = secs,
                    _ => {}
                }
            }
        }
        println!("carpma {crash:.2} sn, bitis {secs:.2} sn");
        assert!((2.0..5.0).contains(&crash), "{crash}");
        let count = |id: u8| drops.iter().filter(|d| d.2 == id).map(|d| d.3).sum::<u32>();
        assert_eq!(count(WOOD), trunk);
        assert!([4, 6].contains(&count(STICK)));
        // Govde yana yatti; esyalar teker teker dustu
        assert!(drops.iter().any(|d| vec2(d.1.x - x as f32, d.1.z - z as f32).length() > 2.0));
        assert!(drops[drops.len() - 1].0 - drops[0].0 > 0.5 && drops[0].0 > crash + LIE);

        // Yari yolda cikilirsa kutukler kaybolmaz
        for &(c, b) in &before {
            world.set(c.0, c.1, c.2, b);
        }
        trees.fell(&mut world, cut, vec2(1.0, 0.0), &cells, Some(0));
        trees.update(&world, 1.0, None);
        let left = trees.finish();
        assert!(trees.items.is_empty() && left.iter().all(|l| l.1 == WOOD));
        assert_eq!(left.iter().map(|l| l.2).sum::<u32>(), trunk);
    }
}
