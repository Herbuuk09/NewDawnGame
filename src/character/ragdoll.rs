//! Ragdoll: olen govdenin (oyuncu, zombi) eklemlerinden gevseyip yigilmasi.
//! Govde, sabit uzunluklu cubuklarla bagli 17 noktadir; noktalar dunyanin
//! bloklarina carpar, duran govde uyur. Yalnizca goruntudur: aga ve kayda girmez.
use super::*;
use crate::world::{cell_of, solid_boxes, World};

const HL: usize = 0; // kalca
const HR: usize = 1;
const SL: usize = 2; // omuz
const SR: usize = 3;
const NK: usize = 4; // boyun, tepe, yuz
const TP: usize = 5;
const NS: usize = 6;
const KL: usize = 7; // diz, ayak
const KR: usize = 8;
const FL: usize = 9;
const FR: usize = 10;
const EL: usize = 11; // dirsek, el
const ER: usize = 12;
const WL: usize = 13;
const WR: usize = 14;
const BL: usize = 15; // karin, legen
const PV: usize = 16;
const N: usize = 17;

/// Noktanin bagli oldugu parca
const PART: [&str; N] = [
    "body", "body", "body", "body", "body", "head", "head", "shin_left", "shin_right", "shin_left", "shin_right", "forearm_left",
    "forearm_right", "forearm_left", "forearm_right", "body", "body",
];
/// Noktanin yaricapi (blok) ve hafifligi (buyuk olan cabuk itilir)
const RADIUS: [f32; N] = [0.12, 0.12, 0.14, 0.14, 0.13, 0.17, 0.10, 0.09, 0.09, 0.09, 0.09, 0.08, 0.08, 0.08, 0.08, 0.15, 0.13];
const LIGHT: [f32; N] = [0.7, 0.7, 0.7, 0.7, 0.8, 0.9, 1.2, 1.2, 1.2, 1.6, 1.6, 1.8, 1.8, 2.2, 2.2, 0.6, 0.6];
/// Govde tek parcadir: bu noktalarin hepsi birbirine bagli
const TORSO: [usize; 7] = [HL, HR, SL, SR, NK, BL, PV];
const BONES: [(usize, usize); 11] =
    [(NK, TP), (NK, NS), (TP, NS), (HL, KL), (HR, KR), (KL, FL), (KR, FR), (SL, EL), (SR, ER), (EL, WL), (ER, WR)];
/// En az uzakliklar (blok): uzuvlar govdeye ve birbirine girmez
const APART: [(usize, usize, f32); 22] = [
    (TP, SL, 0.44), (TP, SR, 0.44), (TP, BL, 0.62), (NS, BL, 0.44), (KL, KR, 0.2), (FL, FR, 0.2), (FL, KR, 0.18), (FR, KL, 0.18),
    (HL, FL, 0.34), (HR, FR, 0.34), (SL, WL, 0.26), (SR, WR, 0.26), (EL, BL, 0.27), (ER, BL, 0.27), (WL, BL, 0.27), (WR, BL, 0.27),
    (WL, PV, 0.25), (WR, PV, 0.25), (KL, BL, 0.42), (KR, BL, 0.42), (WL, TP, 0.3), (WR, TP, 0.3),
];
/// Uzuvlar: kok, eklem, uc ve eklemin bukuldugu yon (diz +1 one cikar, dirsek -1 geri)
const LIMBS: [(usize, usize, usize, f32); 4] = [(HL, KL, FL, 1.0), (HR, KR, FR, 1.0), (SL, EL, WL, -1.0), (SR, ER, WR, -1.0)];

const STEP: f32 = 1.0 / 480.0;
const ROUNDS: usize = 10;
const GRAVITY: f32 = 15.0;
/// En yuksek hiz (blok / sn): nokta bir adimda blok atlamaz
const MAX_SPEED: f32 = 24.0;
/// Bundan yavas nokta durur (blok / sn). Hicbir nokta bu kadar sure (sn) bu
/// uzakligi (blok) asmayinca govde uyur. Uzadikca aralik genisler: duvara
/// yaslanip titreyen govde de durur.
const REST_SPEED: f32 = 0.045;
const REST_SECS: f32 = 0.4;
const REST_RANGE: (f32, f32) = (0.025, 0.12);
const TIRED_SECS: f32 = 2.0;
/// Uyuyan govdenin cevresindeki bloklara bakma araligi (sn)
const WATCH: f32 = 0.25;

type Box3 = (Vec3, Vec3);

