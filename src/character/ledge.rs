//! Kenara tutunup cikma durusu: eller kenarda sabit kalir (ters kinematik),
//! kayarken sirayla yer degistirir; govde once asilir, sonra one yuklenir, sag diz kenara cekilir.
use super::*;

use crate::ledge::HANDS;

/// Avucun kalinligi: el blogun ustunde durur, icine gomulmez
const PALM: f32 = 0.05;

/// Ellerin kenari tutma siddeti (0..1): ustune basinca birakirlar
pub(super) fn hold(ledge: Vec3) -> f32 {
    ledge.x * smooth((ledge.z / 0.45).clamp(0.0, 1.0))
}

/// Kenarda kayan bir elin dongudeki yeri (saga, yukari; blok): yarisinda
/// kenarda sabit durur, yarisinda kalkip bir adim oteye gider
fn hand_step(phase: f32) -> (f32, f32) {
    let u = phase.rem_euclid(1.0);
    let moving = ((u - 0.5) * 2.0).max(0.0);
    ((smooth(moving) - u + 0.25) * animator::HAND_STEP, (moving * PI).sin() * 0.07)
}

/// Parca donusumleri (parcalarin kendi pivotunda) ve siddetleri, adlariyla.
/// `bend`: govdenin one yuklenmesi (birinci sahista az: omuzlar gozun onune gecmesin)
pub(super) fn parts(def: &ModelDef, pose: &Pose, bend: f32) -> Option<[(&'static str, Mat4, f32); 10]> {
    let (ahead, high) = (pose.ledge.y, pose.ledge.z);
    let pivot = |n: &str| def.part(n).map(|i| def.parts[i].pivot);
    // Asiliyken 0, kenarin ustune yuklenince 1, ustunde durunca yine 0
    let press = smooth(((1.55 - high) / 0.7).clamp(0.0, 1.0)) * smooth((high / 0.6).clamp(0.0, 1.0));
    let lean = 0.08 + 0.62 * press * bend;
    let body = pivot("body")?;
    let torso = Mat4::from_rotation_x(lean);
    // Kenar, egilen govdenin ekseninde
    let grip = |side: f32| {
        let (out, lift) = hand_step(pose.slide.x + if side > 0.0 { 0.5 } else { 0.0 });
        // Model +X'i sola bakar
        let at = vec3(body.x + HANDS * side - out * pose.slide.y, high + PALM + lift * pose.slide.y, body.z + ahead);
        body + torso.inverse().transform_point3(at - body)
    };
    let hand = pivot("hand_right")?;
    let arm = |shoulder: Vec3, elbow: Vec3, hand: Vec3, side: f32| {
        // Asiliyken dirsekler asagi, yuklenirken arkaya ve disa bakar
        let pole = vec3(0.5 * side, -1.0 + 1.3 * press, -0.2 - 0.8 * press);
        let (a, b, _) = axe::reach(shoulder, elbow, hand, grip(side), pole);
        (Mat4::from_quat(a), Mat4::from_quat(a.inverse() * b))
    };
    let (left, left_fore) = arm(pivot("arm_left")?, pivot("forearm_left")?, vec3(-hand.x, hand.y, hand.z), 1.0);
    let (right, right_fore) = arm(pivot("arm_right")?, pivot("forearm_right")?, hand, -1.0);
    let hold = hold(pose.ledge);
    // Ayaklar duvarda sirayla iter; sonra sag diz kenara cekilir
    let kick = (high * 6.5).sin() * (1.0 - press);
    let sway = (pose.time * 1.6).sin() * 0.07 * (1.0 - press);
    let x = Mat4::from_rotation_x;
    // Kayarken bacaklar sarkac gibi geride kalir
    let swing = Mat4::from_rotation_z((pose.slide.x * TAU).sin() * 0.16 * pose.slide.y);
    let legs = pose.ledge.x * smooth((high / 0.35).clamp(0.0, 1.0));
    Some([
        ("body", torso, pose.ledge.x),
        ("head", head_rotation(pose, lean * 0.75), pose.ledge.x),
        ("arm_left", left, hold),
        ("forearm_left", left_fore, hold),
        ("arm_right", right, hold),
        ("forearm_right", right_fore, hold),
        ("leg_left", swing * x(sway - 0.30 + 0.30 * kick + 0.45 * press), legs),
        ("shin_left", x(0.55 - 0.30 * kick - 0.25 * press), legs),
        ("leg_right", swing * x(-sway - 0.30 - 0.30 * kick - 1.30 * press), legs),
        ("shin_right", x(0.55 + 0.30 * kick + 1.10 * press), legs),
    ])
}

/// Birinci sahista iki kol: ucuncu sahistakiyle ayni yerde, dunyada. Kamera
/// donse de eller kenarda kalir; sahnenin kamerasi ve derinligiyle cizilir.
pub fn draw_ledge_arms(feet: Vec3, pose: &Pose, look: &Look) {
    let reg = models::registry();
    let Some((pi, def)) = models::index_in(&reg, models::PLAYER_NAME).and_then(|pi| Some((pi, reg.get(pi as usize)?))) else {
        return;
    };
    let Some(hang) = parts(def, pose, 0.15) else { return };
    let mats = models::pose_parts(def, &(body_root(feet, pose) * def.anchor()), |n| {
        let own = player_part_pose(n, pose);
        match hang.iter().find(|p| p.0 == n) {
            Some((_, m, k)) => Some(blend(own.unwrap_or_default(), *m, *k)),
            None => own,
        }
    });
    let mut batch = CubeBatch::new();
    for i in ["arm_left", "arm_right"].into_iter().filter_map(|n| def.part(n)) {
        let arm = models::subtree(def, i, Mat4::IDENTITY);
        let arm: Vec<Option<Mat4>> = arm.iter().zip(&mats).map(|(on, m)| on.map(|_| *m)).collect();
        models::add_parts(&mut batch, pi, &arm, 0.0, 1.0, player_texture(def, look, false).as_ref());
    }
    batch.flush();
}
