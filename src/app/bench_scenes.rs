//! Olcum modunun (`--bench-shot`) gorsel kontrol sahneleri: durus tablolari ve
//! hedef cercevesi duzenegi. Oyunda calismaz.
use super::*;
use std::f32::consts::PI;

/// `--bench-shot poses`: duruslar kameranin (+X'e bakar) onunde uc sira
pub(super) fn draw_pose_sheet(eye: Vec3, textures: &std::collections::HashMap<(u8, u8), Texture2D>) {
    use crate::blocks::*;
    use crate::mobs::{models, render::draw_posed, MobKind};
    crate::character::clear_light_tint();
    let base = Pose { body_yaw: PI + 0.6, time: 1.0, ..Default::default() };
    let side = Pose { body_yaw: PI * 0.5 + 0.25, ..base };
    let hold = |id: u8| Pose { held: Some(id), ..base };
    // Gercek yuruyus: `speed` hizla `frames` kare gitmis karakter
    let walk = |speed: f32, frames: i32| {
        let (yaw, dt) = (side.body_yaw, 1.0 / 60.0);
        let mut anim = Animator::default();
        for i in 0..frames {
            anim.update(vec3(yaw.cos(), 0.0, yaw.sin()) * (speed * dt * i as f32), true, dt);
            anim.step_feet(yaw, true, dt, 0.0, &|_| None);
        }
        Pose { walk_phase: anim.phase, walk_amount: anim.amount, run: anim.run, tread: anim.tread(), feet: anim.feet(yaw), hips: anim.hips(), ..side }
    };
    let chop = |swing: f32| Pose { swing, held: Some(IRON_PICKAXE), ..side };
    let axe = |swing: f32| Pose { swing, axe: 1.0, held: Some(IRON_AXE), ..base };
    let top = [axe(0.0), axe(0.32), axe(0.43), axe(0.5), hold(TORCH), hold(STONE), hold(IRON_SHOVEL), hold(IRON_INGOT)];
    let mid = [
        walk(4.3, 90),
        walk(4.3, 94),
        walk(4.3, 98),
        Pose { held: Some(IRON_AXE), ..walk(4.3, 102) },
        walk(5.6, 97),
        chop(0.3),
        chop(0.5),
        Pose { crouch: true, held: Some(TORCH), ..walk(1.3, 80) },
    ];
    let at = |i: usize, y: f32| eye + vec3(10.0, y, (i as f32 - 3.5) * 1.75);
    for (row, y) in [(top, 1.6), (mid, -0.8)] {
        for (i, pose) in row.iter().enumerate() {
            let hand = draw_character(at(i, y), pose, &Look::local(), 1.0);
            if let Some(id) = pose.held {
                draw_held_item(hand, id, textures);
            }
        }
    }
    let bird = models::find("chicken").map(MobKind::Custom);
    let kinds = [Some(MobKind::Zombie), Some(MobKind::Cow), Some(MobKind::Sheep), bird];
    for (i, kind) in kinds.into_iter().enumerate() {
        let Some(kind) = kind else { continue };
        draw_posed(kind, at(i * 2, -2.7) + vec3(0.0, 0.0, 0.2), PI * 0.5 + 0.3, 2.6, 1.0, 0.0);
        draw_posed(kind, at(i * 2 + 1, -2.7) + vec3(0.0, 0.0, 0.7), PI * 0.5 + 0.3, 0.0, 0.0, 1.0);
    }
}

