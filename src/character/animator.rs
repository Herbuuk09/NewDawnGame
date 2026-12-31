//! Animasyon durumu: yururken, ziplarken, surunurken, nefes alirken degisen
//! degerler (`Animator`), diger oyuncularin yumusatilmis hali (`RemoteAvatar`)
//! ve govdenin bakisi izlemesi.
use super::*;

/// Bir ayak: yerdeyken `at` dunyada sabittir, havadayken `from`dan yeni yerine gider
#[derive(Clone, Copy, Default)]
pub(super) struct Foot {
    pub(super) at: Vec2,
    /// Bastigi zeminin yuksekligi (dunyada) ve ayagin onun ne kadar ustunde oldugu
    pub(super) level: f32,
    pub(super) y: f32,
    /// Adimin basladigi ve bitecegi zemin
    from_level: f32,
    to_level: f32,
    pub(super) from: Vec2,
    pub(super) from_y: f32,
    /// Havadaysa: (adimin basladigi an, ilerleme), ikisi de 0..1
    pub(super) swing: Option<(f32, f32)>,
}

/// Ayaklarin govde ortasindan yana uzakligi (blok)
pub(super) const FOOT_SIDE: f32 = 0.16;

/// Verilen ayak noktasinin yakinindaki zemin (bkz. `world::floor_near`)
pub type Floor<'a> = &'a dyn Fn(Vec3) -> Option<f32>;

/// Yolun bu noktadaki yuksekligi. Tek ayagin altina degil govdenin eninde
/// butun yola bakilir: iki ayak da ayni basamagi ayni yerde cikar, biri yukarida
/// oteki asagida yurumez. Ayagin ucu da sayilir ki burnu basamaga gomulmesin.
fn path_level(at: Vec2, dir: Vec2, level: f32, floor: Floor) -> f32 {
    let side = dir.perp() * FOOT_SIDE;
    let tops = [-1.0, 0.0, 1.0].into_iter().flat_map(|s| [0.0, 0.12].map(|toe| at + side * s + dir * toe));
    tops.filter_map(|p| floor(vec3(p.x, level, p.y))).reduce(f32::max).unwrap_or(level)
}

/// Dururken ayaklarin kaymasi: biri boslukta kaliyorsa ikisi birden, bastigi
/// yer dolu olan en yakin yere. Yakinda yer yoksa sifir.
fn stance_shift(home: [Vec2; 2], level: f32, floor: Floor) -> Vec2 {
    const HALF: f32 = 0.07;
    let held = |p: Vec2| {
        let corners = [vec2(HALF, HALF), vec2(HALF, -HALF), vec2(-HALF, HALF), vec2(-HALF, -HALF)];
        corners.iter().all(|c| floor(vec3(p.x + c.x, level, p.y + c.y)).is_some_and(|y| (y - level).abs() < 0.06))
    };
    let ways = (1..=8).flat_map(|r| (0..16).map(move |i| Vec2::from_angle(i as f32 * TAU / 16.0) * r as f32 * 0.05));
    std::iter::once(Vec2::ZERO).chain(ways).find(|s| home.iter().all(|h| held(*h + *s))).unwrap_or(Vec2::ZERO)
}

/// Adim atan ayagin iki zemin arasindaki yeri: cikarken once yukselir, inerken
/// once ileri gider (basamagin kosesine takilmaz)
fn between_levels(from: f32, to: f32, k: f32) -> f32 {
    from + (to - from) * smooth(if to > from { k * 1.7 } else { (k - 0.35) / 0.65 })
}

/// Yurume ve kosma hizi (blok / sn; ayar carpanlari 1 iken)
const WALK_SPEED: f32 = 4.32;
const SPRINT_SPEED: f32 = 5.61;

