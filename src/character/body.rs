//! Karakterin cizimi: her kemigin durusu (yurume, vurma, surunme) ve ceset.
use super::*;

// Oyuncu modeli `models/player.bbmodel` (gomulu yedegi exe'de, bkz.
// mobs::models). Gruplar: body, head, arm_* > forearm_* (> hand_right: avucun
// ortasi, eldeki esya), leg_* > shin_*. Model yerel eksenleri:
// +Z = ileri, +Y = yukari, +X = karakterin solu.
/// Kol boyu (el grubu olmayan eski modelde esyanin yeri)
pub(super) const ARM_H: f32 = 0.66;

/// Govde donusu: model +Z'si oyuncunun bakis yonune (cos yaw, sin yaw) doner
pub(super) fn body_rotation(body_yaw: f32) -> Mat4 {
    Mat4::from_rotation_y(FRAC_PI_2 - body_yaw)
}

/// Govdenin kalcadan one egilmesi (comelme)
pub(super) fn torso_lean(lean: f32) -> Mat4 {
    Mat4::from_rotation_x(lean)
}

/// Kafanin govdeye gore donusu (boyundan). Govde egildiyse kafa dik kalsin
/// (-lean); once dikey eksende don, sonra kafanin kendi yan ekseninde egil
/// (yoksa donuk kafa yana yatar).
pub(super) fn head_rotation(pose: &Pose, lean: f32) -> Mat4 {
    Mat4::from_rotation_x(-lean)
        * Mat4::from_rotation_y(pose.head_yaw)
        * Mat4::from_rotation_x(-pose.head_pitch.clamp(-1.3, 1.3))
}

/// Asagi / yukari bakarken govdenin payi (one egilme, radyan): kafa tek basina
/// donup boyundan kopmasin, gogus de biraz egilsin
pub(super) fn chest_bow(pose: &Pose) -> f32 {
    let down = -pose.head_pitch;
    let most = if pose.crouch { 0.24 } else { 0.42 };
    if down > 0.0 { most * smooth((down / 1.4).min(1.0)) } else { (down * 0.16).max(-0.2) }
}

/// Yururken kalcanin kaymasi (x: sola, y: yukari): agirlik basan ayagin ustune gecer
fn hip_shift(pose: &Pose) -> Vec3 {
    let (side, high) = animator::weight(pose.walk_phase);
    vec3(side * 0.055, high * 0.032, 0.0) * pose.tread
}

/// Eldeki esyanin tutulus bicimi
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Grip {
    /// Alet / cubuk: sap one ve biraz yukari
    Tool,
    /// Mesale: dik
    Torch,
    /// Blok: onde tasinir
    Block,
    /// Et: vurusta agza goturulur
    Food,
    /// Komur, kulce, tohum, bugday, merdiven
    Small,
}

pub(super) fn grip_of(id: u8) -> Grip {
    use crate::blocks::{COOKED_BEEF, COOKED_MUTTON, LADDER, RAW_BEEF, RAW_MUTTON, STICK, TORCH};
    match id {
        TORCH => Grip::Torch,
        RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON => Grip::Food,
        STICK => Grip::Tool,
        LADDER => Grip::Small,
        _ if crate::survival::tool_info(id).is_some() => Grip::Tool,
        _ if is_tool_or_item(id) => Grip::Small,
        _ => Grip::Block,
    }
}

/// Agza goturulen esya mi
pub fn is_food(id: u8) -> bool {
    grip_of(id) == Grip::Food
}

