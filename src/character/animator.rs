//! Animasyon durumu: yururken, ziplarken, surunurken, nefes alirken degisen
//! degerler (`Animator`), diger oyuncularin yumusatilmis hali (`RemoteAvatar`)
//! ve govdenin bakisi izlemesi.
use super::*;

/// Bir ayak: yerdeyken `at` dunyada sabittir, havadayken `from`dan yeni yerine gider
#[derive(Clone, Copy, Default)]
pub(super) struct Foot {
    pub(super) at: Vec2,
    pub(super) y: f32,
    pub(super) from: Vec2,
    pub(super) from_y: f32,
    /// Havadaysa: (adimin basladigi an, ilerleme), ikisi de 0..1
    pub(super) swing: Option<(f32, f32)>,
}

/// Ayaklarin govde ortasindan yana uzakligi (blok)
pub(super) const FOOT_SIDE: f32 = 0.16;

/// Bu hizda (blok / sn) bir adimin boyu (blok): hizlandikca uzar
pub(super) fn step_length(speed: f32) -> f32 {
    (0.45 + 0.17 * speed).clamp(0.55, 1.6)
}

/// Bir ayagin dongunun ne kadarinda yerde kaldigi: yururken yarisi, kosarken ucte biri
pub(super) fn stance_share(speed: f32) -> f32 {
    0.5 - 0.17 * ((speed - 1.5) / 4.1).clamp(0.0, 1.0)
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
pub(super) const CRAWL_SECS: f32 = 0.6;

/// Bir nefesin suresi (sn): 3600'u tam boler, saat basa donunce sicramaz
pub(super) const BREATH_SECS: f32 = 4.0;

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
                self.anim.swing((s.held != 0).then_some(s.held));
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
            axe: self.anim.axe,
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
