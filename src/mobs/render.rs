//! Hayvan cizimi: kutulardan modeller, tek ModelBuilder ile (hepsi birkac
//! cizim cagrisinda). Model uzayi: orijin ayak ortasi, +Z ileri.
use super::{Mob, MobKind, Mobs, DEATH_TIME, HURT_TIME};
use crate::character::ModelBuilder;
use macroquad::prelude::*;
use std::f32::consts::FRAC_PI_2;

const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

// Inek renkleri
const COW_BROWN: Color = rgb(0.42, 0.27, 0.16);
const COW_WHITE: Color = rgb(0.93, 0.91, 0.87);
const COW_SNOUT: Color = rgb(0.86, 0.66, 0.60);
const COW_HORN: Color = rgb(0.86, 0.83, 0.72);
const COW_HOOF: Color = rgb(0.18, 0.13, 0.10);
// Koyun renkleri
const WOOL: Color = rgb(0.91, 0.89, 0.83);
const SHEEP_FACE: Color = rgb(0.33, 0.30, 0.28);
const SHEEP_LEG: Color = rgb(0.24, 0.21, 0.19);
const EYE_DARK: Color = rgb(0.06, 0.05, 0.05);
const EYE_LIGHT: Color = rgb(0.85, 0.82, 0.75);

impl Mobs {
    /// Kameraya varlik mesafesinden (active_radius, yatay) yakin hayvanlari ciz
    pub fn draw(&mut self, camera: Vec3) {
        let b = &mut self.builder;
        for m in visible(&self.list, camera, self.active_radius) {
            draw_mob(b, m);
        }
        b.red = 0.0;
        b.flush();
    }
}

/// Cizilecek hayvanlar: kameraya `radius`tan (yatay) yakin, devrilmesi bitmemis
pub(super) fn visible(list: &[Mob], camera: Vec3, radius: f32) -> impl Iterator<Item = &Mob> + '_ {
    let r2 = radius * radius;
    list.iter().filter(move |m| {
        let (dx, dz) = (m.pos.x - camera.x, m.pos.z - camera.z);
        dx * dx + dz * dz <= r2 && !m.death_timer.is_some_and(|t| t >= DEATH_TIME)
    })
}

/// Hayvanin kok donusumu: konum, yon ve olurken yana devrilme
fn root_matrix(m: &Mob) -> Mat4 {
    let mut root = Mat4::from_translation(m.pos) * Mat4::from_rotation_y(FRAC_PI_2 - m.yaw);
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

fn draw_mob(b: &mut ModelBuilder, m: &Mob) {
    b.red = (m.hurt_flash / HURT_TIME).clamp(0.0, 1.0);
    let root = root_matrix(m);
    let swing = m.walk_phase.sin() * 0.6 * m.walk_amount.min(1.0);
    match m.kind {
        MobKind::Cow => draw_cow(b, &root, swing),
        MobKind::Sheep => draw_sheep(b, &root, swing),
        MobKind::Custom(i) => {
            // Dokulu model kendi cizimiyle: once biriken kutular cizilsin
            let red = b.red;
            b.flush();
            super::models::draw_model(i, &root, red, b.brightness);
        }
    }
}

/// Dort bacak: kalcadan doner, capraz ciftler birlikte sallanir
#[allow(clippy::too_many_arguments)]
fn legs(b: &mut ModelBuilder, root: &Mat4, swing: f32, x: f32, z: f32, top: f32, w: f32, color: Color, hoof: Option<Color>) {
    for (sx, sz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let s = if sx * sz > 0.0 { swing } else { -swing };
        let hip = *root * Mat4::from_translation(vec3(sx * x, top, sz * z)) * Mat4::from_rotation_x(s);
        let hw = w * 0.5;
        match hoof {
            Some(h) => {
                b.add_box(&hip, vec3(-hw, -top + 0.1, -hw), vec3(hw, 0.0, hw), color);
                b.add_box(&hip, vec3(-hw, -top, -hw), vec3(hw, -top + 0.1, hw), h);
            }
            None => b.add_box(&hip, vec3(-hw, -top, -hw), vec3(hw, 0.0, hw), color),
        }
    }
}

// Inek: kahverengi govde, beyaz lekeler, acik renk burun, kucuk boynuzlar
fn draw_cow(b: &mut ModelBuilder, root: &Mat4, swing: f32) {
    const LEG_TOP: f32 = 0.55;
    legs(b, root, swing, 0.22, 0.42, LEG_TOP, 0.2, COW_BROWN, Some(COW_HOOF));
    // Govde
    b.add_box(root, vec3(-0.33, LEG_TOP, -0.6), vec3(0.33, 1.15, 0.6), COW_BROWN);
    // Beyaz lekeler (govdeden biraz disarida)
    b.add_box(root, vec3(-0.335, 0.72, -0.35), vec3(0.1, 1.155, 0.05), COW_WHITE);
    b.add_box(root, vec3(0.05, 0.62, 0.15), vec3(0.335, 1.155, 0.48), COW_WHITE);
    // Kafa ve burun
    let head = *root * Mat4::from_translation(vec3(0.0, 1.05, 0.62));
    b.add_box(&head, vec3(-0.22, -0.2, 0.0), vec3(0.22, 0.24, 0.36), COW_BROWN);
    b.add_box(&head, vec3(-0.16, -0.2, 0.36), vec3(0.16, -0.02, 0.44), COW_SNOUT);
    // Gozler
    b.add_box(&head, vec3(-0.2, 0.06, 0.36), vec3(-0.12, 0.13, 0.37), EYE_DARK);
    b.add_box(&head, vec3(0.12, 0.06, 0.36), vec3(0.2, 0.13, 0.37), EYE_DARK);
    // Boynuzlar
    b.add_box(&head, vec3(-0.3, 0.18, 0.1), vec3(-0.2, 0.34, 0.18), COW_HORN);
    b.add_box(&head, vec3(0.2, 0.18, 0.1), vec3(0.3, 0.34, 0.18), COW_HORN);
}

// Koyun: kabarik kirli beyaz yun, koyu gri yuz, koyu bacaklar
fn draw_sheep(b: &mut ModelBuilder, root: &Mat4, swing: f32) {
    const LEG_TOP: f32 = 0.5;
    legs(b, root, swing, 0.2, 0.34, LEG_TOP, 0.16, SHEEP_LEG, None);
    // Yun govde (bacaklarin ustunu de orter)
    b.add_box(root, vec3(-0.37, 0.42, -0.52), vec3(0.37, 1.12, 0.52), WOOL);
    // Kafa: koyu yuz, ustunde yun
    let head = *root * Mat4::from_translation(vec3(0.0, 0.95, 0.48));
    b.add_box(&head, vec3(-0.17, -0.22, 0.0), vec3(0.17, 0.16, 0.34), SHEEP_FACE);
    b.add_box(&head, vec3(-0.2, 0.08, -0.02), vec3(0.2, 0.22, 0.26), WOOL);
    // Gozler
    b.add_box(&head, vec3(-0.15, -0.02, 0.34), vec3(-0.08, 0.04, 0.35), EYE_LIGHT);
    b.add_box(&head, vec3(0.08, -0.02, 0.34), vec3(0.15, 0.04, 0.35), EYE_LIGHT);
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
}