/// Sag kolun vurus egrisi: `s` (0..1) -> (kolun kalkisi, dirsek bukulmesi).
/// Once geri / yukari kurulur, sonra hizla one iner ve yerine doner.
pub(super) fn chop(s: f32) -> (f32, f32) {
    const KEYS: [(f32, f32, f32); 5] = [(0.0, 0.0, 0.0), (0.3, 1.9, 0.75), (0.6, 0.95, -0.15), (0.75, 0.75, -0.1), (1.0, 0.0, 0.0)];
    for w in KEYS.windows(2) {
        let (a, b) = (w[0], w[1]);
        if s <= b.0 {
            let k = ((s - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            return (a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k);
        }
    }
    (0.0, 0.0)
}

/// Poz animasyonu: grubun pivotu etrafindaki yerel donusumu (yurume,
/// kol vurusu, comelme, ziplama, nefes, kafa bakisi). Eklem acilari: diz ayagi
/// geri, dirsek eli one buker. Bilinmeyen grup: None (durus).
pub(super) fn player_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
    if pose.lying > 0.0 {
        return lying_part_pose(name, pose.lying);
    }
    let amount = pose.walk_amount.min(1.2);
    let crouch = if pose.crouch { 1.0 } else { 0.0 };
    let crouch_drop = 0.18 * crouch;
    let air = pose.air.clamp(0.0, 1.0);
    let ground = 1.0 - air;
    // Hizlandikca govde hafif one egilir
    let run_lean = pose.run * (1.0 - crouch);
    let bow = chest_bow(pose);
    let lean = 0.45 * crouch + 0.07 * (amount - 0.6).max(0.0) + 0.20 * run_lean + 0.16 * pose.jump.z * air + 0.16 * pose.push.y + bow;
    // Omuzlar da agirligi tasiyan yana yatar; bas dik kalir
    let (side, high) = animator::weight(pose.walk_phase);
    let lean = lean - high * 0.018 * pose.tread;
    let roll = -side * 0.045 * pose.tread - 0.12 * pose.push.x;
    let (sin, cos) = pose.walk_phase.sin_cos();
    let swing = sin * 0.75 * amount;
    // Her adimda govde hafifce yukari kalkar, omuzlar adima karsi doner
    let shift = hip_shift(pose);
    let bounce = if pose.feet.is_some() { pose.hips + shift.y } else { (sin * cos * 2.0).abs() * 0.03 * amount.min(1.0) };
    let hit = (pose.swing * PI).sin().max(0.0);
    let twist = sin * 0.10 * amount + hit * 0.22 * (1.0 - pose.axe) + axe::twist(pose.swing) * pose.axe;
    let breath = (pose.time * 1.7).sin() * (1.0 - amount.min(1.0));
    // `side`: sol +1, sag -1. Kalca one / geri; one giden bacagin dizi bukulur
    let first = if pose.lead < 0.0 { -1.0 } else { 1.0 };
    let leg = |side: f32| {
        let lift = -0.55 * crouch - 0.35 * air - 0.22 * side * first * air;
        Mat4::from_translation(vec3(0.0, -crouch_drop * 0.45, -0.05 * crouch)) * Mat4::from_rotation_x(lift - swing * side * (0.35 + 0.65 * ground))
    };
    let knee = |side: f32| {
        let step = (cos * side).max(0.0) * 0.95 * amount * ground;
        Mat4::from_rotation_x(0.95 * crouch + 0.75 * air + 0.06 * amount + step)
    };
    // Sag kol esyaya gore durur: (kol one, dirsek, yurume salinimi carpani)
    let (raise, bend, sway) = match pose.held.map(grip_of) {
        None => (0.0, 0.14, 1.0),
        Some(Grip::Tool) => (0.10, 0.60, 0.45),
        Some(Grip::Torch) => (0.30, 1.15, 0.2),
        Some(Grip::Block) => (0.25, 0.95, 0.25),
        Some(Grip::Food | Grip::Small) => (0.15, 0.95, 0.35),
    };
    // Yururken kollar rahat sarkar, dirsek yalnizca kosarken bukulur
    let run = (0.45 - 0.27 * pose.tread) * amount;
    let elbow = 0.3 * (1.0 - 0.4 * pose.tread) * amount;
    let arm = 0.9 - 0.3 * pose.tread;
    // Havada: cikarken kollar yukari savrulur, dususte yana acilir; gidilen
    // yonde karsi kol karsi bacakla onde, yana ziplarken ikisi de geride kalir
    let (going, up) = (pose.jump, pose.jump.y);
    let throw = |side: f32| air * (-0.25 - 0.55 * up.max(0.0) + 0.75 * side * pose.lead * going.z);
    let spread = |side: f32| air * (side * (0.22 + 0.55 * (-up).max(0.0)) - 0.40 * going.x);
    match name {
        "leg_left" => Some(leg(1.0)),
        "leg_right" => Some(leg(-1.0)),
        "shin_left" => Some(knee(1.0)),
        "shin_right" => Some(knee(-1.0)),
        "body" => Some(
            Mat4::from_translation(vec3(shift.x, -crouch_drop + bounce + breath * 0.004, -0.05 * crouch)) * Mat4::from_rotation_z(roll) * torso_lean(lean) * Mat4::from_rotation_y(twist),
        ),
        // Kollar karsi bacakla birlikte sallanir, hafif yana acik; gogus
        // egilince asagi sarkmayi surdurur
        "arm_left" => Some(Mat4::from_rotation_x(swing * arm + throw(1.0) - bow * 0.8) * Mat4::from_rotation_z(0.06 + breath * 0.015 + spread(1.0))),
        "forearm_left" => Some(Mat4::from_rotation_x(-(0.14 + run + breath * 0.03 + (-sin).max(0.0) * elbow + 0.3 * air))),
        "arm_right" => {
            let up = if pose.held.map(grip_of) == Some(Grip::Food) { hit * 0.55 } else { chop(pose.swing).0 };
            let hold = if pose.held.is_some() { 0.45 } else { 1.0 };
            let z = -0.06 - breath * 0.015 + spread(-1.0) * hold - hit * 0.2;
            Some(Mat4::from_rotation_x(-swing * arm * sway - raise - up + throw(-1.0) * hold - bow * 0.8) * Mat4::from_rotation_z(z))
        }
        "forearm_right" => {
            let extra = if pose.held.map(grip_of) == Some(Grip::Food) { hit * 1.15 } else { chop(pose.swing).1 };
            let walk = (run + sin.max(0.0) * elbow + 0.3 * air) * if pose.held.is_some() { 0.25 } else { 1.0 };
            Some(Mat4::from_rotation_x(-(bend + walk + breath * 0.03 + extra).clamp(0.0, 2.2)))
        }
        // Kafa govdenin donusunu izlemez, bakis yonunde kalir
        "head" => Some(Mat4::from_rotation_y(-twist) * Mat4::from_rotation_z(-roll * 0.8) * head_rotation(pose, lean - 0.12 * run_lean)),
        _ => None,
    }
}

/// Ceset: kollar ve bacaklar gelisiguzel, `k` ile durustan yatisa gecer
pub(super) fn lying_part_pose(name: &str, k: f32) -> Option<Mat4> {
    let z = |a: f32| Some(Mat4::from_rotation_z(a * k));
    match name {
        "leg_left" => z(0.26),
        "leg_right" => z(-0.10),
        "arm_left" => z(0.75),
        "arm_right" => z(-2.35),
        "forearm_left" => z(0.35),
        "forearm_right" => z(0.7),
        "head" => Some(Mat4::from_rotation_y(0.7 * k)),
        _ => None,
    }
}

/// Surunme: dirsekler onde, kollar ve karsi bacaklar sirayla cekilir
pub(super) fn crawl_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
    // Surunme yavastir: salinim az hizda da tam olsun
    let k = (pose.walk_amount * 3.5).min(1.0);
    let s = pose.walk_phase.sin() * k;
    let hit = (pose.swing * PI).sin().max(0.0);
    // `side`: sol +1, sag -1
    let arm = |side: f32| Some(Mat4::from_rotation_z(0.30 * side) * Mat4::from_rotation_x(-2.55 - 0.30 * s * side - if side < 0.0 { hit * 0.4 } else { 0.0 }));
    let fore = |side: f32| Some(Mat4::from_rotation_x(-0.45 + 0.35 * s * side));
    let leg = |side: f32| Some(Mat4::from_rotation_z(side * (0.16 + 0.22 * (s * side).max(0.0))));
    let shin = |side: f32| Some(Mat4::from_rotation_z(-side * 0.35 * (s * side).max(0.0)));
    match name {
        "arm_left" => arm(1.0),
        "arm_right" => arm(-1.0),
        "forearm_left" => fore(1.0),
        "forearm_right" => fore(-1.0),
        "leg_left" => leg(1.0),
        "leg_right" => leg(-1.0),
        "shin_left" => shin(1.0),
        "shin_right" => shin(-1.0),
        "body" => Some(Mat4::from_rotation_z(0.05 * s)),
        "head" => Some(head_rotation(pose, FRAC_PI_2 * 0.85)),
        _ => None,
    }
}