/// Bu hiz kosu mu (0 yuruyus, 1 kosu); kosma tusu bilinmeyen uzak oyuncular
/// icin. Sinir, ayarlardaki yurume ve kosma hizlarinin arasindadir.
pub(super) fn running(speed: f32) -> f32 {
    let t = crate::tuning::get();
    let (walk, sprint) = (WALK_SPEED * t.walk_speed, SPRINT_SPEED * t.sprint_speed);
    if sprint <= walk {
        return 0.0;
    }
    ((speed - walk) / (sprint - walk) * 1.85 - 0.4).clamp(0.0, 1.0)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Bu hizda (blok / sn) bir adimin boyu (blok): hizlandikca uzar. `run`: 0
/// yuruyus, 1 kosu. Yuruyuste adim uzun ve seyrektir: bacaklar pitir pitir atmaz.
pub(super) fn step_length(speed: f32, run: f32) -> f32 {
    let fast = (0.45 + 0.17 * speed).clamp(0.55, 1.6);
    mix((0.55 + 0.165 * speed).clamp(0.55, 1.6), fast, run)
}

/// Bir ayagin dongunun ne kadarinda yerde kaldigi: yururken yarisi (hizli
/// yuruyuste bacagin yetistigi kadar), kosarken ucte biri
pub(super) fn stance_share(speed: f32, run: f32) -> f32 {
    let walk = (0.53 / step_length(speed, 0.0)).min(0.5);
    mix(walk, 0.5 - 0.17 * ((speed - 1.5) / 4.1).clamp(0.0, 1.0), run)
}

/// Yururken sol ayagin tam govdenin altinda oldugu an (`phase`)
const MID_STANCE: f32 = FRAC_PI_2 + 0.42 * PI;

/// Yururken agirligin yeri: (yan, yukseklik), ikisi de yaklasik -1..1. Yan: +1
/// butun agirlik sol ayakta, -1 sagda. Yukseklik: ayak basinca govde cabuk
/// coker, sonra basan ayagin ustunde yavasca yukselir.
pub(super) fn weight(phase: f32) -> (f32, f32) {
    let t = 2.0 * (phase - FRAC_PI_2) - 1.0;
    ((phase - MID_STANCE).cos(), 0.2 * (2.0 * t).sin() - t.cos())
}

pub(super) fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Hareketten yurume animasyonunu cikarir (yerel ve uzak oyuncular icin)
#[derive(Clone, Copy, Default)]
pub struct Animator {
    prev: Option<Vec3>,
    pub phase: f32,
    pub amount: f32,
    /// Vurus ilerlemesi (0..1); `swing()` ile baslar
    swing_t: f32,
    swinging: bool,
    /// Bu vurus baltayla iki elle mi, iki elli tutusa gecis (0..1) ve son
    /// karede balta hedefe degdi mi
    two_handed: bool,
    pub axe: f32,
    pub struck: bool,
    /// Son karedeki yatay hiz (blok / saniye)
    pub speed: f32,
    /// Havada olma miktari (0..1) ve nefes alma saati (sn)
    pub air: f32,
    pub time: f32,
    /// Yumusatilmis yatay hiz (blok / sn)
    pub velocity: Vec2,
    /// Sol ve sag ayak, yuruyor mu, kalcanin inip kalkmasi (bkz. `step_feet`)
    pub(super) feet: [Foot; 2],
    pub(super) walking: bool,
    pub(super) hips: f32,
    /// Govdenin ustunde durdugu yukseklik: iki ayagin zemininin ortasi
    base: f32,
    /// Yumusatilmis dikey hiz (blok / sn), onde ziplayan bacak (1 sol, -1 sag)
    /// ve ayaklarin son karedeki govde konumu
    rise: f32,
    lead: f32,
    /// Kosu durusu (yumusatilmis; kosarak ziplarken de surer)
    pub run: f32,
    /// Kosma tusunun durumu (uzak oyuncuda bilinmez: hizdan anlasilir)
    pub sprinting: Option<bool>,
    /// Adim siddeti (0..1, dururken ve havada 0; bkz. `tread`) ve govdenin
    /// geriden izledigi hiz: farki hizlanma ve durma yonudur (bkz. `push`)
    stride: f32,
    carried: Vec2,
    /// Bas cevirmenin savrulmasi (x: saga, y: yukari; -1..1), hizi ve son bakis
    pub turn: Vec2,
    turn_speed: Vec2,
    looked: Option<Vec2>,
    /// Son karede yerde miydi: her ziplayista onde olan bacak degisir
    grounded: bool,
    stood: Vec2,
    /// `stance_shift` sonucu, hesaplandigi yer ve uzerinden gecen sure (sn)
    stance: (Vec2, Vec2, f32),
    /// Kenarda dururken govdenin ayaklarla birlikte kaymasi
    lean: Vec2,
    /// Yere yatma ilerlemesi (0 ayakta, 1 surunuyor; bkz. `crawl_to`)
    crawl: f32,
    /// Merdivene tutunma (0..1; bkz. `climb_to`)
    climb: f32,
    /// Kenara tutunma (0..1) ve tutulan yer (bkz. `hold_ledge`)
    holding: f32,
    grip: Vec3,
    /// `Pose::slide`
    pub slide: Vec2,
}

/// Yere yatma / kalkma suresi (sn)
pub(super) const CRAWL_SECS: f32 = 0.6;

/// Bir nefesin suresi (sn): 3600'u tam boler, saat basa donunce sicramaz
pub(super) const BREATH_SECS: f32 = 4.0;

/// Kenarda kayarken bir elin tek adimda aldigi yol (blok)
pub(super) const HAND_STEP: f32 = 0.40;

impl Animator {
    /// Birinci sahista nefes: -1 verilmis, 1 alinmis. `delay` sn geriden gelir;
    /// yuruyunce ve havada kaybolur (yurume sallantisina karismaz).
    pub fn breath(&self, delay: f32) -> f32 {
        let p = (self.time - delay) / BREATH_SECS * TAU;
        // Almak vermekten biraz kisa surer
        (p + 0.3 * p.cos()).sin() * (1.0 - self.amount.min(1.0))
    }

    /// Her karede bir kez. `grounded` havadayken bacak sallanmasin diye.
    pub fn update(&mut self, pos: Vec3, grounded: bool, dt: f32) {
        let dt = dt.max(1e-4);
        let step = self.prev.map_or(Vec3::ZERO, |p| pos - p);
        let step = if step.length() / dt > 60.0 { Vec3::ZERO } else { step };
        let moved = vec2(step.x, step.z).length();
        self.prev = Some(pos);
        let velocity = vec2(step.x, step.z) / dt;
        self.velocity += (velocity - self.velocity) * (1.0 - (-dt * 16.0).exp());
        self.rise += (step.y / dt - self.rise) * (1.0 - (-dt * 20.0).exp());
        // Isinlanma / yeniden dogma animasyonu bozmasin
        let speed = if moved / dt > 25.0 { 0.0 } else { moved / dt };
        self.speed += (speed - self.speed) * (dt * 12.0).min(1.0);
        let target = if grounded { (self.speed / 4.5).min(1.25) } else { 0.15 };
        self.amount += (target - self.amount) * (dt * 10.0).min(1.0);
        let run = match self.sprinting {
            Some(on) => if on { ((self.speed - 2.5) / 2.0).clamp(0.0, 1.0) } else { 0.0 },
            None => running(self.speed),
        };
        self.run += (run - self.run) * (dt * 7.0).min(1.0);
        let stride = if grounded { ((self.speed - 0.3) / 3.0).clamp(0.0, 1.0) } else { 0.0 };
        self.stride += (stride - self.stride) * (1.0 - (-dt * 5.0).exp());
        self.carried += (self.velocity - self.carried) * (1.0 - (-dt * 5.0).exp());
        self.air += (if grounded { 0.0 } else { 1.0 } - self.air) * (dt * 9.0).min(1.0);
        self.time = (self.time + dt) % 3600.0;
        if grounded {
            // Adimlar gercekten gidilen yol kadar ilerler: bacaklar hizla eslesir
            self.phase = (self.phase + moved.min(1.0) * PI / step_length(self.speed, self.run)) % TAU;
        }
        // Ust uste vururken eller saptan ayrilmaz
        let chopping = self.swinging && self.two_handed;
        self.axe = (self.axe + if chopping { dt / 0.12 } else { -dt / 0.3 }).clamp(0.0, 1.0);
        self.struck = false;
        if self.swinging {
            let before = self.swing_t;
            self.swing_t += dt / if self.two_handed { axe::SECS } else { 0.28 };
            self.struck = self.two_handed && before < axe::IMPACT && self.swing_t >= axe::IMPACT;
            if self.swing_t >= 1.0 {
                self.swing_t = 0.0;
                self.swinging = false;
            }
        }
    }

    /// `Pose::tread`
    pub fn tread(&self) -> f32 {
        self.stride * (1.0 - self.run) * (1.0 - self.crawl)
    }

    /// `Pose::push`
    pub fn push(&self, body_yaw: f32) -> Vec2 {
        let (sin, cos) = body_yaw.sin_cos();
        let d = ((self.velocity - self.carried) / 4.3).clamp_length_max(1.0) * (1.0 - self.run) * (1.0 - self.air);
        vec2(d.dot(vec2(sin, -cos)), d.dot(vec2(cos, sin)))
    }

    /// Bakis donunce bas ve el hafifce savrulur, durunca bir kez salinip
    /// yerine oturur (sonumlu yay). Her karede bir kez, `update`ten sonra.
    pub fn turn_head(&mut self, yaw: f32, pitch: f32, dt: f32) {
        let look = vec2(yaw, pitch);
        let d = look - self.looked.replace(look).unwrap_or(look);
        let want = (vec2(wrap_angle(d.x), d.y) / dt.max(1e-4) / 5.0).clamp_length_max(1.0);
        // Yavas karede yay kacmasin: kisa adimlarla
        let steps = (dt / 0.008).ceil().clamp(1.0, 32.0);
        let h = (dt / steps).min(0.008);
        for _ in 0..steps as usize {
            self.turn_speed += ((want - self.turn) * 120.0 - self.turn_speed * 11.0) * h;
            self.turn += self.turn_speed * h;
        }
    }

    /// Birinci sahista adimlar ve bas cevirme: gozun kaymasi (x: saga, y:
    /// yukari; blok), basin yana yatmasi ve one egilmesi (radyan). Yururken bas
    /// basan ayagin ustunde yukselir, kosarken orada coker.
    pub fn head_step(&self) -> (Vec2, f32, f32) {
        let k = self.stride * (1.0 - self.crawl);
        let run = self.phase - FRAC_PI_2 - 0.33 * PI;
        let side = mix((self.phase - MID_STANCE).cos(), run.cos(), self.run);
        let high = mix((2.0 * (self.phase - MID_STANCE)).cos(), -(2.0 * run).cos(), self.run);
        let eye = vec2(-side * 0.018, high * mix(0.014, 0.018, self.run)) * k;
        (eye + vec2(self.turn.x * 0.008, 0.0), -side * 0.0035 * k + self.turn.x * 0.009, -high * 0.0015 * k)
    }

    /// Ayaklari yere basar / adim attirir; `update`ten sonra, govde yonu belli
    /// olunca. Basan ayak dunyada yerinde kalir, govde onun ustunden gecer;
    /// kalkan ayak inecegi yere gider. Durunca ayaklar tek tek govdenin altina gelir.
    /// `level`: govdenin bastigi yukseklik.
    pub fn step_feet(&mut self, body_yaw: f32, grounded: bool, dt: f32, level: f32, floor: Floor) {
        let Some(pos) = self.prev else { return };
        let left = vec2(body_yaw.sin(), -body_yaw.cos());
        let home = [1.0f32, -1.0].map(|side| vec2(pos.x, pos.z) + left * FOOT_SIDE * side);
        let speed = self.velocity.length();
        let dir = self.velocity.normalize_or_zero();
        let (step, share) = (step_length(self.speed, self.run), stance_share(self.speed, self.run));
        let reach = step * share;
        // Yururken ayak govdeye yakin basar, arkada topuk kalkana kadar iter
        let walk = 1.0 - self.run;
        let ahead = reach * (1.0 - 0.06 * walk);
        let here = vec2(pos.x, pos.z);
        let carried = here - self.stood;
        self.stood = here;
        if !grounded {
            if std::mem::take(&mut self.grounded) {
                // Yerden yeni kesildi: bu sefer oteki bacak onden gider ve once o basar
                self.lead = if self.lead > 0.0 { -1.0 } else { 1.0 };
            }
            // Cikarken bacaklar gidilen yone acilir, tepede toplanir, inerken yere uzanir
            let up = (self.rise / 7.0).clamp(-1.0, 1.0);
            // Yerinde ziplarken de bacaklar hafifce makaslanir
            let going = (speed / 5.0).min(1.0);
            let reach = dir * going + vec2(body_yaw.cos(), body_yaw.sin()) * 0.35 * (1.0 - going);
            let tuck = 1.0 - up.abs();
            for (i, (f, home)) in self.feet.iter_mut().zip(home).enumerate() {
                let front = (i == 0) == (self.lead > 0.0);
                let sway = (self.time * 5.0 + i as f32 * PI).sin() * 0.03;
                let (along, high) = if front {
                    (0.34 + 0.10 * up + sway, 0.16 + 0.10 * tuck + 0.08 * up.max(0.0) - 0.08 * (-up).max(0.0))
                } else {
                    (-0.36 * (0.75 + 0.45 * up) + sway, 0.08 + 0.11 * tuck - 0.03 * up.max(0.0))
                };
                // Gecen kareki yeri govdeyle birlikte tasinir, sonra yumusakca yenisine gider
                let k = 1.0 - (-dt * 13.0).exp();
                let from = if (f.at + carried - home).length() > 1.0 { home } else { f.at + carried };
                f.at = from.lerp(home + reach * along, k);
                f.y += (high - f.y) * k;
                (f.level, f.to_level) = (pos.y, pos.y);
                f.swing = None;
            }
            self.base = pos.y;
            self.walking = false;
            self.stance = (Vec2::ZERO, Vec2::MAX, 0.0);
            self.lean *= (-dt * 9.0).exp();
            self.hips *= (-dt * 12.0).exp();
            return;
        }
        if !std::mem::replace(&mut self.grounded, true) {
            self.feet.iter_mut().for_each(|f| f.to_level = level);
        }
        if self.air > 0.6 && self.rise < -2.0 {
            // Yere degdi: dizler inisi karsilar, hemen toparlanir
            self.hips = self.hips.min((self.rise * 0.026).max(-0.24));
        }
        let walking = speed > if self.walking { 0.35 } else { 0.55 };
        if walking != self.walking {
            self.walking = walking;
            if walking {
                // Once geride kalan ayak kalkar
                let behind = |i: usize| (self.feet[i].at - home[i]).dot(dir);
                let first = if behind(0) <= behind(1) { 0.0 } else { 0.5 };
                self.phase = (FRAC_PI_2 + (share - first) * TAU).rem_euclid(TAU);
            }
            self.feet.iter_mut().for_each(|f| f.swing = None);
        }
        self.stance.2 += dt;
        if walking {
            self.stance = (Vec2::ZERO, Vec2::MAX, 0.0);
        } else if self.stance.2 > 0.2 || self.stance.1.distance(home[0]) > 0.02 {
            self.stance = (stance_shift(home, level, floor), home[0], 0.0);
        }
        self.lean += (self.stance.0 * 0.7 - self.lean) * (1.0 - (-dt * 9.0).exp());
        let home = home.map(|h| h + self.stance.0);
        for i in 0..2 {
            let other_up = self.feet[1 - i].swing.is_some();
            let f = &mut self.feet[i];
            if (f.at - home[i]).length() > 1.6 || (f.level - level).abs() > 1.6 {
                // isinlandi
                *f = Foot { at: home[i], level, from_level: level, to_level: level, ..Default::default() };
            }
            // Dongudeki yer: 0 ayak onde yere iner, `share`de arkada kalkar
            let u = ((self.phase - FRAC_PI_2) / TAU + 0.5 * i as f32).rem_euclid(1.0);
            if walking && u >= share {
                let q = (u - share) / (1.0 - share);
                if f.swing.is_none() {
                    f.swing = Some((q, 0.0));
                    (f.from, f.from_y, f.from_level) = (f.at, f.y, f.level);
                }
                let start = f.swing.map_or(q, |s| s.0);
                let k = ((q - start) / (1.0 - start).max(1e-3)).clamp(0.0, 1.0);
                f.swing = Some((start, k));
                // Ayak inene kadar govdenin gidecegi yol da hesaba katilir
                let land = home[i] + dir * (ahead + (1.0 - u) * 2.0 * step);
                let path = here + dir * (land - here).dot(dir);
                f.to_level += (path_level(path, dir, level, floor) - f.to_level) * (1.0 - (-dt * 30.0).exp());
                // Cikarken ayak once kalkar, sonra ileri gider
                let wait = 0.25 * ((f.to_level - f.from_level) * 2.0).clamp(0.0, 1.0);
                f.at = f.from.lerp(land, smooth((k - wait) / (1.0 - wait)));
                // Inerken kenari gecene kadar alcalmaz, gecince birden dusmez
                let under = path_level(here + dir * (f.at - here).dot(dir), dir, level, floor).min(f.from_level);
                f.level = between_levels(f.from_level, f.to_level, k).max(under).max(f.level - 7.0 * dt);
                let climb = (f.to_level - f.from_level).abs() * 0.22;
                let lift = mix(0.07 + 0.014 * self.speed, (0.08 + 0.035 * self.speed).min(0.26), 1.0 - walk);
                f.y = f.from_y * (1.0 - k) + (k * PI).sin() * (lift + climb);
            } else if walking {
                if f.swing.take().is_some() {
                    f.at = home[i] + dir * (ahead - u * 2.0 * step);
                }
                f.y *= (-dt * 25.0).exp();
                f.level += (f.to_level - f.level) * (1.0 - (-dt * 25.0).exp());
                // Sert donuste bacak yetismezse ayak suruklenir
                f.at = home[i] + (f.at - home[i]).clamp_length_max(0.62);
            } else {
                if f.swing.is_none() && !other_up && ((f.at - home[i]).length() > 0.09 || f.y > 0.02 || (f.level - level).abs() > 0.02) {
                    f.swing = Some((0.0, 0.0));
                    (f.from, f.from_y, f.from_level) = (f.at, f.y, f.level);
                }
                if let Some((start, k)) = f.swing {
                    let k = (k + dt / 0.2).min(1.0);
                    f.at = f.from.lerp(home[i], smooth(k));
                    f.to_level = level;
                    f.level = between_levels(f.from_level, level, k);
                    f.y = f.from_y * (1.0 - k) + (k * PI).sin() * 0.06;
                    f.swing = (k < 1.0).then_some((start, k));
                } else {
                    f.y *= (-dt * 25.0).exp();
                }
            }
        }
        // Govde iki ayagin ortasinda yukselir: tek ayak cikinca yarisi kadar
        let middle = (self.feet[0].level + self.feet[1].level) * 0.5;
        self.base += (middle - self.base) * (1.0 - (-dt * 16.0).exp());
        self.base = self.base.clamp(pos.y - 0.45, pos.y + 0.45);
        // Kalca: adim acilinca alcalir; kosarken iki ayak da havadayken yukselir
        // (yururken adimla inip kalkmasi `weight`ten gelir)
        let run = ((0.5 - share) / 0.1).clamp(0.0, 1.0);
        let beat = (2.0 * (self.phase - FRAC_PI_2 - share * PI)).cos();
        let want = if walking { -mix(0.21, 0.15, run) * reach - beat * 0.03 * run } else { 0.0 };
        self.hips += (want - self.hips) * (1.0 - (-dt * if self.air > 0.05 { 7.0 } else { 18.0 }).exp());
    }

    /// Yere yatar ya da kalkar; her karede bir kez
    pub fn crawl_to(&mut self, down: bool, dt: f32) {
        let step = dt / CRAWL_SECS;
        self.crawl = (self.crawl + if down { step } else { -step }).clamp(0.0, 1.0);
    }

    /// Merdivene tutunur ya da birakir; her karede bir kez
    pub fn climb_to(&mut self, on: bool, dt: f32) {
        let step = dt / 0.18;
        self.climb = (self.climb + if on { step } else { -step }).clamp(0.0, 1.0);
    }

    /// Kenara tutunur ya da birakir; her karede bir kez
    pub fn hold_ledge(&mut self, grip: Option<Vec3>, dt: f32) {
        let mut speed = 0.0;
        if let (Some(to), Some(yaw), true) = (grip, self.wall_yaw(), self.holding > 0.5) {
            // Saga dogru gidilen yol; atlayis ve isinlanma sayilmaz
            let step = (to - self.grip).dot(vec3(-yaw.sin(), 0.0, yaw.cos()));
            if step.abs() < 3.0 * dt {
                self.slide.x = (self.slide.x + step / HAND_STEP).rem_euclid(1.0);
                speed = step.abs() / dt.max(1e-4);
            }
        }
        self.slide.y += ((speed / 0.8).min(1.0) - self.slide.y) * (1.0 - (-dt * 12.0).exp());
        self.grip = grip.unwrap_or(self.grip);
        self.holding = (self.holding + if grip.is_some() { dt / 0.10 } else { -dt / 0.16 }).clamp(0.0, 1.0);
    }

    /// `Pose::ledge`
    pub fn ledge(&self, body_yaw: f32) -> Vec3 {
        let to = self.prev.map_or(Vec3::ZERO, |p| self.grip - p);
        vec3(self.holding, to.x * body_yaw.cos() + to.z * body_yaw.sin(), to.y)
    }

    /// Tutundugu duvarin yonu: govde ona donuk kalir. Tutunmuyorsa ya da
    /// kenarin ustune gecerken None.
    pub fn wall_yaw(&self) -> Option<f32> {
        let to = self.prev.map_or(Vec3::ZERO, |p| self.grip - p);
        (self.holding > 0.0 && to.y > 0.2 && vec2(to.x, to.z).length() > 0.2).then(|| to.z.atan2(to.x))
    }

    /// `Pose::climb`: her el yarim blok (iki basamak) yukari uzanir
    pub fn climb(&self) -> Vec2 {
        vec2(self.climb, self.prev.map_or(0.0, |p| p.y.rem_euclid(1.0) * TAU))
    }

    /// `Pose::crawl`
    pub fn crawl(&self) -> f32 {
        self.crawl
    }

    /// `Pose::jump` ve `Pose::lead`
    pub fn jump(&self, body_yaw: f32) -> (Vec3, f32) {
        let (sin, cos) = body_yaw.sin_cos();
        let v = (self.velocity / 5.0).clamp_length_max(1.0);
        (vec3(v.dot(vec2(sin, -cos)), (self.rise / 7.0).clamp(-1.0, 1.0), v.dot(vec2(cos, sin))), self.lead)
    }

    /// `Pose::feet`: ayaklarin govde eksenindeki kaymasi
    pub fn feet(&self, body_yaw: f32) -> Option<[Vec3; 2]> {
        let pos = self.prev?;
        let (sin, cos) = body_yaw.sin_cos();
        let (ahead, left) = (vec2(cos, sin), vec2(sin, -cos));
        Some([0, 1].map(|i| {
            let d = self.feet[i].at - vec2(pos.x, pos.z) - self.lean;
            let side = if i == 0 { FOOT_SIDE } else { -FOOT_SIDE };
            vec3(d.dot(left) - side, self.feet[i].level + self.feet[i].y - pos.y, d.dot(ahead))
        }))
    }

    /// Modelin cizilecegi yer, oyuncunun yerine gore
    pub fn lean(&self) -> Vec3 {
        vec3(self.lean.x, 0.0, self.lean.y)
    }

    /// `Pose::hips`
    pub fn hips(&self) -> f32 {
        self.hips + self.prev.map_or(0.0, |p| self.base - p.y)
    }

    /// Kol vurusunu baslatir (calisan vurus bitmeden yenisi baslamaz). `held`
    /// baltaysa iki elle yandan vurulur.
    /// Yeni bir vurus basladiysa true (ag: PlayerState::swing_seq bunu sayar).
    pub fn swing(&mut self, held: Option<u8>) -> bool {
        if self.swinging {
            return false;
        }
        self.two_handed = crate::survival::is_axe(held);
        self.swinging = true;
        self.swing_t = 0.0;
        true
    }

    pub fn swing_progress(&self) -> f32 {
        if self.swinging {
            self.swing_t
        } else {
            0.0
        }
    }
}

/// Vurulan uzak oyuncunun kizarma suresi (sn)
pub(super) const HURT_FLASH_SECS: f32 = 0.35;

/// Diger oyuncular: ag durumu (PlayerState) 20 Hz gelir; araya yumusak
/// gecis. Kafa oyuncunun baktigi yere bakar, govde yerel ucuncu sahis modeli
/// gibi bakisi izler (`follow_body_yaw`). Yurume animasyonu hareketten,
/// comelme / eldeki esya / kol vurusu ag durumundan gelir.
#[derive(Clone, Copy)]
pub struct RemoteAvatar {
    pub pos: Vec3,
    /// Govde yonu
    yaw: f32,
    /// Yumusatilmis bakis yonu (yaw, pitch). Henuz bakis gelmediyse None:
    /// o zaman govde hareket yonune doner (eski davranis).
    look: Option<(f32, f32)>,
    anim: Animator,
    last_y: f32,
    /// Agdan gelen son durum: hedef konum ve bakis
    target: Vec3,
    net_look: Option<(f32, f32)>,
    crouch: bool,
    crawl: bool,
    climb: bool,
    /// Tuttugu kenar: agdan gelen ve `pos` gibi yumusak izlenen yeri
    ledge: Option<Vec3>,
    ledge_seen: Option<Vec3>,
    held: u8,
    /// Son gorulen vurus sayaci (None: henuz durum gelmedi; ilk durum vurus oynatmaz)
    last_swing_seq: Option<u8>,
    /// Vurulunca kizarma suresi (sn), bkz. lash_hurt
    hurt: f32,
}

impl RemoteAvatar {
    pub fn new(pos: Vec3) -> Self {
        RemoteAvatar {
            pos,
            yaw: 0.0,
            look: None,
            anim: Animator::default(),
            last_y: pos.y,
            target: pos,
            net_look: None,
            crouch: false,
            crawl: false,
            climb: false,
            ledge: None,
            ledge_seen: None,
            held: 0,
            last_swing_seq: None,
            hurt: 0.0,
        }
    }

    /// Bu oyuncuya vurduk: model kisa bir sure kirmizi gorunur
    pub fn flash_hurt(&mut self) {
        self.hurt = HURT_FLASH_SECS;
    }

    /// Agdan gelen durum. Ilk durumda model hemen oraya konur; `swing_seq`
    /// degisince bir kol vurusu baslar (ayni deger tekrar gelirse baslamaz).
    pub fn apply_state(&mut self, s: &crate::protocol::PlayerStateData) {
        let target = vec3(s.p[0], s.p[1], s.p[2]);
        match self.last_swing_seq {
            None => {
                self.pos = target;
                self.last_y = target.y;
            }
            Some(prev) if prev != s.swing_seq => {
                self.anim.swing((s.held != 0).then_some(s.held));
            }
            Some(_) => {}
        }
        self.last_swing_seq = Some(s.swing_seq);
        self.target = target;
        self.net_look = Some((s.yaw, s.pitch));
        self.crouch = s.crouch;
        self.crawl = s.crawl;
        self.ledge = s.ledge.map(Vec3::from);
        if self.ledge_seen.is_none() || self.ledge.is_none() {
            self.ledge_seen = self.ledge;
        }
        self.held = s.held;
    }

    /// Her karede bir kez: son ag durumuna dogru yumusak hareket ve animasyon
    pub fn tick(&mut self, dt: f32, floor: Floor) {
        self.hurt = (self.hurt - dt).max(0.0);
        let (target, look) = (self.target, self.net_look);
        self.update(target, look, dt, floor);
    }

    /// Merdivende mi (dunyadan bakilir, agdan gelmez)
    pub fn set_climbing(&mut self, on: bool) {
        self.climb = on;
    }

    /// Elde tutulan esya (bos el: None)
    pub fn held(&self) -> Option<u8> {
        (self.held != 0).then_some(self.held)
    }

    /// `look`: agdan gelen son bakis yonu (yaw, pitch), yoksa None
    pub fn update(&mut self, target: Vec3, look: Option<(f32, f32)>, dt: f32, floor: Floor) {
        if (target - self.pos).length() > 8.0 {
            self.pos = target; // isinlandi
        } else {
            self.pos += (target - self.pos) * (dt * 14.0).min(1.0);
        }
        let d = vec2(target.x - self.pos.x, target.z - self.pos.z);
        // Basamak cikarken model yukselir ama ayaklar yerdedir
        let standing = floor(target).is_some_and(|y| (y - target.y).abs() < 0.06);
        let grounded = standing || (self.pos.y - self.last_y).abs() < 0.05;
        self.last_y = self.pos.y;
        let climbing = self.climb && !standing;
        self.anim.update(self.pos, grounded || climbing || self.ledge.is_some(), dt);
        if let (Some(seen), Some(to)) = (&mut self.ledge_seen, self.ledge) {
            *seen += (to - *seen) * (dt * 14.0).min(1.0);
        }
        self.anim.hold_ledge(self.ledge_seen, dt);
        self.anim.crawl_to(self.crawl, dt);
        self.anim.climb_to(climbing, dt);

        // Bir kez bakis geldiyse (paket kaybinda bile) son bilinen bakis kullanilir
        match (look.or(self.look), self.look) {
            (Some((yaw, pitch)), None) => {
                // Ilk bakis: kafa ve govde hemen o yone (0'dan donerek gelmesin)
                self.look = Some((wrap_angle(yaw), pitch));
                self.yaw = wrap_angle(yaw);
            }
            (Some((yaw, pitch)), Some((cur_yaw, cur_pitch))) => {
                // 20 Hz paketler arasi titremesin: aciyi sararak yumusak izle
                let k = (dt * 15.0).min(1.0);
                let new_yaw = wrap_angle(cur_yaw + wrap_angle(yaw - cur_yaw) * k);
                let new_pitch = cur_pitch + (pitch - cur_pitch) * k;
                self.look = Some((new_yaw, new_pitch));
                self.yaw = follow_body_yaw(self.yaw, new_yaw, heading(new_yaw, self.anim.velocity), dt);
            }
            (None, _) => {
                if d.length() > 0.02 {
                    let want = d.y.atan2(d.x);
                    self.yaw += wrap_angle(want - self.yaw) * (dt * 10.0).min(1.0);
                }
            }
        }
        if let Some(wall) = self.anim.wall_yaw() {
            self.yaw += wrap_angle(wall - self.yaw) * (dt * 15.0).min(1.0);
        }
        self.anim.step_feet(self.yaw, grounded, dt, target.y, floor);
    }

    /// Yumusatilmis hiz (blok / sn)
    pub fn velocity(&self) -> Vec3 {
        vec3(self.anim.velocity.x, self.anim.rise, self.anim.velocity.y)
    }

    /// Modelin cizilecegi yer
    pub fn place(&self) -> Vec3 {
        self.pos + self.anim.lean()
    }

    pub fn pose(&self) -> Pose {
        let (head_yaw, head_pitch) = match self.look {
            Some((yaw, pitch)) => (head_yaw_for(self.yaw, yaw), pitch),
            None => (0.0, 0.0),
        };
        let (jump, lead) = self.anim.jump(self.yaw);
        Pose {
            jump,
            lead,
            body_yaw: self.yaw,
            head_yaw,
            head_pitch,
            walk_phase: self.anim.phase,
            walk_amount: self.anim.amount,
            run: self.anim.run,
            tread: self.anim.tread(),
            push: self.anim.push(self.yaw),
            swing: self.anim.swing_progress(),
            axe: self.anim.axe,
            crouch: self.crouch,
            hurt: (self.hurt / HURT_FLASH_SECS).clamp(0.0, 1.0),
            air: self.anim.air,
            time: self.anim.time,
            held: self.held(),
            crawl: self.anim.crawl(),
            climb: self.anim.climb(),
            ledge: self.anim.ledge(self.yaw),
            slide: self.anim.slide,
            lying: 0.0,
            feet: self.anim.feet(self.yaw),
            hips: self.anim.hips(),
        }
    }
}

pub fn wrap_angle(a: f32) -> f32 {
    (a + PI).rem_euclid(PI * 2.0) - PI
}

/// Kafanin govdeye gore en fazla donebildigi aci (45 derece)
pub const HEAD_TURN_LIMIT: f32 = PI / 4.0;

/// Yururken govdenin donmek istedigi yon: gidilen yone dogru (capraz ve yan
/// yuruyuste), ama bakistan en fazla 45 derece. Geri yururken govde bakista
/// kalir. Duruyorsa None.
pub fn heading(look: f32, velocity: Vec2) -> Option<f32> {
    if velocity.length() < 0.4 {
        return None;
    }
    let mut d = wrap_angle(velocity.y.atan2(velocity.x) - look);
    if d.abs() > 1.75 {
        d = wrap_angle(d + PI); // geri geri
    }
    Some(look + d.clamp(-HEAD_TURN_LIMIT, HEAD_TURN_LIMIT) * 0.9)
}

/// Govde yonu bakis yonunu gecikmeli izler (Minecraft gibi): bakis govdeden
/// 45 dereceden az saparsa govde durur, fazlasinda govde yumusakca pesinden
/// gelir (aninda donmez; kafa en cok 80 derece onden gider). `heading`:
/// yururken govdenin donecegi yon.
pub fn follow_body_yaw(body: f32, look: f32, heading: Option<f32>, dt: f32) -> f32 {
    const HARD_LIMIT: f32 = 1.4;
    let dt = dt.max(0.0);
    let mut body = body;
    if let Some(h) = heading {
        body += wrap_angle(h - body) * (1.0 - (-dt * 6.0).exp());
    }
    let d = wrap_angle(look - body);
    let over = d - d.clamp(-HEAD_TURN_LIMIT, HEAD_TURN_LIMIT);
    body += over * (1.0 - (-dt * 12.0).exp());
    let d = wrap_angle(look - body);
    wrap_angle(look - d.clamp(-HARD_LIMIT, HARD_LIMIT))
}

/// Kafanin govdeye gore donusu (`Pose::head_yaw`): kafa `look` yonune baksin.
/// Modelde yaw'lar ters isaretle uygulandigi icin (root: PI/2 - body_yaw)
/// head_yaw = body - look olur.
pub fn head_yaw_for(body: f32, look: f32) -> f32 {
    wrap_angle(body - look)
}
