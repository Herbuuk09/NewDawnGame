//! Oyuncu karakteri: Blockbench modeli (`models/player.bbmodel`), yurume /
//! kol sallama animasyonu ve birinci sahis kamerada gorunen el (yururken
//! sallanir).
//!
//! Modelin gruplari (kemikler) ada gore pivotlari etrafinda oynatilir; her
//! ucgen CPU'da donusturulup yuz yonune gore golgelendirilir, butun karakter
//! tek bir mesh olarak cizilir.
use super::blocks::face_color;
use super::mobs::builtin;
use super::mobs::models::{self, ModelDef};
use super::survival::is_tool_or_item;
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

// ======================= GORUNUM =======================
/// Karakterin renkleri
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub skin: Color,
    pub hair: Color,
    pub shirt: Color,
    pub pants: Color,
    pub shoes: Color,
    pub eyes: Color,
}

impl Look {
    /// Yerel oyuncu: Kasif (zeytin yesili palto, kahverengi sac).
    /// Renklerin tek kaynagi `protocol::SkinData::default()`: ag uzerinden
    /// giden gorunum (0..255) ile yerel model / envanter onizlemesi birebir
    /// ayni olsun diye buradan uretilir.
    pub fn local() -> Look {
        crate::multiplayer::look_from_skin(&crate::protocol::SkinData::default())
    }
}

// ======================= POZ / ANIMASYON =======================
/// Bir karede karakterin durusu
#[derive(Clone, Copy, Default)]
pub struct Pose {
    /// Govdenin baktigi yon (oyuncunun yaw'i ile ayni olcu)
    pub body_yaw: f32,
    /// Kafanin govdeye gore fazladan donusu
    pub head_yaw: f32,
    pub head_pitch: f32,
    /// Yurume dongusu (radyan) ve siddeti (0 = duruyor, 1 = yuruyor)
    pub walk_phase: f32,
    pub walk_amount: f32,
    /// Kosu durusu 0..1: govde ve kafa one egilir
    pub run: f32,
    /// Sag kol vurusu (0..1, 0 = vurmuyor)
    pub swing: f32,
    pub crouch: bool,
    /// Hasar kizarmasi (0..1, 0 = yok): model kirmiziya boyanir
    pub hurt: f32,
    /// Havada olma miktari (0..1): bacaklar toplanir
    pub air: f32,
    /// Nefes alma saati (sn)
    pub time: f32,
    /// Sag eldeki esya: kolun durusu ona gore degisir
    pub held: Option<u8>,
    /// Surunme: 0 ayakta, 1 yuzustu one uzanmis; arasi dize inip uzanma
    pub crawl: f32,
    /// Olu: yere serilme (0 ayakta, 1 yatiyor)
    pub lying: f32,
    /// Ayaklarin durustaki yerine gore kaymasi (sol, sag; x: sola, y: yukari,
    /// z: ileri): basan ayak yere sabit kalir. None: bacaklar `walk_phase`ten sallanir.
    pub feet: Option<[Vec3; 2]>,
    /// Yururken kalcanin inip kalkmasi (blok; `feet` varken)
    pub hips: f32,
    /// Havadayken gidilen yon (x: sola, z: ileri; 1 = kosma hizi) ve y: dikey
    /// hiz (1 yeni ziplamis, -1 dusuyor)
    pub jump: Vec3,
    /// Ziplarken onde olan bacak: 1 sol, -1 sag
    pub lead: f32,
}

/// Bir ayak: yerdeyken `at` dunyada sabittir, havadayken `from`dan yeni yerine gider
#[derive(Clone, Copy, Default)]
struct Foot {
    at: Vec2,
    y: f32,
    from: Vec2,
    from_y: f32,
    /// Havadaysa: (adimin basladigi an, ilerleme), ikisi de 0..1
    swing: Option<(f32, f32)>,
}

/// Ayaklarin govde ortasindan yana uzakligi (blok)
const FOOT_SIDE: f32 = 0.16;

/// Bu hizda (blok / sn) bir adimin boyu (blok): hizlandikca uzar
fn step_length(speed: f32) -> f32 {
    (0.45 + 0.17 * speed).clamp(0.55, 1.6)
}

/// Bir ayagin dongunun ne kadarinda yerde kaldigi: yururken yarisi, kosarken ucte biri
fn stance_share(speed: f32) -> f32 {
    0.5 - 0.17 * ((speed - 1.5) / 4.1).clamp(0.0, 1.0)
}

fn smooth(k: f32) -> f32 {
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
    /// Son karedeki yatay hiz (blok / saniye)
    pub speed: f32,
    /// Havada olma miktari (0..1) ve nefes alma saati (sn)
    pub air: f32,
    pub time: f32,
    /// Yumusatilmis yatay hiz (blok / sn)
    pub velocity: Vec2,
    /// Sol ve sag ayak, yuruyor mu, kalcanin inip kalkmasi (bkz. `step_feet`)
    feet: [Foot; 2],
    walking: bool,
    pub hips: f32,
    /// Yumusatilmis dikey hiz (blok / sn), onde ziplayan bacak (1 sol, -1 sag)
    /// ve ayaklarin son karedeki govde konumu
    rise: f32,
    lead: f32,
    /// Kosu durusu (yumusatilmis; kosarak ziplarken de surer)
    pub run: f32,
    /// Son karede yerde miydi: her ziplayista onde olan bacak degisir
    grounded: bool,
    stood: Vec2,
    /// Yere yatma ilerlemesi (0 ayakta, 1 surunuyor; bkz. `crawl_to`)
    crawl: f32,
}

/// Yere yatma / kalkma suresi (sn)
const CRAWL_SECS: f32 = 0.6;