/// Merdivende: eller basamaklarda, kollar ve karsi bacaklar sirayla yukselir
fn climb_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
    let s = pose.climb.y.sin();
    let x = |a: f32| Some(Mat4::from_rotation_x(a));
    // `side`: sol +1, sag -1
    let arm = |side: f32| x(-1.95 - 0.50 * s * side);
    let fore = |side: f32| x(-0.60 + 0.40 * s * side);
    let leg = |side: f32| x(-0.70 + 0.40 * s * side);
    let shin = |side: f32| x(1.05 - 0.45 * s * side);
    match name {
        "arm_left" => arm(1.0),
        "arm_right" => arm(-1.0),
        "forearm_left" => fore(1.0),
        "forearm_right" => fore(-1.0),
        "leg_left" => leg(1.0),
        "leg_right" => leg(-1.0),
        "shin_left" => shin(1.0),
        "shin_right" => shin(-1.0),
        "body" => Some(Mat4::from_rotation_z(0.04 * s)),
        "head" => Some(head_rotation(pose, 0.0)),
        _ => None,
    }
}

/// Yatmaya gecerken: diz cokmus, eller yerde. Donusler surunme pozuyla
/// birlesince parcalar yer duzleminde kalir (govde one, kalca geriye acilir).
pub(super) fn kneel_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
    let x = |a: f32| Some(Mat4::from_rotation_x(a));
    match name {
        "body" => x(KNEEL_LEAN),
        "arm_left" | "arm_right" => x(-KNEEL_LEAN - 0.35),
        "forearm_left" | "forearm_right" => x(-0.55),
        "leg_left" => x(-0.12),
        "leg_right" => x(0.12),
        "shin_left" | "shin_right" => x(FRAC_PI_2),
        "head" => Some(head_rotation(pose, KNEEL_LEAN)),
        _ => None,
    }
}

