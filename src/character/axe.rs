//! Baltayla iki elle yandan vurus: iki el sapta, balta sagdan geriye kurulur ve
//! yatay savrulur. Birinci ve ucuncu sahis ayni egriyi kullanir.
use super::*;

/// Bir vurusun suresi (sn) ve baltanin agaca degdigi an (0..1)
pub(super) const SECS: f32 = 0.52;
pub(super) const IMPACT: f32 = 0.5;
/// Ellerin sapta esyanin tutma noktasina uzakligi (blok)
const HAND_GAP: f32 = 0.115;

/// Vurusun bir ani: sapin yonu (saga ve yukari, derece), tutma noktasi ve govde
/// donusu (radyan; eksi: saga)
struct Key {
    at: f32,
    right: f32,
    up: f32,
    grip: Vec3,
    twist: f32,
}

const fn key(at: f32, right: f32, up: f32, grip: (f32, f32, f32), twist: f32) -> Key {
    Key { at, right, up, grip: vec3(grip.0, grip.1, grip.2), twist }
}

/// Ucuncu sahis; yer modelin pikseli (x: sola, z: ileri)
const BODY: [Key; 5] = [
    key(0.0, 40.0, 30.0, (-2.5, 26.0, 8.0), -0.10),
    key(0.32, 98.0, 32.0, (-4.0, 28.0, 6.5), -0.60),
    key(IMPACT, 12.0, 2.0, (-0.5, 27.0, 8.5), 0.32),
    key(0.62, 14.0, 3.0, (-0.5, 27.0, 8.2), 0.29),
    key(1.0, 40.0, 30.0, (-2.5, 26.0, 8.0), -0.10),
];

/// Birinci sahis; yer gorus ekseninde blok (x: saga, z: geriye)
const VIEW: [Key; 5] = [
    key(0.0, 40.0, 40.0, (0.40, -0.30, -1.05), 0.0),
    key(0.32, 86.0, 24.0, (0.50, -0.22, -1.0), 0.0),
    key(IMPACT, -38.0, 11.0, (0.27, -0.23, -1.02), 0.0),
    key(0.62, -34.0, 12.0, (0.28, -0.23, -1.0), 0.0),
    key(1.0, 40.0, 40.0, (0.40, -0.30, -1.05), 0.0),
];

fn moment(keys: &[Key], s: f32) -> Key {
    let i = keys.windows(2).position(|w| s <= w[1].at).unwrap_or(keys.len() - 2);
    let (a, b) = (&keys[i], &keys[i + 1]);
    let k = ((s - a.at) / (b.at - a.at)).clamp(0.0, 1.0);
    // Agaca inerken gittikce hizlanir, digerleri yumusak
    let k = if b.at == IMPACT { k * k } else { smooth(k) };
    let mix = |a: f32, b: f32| a + (b - a) * k;
    Key { at: s, right: mix(a.right, b.right), up: mix(a.up, b.up), grip: a.grip.lerp(b.grip, k), twist: mix(a.twist, b.twist) }
}

/// Sapi `h`, agzi savrulma yonune bakan esya donusu (sap +Z, agiz -Y); eksen:
/// x sola, z ileri
fn turned(k: &Key) -> (Quat, Vec3) {
    let ((rs, rc), (us, uc)) = (k.right.to_radians().sin_cos(), k.up.to_radians().sin_cos());
    let (h, y) = (vec3(-rs * uc, us, rc * uc), vec3(-rc, 0.0, -rs));
    (Quat::from_mat3(&Mat3::from_cols(y.cross(h), y, h)), h)
}

/// Govdenin donusu
pub(super) fn twist(s: f32) -> f32 {
    moment(&BODY, s).twist
}

