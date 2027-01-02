//! Hayvan cizimi: Blockbench modelleri (`models/cow.bbmodel`,
//! `models/sheep.bbmodel`, ozel canlilar), hepsi tek biriktiriciyle (doku
//! basina bir cizim). Model uzayi: orijin ayak ortasi, +Z ileri.
use super::{models, Mob, MobKind, Mobs, DEATH_TIME, HURT_TIME};
use crate::character::{shrink, CubeBatch, Ragdoll};
use crate::world::World;
use crate::render::Frustum;
use crate::sight::{sight_id, Seen};
use macroquad::prelude::*;
use std::f32::consts::FRAC_PI_2;

/// Canlilarin golgesi bu uzakliga kadar cizilir (blok)
const SHADOW_RADIUS: f32 = 64.0;
/// Bundan uzakta kulak ve kuyruk cizilmez (blok)
const DETAIL_RADIUS: f32 = 48.0;
/// Olen canlinin govdesi yerde bu kadar kalir, sonunda kuculup kaybolur (sn)
const BODY_SECS: f32 = 8.0;
const BODY_FADE: f32 = 0.7;
/// Ayni anda en fazla govde
const MAX_BODIES: usize = 12;

/// Olen canlinin yigilan govdesi
pub(super) struct Body {
    /// Modelin kayittaki yeri
    model: u8,
    doll: Ragdoll,
    age: f32,
}

impl Mobs {
    /// Yeni olen canlilar vurusun yonunde yigilir; eski govdeler kaybolur.
    /// Her karede bir kez, `tick` ya da `tick_mirror`dan sonra.
    pub fn tick_bodies(&mut self, world: &World, dt: f32) {
        for m in self.list.iter_mut().filter(|m| !m.alive() && !m.limp) {
            let Some((model, mut doll)) = go_limp(m) else { continue };
            // Vurulmadan (gun dogunca) ya da istemcide yon bilinmez: geriye yigilir
            let push = if m.knock.length() > 0.5 { m.knock } else { vec3(-m.yaw.cos(), 0.0, -m.yaw.sin()) };
            doll.knock(push, m.vel.y.clamp(0.0, 2.5), m.id % 2 == 0);
            m.limp = true;
            if self.bodies.len() >= MAX_BODIES {
                self.bodies.remove(0);
            }
            self.bodies.push(Body { model, doll, age: 0.0 });
        }
        for b in &mut self.bodies {
            b.age += dt;
            b.doll.tick(world, dt);
        }
        self.bodies.retain(|b| b.age < BODY_SECS);
    }

    /// Kameraya varlik mesafesinden (active_radius, yatay) yakin ve gorus
    /// alanindaki canlilari ciz. `origin`: `view` matrisinin koku.
    /// `tint`: konumdaki isik rengi (bkz. app/sky.rs tint_at)
    pub(crate) fn draw(&mut self, camera: Vec3, view: Mat4, origin: Vec3, tint: &dyn Fn(Vec3) -> Color, seen: Seen) {
        self.draw_seen(camera, self.active_radius, Frustum::from_matrix(view), origin, Some(tint), seen);
    }

    /// Golge haritasina: uzaktaki canlinin golgesi secilmez, cizilmez
    pub(crate) fn draw_shadows(&mut self, camera: Vec3, view: Mat4, origin: Vec3, seen: Seen) {
        self.draw_seen(camera, self.active_radius.min(SHADOW_RADIUS), Frustum::from_matrix(view), origin, None, seen);
    }

    fn draw_seen(&mut self, camera: Vec3, radius: f32, frustum: Frustum, origin: Vec3, tint: Option<&dyn Fn(Vec3) -> Color>, seen: Seen) {
        let mut batch = CubeBatch::new();
        for m in visible(&self.list, camera, radius) {
            let at = m.shown() - origin;
            // Govde ve kafa kutudan tasar, olen yana yatar
            let reach = vec3(2.2, 0.3, 2.2);
            if !frustum.aabb_visible(at - reach, at + reach + vec3(0.0, m.kind.height() + 0.4, 0.0)) {
                continue;
            }
            if !seen(sight_id(1, m.id), m.shown() - vec3(0.6, 0.0, 0.6), m.shown() + vec3(0.6, m.kind.height(), 0.6)) {
                continue;
            }
            if let Some(tint) = tint {
                crate::character::set_light_tint(tint(m.pos + vec3(0.0, 0.6, 0.0)));
            }
            draw_mob(&mut batch, m, tint.is_some().then_some(camera));
        }
        self.draw_bodies(&mut batch, camera, radius, &frustum, origin, tint, seen);
        batch.flush();
    }