pub struct Ragdoll {
    at: [Vec3; N],
    before: [Vec3; N],
    /// Son kipirdadigi yer (bkz. REST_RANGE)
    settled: [Vec3; N],
    /// Noktalarin modeldeki yeri
    rest: [Vec3; N],
    bars: Vec<(usize, usize, f32)>,
    boxes: Vec<Box3>,
    /// Adima bolunmeyi bekleyen, durgun gecen, uyanik gecen ve son bakistan beri gecen sure (sn)
    owed: f32,
    still: f32,
    awake: f32,
    watched: f32,
}

/// `z`ye bakan, `y` ekseni verilen eksen takimi
fn basis(y: Vec3, z: Vec3) -> Mat3 {
    let y = y.try_normalize().unwrap_or(Vec3::Y);
    let x = y.cross(z).try_normalize().unwrap_or_else(|| y.any_orthonormal_vector());
    Mat3::from_cols(x, y, x.cross(y))
}

/// Iki noktayi `len` uzakligina ceker
fn pull(p: &mut [Vec3; N], (a, b, len): (usize, usize, f32), strength: f32) {
    let d = p[b] - p[a];
    let n = d.length().max(1e-6);
    let c = d / n * (n - len) / (LIGHT[a] + LIGHT[b]) * strength;
    p[a] += c * LIGHT[a];
    p[b] -= c * LIGHT[b];
}

impl Ragdoll {
    /// Modelin `mats` durusundan baslar. Parcalari eksik (degistirilmis) modelde None.
    pub fn new(def: &ModelDef, mats: &[Mat4]) -> Option<Ragdoll> {
        let v = |n: &str| def.part(n).map(|i| def.parts[i].pivot);
        let (hl, hr, sl, sr, head) = (v("leg_left")?, v("leg_right")?, v("arm_left")?, v("arm_right")?, v("head")?);
        let (kl, kr, el, er) = (v("shin_left")?, v("shin_right")?, v("forearm_left")?, v("forearm_right")?);
        let up = |a: Vec3, y: f32| vec3(a.x, y, 0.0);
        let rest = [
            hl, hr, sl, sr, head,
            head + vec3(0.0, 0.36, 0.0), head + vec3(0.0, 0.2, 0.22),
            up(hl, kl.y), up(hr, kr.y), up(hl, 0.1), up(hr, 0.1),
            up(el, el.y), up(er, er.y), up(el, el.y - 0.24), up(er, er.y - 0.24),
            (sl + sr) * 0.5 - Vec3::Y * 0.35, (hl + hr) * 0.5,
        ];
        let mut at = rest;
        for (p, name) in at.iter_mut().zip(PART) {
            *p = mats.get(def.part(name)?)?.transform_point3(*p);
        }
        let torso = (0..TORSO.len()).flat_map(|i| (0..i).map(move |j| (TORSO[i], TORSO[j])));
        let bars = torso.chain(BONES).map(|(a, b)| (a, b, rest[a].distance(rest[b]))).collect();
        Some(Ragdoll { at, before: at, settled: at, rest, bars, boxes: Vec::new(), owed: 0.0, still: 0.0, awake: 0.0, watched: 0.0 })
    }

    /// Oyuncunun verilen durusundan
    pub fn player(feet: Vec3, pose: &Pose) -> Option<Ragdoll> {
        let reg = models::registry();
        let def = &reg[models::index_in(&reg, models::PLAYER_NAME)? as usize];
        Ragdoll::new(def, &player_mats(def, feet, pose))
    }

    /// Baslangic hizi (blok / sn): `legs` ayaklarin, `chest` omuzlarin; arasi karisir
    pub fn throw(&mut self, legs: Vec3, chest: Vec3) {
        for i in 0..N {
            let k = (self.rest[i].y / 1.34).clamp(0.0, 1.0);
            self.before[i] = self.at[i] - legs.lerp(chest, k) * STEP;
        }
        self.still = 0.0;
    }

    /// Govdenin ortasi, zemine degdigi yukseklikte
    pub fn ground_center(&self) -> Vec3 {
        let low = (0..N).map(|i| self.at[i].y - RADIUS[i]).fold(f32::MAX, f32::min);
        let mid = (self.at[TP] + (self.at[FL] + self.at[FR]) * 0.5) * 0.5;
        vec3(mid.x, low, mid.z)
    }

    /// Ayaklardan basa yatay yon (oyuncunun yaw'i ile ayni olcu); dikse None
    pub fn yaw(&self) -> Option<f32> {
        let d = self.at[TP] - (self.at[FL] + self.at[FR]) * 0.5;
        (vec2(d.x, d.z).length() > 0.2).then(|| d.z.atan2(d.x))
    }

    fn bounds(&self) -> Box3 {
        let far = Vec3::splat(0.35);
        let (lo, hi) = self.at.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        (lo - far, hi + far)
    }

