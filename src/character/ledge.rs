//! Kenara tutunup cikma durusu: eller kenarda sabit kalir (ters kinematik),
//! govde once asilir, sonra one yuklenir, sag diz kenara cekilir.
use super::*;

/// Ellerin acikligi (blok, ortadan)
const HANDS: f32 = 0.24;

/// Ellerin kenari tutma siddeti (0..1): ustune basinca birakirlar
pub(super) fn hold(ledge: Vec3) -> f32 {
    ledge.x * smooth((ledge.z / 0.45).clamp(0.0, 1.0))
}

/// Parca donusumleri (parcalarin kendi pivotunda) ve siddetleri, adlariyla
pub(super) fn parts(def: &ModelDef, pose: &Pose) -> Option<[(&'static str, Mat4, f32); 10]> {
    let (ahead, high) = (pose.ledge.y, pose.ledge.z);
    let pivot = |n: &str| def.part(n).map(|i| def.parts[i].pivot);
    // Asiliyken 0, kenarin ustune yuklenince 1, ustunde durunca yine 0
    let press = smooth(((1.55 - high) / 0.7).clamp(0.0, 1.0)) * smooth((high / 0.6).clamp(0.0, 1.0));
    let lean = 0.08 + 0.62 * press;
    let body = pivot("body")?;
    let torso = Mat4::from_rotation_x(lean);
    // Kenar, egilen govdenin ekseninde
    let grip = |side: f32| body + torso.inverse().transform_point3(vec3(body.x + HANDS * side, high, body.z + ahead) - body);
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
    let legs = pose.ledge.x * smooth((high / 0.35).clamp(0.0, 1.0));
    Some([
        ("body", torso, pose.ledge.x),
        ("head", head_rotation(pose, lean * 0.75), pose.ledge.x),
        ("arm_left", left, hold),
        ("forearm_left", left_fore, hold),
        ("arm_right", right, hold),
        ("forearm_right", right_fore, hold),
        ("leg_left", x(sway - 0.30 + 0.30 * kick + 0.45 * press), legs),
        ("shin_left", x(0.55 - 0.30 * kick - 0.25 * press), legs),
        ("leg_right", x(-sway - 0.30 - 0.30 * kick - 1.30 * press), legs),
        ("shin_right", x(0.55 + 0.30 * kick + 1.10 * press), legs),
    ])
}

/// Birinci sahista iki kol: (kolun adi, omuzdan ele modelin yeri). `at`: iki
/// elin ortasi (gorus ekseninde), `k`: tutma siddeti
pub(super) fn arms_in_view(def: &ModelDef, at: Vec3, k: f32) -> Option<[(&'static str, Mat4); 2]> {
    let hand = def.parts[def.part("hand_right")?].pivot;
    let arm = |name, side: f32, hand: Vec3| {
        let to = at + vec3(0.30 * side, -(1.0 - k) * 0.7, 0.0);
        // Omuz ucu ekranin altinda kalir
        let from = vec3(0.40 * side, at.y - 0.95, -0.15);
        let turn = Quat::from_rotation_arc(Vec3::NEG_Y, (to - from).normalize());
        (name, Mat4::from_scale_rotation_translation(Vec3::splat(0.74), turn, to) * Mat4::from_translation(-hand))
    };
    Some([arm("arm_right", 1.0, hand), arm("arm_left", -1.0, vec3(-hand.x, hand.y, hand.z))])
}