/// `--bench-shot poses:254`: kenara tutunma; asili, cikisin alti
/// ani ve ustte arkadan, saga kaymanin dort ani
pub(super) fn draw_ledge_sheet(eye: Vec3) {
    crate::character::clear_light_tint();
    let steps = [(0.37, 1.72), (0.37, 1.45), (0.36, 1.15), (0.36, 0.8), (0.36, 0.5), (0.2, 0.2), (0.0, 0.0)];
    for (i, (ahead, high)) in steps.into_iter().enumerate() {
        let at = eye + vec3(8.5, 0.4 - high, i as f32 * 2.0 - 6.4);
        let yaw = PI * 0.5;
        let pose = Pose { body_yaw: yaw, ledge: vec3(1.0, ahead, high), time: 1.0, ..Default::default() };
        draw_character(at, &pose, &Look::local(), 1.0);
        // Tutulan blok: eller tam ust kenarinda
        let block = at + vec3(yaw.cos(), 0.0, yaw.sin()) * (ahead + 0.44) + Vec3::Y * (high - 0.5);
        draw_cube(block, vec3(0.7, 1.0, 1.0), None, GRAY);
    }
    for i in 0..4 {
        let at = eye + vec3(8.0, 1.2, i as f32 * 1.6 - 2.4);
        let slide = vec2(i as f32 * 0.25 + 0.12, 1.0);
        let pose = Pose { ledge: vec3(1.0, 0.37, 1.72), slide, time: 1.0, ..Default::default() };
        draw_character(at, &pose, &Look::local(), 1.0);
        draw_cube(at + vec3(0.81, 1.22, 0.0), vec3(1.0, 1.0, 1.6), None, GRAY);
    }
}

/// `--bench-shot poses:255`: surunme (dort an), ceset ve iskelet
pub(super) fn draw_lying_sheet(eye: Vec3, textures: &std::collections::HashMap<(u8, u8), Texture2D>) {
    crate::character::clear_light_tint();
    let base = Pose { crawl: 1.0, walk_amount: 0.3, body_yaw: PI * 0.5 + 0.3, ..Default::default() };
    let at = |x: f32, y: f32, z: f32| eye + vec3(x, y, z);
    for (i, held) in [None, None, Some(crate::blocks::TORCH), Some(IRON_PICKAXE)].into_iter().enumerate() {
        let pose = Pose { walk_phase: i as f32 * 1.57, held, ..base };
        let hand = draw_character(at(6.0, 0.7, i as f32 * 2.4 - 2.6), &pose, &Look::local(), 1.0);
        if let Some(id) = held {
            draw_held_item(hand, id, textures);
        }
    }
    let look = Look::local();
    crate::character::draw_corpse(at(5.0, -1.4, -1.9), PI * 0.5, 1.0, None, &look, None);
    crate::character::draw_corpse(at(5.0, -1.4, 0.6), PI * 0.5, 0.4, None, &look, None);
    crate::character::draw_corpse(at(5.0, -1.4, 2.6), PI * 0.5, 1.0, Some((0.0, 0.0)), &look, None);
    // Su altinda yosunlanan iskelet (az, yari, tam)
    for (i, moss) in [0.25, 0.6, 1.0].into_iter().enumerate() {
        crate::character::draw_corpse(at(3.6, -1.4, i as f32 * 1.7 - 1.7), PI * 0.5, 1.0, Some((0.0, moss)), &look, None);
    }
    crate::character::draw_corpse(at(5.0, -1.4, 4.8), PI * 0.5, 1.0, Some((0.5, 0.0)), &look, None);
    // Yere yatma (soldan saga)
    for i in 0..6 {
        let pose = Pose { crawl: i as f32 * 0.2, body_yaw: PI * 0.5 + 0.2, feet: Some([Vec3::ZERO; 2]), ..Default::default() };
        draw_character(at(9.0, 1.8, i as f32 * 1.9 - 4.6), &pose, &look, 1.0);
    }
}

