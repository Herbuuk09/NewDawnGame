//! Hayvan cizimi: Blockbench modelleri (`models/cow.bbmodel`,
//! `models/sheep.bbmodel`, ozel canlilar), hepsi tek biriktiriciyle (doku
//! basina bir cizim). Model uzayi: orijin ayak ortasi, +Z ileri.
use super::{models, Mob, MobKind, Mobs, DEATH_TIME, HURT_TIME};
use crate::character::CubeBatch;
use macroquad::prelude::*;
use std::f32::consts::FRAC_PI_2;

impl Mobs {
    /// Kameraya varlik mesafesinden (active_radius, yatay) yakin hayvanlari ciz
    /// `tint`: konumdaki isik rengi (bkz. app/sky.rs tint_at)
    pub fn draw(&mut self, camera: Vec3, tint: &dyn Fn(Vec3) -> Color) {
        let mut batch = CubeBatch::new();
        for m in visible(&self.list, camera, self.active_radius) {
            crate::character::set_light_tint(tint(m.pos + vec3(0.0, 0.6, 0.0)));
            draw_mob(&mut batch, m);
        }
        batch.flush();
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

/// Bacaklarin pozu: kalcadan doner, dort ayaklilarda capraz ciftler birlikte
/// sallanir (on-sol ile arka-sag ayni yone). Iki ayaklilar: leg_left /
/// leg_right; kanatlar (wing_*) yururken hafif acilir. +X hayvanin solu, +Z onu.
fn leg_pose(name: &str, swing: f32) -> Option<Mat4> {
    let s = match name {
        "leg_fl" | "leg_br" | "leg_left" => swing,
        "leg_fr" | "leg_bl" | "leg_right" => -swing,
        "wing_left" => return Some(Mat4::from_rotation_z(swing.abs() * 0.6)),
        "wing_right" => return Some(Mat4::from_rotation_z(-swing.abs() * 0.6)),
        _ => return None,
    };
    Some(Mat4::from_rotation_x(s))
}

fn draw_mob(batch: &mut CubeBatch, m: &Mob) {
    let red = (m.hurt_flash / HURT_TIME).clamp(0.0, 1.0);
    let root = root_matrix(m);
    let swing = m.walk_phase.sin() * 0.6 * m.walk_amount.min(1.0);
    let reg = models::registry();
    // Inek / koyun modeli (assets/models); silindiyse cizilmez
    let found = match m.kind {
        MobKind::Cow => models::index_in(&reg, models::COW_NAME),
        MobKind::Sheep => models::index_in(&reg, models::SHEEP_NAME),
        MobKind::Custom(i) => {
            models::add_model_posed(batch, i, &root, |n| leg_pose(n, swing), red, 1.0, None);
            return;
        }
    };
    // Inek / koyun: Blockbench'teki (0, 0, 0) ayak ortasi
    let Some(index) = found else {
        return;
    };
    let def = &reg[index as usize];
    let root = root * def.anchor();
    models::add_model_posed(batch, index, &root, |n| leg_pose(n, swing), red, 1.0, None);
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
        let mats = models::pose_parts(&def, &def.anchor(), |n| leg_pose(n, 0.5));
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