pub(super) const KNEEL_LEAN: f32 = 1.15;

/// Iki donusumun arasi (donus ve kayma ayri ayri)
pub(super) fn blend(a: Mat4, b: Mat4, k: f32) -> Mat4 {
    let ((_, ra, ta), (_, rb, tb)) = (a.to_scale_rotation_translation(), b.to_scale_rotation_translation());
    Mat4::from_rotation_translation(ra.slerp(rb, k), ta.lerp(tb, k))
}

/// `crawl` ilerlemesinde ayakta -> diz cokmus -> yerde gecisi; iki parca ust
/// uste biner ki hareket ortada durmasin
pub(super) fn lie_down(crawl: f32, stand: Mat4, kneel: Mat4, down: Mat4) -> Mat4 {
    blend(blend(stand, kneel, smooth((crawl / 0.62).min(1.0))), down, smooth(((crawl - 0.36) / 0.64).max(0.0)))
}

/// Modelin ayak ortasindan kafa tepesine yaklasik yarisi (blok)
pub(super) const BODY_MID: f32 = 0.95;

/// Butun govdenin yeri: ayakta ayaklarin ortasi `feet`; yatarken (ceset,
/// surunme) kafa ileride, govde yere paralel
pub(super) fn body_root(feet: Vec3, pose: &Pose) -> Mat4 {
    let place = Mat4::from_translation(feet) * body_rotation(pose.body_yaw);
    if pose.lying > 0.0 {
        // Ayaklar uzerinde one devrilir; sonunda govdenin ortasi `feet`te
        let k = pose.lying;
        return place * Mat4::from_translation(vec3(0.0, 0.20 * k, -BODY_MID * k)) * Mat4::from_rotation_x(FRAC_PI_2 * k);
    }
    if pose.crawl > 0.0 {
        // Kafa carpisma kutusunun onunden tasmasin: bacaklar geride kalir
        let down = Mat4::from_translation(vec3(0.0, 0.22, -1.40)) * Mat4::from_rotation_x(FRAC_PI_2);
        let kneel = Mat4::from_translation(vec3(0.0, -0.22, -0.30));
        return place * lie_down(pose.crawl, Mat4::IDENTITY, kneel, down);
    }
    place
}