impl App {
    /// `--bench-shot water`: dogusa yakin derin denize kayalar, ortasi acik bir
    /// duvar ve yuzen esyalar koyar.
    pub(super) fn setup_water_bench(&mut self) {
        let Some(b) = self.bench.as_mut().filter(|b| b.shot() == bench::BenchShot::Water) else {
            return;
        };
        let g = &mut self.game;
        let Some((x, z)) = b.water_site else {
            let c = cell_of(g.spawn);
            let deep = |x: i32, z: i32| {
                (-2..=2).all(|i| (-2..=2).all(|j| crate::world::terrain_height(x + i * 9, z + j * 9, g.world.terrain()) < crate::SEA - 5))
            };
            let sites = (0..60 * 60).map(|i| (c.0 + (i % 60 - 30) * 16, c.2 + (i / 60 - 30) * 16));
            b.water_site = sites.filter(|&(x, z)| deep(x, z)).min_by_key(|&(x, z)| (x - c.0).pow(2) + (z - c.2).pow(2));
            return;
        };
        let loaded = (-1..=1).all(|i| (-1..=1).all(|j| g.world.is_full((x + i * 16).div_euclid(16), (z + j * 16).div_euclid(16))));
        if !loaded || b.water_ready {
            return;
        }
        b.water_ready = true;
        let mut pillar = |x: i32, z: i32| (1..=crate::SEA + 1).for_each(|y| g.world.set(x, y, z, STONE));
        for (dx, dz) in [(-4, -5), (-3, -5), (-4, -4), (-3, -4), (-5, 4), (0, 0)] {
            pillar(x + dx, z + dz);
        }
        // Duvarin ortasinda 3 blokluk gecit
        for dz in (-16..=16).filter(|d: &i32| d.abs() > 1) {
            pillar(x + 5, z + dz);
        }
        for (i, id) in [STONE, WOOD, IRON_PICKAXE, RAW_BEEF, TORCH].into_iter().enumerate() {
            let at = vec3(x as f32 - 6.5, crate::SEA as f32 + 1.0 + i as f32 * 6.0, z as f32 - 2.0 + i as f32);
            g.dropped.insert_local(at, Vec3::ZERO, id, 1, 99.0);
        }
    }

    /// `--bench-shot outline`: test blogunu (firin, altinda tahta direk) dunyaya
    /// koyar ve kamera ile blok arasini bosaltir. Olcum hicbir seyi kaydetmez.
    pub(super) fn setup_outline_bench(&mut self) {
        let Some(b) = self.bench.as_mut() else {
            return;
        };
        if !b.outline() || b.outline_ready {
            return;
        }
        let t = b.outline_target(self.game.spawn);
        let world = &mut self.game.world;
        let loaded = (-1..=1).all(|dz| {
            (-1..=1).all(|dx| world.is_full((t.0 + dx * 4).div_euclid(16), (t.2 + dz * 4).div_euclid(16)))
        });
        if !loaded {
            return;
        }
        b.outline_ready = true;
        // Kamera tarafini (ve blogun cevresini) bosalt
        for y in t.1..t.1 + 4 {
            for z in t.2 - 3..=t.2 + 1 {
                for x in t.0 - 4..=t.0 + 1 {
                    world.set(x, y, z, AIR);
                }
            }
        }
        world.set(t.0, t.1, t.2, FURNACE);
        // Altinda yere kadar tahta direk (blok havada asili durmasin)
        let mut y = t.1 - 1;
        while y > 0 && !is_solid(world.get(t.0, y, t.2)) {
            world.set(t.0, y, t.2, PLANKS);
            y -= 1;
        }
        // Yaninda tek tas: komsu blokla hizasi da gorunsun; ustunde mesale
        // (isik kontrolu: --bench-hour ile gece)
        world.set(t.0, t.1, t.2 + 1, STONE);
        world.set(t.0, t.1 + 1, t.2 + 1, TORCH);
        // Solunda tarla: iki ot ve bugdayin dort evresi
        for (i, z) in (t.2 - 5..=t.2).enumerate() {
            let x = t.0 + 1;
            for y in t.1..t.1 + 4 {
                (x..x + 4).for_each(|x| world.set(x, y, z, AIR));
            }
            let plant = [TALL_GRASS, SHORT_GRASS, WHEAT_YOUNG, WHEAT_YOUNG + 1, WHEAT_YOUNG + 2, WHEAT_RIPE][i];
            world.set(x, t.1 - 1, z, if i < 2 { GRASS } else { FARMLAND });
            world.set(x, t.1, z, plant);
        }
    }
}
