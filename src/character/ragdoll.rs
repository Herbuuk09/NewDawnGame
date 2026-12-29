//! Ragdoll: olen govdenin eklemlerinden gevseyip yigilmasi. Govde, sabit
//! uzunluklu cubuklarla bagli noktalardir; noktalar dunyanin bloklarina carpar,
//! duran govde uyur. Kollu modeller (oyuncu, zombi, iskelet) asagidaki 17
//! noktayi, hayvanlar modellerinin olcusunden cikan noktalari kullanir
//! (bkz. `Ragdoll::beast`). Yalnizca goruntudur: aga ve kayda girmez.
use super::*;
use crate::world::{cell_of, solid_boxes, World};

// Kollu govdenin noktalari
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
const LIMBS: [(&str, &str, usize, usize, usize, f32); 4] = [
    ("leg_left", "shin_left", HL, KL, FL, 1.0),
    ("leg_right", "shin_right", HR, KR, FR, 1.0),
    ("arm_left", "forearm_left", SL, EL, WL, -1.0),
    ("arm_right", "forearm_right", SR, ER, WR, -1.0),
];

/// Olen hayvanin sirtinin yana devrilme hizi (blok / sn, 1 blok boyunda)
const TIP_SPEED: f32 = 3.4;

/// Hayvan govdesinin kutusu ilk 8 noktadir: sira bitleri x (1 sol), y (2 ust), z (4 on)
const CORNERS: usize = 8;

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

/// Iki parcali uzuv: kok, eklem, uc; eklemin bukuldugu yon (+1 one)
struct Limb {
    upper: String,
    lower: String,
    root: usize,
    joint: usize,
    end: usize,
    bend: f32,
}

/// Koke tek noktadan bagli parca: tavuk bacagi, kanat, kuyruk
struct Flap {
    part: String,
    root: usize,
    end: usize,
}

pub struct Ragdoll {
    at: Vec<Vec3>,
    before: Vec<Vec3>,
    /// Son kipirdadigi yer (bkz. REST_RANGE)
    settled: Vec<Vec3>,
    /// Noktalarin modeldeki yeri, yaricapi (blok) ve hafifligi
    rest: Vec<Vec3>,
    radius: Vec<f32>,
    light: Vec<f32>,
    bars: Vec<(usize, usize, f32)>,
    /// En az uzakliklar
    gaps: Vec<(usize, usize, f32)>,
    limbs: Vec<Limb>,
    flaps: Vec<Flap>,
    /// Kafa: boyun, tepe, yuz ve yuzun boyundan ne kadar onde kalacagi
    head: Option<([usize; 3], f32)>,
    /// Hayvan mi (govdesi kutu) yoksa kollu mu
    beast: bool,
    /// Modelin boyu (bkz. `throw`)
    tall: f32,
    boxes: Vec<Box3>,
    /// Adima bolunmeyi bekleyen, durgun gecen, uyanik gecen ve son bakistan beri gecen sure (sn)
    owed: f32,
    still: f32,
    awake: f32,
    watched: f32,
}

/// Hayvan noktalarini modelin parcalarindan toplar
struct Build<'a> {
    mats: &'a [Mat4],
    doll: Ragdoll,
}

impl Build<'_> {
    /// `part` parcasinin `rest` noktasi
    fn point(&mut self, part: usize, rest: Vec3, radius: f32, light: f32) -> usize {
        let d = &mut self.doll;
        d.at.push(self.mats[part].transform_point3(rest));
        d.rest.push(rest);
        d.radius.push(radius);
        d.light.push(light);
        d.at.len() - 1
    }

    /// Govdeye kaynakli nokta
    fn fixed(&mut self, part: usize, rest: Vec3, radius: f32) -> usize {
        let i = self.point(part, rest, radius, 0.6);
        (0..CORNERS.min(i)).for_each(|c| self.bar(c, i));
        i
    }

    fn bar(&mut self, a: usize, b: usize) {
        let len = self.doll.rest[a].distance(self.doll.rest[b]);
        self.doll.bars.push((a, b, len));
    }

    /// Aradaki uzaklik durustakinin `k` katindan az olmaz
    fn gap(&mut self, a: usize, b: usize, k: f32) {
        let len = self.doll.rest[a].distance(self.doll.rest[b]);
        self.doll.gaps.push((a, b, len * k));
    }
}