/// Bir nefesin suresi (sn): 3600'u tam boler, saat basa donunce sicramaz
const BREATH_SECS: f32 = 4.0;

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
        let run = ((self.speed - 4.6) / 0.7).clamp(0.0, 1.0);
        self.run += (run - self.run) * (dt * 7.0).min(1.0);
        self.air += (if grounded { 0.0 } else { 1.0 } - self.air) * (dt * 9.0).min(1.0);
        self.time = (self.time + dt) % 3600.0;
        if grounded {
            // Adimlar gercekten gidilen yol kadar ilerler: bacaklar hizla eslesir
            self.phase = (self.phase + moved.min(1.0) * PI / step_length(self.speed)) % TAU;
        }
        if self.swinging {
            self.swing_t += dt / 0.28;
            if self.swing_t >= 1.0 {
                self.swing_t = 0.0;
                self.swinging = false;
            }
        }
    }

    /// Ayaklari yere basar / adim attirir; `update`ten sonra, govde yonu belli
    /// olunca. Basan ayak dunyada yerinde kalir, govde onun ustunden gecer;
    /// kalkan ayak inecegi yere gider. Durunca ayaklar tek tek govdenin altina gelir.
    pub fn step_feet(&mut self, body_yaw: f32, grounded: bool, dt: f32) {
        let Some(pos) = self.prev else { return };
        let left = vec2(body_yaw.sin(), -body_yaw.cos());
        let home = [1.0f32, -1.0].map(|side| vec2(pos.x, pos.z) + left * FOOT_SIDE * side);
        let speed = self.velocity.length();
        let dir = self.velocity.normalize_or_zero();
        let (step, share) = (step_length(self.speed), stance_share(self.speed));
        let reach = step * share;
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
                f.swing = None;
            }
            self.walking = false;
            self.hips *= (-dt * 12.0).exp();
            return;
        }
        self.grounded = true;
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
        for i in 0..2 {
            let other_up = self.feet[1 - i].swing.is_some();
            let f = &mut self.feet[i];
            if (f.at - home[i]).length() > 1.6 {
                *f = Foot { at: home[i], ..Default::default() }; // isinlandi
            }
            // Dongudeki yer: 0 ayak onde yere iner, `share`de arkada kalkar
            let u = ((self.phase - FRAC_PI_2) / TAU + 0.5 * i as f32).rem_euclid(1.0);
            if walking && u >= share {
                let q = (u - share) / (1.0 - share);
                if f.swing.is_none() {
                    f.swing = Some((q, 0.0));
                    (f.from, f.from_y) = (f.at, f.y);
                }
                let start = f.swing.map_or(q, |s| s.0);
                let k = ((q - start) / (1.0 - start).max(1e-3)).clamp(0.0, 1.0);
                f.swing = Some((start, k));
                // Ayak inene kadar govdenin gidecegi yol da hesaba katilir
                let land = home[i] + dir * (reach + (1.0 - u) * 2.0 * step);
                f.at = f.from.lerp(land, smooth(k));
                f.y = f.from_y * (1.0 - k) + (k * PI).sin() * (0.08 + 0.035 * self.speed).min(0.26);
            } else if walking {
                if f.swing.take().is_some() {
                    f.at = home[i] + dir * (reach - u * 2.0 * step);
                }
                f.y *= (-dt * 25.0).exp();
                // Sert donuste bacak yetismezse ayak suruklenir
                f.at = home[i] + (f.at - home[i]).clamp_length_max(0.62);
            } else {
                if f.swing.is_none() && !other_up && ((f.at - home[i]).length() > 0.09 || f.y > 0.02) {
                    f.swing = Some((0.0, 0.0));
                    (f.from, f.from_y) = (f.at, f.y);
                }
                if let Some((start, k)) = f.swing {
                    let k = (k + dt / 0.2).min(1.0);
                    f.at = f.from.lerp(home[i], smooth(k));
                    f.y = f.from_y * (1.0 - k) + (k * PI).sin() * 0.06;
                    f.swing = (k < 1.0).then_some((start, k));
                } else {
                    f.y *= (-dt * 25.0).exp();
                }
            }
        }
        // Kalca: adim acilinca alcalir; kosarken iki ayak da havadayken yukselir
        let run = ((0.5 - share) / 0.1).clamp(0.0, 1.0);
        let beat = (2.0 * (self.phase - FRAC_PI_2 - share * PI)).cos();
        let want = if walking { -0.15 * reach + beat * (0.015 - 0.045 * run) } else { 0.0 };
        self.hips += (want - self.hips) * (1.0 - (-dt * if self.air > 0.05 { 7.0 } else { 18.0 }).exp());
    }

    /// Yere yatar ya da kalkar; her karede bir kez
    pub fn crawl_to(&mut self, down: bool, dt: f32) {
        let step = dt / CRAWL_SECS;
        self.crawl = (self.crawl + if down { step } else { -step }).clamp(0.0, 1.0);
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
            let d = self.feet[i].at - vec2(pos.x, pos.z);
            let side = if i == 0 { FOOT_SIDE } else { -FOOT_SIDE };
            vec3(d.dot(left) - side, self.feet[i].y, d.dot(ahead))
        }))
    }

    /// Kol vurusunu baslatir (calisan vurus bitmeden yenisi baslamaz).
    /// Yeni bir vurus basladiysa true (ag: PlayerState::swing_seq bunu sayar).
    pub fn swing(&mut self) -> bool {
        if self.swinging {
            return false;
        }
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
const HURT_FLASH_SECS: f32 = 0.35;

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
                self.anim.swing();
            }
            Some(_) => {}
        }
        self.last_swing_seq = Some(s.swing_seq);
        self.target = target;
        self.net_look = Some((s.yaw, s.pitch));
        self.crouch = s.crouch;
        self.crawl = s.crawl;
        self.held = s.held;
    }

    /// Her karede bir kez: son ag durumuna dogru yumusak hareket ve animasyon
    pub fn tick(&mut self, dt: f32) {
        self.hurt = (self.hurt - dt).max(0.0);
        let (target, look) = (self.target, self.net_look);
        self.update(target, look, dt);
    }

    /// Elde tutulan esya (bos el: None)
    pub fn held(&self) -> Option<u8> {
        (self.held != 0).then_some(self.held)
    }

    /// `look`: agdan gelen son bakis yonu (yaw, pitch), yoksa None
    pub fn update(&mut self, target: Vec3, look: Option<(f32, f32)>, dt: f32) {
        if (target - self.pos).length() > 8.0 {
            self.pos = target; // isinlandi
        } else {
            self.pos += (target - self.pos) * (dt * 14.0).min(1.0);
        }
        let d = vec2(target.x - self.pos.x, target.z - self.pos.z);
        let grounded = (self.pos.y - self.last_y).abs() < 0.05;
        self.last_y = self.pos.y;
        self.anim.update(self.pos, grounded, dt);
        self.anim.crawl_to(self.crawl, dt);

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
        self.anim.step_feet(self.yaw, grounded, dt);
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
            swing: self.anim.swing_progress(),
            crouch: self.crouch,
            hurt: (self.hurt / HURT_FLASH_SECS).clamp(0.0, 1.0),
            air: self.anim.air,
            time: self.anim.time,
            held: self.held(),
            crawl: self.anim.crawl(),
            lying: 0.0,
            feet: self.anim.feet(self.yaw),
            hips: self.anim.hips,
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

// ======================= KARAKTER =======================
// Oyuncu modeli `models/player.bbmodel` (gomulu yedegi exe'de, bkz.
// mobs::models). Gruplar: body, head, arm_* > forearm_* (> hand_right: avucun
// ortasi, eldeki esya), leg_* > shin_*. Model yerel eksenleri:
// +Z = ileri, +Y = yukari, +X = karakterin solu.
/// Kol boyu (el grubu olmayan eski modelde esyanin yeri)
const ARM_H: f32 = 0.66;

/// Govde donusu: model +Z'si oyuncunun bakis yonune (cos yaw, sin yaw) doner
fn body_rotation(body_yaw: f32) -> Mat4 {
    Mat4::from_rotation_y(FRAC_PI_2 - body_yaw)
}

/// Govdenin kalcadan one egilmesi (comelme)
fn torso_lean(lean: f32) -> Mat4 {
    Mat4::from_rotation_x(lean)
}

/// Kafanin govdeye gore donusu (boyundan). Govde egildiyse kafa dik kalsin
/// (-lean); once dikey eksende don, sonra kafanin kendi yan ekseninde egil
/// (yoksa donuk kafa yana yatar).
fn head_rotation(pose: &Pose, lean: f32) -> Mat4 {
    Mat4::from_rotation_x(-lean)
        * Mat4::from_rotation_y(pose.head_yaw)
        * Mat4::from_rotation_x(-pose.head_pitch.clamp(-1.3, 1.3))
}

/// Eldeki esyanin tutulus bicimi
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grip {
    /// Alet / cubuk: sap one ve biraz yukari
    Tool,
    /// Mesale: dik
    Torch,
    /// Blok: onde tasinir
    Block,
    /// Et: vurusta agza goturulur
    Food,
    /// Komur, kulce
    Small,
}

fn grip_of(id: u8) -> Grip {
    use crate::blocks::{COOKED_BEEF, COOKED_MUTTON, RAW_BEEF, RAW_MUTTON, STICK, TORCH};
    match id {
        TORCH => Grip::Torch,
        RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON => Grip::Food,
        STICK => Grip::Tool,
        _ if crate::survival::tool_info(id).is_some() => Grip::Tool,
        _ if is_tool_or_item(id) => Grip::Small,
        _ => Grip::Block,
    }
}

/// Sag kolun vurus egrisi: `s` (0..1) -> (kolun kalkisi, dirsek bukulmesi).
/// Once geri / yukari kurulur, sonra hizla one iner ve yerine doner.
fn chop(s: f32) -> (f32, f32) {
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
fn player_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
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
    let lean = 0.45 * crouch + 0.07 * (amount - 0.6).max(0.0) + 0.20 * run_lean + 0.16 * pose.jump.z * air;
    let (sin, cos) = pose.walk_phase.sin_cos();
    let swing = sin * 0.75 * amount;
    // Her adimda govde hafifce yukari kalkar, omuzlar adima karsi doner
    let bounce = if pose.feet.is_some() { pose.hips } else { (sin * cos * 2.0).abs() * 0.03 * amount.min(1.0) };
    let hit = (pose.swing * PI).sin().max(0.0);
    let twist = sin * 0.10 * amount + hit * 0.22;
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
    let run = 0.45 * amount;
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
            Mat4::from_translation(vec3(0.0, -crouch_drop + bounce + breath * 0.004, 0.0)) * torso_lean(lean) * Mat4::from_rotation_y(twist),
        ),
        // Kollar karsi bacakla birlikte sallanir, hafif yana acik
        "arm_left" => Some(Mat4::from_rotation_x(swing * 0.9 + throw(1.0)) * Mat4::from_rotation_z(0.06 + breath * 0.015 + spread(1.0))),
        "forearm_left" => Some(Mat4::from_rotation_x(-(0.14 + run + breath * 0.03 + (-sin).max(0.0) * 0.3 * amount + 0.3 * air))),
        "arm_right" => {
            let up = if pose.held.map(grip_of) == Some(Grip::Food) { hit * 0.55 } else { chop(pose.swing).0 };
            let hold = if pose.held.is_some() { 0.45 } else { 1.0 };
            let z = -0.06 - breath * 0.015 + spread(-1.0) * hold - hit * 0.2;
            Some(Mat4::from_rotation_x(-swing * 0.9 * sway - raise - up + throw(-1.0) * hold) * Mat4::from_rotation_z(z))
        }
        "forearm_right" => {
            let extra = if pose.held.map(grip_of) == Some(Grip::Food) { hit * 1.15 } else { chop(pose.swing).1 };
            let walk = (run + sin.max(0.0) * 0.3 * amount + 0.3 * air) * if pose.held.is_some() { 0.25 } else { 1.0 };
            Some(Mat4::from_rotation_x(-(bend + walk + breath * 0.03 + extra).clamp(0.0, 2.2)))
        }
        // Kafa govdenin donusunu izlemez, bakis yonunde kalir
        "head" => Some(Mat4::from_rotation_y(-twist) * head_rotation(pose, lean - 0.12 * run_lean)),
        _ => None,
    }
}