/// Oyuncu modelinin parca donusumleri. `feet` ayaklarin ortasi.
pub(super) fn player_mats(def: &ModelDef, feet: Vec3, pose: &Pose) -> Vec<Mat4> {
    // Model +Z'si oyuncunun bakis yonune (cos yaw, sin yaw) donsun
    let root = body_root(feet, pose) * def.anchor();
    let [left, right] = [0, 1].map(|i| planted_leg(def, i, pose));
    let chop = if pose.axe > 0.0 && pose.crawl <= 0.0 && pose.lying <= 0.0 { axe::arms(def, pose.swing) } else { None };
    let hang = if pose.ledge.x > 0.0 && pose.lying <= 0.0 { ledge::parts(def, pose, 1.0) } else { None };
    models::pose_parts(def, &root, |n| {
        let planted = match n {
            "leg_left" => left.map(|l| l.0),
            "shin_left" => left.map(|l| l.1),
            "leg_right" => right.map(|l| l.0),
            "shin_right" => right.map(|l| l.1),
            _ => None,
        };
        let stand = || {
            let mut own = planted.or_else(|| player_part_pose(n, pose));
            // Vururken sag kol merdiveni birakir
            let busy = pose.swing > 0.0 && matches!(n, "arm_right" | "forearm_right");
            if pose.climb.x > 0.0 && !busy {
                own = Some(blend(own.unwrap_or_default(), climb_part_pose(n, pose).unwrap_or_default(), smooth(pose.climb.x)));
            }
            if let Some((_, m, k)) = hang.iter().flatten().find(|p| p.0 == n) {
                own = Some(blend(own.unwrap_or_default(), *m, *k));
            }
            match chop.iter().flatten().find(|a| a.0 == n) {
                Some(a) => Some(blend(own.unwrap_or_default(), a.1, smooth(pose.axe))),
                None => own,
            }
        };
        match pose.crawl {
            k if k <= 0.0 || pose.lying > 0.0 => stand(),
            k if k >= 1.0 => crawl_part_pose(n, pose),
            k => {
                let of = |m: Option<Mat4>| m.unwrap_or_default();
                Some(lie_down(k, of(stand()), of(kneel_part_pose(n, pose)), of(crawl_part_pose(n, pose))))
            }
        }
    })
}

/// Ayagi `Pose::feet`teki yerine getiren kalca ve diz donusumu (iki kemikli
/// ters kinematik; diz one bukulur).
pub(super) fn planted_leg(def: &ModelDef, i: usize, pose: &Pose) -> Option<(Mat4, Mat4)> {
    if pose.crawl >= 1.0 || pose.lying > 0.0 {
        return None;
    }
    let foot = pose.feet?[i];
    let names = [("leg_left", "shin_left"), ("leg_right", "shin_right")][i];
    let (hip, shin) = (def.parts[def.part(names.0)?].pivot, def.parts[def.part(names.1)?].pivot);
    let crouch = if pose.crouch { 1.0 } else { 0.0 };
    let shift = vec3(0.0, pose.hips - 0.18 * crouch, -0.05 * crouch) + hip_shift(pose);
    let len = hip.y;
    let (x, z) = (foot.x - shift.x, foot.z - shift.z);
    // Bacak yetismezse ayak yana kaymaz, topuk kalkar
    let high = (len * len - x * x - z * z).max(0.25 * len * len).sqrt() * 0.9999;
    let down = (len + shift.y - foot.y).clamp(0.3 * len, high);
    let flat = down.hypot(x);
    let knee = 2.0 * (flat.hypot(z) / len).clamp(0.0, 1.0).acos();
    let thigh = (-z).atan2(flat) - knee * 0.5;
    let leg = Mat4::from_translation(shift) * Mat4::from_rotation_z(x.atan2(down)) * Mat4::from_rotation_x(thigh);
    // Diz bacagin ortasindan bukulur
    let axis = Mat4::from_translation(vec3(0.0, len * 0.5, hip.z) - vec3(0.0, shin.y, shin.z));
    Some((leg, axis * Mat4::from_rotation_x(knee) * axis.inverse()))
}