/// Parcalarin ucgenlerini saran kutu
fn part_box<'a>(parts: impl Iterator<Item = &'a models::Part>) -> Option<Box3> {
    let start = (Vec3::MAX, Vec3::MIN);
    let b = parts.flat_map(|p| p.tris.iter().flatten()).fold(start, |(lo, hi), (p, _)| (lo.min(*p), hi.max(*p)));
    (b.0.x <= b.1.x).then_some(b)
}

/// `z`ye bakan, `y` ekseni verilen eksen takimi
fn basis(y: Vec3, z: Vec3) -> Mat3 {
    let y = y.try_normalize().unwrap_or(Vec3::Y);
    let x = y.cross(z).try_normalize().unwrap_or_else(|| y.any_orthonormal_vector());
    Mat3::from_cols(x, y, x.cross(y))
}

/// Iki noktayi `len` uzakligina ceker
fn pull(p: &mut [Vec3], light: &[f32], (a, b, len): (usize, usize, f32), strength: f32) {
    let d = p[b] - p[a];
    let n = d.length().max(1e-6);
    let c = d / n * (n - len) / (light[a] + light[b]) * strength;
    p[a] += c * light[a];
    p[b] -= c * light[b];
}

impl Ragdoll {
    /// Modelin `mats` durusundan baslar. Ucgeni olmayan modelde None.
    pub fn new(def: &ModelDef, mats: &[Mat4]) -> Option<Ragdoll> {
        Ragdoll::upright(def, mats).or_else(|| Ragdoll::beast(def, mats))
    }

    fn empty(tall: f32, beast: bool) -> Ragdoll {
        Ragdoll {
            at: Vec::new(),
            before: Vec::new(),
            settled: Vec::new(),
            rest: Vec::new(),
            radius: Vec::new(),
            light: Vec::new(),
            bars: Vec::new(),
            gaps: Vec::new(),
            limbs: Vec::new(),
            flaps: Vec::new(),
            head: None,
            beast,
            tall,
            boxes: Vec::new(),
            owed: 0.0,
            still: 0.0,
            awake: 0.0,
            watched: 0.0,
        }
    }

    /// Kollu, iki bacakli model; eklemleri eksikse None
    fn upright(def: &ModelDef, mats: &[Mat4]) -> Option<Ragdoll> {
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
        let limb = |(upper, lower, root, joint, end, bend): (&str, &str, usize, usize, usize, f32)| Limb {
            upper: upper.into(),
            lower: lower.into(),
            root,
            joint,
            end,
            bend,
        };
        Some(Ragdoll {
            at: at.to_vec(),
            before: at.to_vec(),
            settled: at.to_vec(),
            rest: rest.to_vec(),
            radius: RADIUS.to_vec(),
            light: LIGHT.to_vec(),
            bars,
            gaps: APART.to_vec(),
            limbs: LIMBS.map(limb).into(),
            head: Some(([NK, TP, NS], 0.08)),
            ..Ragdoll::empty(1.34, false)
        })
    }