    fn draw_bodies(&self, batch: &mut CubeBatch, camera: Vec3, radius: f32, frustum: &Frustum, origin: Vec3, tint: Option<&dyn Fn(Vec3) -> Color>, seen: Seen) {
        let reg = models::registry();
        for (i, b) in self.bodies.iter().enumerate() {
            let Some(def) = reg.get(b.model as usize) else { continue };
            let at = b.doll.ground_center();
            let reach = Vec3::splat(1.8);
            if at.distance(camera) > radius || !frustum.aabb_visible(at - origin - reach, at - origin + reach) || !seen(sight_id(2, i as u64), at - 0.6, at + 0.6) {
                continue;
            }
            if let Some(tint) = tint {
                crate::character::set_light_tint(tint(at + vec3(0.0, 0.6, 0.0)));
            }
            let size = ((BODY_SECS - b.age) / BODY_FADE).clamp(0.0, 1.0);
            let mats: Vec<Option<Mat4>> = b.doll.mats(def).into_iter().enumerate().map(|(i, m)| Some(m * shrink(def, i, size))).collect();
            let red = (1.0 - b.age / HURT_TIME).clamp(0.0, 1.0);
            models::add_seen_parts(batch, b.model, &mats, red, 1.0, None, tint.is_some().then_some(camera));
        }
    }
}

/// Canlinin o anki durusundan gevsek govde ve modeli
fn go_limp(m: &Mob) -> Option<(u8, Ragdoll)> {
    let reg = models::registry();
    let index = model_of(&reg, m.kind)?;
    let def = reg.get(index as usize)?;
    let pose = MobPose { phase: m.walk_phase, amount: m.walk_amount, time: idle_clock(m), ..Default::default() }.of(m.kind, def);
    let mats = models::pose_parts(def, &placed(m, def), |n| part_pose(n, &pose));
    Some((index, Ragdoll::new(def, &mats)?))
}

/// Canlinin modeli (assets/models); silindiyse None
fn model_of(reg: &[models::ModelDef], kind: MobKind) -> Option<u8> {
    match kind {
        MobKind::Cow => models::index_in(reg, models::COW_NAME),
        MobKind::Sheep => models::index_in(reg, models::SHEEP_NAME),
        MobKind::Zombie => models::index_in(reg, models::ZOMBIE_NAME),
        MobKind::Custom(i) => Some(i),
    }
}

/// Modelin dunyadaki yeri. Inek / koyun / zombi: Blockbench'teki (0, 0, 0) ayak ortasi
fn placed(m: &Mob, def: &models::ModelDef) -> Mat4 {
    let root = root_matrix(m);
    if matches!(m.kind, MobKind::Custom(_)) { root } else { root * def.anchor() }
}

/// Bosta hareketlerin saati (sn): her hayvanda kayik
fn idle_clock(m: &Mob) -> f32 {
    (crate::clock::now() % 3600.0) as f32 + (m.id % 97) as f32 * 1.7
}

/// Cizilecek hayvanlar: kameraya `radius`tan (yatay) yakin, devrilmesi bitmemis
pub(super) fn visible(list: &[Mob], camera: Vec3, radius: f32) -> impl Iterator<Item = &Mob> + '_ {
    let r2 = radius * radius;
    list.iter().filter(move |m| {
        let (dx, dz) = (m.pos.x - camera.x, m.pos.z - camera.z);
        dx * dx + dz * dz <= r2 && !m.limp && !m.death_timer.is_some_and(|t| t >= DEATH_TIME)
    })
}

/// Hayvanin kok donusumu: konum, yon ve olurken yana devrilme
fn root_matrix(m: &Mob) -> Mat4 {
    let mut root = Mat4::from_translation(m.shown()) * Mat4::from_rotation_y(FRAC_PI_2 - m.yaw);
    if let Some(t) = m.death_timer {
        // Yana (+X) devrilir: dis alt kenar etrafinda doner
        let k = (t / DEATH_TIME).clamp(0.0, 1.0);
        let angle = (k * (2.0 - k)) * FRAC_PI_2;
        let hw = m.kind.half_width();
        root = root
            * Mat4::from_translation(vec3(hw, 0.0, 0.0))
            * Mat4::from_rotation_z(-angle)
            * Mat4::from_translation(vec3(-hw, 0.0, 0.0));
    }
    root
}