/// Ceset: kollar ve bacaklar gelisiguzel, `k` ile durustan yatisa gecer
fn lying_part_pose(name: &str, k: f32) -> Option<Mat4> {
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
fn crawl_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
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

/// Yatmaya gecerken: diz cokmus, eller yerde. Donusler surunme pozuyla
/// birlesince parcalar yer duzleminde kalir (govde one, kalca geriye acilir).
fn kneel_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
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

const KNEEL_LEAN: f32 = 1.15;

/// Iki donusumun arasi (donus ve kayma ayri ayri)
fn blend(a: Mat4, b: Mat4, k: f32) -> Mat4 {
    let ((_, ra, ta), (_, rb, tb)) = (a.to_scale_rotation_translation(), b.to_scale_rotation_translation());
    Mat4::from_rotation_translation(ra.slerp(rb, k), ta.lerp(tb, k))
}

/// `crawl` ilerlemesinde ayakta -> diz cokmus -> yerde gecisi; iki parca ust
/// uste biner ki hareket ortada durmasin
fn lie_down(crawl: f32, stand: Mat4, kneel: Mat4, down: Mat4) -> Mat4 {
    blend(blend(stand, kneel, smooth((crawl / 0.62).min(1.0))), down, smooth(((crawl - 0.36) / 0.64).max(0.0)))
}

/// Modelin ayak ortasindan kafa tepesine yaklasik yarisi (blok)
const BODY_MID: f32 = 0.95;

/// Butun govdenin yeri: ayakta ayaklarin ortasi `feet`; yatarken (ceset,
/// surunme) kafa ileride, govde yere paralel
fn body_root(feet: Vec3, pose: &Pose) -> Mat4 {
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
fn player_mats(def: &ModelDef, feet: Vec3, pose: &Pose) -> Vec<Mat4> {
    // Model +Z'si oyuncunun bakis yonune (cos yaw, sin yaw) donsun
    let root = body_root(feet, pose) * def.anchor();
    let [left, right] = [0, 1].map(|i| planted_leg(def, i, pose));
    models::pose_parts(def, &root, |n| {
        let planted = match n {
            "leg_left" => left.map(|l| l.0),
            "shin_left" => left.map(|l| l.1),
            "leg_right" => right.map(|l| l.0),
            "shin_right" => right.map(|l| l.1),
            _ => None,
        };
        let stand = || planted.or_else(|| player_part_pose(n, pose));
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
fn planted_leg(def: &ModelDef, i: usize, pose: &Pose) -> Option<(Mat4, Mat4)> {
    if pose.crawl >= 1.0 || pose.lying > 0.0 {
        return None;
    }
    let foot = pose.feet?[i];
    let names = [("leg_left", "shin_left"), ("leg_right", "shin_right")][i];
    let (hip, shin) = (def.parts[def.part(names.0)?].pivot, def.parts[def.part(names.1)?].pivot);
    let crouch = if pose.crouch { 1.0 } else { 0.0 };
    let shift = vec3(0.0, pose.hips - 0.18 * crouch, -0.05 * crouch);
    let len = hip.y;
    let (x, z) = (foot.x, foot.z - shift.z);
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
fn hand_matrix(def: &ModelDef, mats: &[Mat4]) -> Mat4 {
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
fn player_texture(def: &ModelDef, look: &Look, closed: bool) -> Option<Texture2D> {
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
fn blinking(time: f32) -> bool {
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
/// `crumble`: kemiklerin tozlasmasi (0 saglam, 1 yok).
pub fn draw_corpse(pos: Vec3, yaw: f32, fallen: f32, skeleton: bool, crumble: f32, look: &Look) {
    let pose = Pose { body_yaw: yaw, lying: fallen.max(0.001), ..Default::default() };
    if !skeleton {
        draw_character(pos, &pose, look, 1.0);
        return;
    }
    let reg = models::registry();
    let Some(i) = models::index_in(&reg, models::SKELETON_NAME) else {
        return;
    };
    let def = &reg[i as usize];
    // Kemikler etten ince: kafatasi yere gomulmesin diye biraz yuksekte
    let root = body_root(pos + vec3(0.0, 0.06 - 0.10 * crumble, 0.0), &pose) * def.anchor();
    // Tozlasirken kemikler farkli anlarda ufalanir
    let left = |n: &str| {
        let turn = n.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 100;
        1.0 - smooth(((crumble - turn as f32 * 0.004) / 0.6).clamp(0.0, 1.0))
    };
    let mut batch = CubeBatch::new();
    models::add_model_posed(&mut batch, i, &root, |n| {
        let m = lying_part_pose(n, pose.lying);
        if crumble > 0.0 { Some(m.unwrap_or_default() * Mat4::from_scale(Vec3::splat(left(n).max(0.01)))) } else { m }
    }, 0.0, 1.0, None);
    batch.flush();
}

// ======================= DOKULU BLOK KUPU =======================
/// Kup yuzlerinin sirasi (`draw_block_cube_faces`): +X, -X, ust, alt, +Z, -Z
pub const CUBE_FACES: usize = 6;

/// Blogun kup yuzlerinin dokulari, `draw_block_cube_faces` sirasiyla. Doku
/// tablosu (blok, dunya yonu) anahtarlidir (0 ust, 1 alt, 2 +X, 3 -X, 4 +Z,
/// 5 -Z; bkz. resource_packs::block_net). Eksik yuz blogun baska bir yuzunu
/// kullanir; hic dokusu yoksa None.
pub fn block_cube_textures(textures: &HashMap<(u8, u8), Texture2D>, id: u8) -> Option<[&Texture2D; CUBE_FACES]> {
    let any = [4u8, 2, 0, 1, 3, 5].iter().find_map(|d| textures.get(&(id, *d)))?;
    let get = |dir: u8| textures.get(&(id, dir)).unwrap_or(any);
    Some([get(2), get(3), get(0), get(1), get(4), get(5)])
}

/// Yuz basina dokulu kup. Sira: +X, -X, ust (+Y), alt (-Y), +Z, -Z.
/// macroquad'in `draw_cube`'u yan yuzlerde v = 0'i ALTA koyar (dokular ters
/// cikar); burada dunya mesh'iyle birebir ayni UV (world/mesh.rs): yan
/// yuzlerde kose sirasi [sag-alt, sag-ust, sol-ust, sol-alt] (disaridan
/// bakana gore), v = 0 USTTE, u = 0 SOLDA; ust ve alt yuzlerde u +X'e, v +Z'ye
/// dogru artar. Boylece blok dokulari (blok, yon) tablosundan aynen konur ve
/// elde / yerde dunyadaki gibi gorunur. Ayni dokuyu kullanan ardisik yuzler
/// tek cizimde gider.
pub fn draw_block_cube_faces(center: Vec3, size: Vec3, textures: [&Texture2D; CUBE_FACES], color: Color) {
    let mut batch = CubeBatch::new();
    batch.block_cube(&Mat4::IDENTITY, center, size, textures, color);
}

/// Kup yuzlerinin koseleri ve UV'leri (`draw_block_cube_faces` sirasi)
fn block_cube_corners(center: Vec3, size: Vec3) -> [([Vec3; 4], [[f32; 2]; 4]); CUBE_FACES] {
    let (min, max) = (center - size * 0.5, center + size * 0.5);
    const SIDE_UV: [[f32; 2]; 4] = [[1.0, 1.0], [1.0, 0.0], [0.0, 0.0], [0.0, 1.0]];
    const TOP_UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    const BOTTOM_UV: [[f32; 2]; 4] = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    [
        ([vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, max.y, max.z), vec3(max.x, min.y, max.z)], SIDE_UV),
        ([vec3(min.x, min.y, max.z), vec3(min.x, max.y, max.z), vec3(min.x, max.y, min.z), vec3(min.x, min.y, min.z)], SIDE_UV),
        ([vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(max.x, max.y, max.z), vec3(max.x, max.y, min.z)], TOP_UV),
        ([vec3(min.x, min.y, max.z), vec3(min.x, min.y, min.z), vec3(max.x, min.y, min.z), vec3(max.x, min.y, max.z)], BOTTOM_UV),
        ([vec3(max.x, min.y, max.z), vec3(max.x, max.y, max.z), vec3(min.x, max.y, max.z), vec3(min.x, min.y, max.z)], SIDE_UV),
        ([vec3(min.x, min.y, min.z), vec3(min.x, max.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, min.y, min.z)], SIDE_UV),
    ]
}

/// Kup biriktirici: yuzler dokularina gore toplanir, koseler CPU'da
/// donusturulur (model matrisi yok). Boylece yerdeki butun esyalar doku
/// basina TEK cizimde gider; eskiden esya / kopya / yuz grubu basina ayri
/// cizim vardi ve macroquad her ayri cizim icin hic geri vermedigi bir GPU
/// tamponu acar (bkz. main.rs MAX_DRAW_VERTICES). Birakilinca (ya da
/// `flush`) cizer.
pub struct CubeBatch {
    /// (doku, koseler, indeksler); None = dokusuz (duz renk)
    parts: Vec<(Option<Texture2D>, Vec<Vertex>, Vec<u16>)>,
}

thread_local! {
    /// Dunyada cizilenlerin (hayvan, oyuncu, esya, mesale...) isik rengi:
    /// biriktiriciye eklenen her kosenin rengiyle carpilir. Arayuzde beyaz.
    static LIGHT_TINT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([1.0, 1.0, 1.0]) };
}

/// Bundan sonra eklenen kupler bu isikla boyanir (bkz. render::SceneLight::tint)
pub fn set_light_tint(c: Color) {
    LIGHT_TINT.with(|t| t.set([c.r, c.g, c.b]));
}

/// Isik rengini kaldirir (arayuz cizimi oncesi)
pub fn clear_light_tint() {
    LIGHT_TINT.with(|t| t.set([1.0, 1.0, 1.0]));
}

fn tinted(c: Color) -> Color {
    let t = LIGHT_TINT.with(|t| t.get());
    Color::new(c.r * t[0], c.g * t[1], c.b * t[2], c.a)
}

impl CubeBatch {
    pub fn new() -> Self {
        CubeBatch { parts: Vec::new() }
    }

    /// Bu dokunun biriktirme kovasi; dolmak uzereyse once cizilir
    fn part(&mut self, texture: Option<&Texture2D>, verts: usize) -> &mut (Option<Texture2D>, Vec<Vertex>, Vec<u16>) {
        let i = match self.parts.iter().position(|p| p.0.as_ref() == texture) {
            Some(i) => i,
            None => {
                self.parts.push((texture.cloned(), Vec::new(), Vec::new()));
                self.parts.len() - 1
            }
        };
        if self.parts[i].1.len() + verts > crate::MAX_DRAW_VERTICES - 64 {
            Self::draw_part(&mut self.parts[i]);
        }
        &mut self.parts[i]
    }

    fn draw_part(p: &mut (Option<Texture2D>, Vec<Vertex>, Vec<u16>)) {
        if p.2.is_empty() {
            return;
        }
        let mesh = Mesh {
            vertices: std::mem::take(&mut p.1),
            indices: std::mem::take(&mut p.2),
            texture: p.0.clone(),
        };
        draw_mesh(&mesh);
        p.1 = mesh.vertices;
        p.2 = mesh.indices;
        p.1.clear();
        p.2.clear();
    }

    /// Hazir koseli ucgen (koseler dunya ekseninde)
    pub fn tri(&mut self, texture: Option<&Texture2D>, mut v: [Vertex; 3]) {
        let t = LIGHT_TINT.with(|t| t.get());
        if t != [1.0, 1.0, 1.0] {
            for vx in v.iter_mut() {
                for k in 0..3 {
                    vx.color[k] = (vx.color[k] as f32 * t[k]).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        let (_, verts, idx) = self.part(texture, 3);
        let base = verts.len() as u16;
        verts.extend_from_slice(&v);
        idx.extend_from_slice(&[base, base + 1, base + 2]);
    }

    fn quad(&mut self, texture: Option<&Texture2D>, m: &Mat4, corners: [Vec3; 4], uv: [[f32; 2]; 4], color: Color) {
        let color = tinted(color);
        let (_, v, i) = self.part(texture, 4);
        let base = v.len() as u16;
        for k in 0..4 {
            v.push(Vertex::new2(m.transform_point3(corners[k]), vec2(uv[k][0], uv[k][1]), color));
        }
        i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Yuz basina dokulu kup (`draw_block_cube_faces` ile ayni geometri / UV)
    pub fn block_cube(&mut self, m: &Mat4, center: Vec3, size: Vec3, textures: [&Texture2D; CUBE_FACES], color: Color) {
        for (f, (corners, uv)) in block_cube_corners(center, size).into_iter().enumerate() {
            self.quad(Some(textures[f]), m, corners, uv, color);
        }
    }

    /// Dokusuz duz renkli kup (macroquad `draw_cube(.., None, ..)` ile ayni yuzler)
    pub fn color_cube(&mut self, m: &Mat4, center: Vec3, size: Vec3, color: Color) {
        let (min, max) = (center - size * 0.5, center + size * 0.5);
        const UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let faces = [
            [vec3(min.x, min.y, max.z), vec3(max.x, min.y, max.z), vec3(max.x, max.y, max.z), vec3(min.x, max.y, max.z)],
            [vec3(min.x, min.y, min.z), vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(min.x, max.y, min.z)],
            [vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(max.x, max.y, max.z), vec3(max.x, max.y, min.z)],
            [vec3(min.x, min.y, min.z), vec3(min.x, min.y, max.z), vec3(max.x, min.y, max.z), vec3(max.x, min.y, min.z)],
            [vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, max.y, max.z), vec3(max.x, min.y, max.z)],
            [vec3(min.x, min.y, min.z), vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(min.x, min.y, max.z)],
        ];
        for corners in faces {
            self.quad(None, m, corners, UV, color);
        }
    }

    /// Biriken her seyi cizer (dokulara gore, ilk gorulme sirasiyla)
    pub fn flush(&mut self) {
        for p in &mut self.parts {
            Self::draw_part(p);
        }
    }
}

impl Drop for CubeBatch {
    fn drop(&mut self) {
        self.flush();
    }
}

// ======================= ELDEKI ESYA =======================
/// Alet pikselinin ve kucuk esya (kulce, et) pikselinin boyu (blok)
const TOOL_PIXEL: f32 = 0.052;
const ITEM_PIXEL: f32 = 0.036;

/// Eldeki esyayi cizer. `hand`: avucun ortasi (hand_right); kol asagi
/// sarkarken +Z ileri, -Y parmak ucu. Sap +Z boyunca avuctan gecer, aletin
/// agzi -Y'ye bakar: kol kalkip inince agiz one vurur.
pub fn draw_held_item(hand: Mat4, id: u8, textures: &HashMap<(u8, u8), Texture2D>) {
    let place = match grip_of(id) {
        // Yumrugun onunde, kosesi ileri
        Grip::Block => Mat4::from_translation(vec3(0.0, -0.30, 0.06)) * Mat4::from_rotation_z(PI / 4.0) * Mat4::from_scale(Vec3::splat(0.375)),
        Grip::Food | Grip::Small => Mat4::from_translation(vec3(0.0, -0.07, 0.02)),
        Grip::Tool | Grip::Torch => Mat4::IDENTITY,
    };
    draw_item(hand * place, id, textures);
}

/// Esya kendi ekseninde: sap / dik yon +Z, agiz -Y, tutulan yer ortada;
/// blok 1 birimlik kup
fn draw_item(m: Mat4, id: u8, textures: &HashMap<(u8, u8), Texture2D>) {
    let mut batch = CubeBatch::new();
    if grip_of(id) == Grip::Block {
        // Blogun ustu +Z'ye gelsin
        let m = m * Mat4::from_rotation_x(FRAC_PI_2);
        match block_cube_textures(textures, id) {
            Some(t) => {
                for (f, (corners, uv)) in block_cube_corners(Vec3::ZERO, Vec3::ONE).into_iter().enumerate() {
                    batch.quad(Some(t[f]), &m, corners, uv, shaded(&m, corners, WHITE));
                }
            }
            None => shaded_box(&mut batch, &m, Vec3::ZERO, Vec3::ONE, face_color(id, 1, 1.0, 1.0)),
        }
        return;
    }
    if id == crate::blocks::TORCH {
        for i in 0..6 {
            let k = if i % 2 == 0 { 1.0 } else { 0.86 };
            let wood = Color::new(0.52 * k, 0.36 * k, 0.18 * k, 1.0);
            shaded_box(&mut batch, &m, vec3(0.0, 0.0, -0.15 + 0.1 * i as f32), vec3(0.105, 0.105, 0.1), wood);
        }
        batch.flush();
        let tip = m * Mat4::from_translation(vec3(0.0, 0.0, 0.45)) * Mat4::from_rotation_x(FRAC_PI_2);
        let tint = LIGHT_TINT.with(|t| t.replace([1.0, 1.0, 1.0]));
        crate::render::add_flame(&mut batch, &tip, Vec3::ZERO, 0.15);
        LIGHT_TINT.with(|t| t.set(tint));
        crate::render::flush_flames(&mut batch);
        return;
    }
    add_shape(&mut batch, &m, id);
}

/// 16x16 seklin her pikselini kalin bir kup olarak ekler; komsu pikselle
/// bitisen yuzler cizilmez
fn add_shape(batch: &mut CubeBatch, m: &Mat4, id: u8) {
    let shape = held_shape(id);
    let at = |x: i32, y: i32| -> u8 {
        if (0..16).contains(&x) && (0..16).contains(&y) {
            shape[15 - y as usize].as_bytes()[x as usize]
        } else {
            b'.'
        }
    };
    // Aletlerin capraz sapi +Z'ye gelir; digerleri dik durur. Resmin sagi -Y.
    let tool = grip_of(id) == Grip::Tool;
    let (turn, px, grip) = if tool { (-PI / 4.0, TOOL_PIXEL, vec2(4.0, 4.0)) } else { (0.0, ITEM_PIXEL, vec2(8.0, 5.0)) };
    let m = *m
        * Mat4::from_rotation_x(turn)
        * Mat4::from_cols(-Vec4::Y * px, Vec4::Z * px, -Vec4::X * px, Vec4::W)
        * Mat4::from_translation(vec3(-grip.x, -grip.y, 0.0));
    for y in 0..16 {
        for x in 0..16 {
            let key = at(x, y);
            if key == b'.' {
                continue;
            }
            let color = shape_color(id, key);
            // block_cube_corners sirasi: +X, -X, ust, alt, on, arka
            let hidden = [at(x + 1, y), at(x - 1, y), at(x, y + 1), at(x, y - 1), b'.', b'.'].map(|k| k != b'.');
            let depth = if tool { 1.0 } else { 1.4 };
            for (f, (corners, uv)) in block_cube_corners(vec3(x as f32, y as f32, 0.0), vec3(1.0, 1.0, depth)).into_iter().enumerate() {
                if !hidden[f] {
                    batch.quad(None, &m, corners, uv, shaded(&m, corners, color));
                }
            }
        }
    }
}

/// Yuzun yonune gore golgeli renk (modellerin golgesiyle ayni)
fn shaded(m: &Mat4, c: [Vec3; 4], color: Color) -> Color {
    let p = c.map(|c| m.transform_point3(c));
    // block_cube_corners koseleri disaridan bakana gore hep ayni sirada
    let k = models::face_shade((p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(), 1.0);
    Color::new(color.r * k, color.g * k, color.b * k, color.a)
}

fn shaded_box(batch: &mut CubeBatch, m: &Mat4, center: Vec3, size: Vec3, color: Color) {
    for (corners, uv) in block_cube_corners(center, size) {
        batch.quad(None, m, corners, uv, shaded(m, corners, color));
    }
}

/// Esyanin piksel sekli
fn held_shape(id: u8) -> &'static crate::held_shapes::Shape {
    use crate::blocks::{COAL, COOKED_BEEF, COOKED_MUTTON, RAW_BEEF, RAW_MUTTON, STICK};
    use crate::held_shapes as shapes;
    use crate::survival::{tool_info, ToolKind};
    match (tool_info(id), id) {
        (Some((ToolKind::Pickaxe, _)), _) => &shapes::PICKAXE,
        (Some((ToolKind::Axe, _)), _) => &shapes::AXE,
        (Some((ToolKind::Shovel, _)), _) => &shapes::SHOVEL,
        (_, STICK) => &shapes::STICK,
        (_, RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON) => &shapes::MEAT,
        (_, COAL) => &shapes::LUMP,
        _ => &shapes::INGOT,
    }
}

/// Sekildeki harfin rengi (bkz. held_shapes)
fn shape_color(id: u8, key: u8) -> Color {
    let tone = |c: Color, k: f32| Color::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), 1.0);
    let wood = Color::new(0.58, 0.40, 0.20, 1.0);
    let meat = grip_of(id) == Grip::Food;
    let (body, dark) = if crate::survival::tool_info(id).is_some() {
        crate::ui::tool_head_colors(id)
    } else if meat {
        let c = crate::ui::meat_colors(id).0;
        (c, tone(c, 0.72))
    } else {
        let c = face_color(id, 1, 1.0, 1.0);
        (c, tone(c, 0.68))
    };
    match key {
        b'h' => wood,
        b'g' => tone(wood, 0.78),
        b'H' => tone(wood, 0.58),
        b'a' => tone(body, 1.18),
        b'c' => dark,
        b'f' => crate::ui::meat_colors(id).1,
        b'w' => Color::new(0.93, 0.89, 0.80, 1.0),
        _ => body,
    }
}

// ======================= BIRINCI SAHIS EL =======================
/// Eli dunyanin onune cizen kamera: derinlik degerleri en yakin dilime sikistirilir,
/// boylece el duvara yaklasinca blogun icine girmez.
struct HandCamera {
    matrix: Mat4,
}

impl Camera for HandCamera {
    fn matrix(&self) -> Mat4 {
        self.matrix
    }
    fn depth_enabled(&self) -> bool {
        true
    }
    fn render_pass(&self) -> Option<macroquad::texture::RenderPass> {
        None
    }
    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

/// Birinci sahiste esyanin yeri ve vurusu (Minecraft'taki gibi: kol gorunmez,
/// esya sag altta buyuk durur). Eksen: x sag, y yukari, -z ileri. `s`: vurus
/// ilerlemesi (0..1).
fn held_in_view(id: u8, s: f32) -> Mat4 {
    let grip = grip_of(id);
    let (hit, root) = ((s * PI).sin(), (s.sqrt() * PI).sin());
    if grip == Grip::Food {
        // Yerken agza goturulur
        let at = vec3(0.50, -0.42, -1.15).lerp(vec3(0.02, -0.24, -0.85), root);
        return Mat4::from_translation(at) * upright(0.95 - 0.6 * root, 0.1) * Mat4::from_scale(Vec3::splat(0.78));
    }
    let deg = |d: f32| d.to_radians();
    let swing = Mat4::from_translation(vec3(-0.4 * root, 0.2 * (s.sqrt() * TAU).sin(), -0.25 * hit))
        * Mat4::from_translation(vec3(0.56, -0.52, -1.22))
        * Mat4::from_rotation_y(deg(45.0 - 20.0 * (s * s * PI).sin()))
        * Mat4::from_rotation_z(deg(-20.0) * root)
        * Mat4::from_rotation_x(deg(-80.0) * root)
        * Mat4::from_rotation_y(deg(-45.0));
    swing
        * match grip {
            Grip::Tool => Mat4::from_translation(vec3(0.04, -0.10, 0.0)) * upright(0.55, 0.30) * Mat4::from_scale(Vec3::splat(0.84)),
            Grip::Torch => Mat4::from_translation(vec3(-0.06, 0.02, 0.0)) * upright(0.4, 0.12) * Mat4::from_scale(Vec3::splat(0.68)),
            Grip::Block => Mat4::from_rotation_y(PI / 4.0) * Mat4::from_rotation_x(-FRAC_PI_2) * Mat4::from_scale(Vec3::splat(0.40)),
            Grip::Food | Grip::Small => Mat4::from_translation(vec3(-0.05, 0.10, 0.0)) * upright(0.95, 0.1) * Mat4::from_scale(Vec3::splat(0.78)),
        }
}

/// Esya ekseninden (sap +Z, agiz -Y) goruse: sap yukari, agiz ileri; `yaw`
/// kadar donuk (yassi yuzu gorunsun), `lean` kadar one yatik
fn upright(yaw: f32, lean: f32) -> Mat4 {
    Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(-lean) * Mat4::from_rotation_y(PI) * Mat4::from_rotation_x(-FRAC_PI_2)
}

/// Birinci sahis el / eldeki esya. Sahnenin kendi kamerasi (`view_proj`) ile
/// ayni gorunur; `rebind` kameradan sonra sahne hedefini tekrar baglar.
#[allow(clippy::too_many_arguments)]
pub fn draw_first_person_hand(
    view_proj: Mat4,
    eye: Vec3,
    front: Vec3,
    anim: &Animator,
    look: &Look,
    held: Option<u8>,
    textures: &HashMap<(u8, u8), Texture2D>,
    brightness: f32,
    rebind: impl Fn(),
) {
    // Derinligi [-1, -0.9] araligina sikistir (z' = 0.05 z - 0.95 w)
    let squash = Mat4::from_cols(
        vec4(1.0, 0.0, 0.0, 0.0),
        vec4(0.0, 1.0, 0.0, 0.0),
        vec4(0.0, 0.0, 0.05, 0.0),
        vec4(0.0, 0.0, -0.95, 1.0),
    );
    set_camera(&HandCamera {
        matrix: squash * view_proj,
    });
    rebind();

    // Kamera cercevesi: x = ekranin sagi, y = yukari, z = bakis yonu
    let right = front.cross(Vec3::Y).normalize_or_zero();
    let up = right.cross(front).normalize_or_zero();
    let frame = Mat4::from_cols(
        right.extend(0.0),
        up.extend(0.0),
        front.extend(0.0),
        eye.extend(1.0),
    );

    // Yururken sallanma: yanlara yay, asagi yukari zipla
    let a = anim.amount.min(1.2);
    let bob_x = anim.phase.sin() * 0.035 * a;
    let bob_y = -(anim.phase.cos()).abs() * 0.03 * a + 0.012 * a;
    // Dururken hafif nefes alma: kol goguse gore biraz gec kalir
    let breath = anim.breath(0.25);
    let breathe = breath * 0.011;
    let s = anim.swing_progress();
    let hit = (s * PI).sin();
    let hit2 = (s.sqrt() * PI).sin();

    if let Some(id) = held {
        let view = Mat4::from_cols(right.extend(0.0), up.extend(0.0), (-front).extend(0.0), eye.extend(1.0));
        let bob = Mat4::from_translation(vec3(bob_x, bob_y + breathe, 0.0)) * Mat4::from_rotation_x(breath * 0.008);
        draw_item(view * bob * held_in_view(id, s), id, textures);
        return;
    }

    // Omuz ekranin sag altinin disinda; kol yukari-ileri uzanir, el sag altta gorunur.
    // Vurusta kol ileri-asagi ve biraz ice dogru savrulur.
    let tx = 0.27 + bob_x - hit2 * 0.12;
    let ty = -0.29 + bob_y + breathe + hit * 0.05;
    let tz = 0.32 + hit * 0.08;
    let arm = frame
        * Mat4::from_translation(vec3(tx, ty, tz))
        * Mat4::from_scale(Vec3::splat(0.58))
        * Mat4::from_rotation_y(-0.12 - hit * 0.45)
        * Mat4::from_rotation_x(-1.85 - hit * 0.30 + breath * 0.02)
        * Mat4::from_rotation_z(0.10 + hit * 0.2);

    // Sag kol (ve alt gruplari) oyuncu modelinden: omuz = `arm` orijini
    let reg = models::registry();
    let pi = models::index_in(&reg, models::PLAYER_NAME);
    if let Some((pi, def, i)) = pi.and_then(|pi| reg.get(pi as usize).and_then(|d| Some((pi, d, d.part("arm_right")?)))) {
        let place = arm * Mat4::from_translation(-def.parts[i].pivot);
        let mats = models::subtree(def, i, place);
        let texture = player_texture(def, look, false);
        let mut batch = CubeBatch::new();
        models::add_parts(&mut batch, pi, &mats, 0.0, brightness, texture.as_ref());
        batch.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        wrap_angle(a - b).abs() < 1e-4
    }

    /// Bakis sabitken govdenin sonunda durdugu yon
    fn settle(mut body: f32, look: f32) -> f32 {
        for _ in 0..120 {
            body = follow_body_yaw(body, look, None, 0.016);
        }
        body
    }

    #[test]
    fn breath_is_gentle_and_fades_when_walking() {
        let mut a = Animator::default();
        let (mut low, mut high, mut last) = (0.0f32, 0.0f32, a.breath(0.0));
        for i in 0..=480 {
            a.time = i as f32 / 60.0;
            let b = a.breath(0.0);
            assert!((b - last).abs() < 0.4 || i == 0, "sicrama");
            (low, high, last) = (low.min(b), high.max(b), b);
        }
        assert!(low < -0.95 && high > 0.95 && high <= 1.0);
        let end = |time: f32| Animator { time, ..Default::default() }.breath(0.0);
        assert!((end(3600.0) - end(0.0)).abs() < 0.01, "saat basa donunce");
        a.amount = 1.0;
        assert_eq!(a.breath(0.0).abs(), 0.0);
    }

    /// Yururken basan ayak dunyada kaymaz, hizi ne olursa olsun; durunca ayaklar toplanir
    #[test]
    fn planted_foot_does_not_slide() {
        let def = player_def();
        let dt = 1.0 / 60.0;
        for (speed, side) in [(1.3f32, 0.0f32), (4.3, 0.0), (5.6, 0.0), (4.3, 0.7), (4.3, PI)] {
            let mut a = Animator::default();
            let yaw = FRAC_PI_2;
            let step = vec3((yaw + side).cos(), 0.0, (yaw + side).sin()) * speed * dt;
            let mut pos = Vec3::ZERO;
            let foot = |a: &Animator, pos: Vec3, i: usize| {
                let pose = Pose { body_yaw: yaw, feet: a.feet(yaw), hips: a.hips, ..Default::default() };
                let part = def.part(["shin_left", "shin_right"][i]).unwrap();
                let hip = def.parts[def.part(["leg_left", "leg_right"][i]).unwrap()].pivot;
                player_mats(&def, pos, &pose)[part].transform_point3(vec3(hip.x, 0.0, hip.z))
            };
            let (mut planted, mut steps) = (0, 0);
            for n in 0..240 {
                let before = [0, 1].map(|i| (a.feet[i], foot(&a, pos, i)));
                pos += step;
                a.update(pos, true, dt);
                a.step_feet(yaw, true, dt);
                if n < 60 {
                    continue;
                }
                for (i, (f, at)) in before.into_iter().enumerate() {
                    if f.swing.is_none() && a.feet[i].swing.is_none() {
                        planted += 1;
                        let slid = foot(&a, pos, i) - at;
                        assert!(vec2(slid.x, slid.z).length() < 0.012, "hiz {speed} yon {side}: {slid:?}");
                        assert!(at.y < 0.16, "basan ayak havada: {at:?}");
                    }
                    steps += (f.swing.is_some() && a.feet[i].swing.is_none()) as i32;
                }
            }
            assert!(planted > 90, "hiz {speed}: {planted}");
            // Adim sayisi gercek hizla eslesir
            let want = 3.0 * speed / step_length(speed);
            assert!((steps as f32 - want).abs() <= 1.6, "hiz {speed}: {steps} adim, beklenen {want}");
            for _ in 0..90 {
                a.update(pos, true, dt);
                a.step_feet(yaw, true, dt);
            }
            for f in a.feet(yaw).unwrap() {
                assert!(f.length() < 0.1, "durunca ayak {f:?}");
            }
        }
    }

    /// Ziplarken bacaklar gidilen yone acilir ve havada hareket eder; inince adim surer
    #[test]
    fn jump_moves_limbs_toward_the_jump() {
        let dt = 1.0 / 60.0;
        let yaw = FRAC_PI_2; // ileri = +Z, sol = +X
        for dir in [Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X] {
            let mut a = Animator::default();
            let mut pos = Vec3::ZERO;
            let mut go = |a: &mut Animator, y: f32| {
                pos += dir * 5.0 * dt;
                pos.y = y;
                a.update(pos, y <= 0.0, dt);
                a.step_feet(yaw, y <= 0.0, dt);
            };
            for _ in 0..60 {
                go(&mut a, 0.0);
            }
            let mut poses = Vec::new();
            for i in 1..36 {
                let t = i as f32 * dt;
                go(&mut a, (8.4 * t - 14.5 * t * t).max(0.001));
                poses.push(a.feet(yaw).unwrap());
            }
            let (jump, _) = a.jump(yaw);
            assert!(vec3(jump.x, 0.0, jump.z).dot(dir) > 0.8 && jump.y < -0.5, "{jump:?}");
            // Bir ayak yon tarafinda, oteki geride
            let mid = poses[14].map(|f| f.dot(dir));
            assert!(mid[0].max(mid[1]) > 0.2 && mid[0].min(mid[1]) < -0.15, "{dir}: {mid:?}");
            let moved = (0..2).map(|i| (poses[4][i] - poses[30][i]).length()).fold(0.0, f32::max);
            assert!(moved > 0.1, "ayaklar havada sabit: {moved}");
            for _ in 0..30 {
                go(&mut a, 0.0);
            }
            assert!(a.walking && a.feet.iter().any(|f| f.swing.is_some() || f.y < 0.02));
        }
    }

    /// Ust uste ziplayinca onden giden (ve once basan) bacak her seferinde degisir
    #[test]
    fn jumps_alternate_legs() {
        let dt = 1.0 / 60.0;
        for speed in [0.0, 4.3, 5.6] {
            let mut a = Animator::default();
            let mut pos = Vec3::ZERO;
            let mut front = Vec::new();
            for _ in 0..4 {
                for i in 0..46 {
                    let t = i as f32 * dt;
                    pos.x += speed * dt;
                    pos.y = (8.4 * t - 14.5 * t * t).max(0.0);
                    let grounded = i > 0 && pos.y <= 0.0;
                    a.update(pos, grounded, dt);
                    a.step_feet(0.0, grounded, dt);
                    if i == 32 {
                        let feet = a.feet(0.0).unwrap();
                        assert!((feet[0].z - feet[1].z).abs() > 0.08, "hiz {speed}: {feet:?}");
                        front.push(feet[0].z > feet[1].z);
                    }
                }
            }
            assert!(front.windows(2).all(|w| w[0] != w[1]), "hiz {speed}: {front:?}");
        }
    }

    /// Kosarken govde ve kafa one egilir, yururken dik kalir
    #[test]
    fn running_leans_forward() {
        let lean = |speed: f32| {
            let mut a = Animator::default();
            let mut pos = Vec3::ZERO;
            for _ in 0..90 {
                pos.x += speed / 60.0;
                a.update(pos, true, 1.0 / 60.0);
            }
            let pose = Pose { run: a.run, walk_amount: a.amount, ..Default::default() };
            let tilt = |m: Mat4| m.transform_vector3(Vec3::Y).z;
            let body = player_part_pose("body", &pose).unwrap();
            (tilt(body), tilt(body * player_part_pose("head", &pose).unwrap()))
        };
        let (walk, run) = (lean(4.3), lean(5.6));
        assert!(walk.0 < 0.05 && walk.1.abs() < 0.02, "yururken {walk:?}");
        assert!(run.0 > 0.18 && run.0 < 0.32 && run.1 > 0.08, "kosarken {run:?}");
    }

    /// Yere yatarken hicbir parca bir anda sicramaz, govde yere girmez
    #[test]
    fn lying_down_is_smooth() {
        let def = player_def();
        let mut a = Animator::default();
        a.update(Vec3::ZERO, true, 0.016);
        a.step_feet(0.0, true, 0.016);
        let mats = |c: f32| player_mats(&def, Vec3::ZERO, &Pose { crawl: c, feet: a.feet(0.0), ..Default::default() });
        let at = |m: &[Mat4]| -> Vec<Vec3> { m.iter().zip(&def.parts).map(|(m, p)| m.transform_point3(p.pivot)).collect() };
        let mut last = at(&mats(0.0));
        for i in 1..=60 {
            let now = at(&mats(i as f32 / 60.0));
            for ((p, q), part) in now.iter().zip(&last).zip(&def.parts) {
                assert!((*p - *q).length() < 0.10, "{} {i}: {}", part.name, (*p - *q).length());
                assert!(part.name.is_empty() || p.y > -0.05, "{} {i} yerde: {}", part.name, p.y);
            }
            last = now;
        }
    }

    #[test]
    fn blinks_briefly_every_few_seconds() {
        let shut: Vec<bool> = (0..6000).map(|i| blinking(i as f32 * 0.01)).collect();
        let blinks = shut.windows(2).filter(|w| !w[0] && w[1]).count();
        assert!((13..30).contains(&blinks), "{blinks}");
        assert!(shut.iter().filter(|s| **s).count() < 400 && !blinking(0.0));
    }

    #[test]
    fn body_stays_within_limit() {
        let body = 0.3;
        assert!(close(follow_body_yaw(body, body + 0.5, None, 0.016), body));
        assert!(close(follow_body_yaw(body, body - 0.7, None, 0.016), body));
    }

    #[test]
    fn body_dragged_to_limit() {
        assert!(close(settle(0.0, 1.5), 1.5 - HEAD_TURN_LIMIT));
        assert!(close(settle(0.0, -1.5), -1.5 + HEAD_TURN_LIMIT));
        // Aninda degil, yumusakca doner
        let b = follow_body_yaw(0.0, 1.3, None, 0.016);
        assert!(b > 0.0 && b < 0.2, "{b}");
    }

    #[test]
    fn wraps_around_pi() {
        // Govde +170 derece, bakis -170 derece: fark sadece 20 derece
        let body = 170f32.to_radians();
        let look = -170f32.to_radians();
        assert!(close(follow_body_yaw(body, look, None, 0.016), body));
        // Govde +170, bakis -100: fark 90 derece, govde -145'e cekilir
        let look = -100f32.to_radians();
        let b = settle(body, look);
        assert!(close(b, (-145f32).to_radians()));
        assert!(b.abs() <= PI);
    }

    #[test]
    fn moving_converges_to_look() {
        let mut body = 0.0;
        let look = 0.6;
        let mut last = wrap_angle(look - body).abs();
        for _ in 0..120 {
            body = follow_body_yaw(body, look, Some(look), 1.0 / 60.0);
            let d = wrap_angle(look - body).abs();
            assert!(d <= last + 1e-6);
            last = d;
        }
        assert!(last < 0.01);
    }

    /// Modelin kafasinin (yuzunun) dunyada baktigi yon (draw_character zinciri)
    fn head_front(pose: &Pose) -> Vec3 {
        let lean = if pose.crouch { 0.45 } else { 0.0 };
        let m = body_rotation(pose.body_yaw) * torso_lean(lean) * head_rotation(pose, lean);
        m.transform_vector3(Vec3::Z)
    }

    fn front_for(yaw: f32, pitch: f32) -> Vec3 {
        let mut player = crate::player::Player::new();
        player.yaw = yaw;
        player.pitch = pitch;
        player.front()
    }

    #[test]
    fn remote_head_follows_network_look_while_standing() {
        let pos = vec3(5.0, 20.0, 5.0);
        let mut avatar = RemoteAvatar::new(pos);
        avatar.update(pos, Some((0.0, 0.0)), 1.0 / 60.0);
        // Yerinde durup arkasina (ve asagi) bakiyor: kafa tam o yone donmeli
        for &(yaw, pitch) in &[(2.5f32, -0.6f32), (-2.0, 0.9), (8.0, 0.3)] {
            for _ in 0..90 {
                avatar.update(pos, Some((yaw, pitch)), 1.0 / 60.0);
            }
            let pose = avatar.pose();
            let face = head_front(&pose);
            let want = front_for(yaw, pitch);
            assert!((face - want).length() < 1e-3, "yaw={yaw}: {face:?} != {want:?}");
            // Govde kafadan en fazla 45 derece sapar
            assert!(wrap_angle(yaw - pose.body_yaw).abs() <= HEAD_TURN_LIMIT + 1e-3);
        }
    }

    #[test]
    fn remote_walking_backward_does_not_flip_body() {
        let look = 0.4f32;
        let back = vec3(-look.cos(), 0.0, -look.sin()); // bakisin tersi
        let mut pos = vec3(0.0, 20.0, 0.0);
        let mut avatar = RemoteAvatar::new(pos);
        for _ in 0..180 {
            pos += back * (4.0 / 60.0);
            avatar.update(pos, Some((look, 0.0)), 1.0 / 60.0);
            let body = avatar.pose().body_yaw;
            assert!(wrap_angle(look - body).abs() <= HEAD_TURN_LIMIT + 1e-3, "govde dondu: {body}");
        }
        // Yururken govde bakisa hizalanir (Minecraft gibi), harekete degil
        let pose = avatar.pose();
        assert!(wrap_angle(look - pose.body_yaw).abs() < 0.05);
        assert!((head_front(&pose) - front_for(look, 0.0)).length() < 1e-3);
    }

    #[test]
    fn remote_state_crouch_held_and_swing_once_per_seq() {
        use crate::protocol::PlayerStateData;
        let dt = 1.0 / 60.0;
        let mut avatar = RemoteAvatar::new(Vec3::ZERO);
        let s = PlayerStateData { p: [10.0, 20.0, 5.0], swing_seq: 200, crouch: true, held: 3, ..Default::default() };
        avatar.apply_state(&s);
        avatar.tick(dt);
        // Ilk durum: model hemen orada, vurus yok (eski sayac degeri vurus degil)
        assert_eq!(avatar.pos, vec3(10.0, 20.0, 5.0));
        assert_eq!(avatar.pose().swing, 0.0);
        assert!(avatar.pose().crouch);
        assert_eq!(avatar.held(), Some(3));
        // Ayni sayac tekrar gelince vurus baslamaz
        avatar.apply_state(&s);
        avatar.tick(dt);
        assert_eq!(avatar.pose().swing, 0.0);
        // Sayac degisince (sarmali: 255 -> 0 da) tek vurus
        let s2 = PlayerStateData { swing_seq: 201, crouch: false, held: 0, ..s };
        avatar.apply_state(&s2);
        avatar.tick(dt);
        assert!(avatar.pose().swing > 0.0);
        assert!(!avatar.pose().crouch);
        assert_eq!(avatar.held(), None);
        for _ in 0..30 {
            avatar.apply_state(&s2);
            avatar.tick(dt);
        }
        assert_eq!(avatar.pose().swing, 0.0, "vurus bitti, yenisi baslamadi");
        let mut wrap = RemoteAvatar::new(Vec3::ZERO);
        wrap.apply_state(&PlayerStateData { swing_seq: 255, ..s });
        wrap.apply_state(&PlayerStateData { swing_seq: 0, ..s });
        wrap.tick(dt);
        assert!(wrap.pose().swing > 0.0);
    }

    #[test]
    fn local_swing_reports_only_new_swings() {
        let mut a = Animator::default();
        assert!(a.swing());
        assert!(!a.swing(), "calisan vurus yeniden sayilmaz");
        for _ in 0..30 {
            a.update(Vec3::ZERO, true, 1.0 / 60.0);
        }
        assert!(a.swing());
    }

    #[test]
    fn remote_without_look_faces_movement() {
        let mut pos = vec3(0.0, 20.0, 0.0);
        let mut avatar = RemoteAvatar::new(pos);
        for _ in 0..120 {
            pos.z += 4.0 / 60.0;
            avatar.update(pos, None, 1.0 / 60.0);
        }
        assert!(wrap_angle(FRAC_PI_2 - avatar.pose().body_yaw).abs() < 0.05);
    }

    fn player_def() -> ModelDef {
        models::parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/player.bbmodel")).unwrap(), "player").unwrap()
    }

    #[test]
    fn head_looks_ahead_in_every_pose() {
        let def = player_def();
        for (crouch, air, swing) in [(false, 0.0, 0.4), (true, 0.0, 0.0), (false, 1.0, 0.7)] {
            let pose = Pose { body_yaw: 0.7, head_yaw: 0.3, head_pitch: -0.4, walk_phase: 1.1, walk_amount: 0.9, swing, crouch, air, ..Default::default() };
            let mats = player_mats(&def, vec3(3.0, 20.0, -7.0), &pose);
            let face = mats[def.part("head").unwrap()].transform_vector3(Vec3::Z);
            let want = (body_rotation(0.7) * head_rotation(&pose, 0.0)).transform_vector3(Vec3::Z);
            assert!((face - want).length() < 1e-4, "{face:?} != {want:?}");
        }
    }

    /// Modelde eklemler var ve dogru yone bukuluyor
    #[test]
    fn knees_bend_back_and_elbows_forward() {
        let def = player_def();
        // body_yaw = PI/2: model +Z'si dunya +Z'si
        let at = |pose: &Pose, part: &str, p: Vec3| {
            let i = def.part(part).unwrap_or_else(|| panic!("{part} yok"));
            player_mats(&def, Vec3::ZERO, pose)[i].transform_point3(p - vec3(def.anchor().w_axis.x, 0.0, def.anchor().w_axis.z))
        };
        let stand = Pose { body_yaw: FRAC_PI_2, ..Default::default() };
        // Adim ortasi: sol bacak one gidiyor, ayagi yerden kalkar ve geride kalir
        let step = Pose { walk_amount: 1.0, ..stand };
        let foot = vec3(0.14, 0.0, 0.0);
        let (a, b) = (at(&stand, "shin_left", foot), at(&step, "shin_left", foot));
        assert!(b.y > a.y + 0.05 && b.z < a.z - 0.1, "{a:?} -> {b:?}");
        assert!((at(&step, "shin_right", vec3(-0.14, 0.0, 0.0)).y).abs() < 0.03, "sag ayak yerde");
        // Comelince ayaklar yerde kalir
        let low = at(&Pose { crouch: true, ..stand }, "shin_left", vec3(0.14, 0.0, 0.12));
        assert!(low.y.abs() < 0.08, "{low:?}");
        let hand = |held| player_mats(&def, Vec3::ZERO, &Pose { held, ..stand })[def.part("hand_right").unwrap()];
        let grip = def.parts[def.part("hand_right").unwrap()].pivot;
        assert!(hand(Some(crate::blocks::STONE_AXE)).transform_point3(grip).z > hand(None).transform_point3(grip).z + 0.1);
    }

    /// Aletin sapi one-yukari bakar, mesale dik durur; vurusta alet kalkip iner
    #[test]
    fn held_items_point_the_right_way() {
        let def = player_def();
        let hand = |id: u8, swing: f32| {
            let pose = Pose { body_yaw: FRAC_PI_2, held: Some(id), swing, ..Default::default() };
            let mats = player_mats(&def, Vec3::ZERO, &pose);
            hand_matrix(&def, &mats)
        };
        let tool = hand(crate::blocks::IRON_PICKAXE, 0.0).transform_vector3(Vec3::Z);
        assert!(tool.z > 0.6 && tool.y > 0.3, "{tool:?}");
        let torch = hand(crate::blocks::TORCH, 0.0).transform_vector3(Vec3::Z);
        assert!(torch.y > 0.95, "{torch:?}");
        let up = hand(crate::blocks::IRON_PICKAXE, 0.3).w_axis.y;
        let down = hand(crate::blocks::IRON_PICKAXE, 0.7).w_axis.y;
        assert!(up > hand(crate::blocks::IRON_PICKAXE, 0.0).w_axis.y + 0.4 && down < up - 0.2, "{up} {down}");
        for id in (0..=255u8).filter(|&id| is_tool_or_item(id)) {
            let shape = held_shape(id);
            assert!(shape.iter().all(|r| r.len() == 16) && shape.iter().any(|r| r.contains('b') || r.contains('h')), "{id}");
        }
    }

    #[test]
    fn head_faces_player_front() {
        // draw_character'daki gercek zincir: govde donusu * egilme * kafa donusu.
        // Kafanin yerel +Z'si (yuzu) oyuncunun bakis yonune (Player::front) denk olmali.
        let mut player = crate::player::Player::new();
        let offsets = [0.0f32, 30f32.to_radians(), -30f32.to_radians(), 45f32.to_radians()];
        let yaws = [0.0f32, 1.0, -2.0, 3.1, -3.1];
        let pitches = [0.0f32, 0.6, -0.9, 1.2];
        for &off in &offsets {
            for &yaw in &yaws {
                for &pitch in &pitches {
                    for crouch in [false, true] {
                        let lean = if crouch { 0.45 } else { 0.0 };
                        let body = wrap_angle(yaw - off);
                        let pose = Pose {
                            body_yaw: body,
                            head_yaw: head_yaw_for(body, yaw),
                            head_pitch: pitch,
                            crouch,
                            ..Default::default()
                        };
                        let m = body_rotation(pose.body_yaw) * torso_lean(lean) * head_rotation(&pose, lean);
                        let face = m.transform_vector3(Vec3::Z);
                        player.yaw = yaw;
                        player.pitch = pitch;
                        let front = player.front();
                        assert!(
                            (face - front).length() < 1e-4,
                            "off={off} yaw={yaw} pitch={pitch} crouch={crouch}: {face:?} != {front:?}"
                        );
                        // Kafa yana yatmasin: yerel +X yatay kalir
                        assert!(m.transform_vector3(Vec3::X).y.abs() < 1e-4);
                    }
                }
            }
        }
    }
}