    /// Hayvan: govde kutusu, `leg*` bacaklari (varsa `shin*` ile dizli), kafa,
    /// kanatlar ve sarkan kuyruk. Olculer modelden cikar, ozel canlilarda da calisir.
    fn beast(def: &ModelDef, mats: &[Mat4]) -> Option<Ragdoll> {
        let body = def.part("body").unwrap_or(0);
        let (lo, hi) = part_box(def.parts.get(body..=body)?.iter()).or_else(|| part_box(def.parts.iter()))?;
        let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        let r = (half.min_element() * 0.45).max(0.03);
        let inner = (half - r).max(Vec3::ZERO);
        let mut b = Build { mats, doll: Ragdoll::empty(def.max.y.max(0.1), true) };
        for i in 0..CORNERS {
            let side = |bit: usize| if i & bit > 0 { 1.0 } else { -1.0 };
            b.fixed(body, mid + inner * vec3(side(1), side(2), side(4)), r);
        }
        // Uzun govdenin ortasi blok kosesine gomulmesin: sag alt, sol alt, sag ust, sol ust
        let middle: [usize; 4] = std::array::from_fn(|i| {
            let side = |bit: usize| if i & bit > 0 { 1.0 } else { -1.0 };
            b.fixed(body, mid + inner * vec3(side(1), side(2), 0.0), r)
        });
        let mut feet: Vec<(usize, Vec3)> = Vec::new();
        for (i, part) in def.parts.iter().enumerate() {
            let child = def.parts.iter().position(|p| p.parent == Some(i) && p.name.starts_with("shin"));
            let name = part.name.as_str();
            let whole = std::iter::once(part).chain(child.map(|c| &def.parts[c]));
            let Some((lo, hi)) = part_box(whole) else { continue };
            let pivot = part.pivot;
            if name.starts_with("leg") {
                let thick = ((hi.x - lo.x).min(hi.z - lo.z) * 0.42).max(0.02);
                let foot = vec3(pivot.x, lo.y + thick, pivot.z);
                let root = b.fixed(i, pivot, thick);
                let end = b.point(child.unwrap_or(i), foot, thick, 1.6);
                if let Some(c) = child {
                    let joint = b.point(i, vec3(pivot.x, def.parts[c].pivot.y, pivot.z), thick, 1.2);
                    b.bar(root, joint);
                    b.bar(joint, end);
                    b.gap(root, end, 0.5);
                    b.gap(joint, middle[2], 0.55);
                    b.gap(joint, middle[3], 0.55);
                    b.doll.limbs.push(Limb { upper: name.into(), lower: def.parts[c].name.clone(), root, joint, end, bend: 1.0 });
                } else {
                    b.bar(root, end);
                    b.doll.flaps.push(Flap { part: name.into(), root, end });
                }
                b.gap(end, middle[2], 0.55);
                b.gap(end, middle[3], 0.55);
                for &(other, _) in feet.iter().filter(|f| (f.1.z - foot.z).abs() < 0.1) {
                    b.gap(end, other, 0.7);
                }
                feet.push((end, foot));
            } else if name == "head" {
                let thick = ((hi - lo).min_element() * 0.35).max(0.02);
                let neck = b.fixed(i, pivot, thick);
                let top = b.point(i, vec3(pivot.x, hi.y - thick, (lo.z + hi.z) * 0.5), thick, 1.0);
                let face = b.point(i, vec3(pivot.x, (lo.y + hi.y) * 0.5 - thick * 0.5, hi.z - thick), thick, 1.2);
                b.bar(neck, top);
                b.bar(neck, face);
                b.bar(top, face);
                // Kafa omuzlarin icine donmez
                (4..CORNERS).for_each(|c| b.gap(face, c, 0.7));
                (6..CORNERS).for_each(|c| b.gap(top, c, 0.6));
                let ahead = (b.doll.rest[face].z - pivot.z) * 0.45;
                b.doll.head = Some(([neck, top, face], ahead));
            } else if name.starts_with("wing") || (name == "tail" && pivot.y - lo.y > (hi.y - lo.y) * 0.6) {
                let tip = vec3((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
                let root = b.fixed(i, pivot, 0.02);
                let end = b.point(i, tip, 0.03, 2.0);
                b.bar(root, end);
                middle.iter().for_each(|&m| b.gap(end, m, 0.8));
                b.doll.flaps.push(Flap { part: name.into(), root, end });
            }
        }
        let mut doll = b.doll;
        (doll.before, doll.settled) = (doll.at.clone(), doll.at.clone());
        Some(doll)
    }

    /// Oyuncunun verilen durusundan
    pub fn player(feet: Vec3, pose: &Pose) -> Option<Ragdoll> {
        let reg = models::registry();
        let def = &reg[models::index_in(&reg, models::PLAYER_NAME)? as usize];
        Ragdoll::new(def, &player_mats(def, feet, pose))
    }

    /// Baslangic hizi (blok / sn): `legs` ayaklarin, `chest` omuzlarin; arasi karisir
    pub fn throw(&mut self, legs: Vec3, chest: Vec3) {
        for i in 0..self.at.len() {
            let k = (self.rest[i].y / self.tall).clamp(0.0, 1.0);
            self.before[i] = self.at[i] - legs.lerp(chest, k) * STEP;
        }
        self.still = 0.0;
    }

    /// Vurusla yigilma: `push` yatay itis (blok / sn), `up` ziplama. Dort ayakli
    /// yerinde cokmesin diye itildigi yana devrilir; yan belli degilse `coin` secer.
    pub fn knock(&mut self, push: Vec3, up: f32, coin: bool) {
        let up = Vec3::Y * up;
        if !self.beast {
            self.throw(push * 0.4 + up, push * 1.3 + up);
            return;
        }
        let (above, front) = self.axes(&self.at);
        let left = above.cross(front);
        let side = push.dot(left);
        let side = if side.abs() > 0.3 { side.signum() } else if coin { 1.0 } else { -1.0 };
        // Buyuk govdeyi devirmek icin daha cok hiz gerekir
        let tip = left * side * TIP_SPEED * self.tall.sqrt();
        self.throw(push * 0.4 + up - tip * 0.5, push * 0.9 + up + tip);
    }

    /// Govdenin ortasi, zemine degdigi yukseklikte
    pub fn ground_center(&self) -> Vec3 {
        let low = self.at.iter().zip(&self.radius).map(|(p, r)| p.y - r).fold(f32::MAX, f32::min);
        let mid = if self.beast { self.core(&self.at) } else { (self.at[TP] + (self.at[FL] + self.at[FR]) * 0.5) * 0.5 };
        vec3(mid.x, low, mid.z)
    }

    /// Kollu govdede ayaklardan basa yatay yon (oyuncunun yaw'i ile ayni olcu); dikse None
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
        let c = cell_of(self.core(&self.at));
        let water = world.get(c.0, c.1, c.2) == crate::WATER;
        // Yavas karede hareket yavaslar, kare daha da uzamaz
        self.owed = (self.owed + dt).min(0.05);
        while self.owed >= STEP && self.still < REST_SECS {
            self.owed -= STEP;
            self.step(water);
        }
    }

    /// Govdenin ortasi: kutunun, kolluda karnin yeri
    fn core(&self, p: &[Vec3]) -> Vec3 {
        if self.beast { p[..CORNERS].iter().sum::<Vec3>() / CORNERS as f32 } else { p[BL] }
    }

    /// Govdenin yukarisi ve baktigi yon
    fn axes(&self, p: &[Vec3]) -> (Vec3, Vec3) {
        if self.beast {
            let along = |bit: usize| (0..CORNERS).map(|i| if i & bit > 0 { p[i] } else { -p[i] }).sum::<Vec3>().normalize_or_zero();
            let front = along(4);
            return (front.cross(along(1)), front);
        }
        let up = p[SL] + p[SR] - p[HL] - p[HR];
        (up, (p[SL] - p[SR]).cross(up).normalize_or_zero())
    }

    fn step(&mut self, water: bool) {
        let (drag, gravity) = if water { (3.0, GRAVITY * 0.2) } else { (0.35, GRAVITY) };
        let start = self.at.clone();
        for (p, q) in self.at.iter_mut().zip(&self.before) {
            *p += ((*p - *q) * (1.0 - drag * STEP)).clamp_length_max(MAX_SPEED * STEP) + Vec3::NEG_Y * gravity * STEP * STEP;
        }
        self.before = start;
        let mut touching = false;
        for _ in 0..ROUNDS {
            for &bar in &self.bars {
                pull(&mut self.at, &self.light, bar, 1.0);
            }
            for &gap in &self.gaps {
                if self.at[gap.0].distance(self.at[gap.1]) < gap.2 {
                    pull(&mut self.at, &self.light, gap, 0.4);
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
            self.settled.copy_from_slice(&self.at);
            self.still = 0.0;
        }
    }

    /// Diz geriye, dirsek one kirilmaz; yuz gogsun yonunde kalir
    fn bend_joints(&mut self) {
        let front = self.axes(&self.at).1;
        let p = &mut self.at;
        for &Limb { root, joint, end, bend, .. } in &self.limbs {
            let along = (p[end] - p[root]).normalize_or_zero();
            let out = (front - along * front.dot(along)) * bend;
            let x = (p[joint] - (p[root] + p[end]) * 0.5).dot(out);
            if x < 0.0 {
                p[joint] -= out * x * 0.5;
                p[end] += out * x * 0.25;
                p[root] += out * x * 0.1;
            }
        }
        if let Some(([neck, _, face], ahead)) = self.head {
            let x = (p[face] - p[neck]).dot(front);
            if x < ahead {
                p[face] += front * (ahead - x) * 0.3;
            }
        }
    }

    /// Noktalari bloklarin disina iter, degdigi yerde surtunur. Degen varsa true.
    fn collide(&mut self) -> bool {
        let mut touching = false;
        for ((p, q), r) in self.at.iter_mut().zip(&mut self.before).zip(&self.radius) {
            for (lo, hi) in &self.boxes {
                let d = *p - p.clamp(*lo, *hi);
                let len = d.length();
                if len >= *r {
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

    /// `def` modelinin parca donusumleri (kurulan model ya da ayni kemikli iskelet)
    pub fn mats(&self, def: &ModelDef) -> Vec<Mat4> {
        let (p, r) = (&self.at[..], &self.rest[..]);
        let (up, front) = self.axes(p);
        let (rest_up, rest_front) = self.axes(r);
        let place = |to: Vec3, turn: Mat3, from: Vec3| Mat4::from_translation(to) * Mat4::from_mat3(turn) * Mat4::from_translation(-from);
        let fit = |a: usize, b: usize, z: Vec3, rest_z: Vec3| place(p[a], basis(p[a] - p[b], z) * basis(r[a] - r[b], rest_z).transpose(), r[a]);
        let turn = basis(up, front) * basis(rest_up, rest_front).transpose();
        let middle = |v: &[Vec3]| if self.beast { self.core(v) } else { (v[HL] + v[HR]) * 0.5 };
        let body = place(middle(p), turn, middle(r));
        let part = |name: &str| -> Option<Mat4> {
            if name == "body" {
                return Some(body);
            }
            if name == "head" {
                let [neck, top, face] = self.head?.0;
                return Some(fit(top, neck, p[face] - p[neck], r[face] - r[neck]));
            }
            if let Some(f) = self.flaps.iter().find(|f| f.part == name) {
                // Govdeyle doner, sonra ucuna en kisa yoldan egilir
                let from = (turn * (r[f.end] - r[f.root])).normalize_or(Vec3::NEG_Y);
                let to = (p[f.end] - p[f.root]).normalize_or(from);
                return Some(place(p[f.root], Mat3::from_quat(Quat::from_rotation_arc(from, to)) * turn, r[f.root]));
            }
            let l = self.limbs.iter().find(|l| l.upper == name || l.lower == name)?;
            let along = (p[l.end] - p[l.root]).normalize_or_zero();
            let out = p[l.joint] - (p[l.root] + p[l.end]) * 0.5;
            let z = front * 0.06 + (out - along * out.dot(along)) * l.bend;
            Some(if l.upper == name { fit(l.root, l.joint, z, Vec3::Z) } else { fit(l.joint, l.end, z, Vec3::Z) })
        };
        let mut mats: Vec<Mat4> = Vec::with_capacity(def.parts.len());
        for d in &def.parts {
            let m = part(&d.name).or_else(|| mats.get(d.parent?).copied()).unwrap_or(body);
            mats.push(m);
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

    fn model(name: &str) -> ModelDef {
        let path = format!("{}/assets/models/{name}.bbmodel", env!("CARGO_MANIFEST_DIR"));
        models::parse(&std::fs::read(path).unwrap(), name).unwrap()
    }

    fn doll(name: &str, feet: Vec3) -> Ragdoll {
        let def = model(name);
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

    /// Hayvanlar da yigilir: durusu bozulmadan baslar, yere coker, uyur
    #[test]
    fn animals_collapse_too() {
        for name in ["cow", "sheep", "chicken"] {
            let def = model(name);
            for (push, yaw) in [(vec3(0.0, 0.0, 1.5), 0.0), (vec3(4.0, 2.0, 0.0), 0.7), (vec3(-2.0, 0.0, 1.0), 2.4)] {
                let world = ground();
                let root = Mat4::from_translation(vec3(3.0, 20.5, 8.0)) * Mat4::from_rotation_y(yaw) * def.anchor();
                let stand = models::pose_parts(&def, &root, |_| None);
                let mut d = Ragdoll::new(&def, &stand).unwrap();
                assert!(d.beast && d.head.is_some());
                assert_eq!(d.limbs.len(), if name == "chicken" { 0 } else { 4 }, "{name}");
                for (a, b) in d.mats(&def).iter().zip(&stand) {
                    assert!(a.abs_diff_eq(*b, 1e-3), "{name}: ilk an durusu bozuldu");
                }
                let tall = d.core(&d.at).y - 20.5;
                d.knock(push, 0.5, yaw > 1.0);
                for _ in 0..600 {
                    d.tick(&world, 1.0 / 60.0);
                    assert!(d.at.iter().all(|p| p.is_finite() && p.y > 20.4), "{name} {push}: {:?}", d.at);
                }
                assert!(d.still >= REST_SECS, "{name} {push}: durmadi");
                let floor = if d.core(&d.at).x > 4.5 { 21.5 } else { 20.5 };
                let high = d.core(&d.at).y - floor;
                assert!(high < tall * 0.85, "{name} {push}: ayakta kaldi {tall} -> {high}");
                for &(a, b, len) in &d.bars {
                    assert!((d.at[a].distance(d.at[b]) - len).abs() < 0.06, "{name}: kemik uzadi");
                }
            }
        }
    }
}