/// Hayvanin bir karedeki durusu
#[derive(Clone, Copy, Default)]
struct MobPose {
    /// Yurume dongusu ve siddeti
    phase: f32,
    amount: f32,
    /// Bosta hareketlerin saati (sn; her hayvanda kayik)
    time: f32,
    /// Otlama / yem gagalama (0..1)
    graze: f32,
    bird: bool,
    zombie: bool,
}

impl MobPose {
    /// Turun kendi hareketleri: kus gagalar, zombi kollarini uzatir
    fn of(self, kind: MobKind, def: &models::ModelDef) -> Self {
        let zombie = kind == MobKind::Zombie;
        let bird = matches!(kind, MobKind::Custom(_)) && def.part("wing_left").is_some();
        MobPose { bird, zombie, graze: if zombie { 0.0 } else { self.graze }, ..self }
    }
}

/// Dururken arada bir otlar: 0..1, yurumeye baslayinca hemen kalkar
fn graze_amount(time: f32, walk: f32) -> f32 {
    let k = (((time * 0.45).sin() - 0.1) * 3.0).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k) * (1.0 - walk * 4.0).clamp(0.0, 1.0)
}

/// Grubun yerel donusumu. Bacaklar kalcadan doner, dort ayaklilarda capraz
/// ciftler birlikte sallanir (on-sol ile arka-sag ayni yone); one giden
/// bacagin dizi (shin_*) bukulur. Kuyruk, kulak, kafa ve kanatlar bosta da
/// oynar. +X hayvanin solu, +Z onu.
fn part_pose(name: &str, p: &MobPose) -> Option<Mat4> {
    let amount = p.amount.min(1.0);
    let (sin, cos) = p.phase.sin_cos();
    let swing = sin * 0.6 * amount;
    let knee = |forward: f32| Some(Mat4::from_rotation_x(forward.max(0.0) * 0.9 * amount));
    // Kulak arada bir seyirir
    let twitch = ((p.time * 0.9).sin() - 0.93).max(0.0) * 14.0 * (p.time * 22.0).sin() * 0.35;
    match name {
        "leg_fl" | "leg_br" | "leg_left" => Some(Mat4::from_rotation_x(swing)),
        "leg_fr" | "leg_bl" | "leg_right" => Some(Mat4::from_rotation_x(-swing)),
        "shin_fl" | "shin_br" => knee(-cos),
        "shin_fr" | "shin_bl" => knee(cos),
        "body" if p.bird => Some(Mat4::from_rotation_z(swing * 0.12)),
        "body" => Some(Mat4::from_translation(vec3(0.0, (sin * cos).abs() * 0.03 * amount, 0.0))),
        // Zombi kollarini one uzatir
        "arm_left" | "arm_right" if p.zombie => {
            let side = if name == "arm_left" { 1.0 } else { -1.0 };
            Some(Mat4::from_rotation_x(-1.35 + side * (p.time * 1.7).sin() * 0.10 + swing * side * 0.2))
        }
        "head" if p.zombie => Some(Mat4::from_rotation_z((p.time * 0.8).sin() * 0.12) * Mat4::from_rotation_x(0.12)),
        "tail" if p.bird => Some(Mat4::from_rotation_x((p.time * 3.0).sin() * 0.06 + p.graze * 0.25)),
        "tail" => Some(Mat4::from_rotation_z((p.time * 2.1).sin() * (0.10 + 0.12 * amount)) * Mat4::from_rotation_x(0.08 + 0.22 * amount)),
        "ear_left" => Some(Mat4::from_rotation_z(-0.05 + twitch)),
        "ear_right" => Some(Mat4::from_rotation_z(0.05 + twitch)),
        "wing_left" | "wing_right" => {
            let open = swing.abs() * 0.6 + ((p.time * 0.7).sin() - 0.95).max(0.0) * 16.0 * (p.time * 18.0).sin().abs();
            Some(Mat4::from_rotation_z(if name == "wing_left" { open } else { -open }))
        }
        // Tavuk gagalar ve yururken kafasini one atar; digerleri otlar
        "head" if p.bird => {
            let peck = p.graze * (0.75 + 0.25 * (p.time * 9.0).sin());
            Some(Mat4::from_translation(vec3(0.0, -0.10 * peck, 0.06 * peck + sin * cos * 0.08 * amount)) * Mat4::from_rotation_x(0.95 * peck))
        }
        "head" => {
            let chew = p.graze * (p.time * 6.0).sin() * 0.04;
            let nod = (sin * cos) * 0.10 * amount + (p.time * 1.3).sin() * 0.02;
            Some(Mat4::from_translation(vec3(0.0, -0.30 * p.graze, 0.02 * p.graze)) * Mat4::from_rotation_x(0.55 * p.graze + nod + chew))
        }
        _ => None,
    }
}