    /// Her karede bir kez. Uyuyan govde cevresindeki bloklar degisince uyanir.
    pub fn tick(&mut self, world: &World, dt: f32) {
        let asleep = self.still >= REST_SECS;
        self.watched += dt;
        if asleep && self.watched < WATCH {
            return;
        }
        self.watched = 0.0;
        let (lo, hi) = self.bounds();
        let old = std::mem::take(&mut self.boxes);
        solid_boxes(world, lo, hi, &mut self.boxes);
        if asleep {
            if old == self.boxes {
                return;
            }
            (self.still, self.awake) = (0.0, 0.0);
        }
        let c = cell_of(self.at[BL]);
        let water = world.get(c.0, c.1, c.2) == crate::WATER;
        // Yavas karede hareket yavaslar, kare daha da uzamaz
        self.owed = (self.owed + dt).min(0.05);
        while self.owed >= STEP && self.still < REST_SECS {
            self.owed -= STEP;
            self.step(water);
        }
    }

    /// Gogsun baktigi yon
    fn front(&self) -> Vec3 {
        let p = &self.at;
        (p[SL] - p[SR]).cross(p[SL] + p[SR] - p[HL] - p[HR]).normalize_or_zero()
    }

    fn step(&mut self, water: bool) {
        let (drag, gravity) = if water { (3.0, GRAVITY * 0.2) } else { (0.35, GRAVITY) };
        let start = self.at;
        for (p, q) in self.at.iter_mut().zip(self.before) {
            *p += ((*p - q) * (1.0 - drag * STEP)).clamp_length_max(MAX_SPEED * STEP) + Vec3::NEG_Y * gravity * STEP * STEP;
        }
        self.before = start;
        let mut touching = false;
        for _ in 0..ROUNDS {
            for &bar in &self.bars {
                pull(&mut self.at, bar, 1.0);
            }
            for gap in APART {
                if self.at[gap.0].distance(self.at[gap.1]) < gap.2 {
                    pull(&mut self.at, gap, 0.4);
                }
            }
            self.bend_joints();
            touching |= self.collide();
        }
        // Durgunken kipirdamasin (havadayken yeni baslayan dusus de yavastir)
        if !touching {
            self.still = 0.0;
            return;
        }
        for (p, q) in self.at.iter().zip(&mut self.before) {
            if p.distance(*q) < REST_SPEED * STEP {
                *q = *p;
            }
        }
        self.awake += STEP;
        let range = (REST_RANGE.0 + (self.awake - TIRED_SECS).max(0.0) * 0.03).min(REST_RANGE.1);
        if self.at.iter().zip(&self.settled).all(|(p, s)| p.distance(*s) < range) {
            self.still += STEP;
        } else {
            self.settled = self.at;
            self.still = 0.0;
        }
    }

    /// Diz geriye, dirsek one kirilmaz; yuz gogsun yonunde kalir
    fn bend_joints(&mut self) {
        let front = self.front();
        let p = &mut self.at;
        for (root, joint, end, sign) in LIMBS {
            let along = (p[end] - p[root]).normalize_or_zero();
            let out = (front - along * front.dot(along)) * sign;
            let x = (p[joint] - (p[root] + p[end]) * 0.5).dot(out);
            if x < 0.0 {
                p[joint] -= out * x * 0.5;
                p[end] += out * x * 0.25;
                p[root] += out * x * 0.1;
            }
        }
        let x = (p[NS] - p[NK]).dot(front);
        if x < 0.08 {
            p[NS] += front * (0.08 - x) * 0.3;
        }
    }