/// Kol, on kol ve el donusumleri (parcalarin kendi pivotunda), adlariyla
pub(super) fn arms(def: &ModelDef, s: f32) -> Option<[(&'static str, Mat4); 5]> {
    let pivot = |n: &str| def.part(n).map(|i| def.parts[i].pivot);
    let k = moment(&BODY, s);
    let px = pivot("leg_left")?.y / 18.0;
    let (turn, along) = turned(&k);
    let grip = k.grip * px + vec3(pivot("body")?.x, 0.0, pivot("body")?.z);
    let hand = pivot("hand_right")?;
    let mirror = |v: Vec3| vec3(-v.x, v.y, v.z);
    // Iki kemikli ters kinematik: (kol, on kol) donusu ve elin vardigi yer
    let reach = |shoulder: Vec3, elbow: Vec3, hand: Vec3, to: Vec3, out: f32| {
        let (upper, lower) = (elbow - shoulder, hand - elbow);
        let (a, b) = (upper.length(), lower.length());
        let way = to - shoulder;
        let d = way.length().clamp((a - b).abs() + 1e-3, (a + b) * 0.999);
        let dir = way.normalize_or(Vec3::NEG_Y);
        let ahead = (a * a - b * b + d * d) / (2.0 * d);
        // Dirsek disa ve asagi bakar
        let pole = vec3(out, -0.9, -0.3);
        let side = (pole - dir * pole.dot(dir)).normalize_or(Vec3::X);
        let bend = shoulder + dir * ahead + side * (a * a - ahead * ahead).max(0.0).sqrt();
        let end = shoulder + dir * d;
        let first = Quat::from_rotation_arc(upper.normalize(), (bend - shoulder).normalize());
        let second = Quat::from_rotation_arc(lower.normalize(), (end - bend).normalize());
        (first, second, end)
    };
    let gap = along * HAND_GAP;
    let (ra, rf, end) = reach(pivot("arm_right")?, pivot("forearm_right")?, hand, grip + gap, -1.0);
    let (la, lf, _) = reach(pivot("arm_left")?, pivot("forearm_left")?, mirror(hand), grip - gap, 1.0);
    let turned_by = Mat4::from_quat;
    Some([
        ("arm_right", turned_by(ra)),
        ("forearm_right", turned_by(ra.inverse() * rf)),
        // Eldeki esya elin degil sapin yonunu tutar
        ("hand_right", turned_by(rf.inverse()) * Mat4::from_translation(grip - end) * turned_by(turn)),
        ("arm_left", turned_by(la)),
        ("forearm_left", turned_by(la.inverse() * lf)),
    ])
}

/// Birinci sahista baltanin yeri; `rest`: elde dururkenki hali, `k`: iki elli
/// tutusa gecis (0..1)
pub(super) fn in_view(rest: Mat4, s: f32, k: f32) -> Mat4 {
    let (scale, turn, at) = rest.to_scale_rotation_translation();
    let m = moment(&VIEW, s);
    let to = Quat::from_rotation_y(PI) * turned(&m).0;
    let k = smooth(k);
    Mat4::from_scale_rotation_translation(scale, turn.slerp(to, k), at.lerp(m.grip, k))
}

/// Birinci sahista iki kol: (kolun adi, omuzdan ele modelin yeri). `axe`: baltanin yeri
pub(super) fn arms_in_view(def: &ModelDef, axe: Mat4, k: f32) -> Option<[(&'static str, Mat4); 2]> {
    let hand = def.parts[def.part("hand_right")?].pivot;
    let along = axe.transform_vector3(Vec3::Z).normalize_or(Vec3::Y);
    let at = axe.transform_point3(Vec3::ZERO);
    let arm = |name, side: f32, hand: Vec3| {
        let to = at + along * HAND_GAP * side - Vec3::Y * (1.0 - smooth(k)) * 0.8;
        // Kollar ekranin altindan gelir
        let from = vec3(0.12 + 0.42 * side, -1.05, -0.45);
        let turn = Quat::from_rotation_arc(Vec3::NEG_Y, (to - from).normalize());
        (name, Mat4::from_scale_rotation_translation(Vec3::splat(0.62), turn, to) * Mat4::from_translation(-hand))
    };
    Some([arm("arm_right", 1.0, hand), arm("arm_left", -1.0, vec3(-hand.x, hand.y, hand.z))])
}