/// Poz sayfasi (`--bench-shot poses`): tek hayvan, verilen durusla
pub fn draw_posed(kind: MobKind, pos: Vec3, yaw: f32, phase: f32, amount: f32, graze: f32) {
    let mut batch = CubeBatch::new();
    let pose = MobPose { phase, amount, time: 0.6, graze, ..Default::default() };
    draw_with(&mut batch, &Mob::new(0, kind, pos, yaw), pose, None);
}

/// `eye`: kamera; None = golge (butun yuzler)
fn draw_mob(batch: &mut CubeBatch, m: &Mob, eye: Option<Vec3>) {
    let time = idle_clock(m);
    let phase = m.walk_phase + vec2(m.vel.x, m.vel.z).length() * m.lag * super::ai::STRIDE;
    let mut pose = MobPose { phase, amount: m.walk_amount, time, graze: 0.0, ..Default::default() };
    if m.alive() && m.hurt_flash <= 0.0 {
        pose.graze = graze_amount(time, m.walk_amount);
    }
    draw_with(batch, m, pose, eye);
}

fn draw_with(batch: &mut CubeBatch, m: &Mob, pose: MobPose, eye: Option<Vec3>) {
    let red = (m.hurt_flash / HURT_TIME).clamp(0.0, 1.0);
    let reg = models::registry();
    let Some((index, def)) = model_of(&reg, m.kind).and_then(|i| Some((i, reg.get(i as usize)?))) else {
        return;
    };
    let pose = pose.of(m.kind, def);
    let root = placed(m, def);
    let far = eye.is_some_and(|eye| eye.distance_squared(m.pos) > DETAIL_RADIUS * DETAIL_RADIUS);
    let mats = models::pose_parts(def, &root, |n| part_pose(n, &pose));
    let parts: Vec<Option<Mat4>> = def.parts.iter().zip(mats).map(|(p, mat)| (!far || !tiny(&p.name)).then_some(mat)).collect();
    models::add_seen_parts(batch, index, &parts, red, 1.0, None, eye);
}

/// Uzaktan secilmeyen parcalar
fn tiny(part: &str) -> bool {
    part.starts_with("ear") || part == "tail"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dying_mob_tips_over_sideways() {
        let mut m = Mob::new(1, MobKind::Cow, vec3(0.0, 10.0, 0.0), 0.0);
        let top = |m: &Mob| root_matrix(m).transform_point3(vec3(0.0, 1.0, 0.0));
        assert!((top(&m).y - 11.0).abs() < 1e-4, "ayakta");
        m.death_timer = Some(DEATH_TIME);
        let lying = top(&m);
        assert!(lying.y < 10.5, "yatmis: {:?}", lying);
    }

    #[test]
    fn cow_legs_swing_in_diagonal_pairs_about_hips() {
        let def = models::parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/cow.bbmodel")).unwrap(), "cow").unwrap();
        let mats = models::pose_parts(&def, &def.anchor(), |n| part_pose(n, &MobPose { phase: std::f32::consts::FRAC_PI_2, amount: 0.8, ..Default::default() }));
        let foot = |name: &str| {
            let i = def.part(name).unwrap();
            let hip = def.parts[i].pivot;
            // Kalca yerinde kalir, ayak one / arkaya gider
            assert!((mats[i].transform_point3(hip) - def.anchor().transform_point3(hip)).length() < 1e-5);
            mats[i].transform_point3(vec3(hip.x, 0.0, hip.z)).z - def.anchor().transform_point3(hip).z
        };
        let (fl, fr, bl, br) = (foot("leg_fl"), foot("leg_fr"), foot("leg_bl"), foot("leg_br"));
        assert!(fl.abs() > 0.1 && (fl - br).abs() < 1e-5 && (fr - bl).abs() < 1e-5 && fl * fr < 0.0);
        // Eski kod: hip * Rx(swing) -> ayak (0, -top, 0) -Z yonune gider
        assert!(fl < 0.0);
    }
}