    /// Noktalari bloklarin disina iter, degdigi yerde surtunur. Degen varsa true.
    fn collide(&mut self) -> bool {
        let mut touching = false;
        for ((p, q), r) in self.at.iter_mut().zip(&mut self.before).zip(RADIUS) {
            for (lo, hi) in &self.boxes {
                let d = *p - p.clamp(*lo, *hi);
                let len = d.length();
                if len >= r {
                    continue;
                }
                touching = true;
                let push = if len > 1e-5 {
                    d / len * (r - len)
                } else {
                    // Merkezi blogun icinde: en yakin yandan ya da ustten cikar
                    let (a, b) = (*p - *lo, *hi - *p);
                    let ways = [(b.y, Vec3::Y), (a.x, Vec3::NEG_X), (b.x, Vec3::X), (a.z, Vec3::NEG_Z), (b.z, Vec3::Z)];
                    let way = ways.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, Vec3::Y));
                    way.1 * (way.0 + r)
                };
                *p += push;
                let n = push.normalize_or_zero();
                let v = *p - *q;
                let into = n * v.dot(n);
                *q += (v - into) * 0.07 + into;
            }
        }
        touching
    }

    /// `def` modelinin parca donusumleri (oyuncu ya da ayni kemikli iskelet)
    pub fn mats(&self, def: &ModelDef) -> Vec<Mat4> {
        let (p, r) = (&self.at, &self.rest);
        let front = self.front();
        let place = |to: Vec3, turn: Mat3, from: Vec3| Mat4::from_translation(to) * Mat4::from_mat3(turn) * Mat4::from_translation(-from);
        let fit = |a: usize, b: usize, z: Vec3| place(p[a], basis(p[a] - p[b], z) * basis(r[a] - r[b], Vec3::Z).transpose(), r[a]);
        let mid = |v: &[Vec3; N], a: usize, b: usize| (v[a] + v[b]) * 0.5;
        let spine = |v: &[Vec3; N]| mid(v, SL, SR) - mid(v, HL, HR);
        let body = place(mid(p, HL, HR), basis(spine(p), front) * basis(spine(r), Vec3::Z).transpose(), mid(r, HL, HR));
        let head = fit(TP, NK, p[NS] - p[NK]);
        let limbs = LIMBS.map(|(root, joint, end, sign)| {
            let along = (p[end] - p[root]).normalize_or_zero();
            let out = p[joint] - mid(p, root, end);
            let z = front * 0.06 + (out - along * out.dot(along)) * sign;
            (fit(root, joint, z), fit(joint, end, z))
        });
        let mut mats: Vec<Mat4> = Vec::with_capacity(def.parts.len());
        for part in &def.parts {
            mats.push(match part.name.as_str() {
                "body" => body,
                "head" => head,
                "leg_left" => limbs[0].0,
                "shin_left" => limbs[0].1,
                "leg_right" => limbs[1].0,
                "shin_right" => limbs[1].1,
                "arm_left" => limbs[2].0,
                "forearm_left" => limbs[2].1,
                "arm_right" => limbs[3].0,
                "forearm_right" => limbs[3].1,
                _ => part.parent.and_then(|i| mats.get(i).copied()).unwrap_or(body),
            });
        }
        mats
    }
}

/// Parcayi kendi ekleminde kucultur (dagilan kemik, kaybolan govde)
pub fn shrink(def: &ModelDef, part: usize, size: f32) -> Mat4 {
    let at = def.parts[part].pivot;
    Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(size.max(0.01))) * Mat4::from_translation(-at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, STONE};

    /// Duz tas zemin (ust yuzu 20.5), x > 4'te bir blok yuksek
    fn ground() -> World {
        let mut world = World::new(3);
        let empty = crate::world::gen_chunk_data(0, 0, 3.into()).blocks.len();
        world.accept_generated(0, 0, vec![AIR; empty]);
        for (x, z) in (0..16).flat_map(|x| (0..16).map(move |z| (x, z))) {
            (15..=20).for_each(|y| world.set(x, y, z, STONE));
            if x > 4 {
                world.set(x, 21, z, STONE);
            }
        }
        world
    }

    fn doll(name: &str, feet: Vec3) -> Ragdoll {
        let path = format!("{}/assets/models/{name}.bbmodel", env!("CARGO_MANIFEST_DIR"));
        let def = models::parse(&std::fs::read(path).unwrap(), name).unwrap();
        Ragdoll::new(&def, &player_mats(&def, feet, &Pose::default())).unwrap()
    }

    /// Yigilir, uyur, bloga girmez, kemikleri uzamaz; alti kazilinca uyanip duser
    #[test]
    fn collapses_onto_the_ground_and_sleeps() {
        for name in ["player", "zombie", "skeleton"] {
            for push in [Vec3::ZERO, vec3(4.0, 2.0, 0.0), vec3(-3.0, 0.0, 2.0)] {
                let mut world = ground();
                let mut d = doll(name, vec3(3.0, 20.5, 8.0));
                d.throw(push * 0.6, push);
                for _ in 0..600 {
                    d.tick(&world, 1.0 / 60.0);
                    assert!(d.at.iter().all(|p| p.is_finite() && p.y > 20.4), "{name} {push}: {:?}", d.at);
                }
                assert!(d.at[NK].y < 22.3, "{name} {push}: ayakta kaldi {}", d.at[NK]);
                assert!(d.still >= REST_SECS, "{name} {push}: durmadi");
                for &(a, b, len) in &d.bars {
                    assert!((d.at[a].distance(d.at[b]) - len).abs() < 0.05, "{name}: kemik uzadi");
                }
                let low = d.ground_center().y;
                let c = cell_of(d.at[BL]);
                for (x, z) in (-3..=3).flat_map(|x| (-3..=3).map(move |z| (x, z))) {
                    (19..=21).for_each(|y| world.set(c.0 + x, y, c.2 + z, AIR));
                }
                for _ in 0..240 {
                    d.tick(&world, 1.0 / 60.0);
                }
                assert!(d.ground_center().y < low - 0.7, "{name} {push}: kazilinca dusmedi");
            }
        }
    }
}