/// Eldeki esyanin donusumu: `hand_right` grubunun pivotu (grup silindiyse
/// sag kolun ucu)
pub(super) fn hand_matrix(def: &ModelDef, mats: &[Mat4]) -> Mat4 {
    let at = |i: usize| mats.get(i).copied().unwrap_or_default() * Mat4::from_translation(def.parts[i].pivot);
    if let Some(i) = def.part("hand_right") {
        return at(i);
    }
    if let Some(i) = def.part("arm_right") {
        return at(i) * Mat4::from_translation(vec3(0.0, -ARM_H + 0.06, 0.12));
    }
    mats.first().copied().unwrap_or_default() * Mat4::from_translation(vec3(0.0, 1.0, 0.0))
}

thread_local! {
    /// Gorunum renkleriyle boyanmis dokular (gorunum ve model yuklemesi basina bir kez)
    static LOOK_TEXTURES: std::cell::RefCell<HashMap<([u8; 18], u32, bool), Texture2D>> = std::cell::RefCell::new(HashMap::new());
}

/// Oyuncu dokusu (onbellekten): dosyada renk maskesi varsa (ya da eski
/// paletli modelse) oyuncunun renkleriyle boyanir; yoksa dosyanin dokusu (None).
/// `closed`: gozleri kapali
pub(super) fn player_texture(def: &ModelDef, look: &Look, closed: bool) -> Option<Texture2D> {
    if def.tint.is_none() && !def.old_palette {
        return None;
    }
    let mut key = [0u8; 18];
    for (k, c) in [look.skin, look.hair, look.shirt, look.pants, look.shoes, look.eyes].iter().enumerate() {
        key[k * 3..k * 3 + 3].copy_from_slice(&[c.r, c.g, c.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    let key = (key, models::generation(), closed);
    Some(LOOK_TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        if let Some(tex) = t.get(&key) {
            return tex.clone();
        }
        if t.len() > 64 {
            t.clear();
        }
        let (w, h, px) = match &def.tint {
            Some(t) => (t.width, t.height, if closed { t.paint_closed(look) } else { t.paint(look) }),
            None => {
                let side = builtin::PALETTE_SIDE as u16;
                (side, side, builtin::palette_rgba(&builtin::player_palette(look)))
            }
        };
        let tex = Texture2D::from_rgba8(w, h, &px);
        tex.set_filter(FilterMode::Nearest);
        t.insert(key, tex.clone());
        tex
    }))
}

/// Goz kirpma: birkac saniyede bir, duzensiz aralikla kisa bir an; bazen iki kez
pub(super) fn blinking(time: f32) -> bool {
    const EVERY: f32 = 3.8;
    let turn = (time / EVERY).floor();
    let random = |salt: f32| ((turn + salt) * 12.9898).sin().abs() * 437.585 % 1.0;
    let t = time - turn * EVERY - 0.3 - 2.8 * random(0.0);
    (0.0..0.13).contains(&t) || random(0.5) < 0.25 && (0.27..0.39).contains(&t)
}

/// Bloklu insan karakteri (player.bbmodel). `feet` ayaklarin ortasi.
/// Sag elde tutulan esyanin donusumunu dondurur (esya cizimi icin).
pub fn draw_character(feet: Vec3, pose: &Pose, look: &Look, brightness: f32) -> Mat4 {
    let reg = models::registry();
    // Oyuncu modeli (assets/models/player.bbmodel); silindiyse cizilmez
    let Some(pi) = models::index_in(&reg, models::PLAYER_NAME) else {
        return Mat4::from_translation(feet);
    };
    let def = &reg[pi as usize];
    let mats = player_mats(def, feet, pose);
    let texture = player_texture(def, look, pose.lying > 0.0 || blinking(pose.time));
    let all: Vec<Option<Mat4>> = mats.iter().copied().map(Some).collect();
    let mut batch = CubeBatch::new();
    models::add_parts(&mut batch, pi, &all, pose.hurt, brightness, texture.as_ref());
    batch.flush();
    hand_matrix(def, &mats)
}

/// Olen oyuncunun cesedi: yuzustu serilir; iskelete donunce ayni yerde, ayni
/// yone ayni durusla kemikler (skeleton.bbmodel) kalir. `fallen`: 0 ayakta, 1 yatiyor.
/// `bones`: iskeletse tozlasmasi (0 saglam, 1 yok) ve yosunu (0..1). `doll` varsa durus ondan gelir.
pub fn draw_corpse(pos: Vec3, yaw: f32, fallen: f32, bones: Option<(f32, f32)>, look: &Look, doll: Option<&Ragdoll>) {
    let pose = Pose { body_yaw: yaw, lying: fallen.max(0.001), ..Default::default() };
    let reg = models::registry();
    let Some(i) = models::index_in(&reg, if bones.is_some() { models::SKELETON_NAME } else { models::PLAYER_NAME }) else {
        return;
    };
    let def = &reg[i as usize];
    let mut batch = CubeBatch::new();
    let Some((crumble, moss)) = bones else {
        let mats = doll.map_or_else(|| player_mats(def, pos, &pose), |d| d.mats(def));
        let mats: Vec<Option<Mat4>> = mats.into_iter().map(Some).collect();
        models::add_parts(&mut batch, i, &mats, 0.0, 1.0, player_texture(def, look, true).as_ref());
        batch.flush();
        return;
    };
    // Kemikler etten ince: kafatasi yere gomulmesin diye biraz yuksekte
    let root = body_root(pos + vec3(0.0, 0.06 - 0.10 * crumble, 0.0), &pose) * def.anchor();
    // Tozlasirken kemikler farkli anlarda ufalanir
    let left = |n: &str| {
        let turn = n.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 100;
        1.0 - smooth(((crumble - turn as f32 * 0.004) / 0.6).clamp(0.0, 1.0))
    };
    let mats = match doll {
        Some(d) => d.mats(def),
        None => models::pose_parts(def, &root, |n| lying_part_pose(n, pose.lying)),
    };
    let mats: Vec<Option<Mat4>> = mats.into_iter().enumerate().map(|(k, m)| Some(m * shrink(def, k, left(&def.parts[k].name)))).collect();
    models::add_parts(&mut batch, i, &mats, 0.0, 1.0, mossy_texture(def, moss).as_ref());
    batch.flush();
}

/// Yosunun kac basamakta buyudugu (basamak basina bir doku)
const MOSS_STEPS: usize = 12;

thread_local! {
    /// Yosunlu iskelet dokulari (basamak ve model yuklemesi basina bir kez)
    static MOSS_TEXTURES: std::cell::RefCell<HashMap<(usize, u32), Option<Texture2D>>> = std::cell::RefCell::new(HashMap::new());
}

/// Modelin dokusu, `moss` (0..1) kadari yosunla kapli; yosun yoksa None
fn mossy_texture(def: &ModelDef, moss: f32) -> Option<Texture2D> {
    let step = (moss * MOSS_STEPS as f32).round() as usize;
    if step == 0 {
        return None;
    }
    MOSS_TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        t.entry((step, models::generation()))
            .or_insert_with(|| {
                let mut img = Image::from_file_with_format(def.png.as_ref()?, Some(ImageFormat::Png)).ok()?;
                grow_moss(&mut img.bytes, img.width as usize, step as f32 / MOSS_STEPS as f32);
                let tex = Texture2D::from_image(&img);
                tex.set_filter(FilterMode::Nearest);
                Some(tex)
            })
            .clone()
    })
}

/// RGBA dokunun `moss` kadarini obek obek yesile boyar; kapanan yer sonra acilmaz
fn grow_moss(px: &mut [u8], width: usize, moss: f32) {
    let noise = |x: usize, y: usize, salt: u32| {
        let h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ salt.wrapping_mul(0x9E37_79B1);
        let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xffff) as f32 / 65536.0
    };
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % width, i / width);
        let grain = noise(x, y, 3);
        if noise(x / 3, y / 3, 1) * 0.65 + noise(x, y, 2) * 0.35 > moss * 0.88 {
            continue;
        }
        // Kemigin golgeleri yosunun altindan da secilir
        let light = (p[0] as f32 + p[1] as f32 + p[2] as f32) / 765.0 * 0.6 + 0.4;
        for (c, tone) in p.iter_mut().zip([92.0, 122.0, 66.0]) {
            *c = (tone * light * (0.75 + 0.5 * grain)) as u8;
        }
    }
}
