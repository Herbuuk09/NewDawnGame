//! Oyuncu: konum, bakis, hareket fizigi (yurume, ziplama, yuzme, ucma),
//! dusme hasari ve kamera yumusatmalari.
//!
//! Fizik Minecraft'taki gibi saniyede 20 TIK ile, sabit adimla calisir ve ayni
//! katsayilari kullanir (hizlar blok/tik):
//!   yerde:  hiz = onceki * 0.70 + ivme (yurume 4.32, kosma 5.61 blok/sn: Minecraft
//!           hizi; ama tam hiza ~0.35 sn'de cikar, durunca / donunce kayarak yavaslar)
//!   havada: hiz = onceki * 0.91 + 0.0196  (yon degistirmek zor, momentum korunur)
//!   dikey:  ziplama 0.42; her tik (hiz - 0.08) * 0.98  (~1.25 blok yukseklik);
//!           dusus cikistan agirdir, inis hizi keser ve kisa bir an bekletir
//!   kosarak ziplama ileri 0.2 itis verir
//!   merdiven: duvara dogru yurumek ya da ziplama tusu cikarir, birakinca
//!           yavasca kayar, egilme tutar; dusme hasari olmaz
//!   kenar: havadayken yeniden ziplama tusu, onde kenar varsa tutunur; bir daha
//!           basinca cikar, kosede egilirken basinca asagi sarkar, Ctrl ya da egilme tusu birakir (bkz. ledge.rs)
//!   yarim blokluk basamak ziplamadan cikilir ve inilir
//! Kamera iki tik arasini yumusakca ara degerler: goruntu 20 FPS'e dusmez.
use super::character::wrap_angle;
use super::ledge::Ledge;
use super::settings::Settings;
use super::touch::{is_key_down, is_key_pressed};
use super::survival::{energy, fall_damage};
use super::world::{branch_floor, cell_of, collides, collides_crawling, on_ladder, overhang, World};
use super::WATER;
use macroquad::prelude::*;

/// Ayakta goz yuksekligi / egilirken
const EYE_STAND: f32 = 1.62;
const EYE_CROUCH: f32 = 1.27;
/// Surunurken goz yuksekligi (bir blokluk boslukta tavanin altinda)
const EYE_CRAWL: f32 = 0.6;
/// Kosarken gorus acisi bu kadar genisler (ayardaki FOV x 1.15)
const SPRINT_FOV_SCALE: f32 = 1.15;
/// Bu yukseklikten asagi dusen oyuncu bosluga dusmus sayilir
pub const VOID_Y: f32 = -20.0;

/// Fizik adimi: saniyede 20 tik
pub const TICK: f32 = 0.05;
/// Yerde surtunme: hareket ederken (hizlanma ve yon degistirme suresi) ve tus
/// birakilinca (durma). Kuculdukce hareket sertlesir (Minecraft: 0.546).
const GROUND_DRAG: f32 = 0.70;
const STOP_DRAG: f32 = 0.66;
/// Egilirken durma: kenarda ince ayar yapan kaymaz
const SNEAK_STOP_DRAG: f32 = 0.2;
const AIR_DRAG: f32 = 0.91;
const WATER_DRAG: f32 = 0.8;
/// Suda tik basina batma ivmesi
const WATER_SINK: f32 = 0.02;
/// Ziplama tusuyla yuzeyde yuzerken ayaklarin derinligi: burada kaldirma
/// kuvveti biter, FLOAT_EASE blok altinda tamdir (goz suyun ustunde kalir)
const FLOAT_DEPTH: f32 = 0.85;
const FLOAT_EASE: f32 = 0.6;
/// Tik basina ivme
/// (yerde: son hiz Minecraft'inkiyle ayni kalsin diye surtunmeye gore olcekli)
const WALK_ACCEL: f32 = 0.1 * (1.0 - GROUND_DRAG) / (1.0 - 0.546);
const SPRINT_ACCEL: f32 = WALK_ACCEL * 1.3;
const AIR_ACCEL: f32 = 0.02;
const AIR_SPRINT_ACCEL: f32 = 0.026;
const WATER_ACCEL: f32 = 0.02;
const FLY_ACCEL: f32 = 0.05;
const FLY_SPRINT_ACCEL: f32 = 0.1;
/// Egilirken girdi carpani
const SNEAK_FACTOR: f32 = 0.3;
const GRAVITY: f32 = 0.08;
const VERTICAL_DRAG: f32 = 0.98;
const JUMP: f32 = 0.42;
const SPRINT_JUMP_BOOST: f32 = 0.2;
/// Inerken yercekimi: dusus cikistan agir ve hizli
const FALL_GRAVITY: f32 = 1.25;
/// En hizli dusus (blok/tik)
const MAX_FALL: f32 = 3.92;
/// Inisten sonra yeniden ziplamaya kadar gecen tik: ziplama tusu basili
/// tutulunca sekerek gitmez
const LAND_REST: u8 = 3;
/// Inis yatay hizin bu kadarini birakir
const LAND_KEEP: f32 = 0.78;
/// Inerken kameranin cokup dogrulma suresi (sn)
const LAND_DIP_SECS: f32 = 0.34;
/// Ziplama tusuna inmeden hemen once basildiysa hatirlanir (sn)
const JUMP_MEMORY: f32 = 0.2;
/// Ziplamadan cikilan / inilen yukseklik (bkz. world::steps)
const STAIR: f32 = 0.5;
/// Basamakta goruntunun oyuncuya yetisme hizi (1/sn)
const STAIR_CATCH_UP: f32 = 14.0;

/// Merdivende cikis hizi, en hizli kayma ve yana gidis (blok/tik)
const CLIMB_UP: f32 = 0.12;
const CLIMB_DOWN: f32 = 0.15;
const CLIMB_SIDE: f32 = 0.15;

/// Havada basilan ziplama tusu kenar bulunana kadar hatirlanir (sn)
const GRAB_MEMORY: f32 = 0.25;
/// Ziplayinca ayaklarin ciktigi yukseklik
const JUMP_PEAK: f32 = 1.2;
/// Bundan hizli duserken (blok/tik) kollar oyuncuyu tutamaz
const GRAB_MAX_FALL: f32 = 0.95;

/// Carpisma kutusunun yari genisligi (world::collides ile ayni)
pub const HALF_W: f32 = 0.3;
/// Egilirken kenardan sarkan govdenin zemine cekilmesi (blok / tik)
const EDGE_PULL: f32 = 0.06;
/// Ayakta dururken govdenin ortasi kenardan bu kadar tasarsa kayar (blok) ve
/// kaymanin hizlanmasi (blok / tik^2)
const EDGE_SLIP: f32 = 0.10;
const SLIP_GAIN: f32 = 0.02;
/// Duvara dayanirken birakilan pay (kutu duvar hucresine girmesin)
const WALL_GAP: f32 = 0.001;

/// Tek eksende `pos`tan `vel` yonune giderken kutunun on yuzunun ilk blok
/// sinirina (hucre kenari k + 0.5) degdigi konum. Bu tikte o sinira
/// ulasilmiyorsa None.
fn contact(pos: f32, vel: f32) -> Option<f32> {
    let at = if vel > 0.0 {
        let edge = pos + HALF_W;
        (edge - 0.5).floor() + 1.5 - HALF_W - WALL_GAP
    } else if vel < 0.0 {
        let edge = pos - HALF_W;
        (edge - 0.5).ceil() - 0.5 + HALF_W + WALL_GAP
    } else {
        return None;
    };
    let ahead = (at - pos) * vel.signum();
    (ahead > 0.0 && ahead <= vel.abs()).then_some(at)
}

/// Ince dala dayanirken: `from`dan `to`ya giden yolun bos kalan kismi
fn slide(from: Vec3, to: Vec3, blocked: impl Fn(Vec3) -> bool) -> Vec3 {
    let (mut free, mut hit) = (0.0, 1.0);
    for _ in 0..7 {
        let mid = (free + hit) * 0.5;
        if blocked(from.lerp(to, mid)) {
            hit = mid;
        } else {
            free = mid;
        }
    }
    // Duvara zaten dayaliysa oldugu yerde kalir
    if from.distance(to) * free > 0.01 { from.lerp(to, free) } else { from }
}

/// Bu karedeki hareket girdisi (menu / sohbet acikken hepsi kapali)
#[derive(Default, Clone, Copy)]
pub struct MoveInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump_down: bool,
    pub jump_pressed: bool,
    pub crouch: bool,
    /// Egilme + C bu karede basildi: surunmeye gecer / surunmeden kalkar
    pub crawl_pressed: bool,
    /// Tutulan kenari birak: Ctrl ya da egilme tusuna yeni basildi
    pub let_go: bool,
    /// Enerjisi bitti: kenara tutunamaz, tuttugunu birakir
    pub tired: bool,
    /// Kosma tusu basili (ileri giderken). Yalnizca kosmayi
    /// BASLATIR: tus birakilinca da ileri tusu basili oldukca kosma surer
    /// (Minecraft gibi). Asil durum `Player::sprinting`.
    pub sprint: bool,
}

/// Egilme tusu basiliyken surunmeyi acar / kapatir
pub const CRAWL_KEY: KeyCode = KeyCode::C;

impl MoveInput {
    pub fn read(settings: &Settings) -> MoveInput {
        let crouch_key = is_key_down(settings.crouch);
        let sprint_key = is_key_down(settings.sprint);
        let forward = is_key_down(settings.forward);
        MoveInput {
            forward,
            backward: is_key_down(settings.backward),
            left: is_key_down(settings.left),
            right: is_key_down(settings.right),
            jump_down: is_key_down(settings.jump),
            jump_pressed: is_key_pressed(settings.jump),
            // Eski ayarlarda crouch ve sprint ayni tusa kaydedilmis olabilir:
            // sprint tusu basiliyken oyuncu yavaslamasin.
            crouch: crouch_key && !sprint_key,
            crawl_pressed: crouch_key && is_key_pressed(CRAWL_KEY),
            let_go: [KeyCode::LeftControl, KeyCode::RightControl, settings.crouch].into_iter().any(is_key_pressed),
            // Egilme burada elenmez: ucarken egilme "asagi in" demektir,
            // kosmayi bozup bozmayacagina Player::update karar verir.
            sprint: sprint_key && forward,
            tired: false,
        }
    }
}

/// Hareketin sonucu (hasar main'de uygulanir: tanri modu vb.)
#[derive(Default)]
pub struct MoveResult {
    /// Yere carpinca alinan dusme hasari (can puani)
    pub fall_damage: i32,
    /// Bosluga dustu
    pub in_void: bool,
    /// Ziplama ve tutunmanin harcadigi enerji (bkz. survival/energy.rs)
    pub effort: f32,
}

pub struct Player {
    /// Ayaklarin konumu (fizik tikindeki)
    pub pos: Vec3,
    /// Bir onceki tikteki konum (kamera ara degerlemesi icin)
    prev_pos: Vec3,
    /// Hiz (blok/tik)
    pub vel: Vec3,
    pub on_ground: bool,
    pub yaw: f32,
    pub pitch: f32,
    /// Tanri modunda cift ziplama ile ucma
    pub flying: bool,
    jump_tap_timer: f32,
    /// Havadayken ulasilan en yuksek nokta (dusme hasari icin)
    pub fall_start_y: f32,
    /// Son basilan zeminin (ya da su / merdivenin) yuksekligi
    ground_y: f32,
    /// Tuttugu kenar: asili ya da cikiyor
    ledge: Option<Ledge>,
    /// Sarkarken bakisin duvara donecegi kalan aci (radyan)
    turn: f32,
    /// Havadaki ziplama basisi hala gecerli (sn)
    grab_wish: f32,
    pub eye_h: f32,
    pub fov: f32,
    pub crouching: bool,
    /// Surunuyor: istenince (Egilme + C) baslar; ustu kapaliyken kalkamaz
    pub crawling: bool,
    /// Merdivende asili (ayagi yerde degil)
    pub climbing: bool,
    /// Istenerek yere yatildi: egilme birakilsa da surunme surer. Yine
    /// Egilme + C ya da ziplama kaldirir
    prone: bool,
    /// Kosuyor mu (kilitli durum: tusla baslar, ileri / egilme / duvar ile biter)
    pub sprinting: bool,
    /// Son tikte ileri giderken duvara dayandi (kosmayi bitirir, yeniden baslatmaz)
    hit_wall: bool,
    /// Bir sonraki tike kalan zaman
    tick_time: f32,
    /// Yeniden ziplayana kadar kalan tik
    rest: u8,
    /// Son ziplama basisi hala gecerli (sn)
    jump_wish: f32,
    /// Inis: kameranin cokmesi (blok) ve inisten beri gecen sure (sn)
    dip: (f32, f32),
    /// Basamakta bir tikte alinan yuksekligin henuz gosterilmeyen kismi
    stair: f32,
}

impl Player {
    pub fn new() -> Player {
        Player {
            pos: Vec3::ZERO,
            prev_pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            on_ground: false,
            yaw: 1.18,
            pitch: 0.0,
            flying: false,
            jump_tap_timer: 0.0,
            fall_start_y: 0.0,
            ground_y: 0.0,
            ledge: None,
            turn: 0.0,
            grab_wish: 0.0,
            eye_h: EYE_STAND,
            fov: crate::settings::DEFAULT_FOV,
            crouching: false,
            crawling: false,
            climbing: false,
            prone: false,
            sprinting: false,
            hit_wall: false,
            tick_time: 0.0,
            rest: 0,
            jump_wish: 0.0,
            dip: (0.0, 0.0),
            stair: 0.0,
        }
    }

    /// Oyuncuyu bir noktaya koyar (dunyaya giris, yeniden dogma, isinlanma)
    pub fn place(&mut self, pos: Vec3) {
        self.pos = pos;
        self.prev_pos = pos;
        self.vel = Vec3::ZERO;
        self.on_ground = false;
        self.fall_start_y = pos.y;
        self.ground_y = pos.y;
        self.ledge = None;
        self.turn = 0.0;
        self.grab_wish = 0.0;
        self.sprinting = false;
        self.hit_wall = false;
        self.prone = false;
        self.stair = 0.0;
    }

    /// Yeni dunyaya giris: konum, bakis ve hareket durumu sifirlanir
    pub fn spawn_at(&mut self, pos: Vec3, yaw: f32, pitch: f32) {
        *self = Player {
            yaw,
            pitch,
            ..Player::new()
        };
        self.place(pos);
    }

    pub fn stop_flying(&mut self) {
        self.flying = false;
        self.jump_tap_timer = 0.0;
    }

    /// Fare hareketiyle bakis
    pub fn look(&mut self, mouse_delta: Vec2) {
        self.yaw += mouse_delta.x * 0.003;
        self.pitch = (self.pitch - mouse_delta.y * 0.003).clamp(-1.5, 1.5);
    }

    /// Cizim icin konum: iki fizik tiki arasinda yumusak ara deger
    pub fn render_pos(&self) -> Vec3 {
        let t = (self.tick_time / TICK).clamp(0.0, 1.0);
        self.prev_pos.lerp(self.pos, t) - Vec3::Y * self.stair
    }

    pub fn eye(&self) -> Vec3 {
        // Inis: hizla coker, yumusakca dogrulur
        let t = (self.dip.1 / LAND_DIP_SECS).clamp(0.0, 1.0);
        let down = if t < 0.25 { (t * 4.0 * std::f32::consts::FRAC_PI_2).sin() } else { ((t - 0.25) / 0.75 * std::f32::consts::PI).cos() * 0.5 + 0.5 };
        self.render_pos() + vec3(0.0, self.eye_h - self.dip.0 * down, 0.0)
    }

    /// Tuttugu kenarin yeri, `render_pos` gibi ara degerli (tutunmuyorsa None)
    pub fn grip(&self) -> Option<Vec3> {
        self.ledge.map(|l| l.before.lerp(l.hands(), (self.tick_time / TICK).clamp(0.0, 1.0)))
    }

    /// Kenara cikisin gecen kismi (0..1; asiliyken ve tutunmuyorken 0)
    pub fn ledge_progress(&self) -> f32 {
        self.ledge.map_or(0.0, |l| l.progress())
    }

    /// Onunde uygun bir kenar varsa tutunur
    fn grab_ledge(&mut self, world: &World, result: &mut MoveResult) -> bool {
        let wet = world.water_depth(self.pos + vec3(0.0, 0.4, 0.0)) > 0.0;
        let free = !self.on_ground && !self.climbing && !self.crawling && !self.flying && !wet && self.vel.y > -GRAB_MAX_FALL;
        self.ledge = free.then(|| Ledge::find(world, self.pos, self.yaw, self.ground_y, self.vel.y > 0.0)).flatten();
        if self.ledge.is_some() {
            (self.grab_wish, self.jump_wish) = (0.0, 0.0);
            result.effort += energy::GRAB_COST;
        }
        self.ledge.is_some()
    }

    /// Kenardayken bir tik: sag / sol tusu kenar boyunca kaydirir. Kenar yok
    /// olursa duser.
    fn hold_ledge(&mut self, world: &World, input: MoveInput, result: &mut MoveResult) {
        let Some(mut ledge) = self.ledge.take() else { return };
        self.vel = Vec3::ZERO;
        self.hit_wall = false;
        self.fall_start_y = self.pos.y;
        self.crouching = false;
        let side = input.right as i32 as f32 - input.left as i32 as f32;
        let slid = ledge.slide(world, self.yaw, side);
        if !ledge.climbing() {
            result.effort += TICK * if slid { energy::SLIDE_COST } else { energy::HANG_COST };
        }
        let Some(next) = ledge.advance(world).filter(|&p| !collides(world, p)) else { return };
        self.pos = next;
        self.on_ground = ledge.done();
        if self.on_ground {
            self.fall_start_y = self.pos.y;
            self.ground_y = self.pos.y;
        } else {
            self.ledge = Some(ledge);
        }
    }

    /// Bakis yonu (birim vektor)
    pub fn front(&self) -> Vec3 {
        vec3(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        )
    }

    /// Egilme / kosma kamera yumusatmalari (her karede). `base_fov`: ayardaki
    /// gorus acisi (derece).
    pub fn smooth_camera(&mut self, dt: f32, base_fov: f32) {
        let target_eye = if self.crawling {
            EYE_CRAWL
        } else if self.crouching {
            EYE_CROUCH
        } else {
            EYE_STAND
        };
        self.dip.1 += dt;
        // Yere yatip kalkarken goz, govdenin animasyonuyla birlikte iner
        let rate = if self.crawling || self.eye_h < EYE_CROUCH - 0.08 { 6.0 } else { 12.0 };
        self.eye_h += (target_eye - self.eye_h) * (rate * dt).min(1.0);
        let target_fov = if self.sprinting {
            (base_fov * SPRINT_FOV_SCALE).min(170.0)
        } else {
            base_fov
        };
        self.fov += (target_fov - self.fov) * (8.0 * dt).min(1.0);
    }

    /// Bir karelik hareket: gecen sure kadar 20 Hz fizik tiki calistirir.
    /// `input` menu acikken bos gelir; fizik (yercekimi, su) yine de isler.
    pub fn update(
        &mut self,
        world: &World,
        input: MoveInput,
        god_mode: bool,
        spawn: Vec3,
        dt: f32,
    ) -> MoveResult {
        let mut result = MoveResult::default();
        self.crouching = input.crouch;
        self.jump_wish = if input.jump_pressed { JUMP_MEMORY } else { (self.jump_wish - dt).max(0.0) };

        // Havada basilan ziplama tusu yalnizca kenar varsa bir ise yarar
        let mut grabbed = self.ledge.is_some();
        self.grab_wish = (self.grab_wish - dt).max(0.0);
        let spent = input.tired && !self.ledge.is_some_and(|l| l.climbing());
        if input.let_go || spent {
            self.ledge = None;
            self.grab_wish = 0.0;
        }
        // Kosede egilirken ziplama tusu asagi sarkitir
        let front = self.front();
        let corner = input.jump_pressed && input.crouch && !input.tired && self.on_ground && !self.crawling && !self.flying;
        if let Some(ledge) = corner.then(|| Ledge::below(world, self.pos, self.yaw)).flatten() {
            self.turn = wrap_angle(ledge.wall_yaw() - self.yaw);
            self.ledge = Some(ledge);
            self.on_ground = false;
            grabbed = true;
            (self.grab_wish, self.jump_wish) = (0.0, 0.0);
            result.effort += energy::GRAB_COST;
        } else if let Some(ledge) = self.ledge.as_mut().filter(|_| input.jump_pressed) {
            if ledge.leap(world, front) {
                result.effort += energy::LEAP_COST;
            } else if ledge.climb(world, self.pos, front) {
                result.effort += energy::CLIMB_COST;
            }
            (self.grab_wish, self.jump_wish) = (0.0, 0.0);
        } else if input.jump_pressed && !self.on_ground && !input.tired {
            self.grab_wish = GRAB_MEMORY;
            // Yukselirken kenar birazdan yetisecekse basis ona sayilir (ucmayi acmaz)
            let peak = vec3(self.pos.x, self.ground_y + JUMP_PEAK, self.pos.z);
            grabbed = self.grab_ledge(world, &mut result) || !self.flying && self.vel.y > 0.0 && Ledge::find(world, peak, self.yaw, self.ground_y, true).is_some();
        }

        // Koseden sarkarken bakis duvara doner
        let turned = if self.ledge.is_some() { self.turn * (1.0 - (-dt * 9.0).exp()) } else { 0.0 };
        self.yaw += turned;
        self.turn = if self.ledge.is_some() { self.turn - turned } else { 0.0 };

        // Tanri modunda cift ziplama ucmayi acar / kapatir
        self.jump_tap_timer = (self.jump_tap_timer - dt).max(0.0);
        if !god_mode {
            self.stop_flying();
        } else if input.jump_pressed && !grabbed {
            if self.jump_tap_timer > 0.0 {
                self.flying = !self.flying;
                self.jump_tap_timer = 0.0;
                self.vel.y = 0.0;
            } else {
                self.jump_tap_timer = 0.35;
            }
        }

        if self.flying || self.crawling && input.jump_pressed {
            self.prone = false;
        } else if input.crawl_pressed {
            self.prone = !self.crawling;
        }

        // Kilitli kosma: tusla baslar, tus birakilsa da ileri basili oldukca
        // surer; ileri birakilinca, geri basilinca veya egilince biter (duvar:
        // tick icinde). Ucarken egilme asagi inmektir, kosmayi bozmaz.
        let sneaking = (input.crouch || self.crawling) && !self.flying;
        if !input.forward || input.backward || sneaking {
            self.sprinting = false;
        } else if input.sprint && !self.hit_wall {
            self.sprinting = true;
        }

        self.stair *= (-STAIR_CATCH_UP * dt).exp();
        // Cok yavas karede (takilma) en fazla 5 tik: oyuncu isinlanmasin
        self.tick_time = (self.tick_time + dt).min(TICK * 5.0);
        while self.tick_time >= TICK {
            self.tick_time -= TICK;
            self.prev_pos = self.pos;
            self.tick(world, input, god_mode, &mut result);
        }

        if self.pos.y < VOID_Y {
            if god_mode {
                self.place(spawn);
            } else {
                result.in_void = true;
            }
        }
        result
    }

    /// Bir fizik tiki (1/20 sn)
    /// Su anki boyla (ayakta / surunurken) `feet` konumunda bloklara deger mi
    fn blocked(&self, world: &World, feet: Vec3) -> bool {
        if self.crawling {
            collides_crawling(world, feet)
        } else {
            collides(world, feet)
        }
    }

    pub fn collides_now(&self, world: &World) -> bool {
        self.blocked(world, self.pos)
    }

    /// Ayagi basamagin yuksekligine getirir; goruntu yumusakca yetisir
    fn stand_at(&mut self, y: f32) {
        self.stair += y - self.pos.y;
        self.prev_pos.y = y;
        self.pos.y = y;
    }

    /// Yerdeyken `to`ya giden yolu kapatan yarim blokluk basamaga cikar
    fn step_up(&mut self, world: &World, to: Vec3) -> bool {
        let y = ((self.pos.y + 0.01) / STAIR).floor() * STAIR + STAIR;
        let free = self.on_ground
            && !self.flying
            && !self.blocked(world, vec3(self.pos.x, y, self.pos.z))
            && !self.blocked(world, vec3(to.x, y, to.z));
        if free {
            self.stand_at(y);
            (self.pos.x, self.pos.z) = (to.x, to.z);
        }
        free
    }

    /// Yururken ayagin altindan yarim blok inen zemine iner (dusmez)
    fn step_down(&mut self, world: &World) -> bool {
        let y = ((self.pos.y - 0.01) / STAIR).floor() * STAIR;
        let down = |y: f32| vec3(self.pos.x, y, self.pos.z);
        let found = !self.blocked(world, down(y)) && self.blocked(world, down(y - 0.06));
        if found {
            self.stand_at(y);
        }
        found
    }

    /// Surunme `prone` iken surer. Kalkmak istenince ustu kapaliysa acik yere
    /// cikana kadar surer; kayit alcak yerde acilirsa da (basi blogun icinde)
    /// surunerek baslar. Yurumek ya da egilmek kendiliginden baslatmaz.
    fn update_crawl(&mut self, world: &World, flying: bool) {
        let no_headroom = collides(world, self.pos) && (self.crawling || !collides_crawling(world, self.pos));
        self.crawling = self.prone && !flying || no_headroom;
    }

    fn tick(&mut self, world: &World, input: MoveInput, god_mode: bool, result: &mut MoveResult) {
        if self.ledge.is_some() || self.grab_wish > 0.0 && self.grab_ledge(world, result) {
            self.hold_ledge(world, input, result);
            return;
        }
        let in_water = {
            let c = cell_of(self.pos + vec3(0.0, 0.4, 0.0));
            world.get(c.0, c.1, c.2) == WATER
        };
        let flying = god_mode && self.flying;
        // Derindeki basinc hareketi agirlastirir (yuzeyde 1, 10 blokta 0.71)
        let ease = 1.0 / (0.6 + 0.4 * super::world::water::pressure_at(world.water_depth(self.pos + vec3(0.0, 0.9, 0.0))));

        // Girdi: ileri / yan (-1..1), Minecraft gibi 0.98 ve egilirken 0.3 carpani
        let axis = |pos: bool, neg: bool| (pos as i32 - neg as i32) as f32 * 0.98;
        let mut forward = axis(input.forward, input.backward);
        let mut strafe = axis(input.right, input.left);
        if (input.crouch || self.crawling) && !flying {
            forward *= SNEAK_FACTOR;
            strafe *= SNEAK_FACTOR;
        }

        // Oyun degerleri (NewDawn Engine / oyun_ayarlari.json): hiz carpanlari
        let t = crate::tuning::get();
        let move_mul = if self.sprinting { t.sprint_speed } else { t.walk_speed };
        let (accel, drag) = if flying {
            (if self.sprinting { FLY_SPRINT_ACCEL } else { FLY_ACCEL } * t.fly_speed, AIR_DRAG)
        } else if in_water {
            (WATER_ACCEL * move_mul * ease, WATER_DRAG)
        } else if self.on_ground {
            (if self.sprinting { SPRINT_ACCEL } else { WALK_ACCEL } * move_mul, if forward != 0.0 || strafe != 0.0 { GROUND_DRAG } else if input.crouch { SNEAK_STOP_DRAG } else { STOP_DRAG })
        } else {
            (if self.sprinting { AIR_SPRINT_ACCEL } else { AIR_ACCEL } * move_mul, AIR_DRAG)
        };

        let fwd = vec3(self.yaw.cos(), 0.0, self.yaw.sin());
        let right = fwd.cross(Vec3::Y);

        // Ziplama / yuzme / ucus dikey hiz
        if flying {
            if input.jump_down {
                self.vel.y += 0.15;
            }
            if input.crouch {
                self.vel.y -= 0.15;
            }
        } else if in_water {
            if input.jump_down {
                let depth = world.water_depth(self.pos + vec3(0.0, 0.4, 0.0)) + 0.4;
                if self.on_ground && depth < FLOAT_DEPTH + FLOAT_EASE {
                    // Sig suda dipten ziplanir
                    if self.rest == 0 && !self.crawling {
                        self.vel.y = JUMP * t.jump_power;
                    }
                } else {
                    // Yuzeye yaklasinca kuvvet azalir: suya girip cikarak titremez
                    self.vel.y += (WATER_SINK + WATER_SINK * ease) * ((depth - FLOAT_DEPTH) / FLOAT_EASE).clamp(0.0, 1.0);
                }
            }
            // Akinti surukler: birakilan oyuncu suyun hizina ulasir
            let flow = world.flow_at(self.pos + vec3(0.0, 0.4, 0.0)) * (TICK * (1.0 - WATER_DRAG));
            self.vel.x += flow.x;
            self.vel.z += flow.z;
        } else if (input.jump_down || self.jump_wish > 0.0) && self.on_ground && self.rest == 0 && !self.crawling {
            self.jump_wish = 0.0;
            self.vel.y = JUMP * crate::tuning::get().jump_power;
            result.effort += energy::JUMP_COST;
            if self.sprinting {
                self.vel += fwd * SPRINT_JUMP_BOOST;
            }
        }

        let waiting = self.rest > 0 && input.jump_down;
        self.rest = self.rest.saturating_sub(1);

        // Girdi yonunde ivme (capraz gitmek daha hizli olmasin)
        let len = (forward * forward + strafe * strafe).sqrt();
        if len >= 0.01 {
            let m = accel / len.max(1.0);
            let push = (fwd * forward + right * strafe) * m;
            self.vel.x += push.x;
            self.vel.z += push.z;
        }

        // Hareket ve carpisma (eksen eksen)
        self.update_crawl(world, flying);

        let ladder = !flying && !in_water && on_ladder(world, self.pos);
        if ladder && !self.on_ground {
            self.vel.x = self.vel.x.clamp(-CLIMB_SIDE, CLIMB_SIDE);
            self.vel.z = self.vel.z.clamp(-CLIMB_SIDE, CLIMB_SIDE);
            self.vel.y = self.vel.y.max(if input.crouch { 0.0 } else { -CLIMB_DOWN });
        }

        // Egilirken kenardan dusulmez; govdenin ortasi da zeminin ustunde kalir
        // (ayaklar boslukta durmasin). Ayakta durulabilen kadar sarkan yerinde
        // kalir, daha cok sarkan o yere cekilir; cekis hiz birakmaz (kaydirmaz).
        let guard = input.crouch && self.on_ground && !flying;
        let hang = overhang(world, self.pos).filter(|_| guard).unwrap_or(Vec3::ZERO);
        let free = |at: Vec3| !guard || overhang(world, at).is_some_and(|d| d.length() <= hang.length() + 0.001);
        let mut pulled = Vec3::ZERO;
        if hang.length() > EDGE_SLIP {
            let way = hang.normalize();
            let away = vec3(self.vel.x, 0.0, self.vel.z).dot(way).min(0.0);
            pulled = way * (hang.length() - EDGE_SLIP).min(EDGE_PULL);
            self.vel += pulled - way * away;
        }
        // Agirligi boslukta olan duramaz: kenardan disari kayip duser
        let idle = self.on_ground && !flying && !in_water && !input.crouch && !self.crawling && forward == 0.0 && strafe == 0.0;
        if let Some(hang) = overhang(world, self.pos).filter(|h| idle && h.length() > EDGE_SLIP) {
            let slip = hang.normalize() * -SLIP_GAIN;
            (self.vel.x, self.vel.z) = (self.vel.x + slip.x, self.vel.z + slip.z);
        }
        let mut blocked = false;
        let mut np = self.pos;
        np.x += self.vel.x;
        if self.blocked(world, np) && !self.step_up(world, np) {
            blocked = true;
            // Duvara kadar ilerle (eskiden bu tikteki hareket tamamen iptal
            // oluyordu: oyuncu duvardan 0.3 bloga kadar uzakta duruyordu)
            let wall = contact(self.pos.x, self.vel.x).map(|x| vec3(x, self.pos.y, self.pos.z)).filter(|&at| !self.blocked(world, at));
            let at = wall.unwrap_or_else(|| slide(self.pos, np, |p| self.blocked(world, p)));
            if free(at) {
                self.pos.x = at.x;
            }
            self.vel.x = 0.0;
        } else if !free(np) {
            self.vel.x = 0.0;
        } else {
            self.pos.x = np.x;
        }
        np = self.pos;
        np.z += self.vel.z;
        if self.blocked(world, np) && !self.step_up(world, np) {
            blocked = true;
            let wall = contact(self.pos.z, self.vel.z).map(|z| vec3(self.pos.x, self.pos.y, z)).filter(|&at| !self.blocked(world, at));
            let at = wall.unwrap_or_else(|| slide(self.pos, np, |p| self.blocked(world, p)));
            if free(at) {
                self.pos.z = at.z;
            }
            self.vel.z = 0.0;
        } else if !free(np) {
            self.vel.z = 0.0;
        } else {
            self.pos.z = np.z;
        }

        if self.vel.x != 0.0 {
            self.vel.x -= pulled.x;
        }
        if self.vel.z != 0.0 {
            self.vel.z -= pulled.z;
        }

        // Duvara dayanma: ileri giderken carpisma oldu ve ileri yonde neredeyse
        // ilerlenemedi -> kosma biter. Duvar boyunca capraz kayarken surer.
        // Yalnizca yerde (bu tik ziplamadan) veya ucarken sayilir: kosarak
        // ziplayip 1 blokluk basamagin yanina surtunmek kosmayi bozmasin.
        // Inis beklemesinde ziplamaya hazirlanirken de sayilmaz.
        // (on_ground burada hala tik basindaki deger; ziplama tikinda vel.y > 0)
        let wall_counts = flying || (self.on_ground && self.vel.y <= 0.0 && !waiting);
        let moved = self.pos - self.prev_pos;
        let progress = moved.x * fwd.x + moved.z * fwd.z;
        self.hit_wall = wall_counts && blocked && input.forward && progress < 0.05;
        if self.hit_wall {
            self.sprinting = false;
        }

        // Karaya cikis: suda, kafa disarida ve bir kenara dayaniyorsan sicra
        if in_water && input.jump_down && blocked {
            let hc = cell_of(self.pos + vec3(0.0, 1.7, 0.0));
            if world.get(hc.0, hc.1, hc.2) != WATER {
                self.vel.y = JUMP * crate::tuning::get().jump_power;
            }
        }

        let pushing = blocked && (forward != 0.0 || strafe != 0.0);
        if ladder && !self.crawling && (pushing || input.jump_down) {
            self.vel.y = CLIMB_UP;
        }

        np = self.pos;
        np.y += self.vel.y;
        let mut landed = false;
        // `blocked` ayaktan 0.05 yukari bakar. Suda batis bundan yavas: ayak her
        // tikte zemine gomulup geri itilir, karakter titrerdi
        let skin = if in_water && self.vel.y < 0.0 { 0.05 } else { 0.0 };
        if self.blocked(world, np - Vec3::Y * skin) {
            if self.vel.y < 0.0 {
                // Zemine tam otur (ust yuzey: blokta hucre + 0.5, arazi
                // basamaginda hucre + 0). Ayak tam yuzeyde: eskiden 0.049 blok gomuluyordu
                // (model zemine batiyor, dusme mesafesi 0.049 fazla olcuyordu).
                // collides ayaktan 0.05 yukaridan baktigi icin yuzey kendi hucresi sayilmaz.
                // Hizli duseste (tikte 3.9 bloga kadar) zemin birkac blok asagida
                // olabilir: pos ile np arasindaki en alcak bos yuzeye in. Eskiden
                // yalnizca np'nin hucresine bakiliyordu; o doluysa oyuncu havada
                // "yere degmis" sayiliyor, dusme hasari eksik olculuyordu.
                let mut surface = ((self.pos.y + 0.05) / STAIR).floor() * STAIR;
                while surface >= np.y - 0.001
                    && !self.blocked(world, vec3(self.pos.x, surface, self.pos.z))
                {
                    self.pos.y = surface;
                    surface -= STAIR;
                }
                if let Some(top) = branch_floor(world, self.pos, self.pos.y - np.y) {
                    self.pos.y = top;
                }
                landed = !self.on_ground;
                if flying {
                    self.flying = false; // ucarken yere degince yuruyuse don
                }
            }
            self.on_ground = self.vel.y < 0.0;
            self.vel.y = 0.0;
        } else if self.on_ground && self.vel.y <= 0.0 && !flying && !in_water && self.step_down(world) {
            self.vel.y = 0.0;
        } else {
            self.pos.y = np.y;
            self.on_ground = false;
        }

        // Tik sonu: yercekimi ve surtunme
        if flying {
            self.vel.y *= 0.6;
        } else if in_water {
            self.vel.y = self.vel.y * WATER_DRAG - WATER_SINK;
        } else {
            let weight = if self.vel.y < 0.0 && !self.on_ground { FALL_GRAVITY } else { 1.0 };
            self.vel.y = ((self.vel.y - GRAVITY * weight * crate::tuning::get().gravity) * VERTICAL_DRAG).max(-MAX_FALL);
        }
        self.vel.x *= drag;
        self.vel.z *= drag;
        if self.vel.x.abs() < 0.003 {
            self.vel.x = 0.0;
        }
        if self.vel.z.abs() < 0.003 {
            self.vel.z = 0.0;
        }

        self.climbing = ladder && !self.on_ground;
        // Dusme hasari: havada ulasilan en yuksek noktadan yere kadar
        if in_water || flying || ladder {
            self.fall_start_y = self.pos.y; // suya dusmek ve merdivene tutunmak hasar vermez
        } else if !self.on_ground {
            self.fall_start_y = self.fall_start_y.max(self.pos.y);
        }
        // Hizli duseste su tek tikte gecilebilir (tik basinda henuz suda degil,
        // tik sonunda dipte): bu tikte gecilen sutunda su varsa da hasar yok.
        let crossed_water = landed && {
            let (lo, hi) = (cell_of(self.pos), cell_of(self.prev_pos + vec3(0.0, 0.4, 0.0)));
            (lo.1..=hi.1).any(|y| world.get(lo.0, y, lo.2) == WATER)
        };
        if crossed_water {
            self.fall_start_y = self.pos.y;
        }
        if landed && !flying {
            let fell = self.fall_start_y - self.pos.y;
            result.fall_damage += fall_damage(fell);
            if fell > 0.6 {
                // Agir inis: hiz kesilir, dizler ve kamera coker
                self.rest = LAND_REST;
                self.vel.x *= LAND_KEEP;
                self.vel.z *= LAND_KEEP;
                self.dip = ((0.05 + 0.05 * fell).min(0.30), 0.0);
            }
        }
        if self.on_ground {
            self.fall_start_y = self.pos.y;
        }
        if self.on_ground || in_water || ladder || flying {
            self.ground_y = self.pos.y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{gen_chunk_data, terrain_height};

    /// Duz bir zemin: 3x3 chunk, her yer y=20'ye kadar tas
    fn flat_world() -> World {
        let mut world = World::new(1);
        for cz in -1..=1 {
            for cx in -1..=1 {
                let mut blocks = gen_chunk_data(cx, cz, 1.into()).blocks;
                for y in 0..crate::world::chunk_height(&blocks) {
                    for z in 0..16 {
                        for x in 0..16 {
                            blocks[crate::world::idx(x, y, z)] = if y <= 20 { crate::STONE } else { crate::AIR };
                        }
                    }
                }
                world.accept_generated(cx, cz, blocks);
            }
        }
        let _ = terrain_height;
        world
    }

    fn input(forward: bool, sprint: bool, crouch: bool, jump: bool) -> MoveInput {
        MoveInput {
            forward,
            sprint,
            crouch,
            jump_down: jump,
            ..Default::default()
        }
    }

    /// `ticks` tik boyunca ayni girdiyle hareket
    fn run(p: &mut Player, world: &World, inp: MoveInput, ticks: usize) {
        for _ in 0..ticks {
            p.update(world, inp, false, Vec3::ZERO, TICK);
        }
    }

    fn standing(world: &World) -> Player {
        let mut p = Player::new();
        p.yaw = 0.0; // +x yonune bak
        p.place(vec3(0.0, 21.5, 0.0));
        run(&mut p, world, MoveInput::default(), 20);
        assert!(p.on_ground);
        p
    }

    /// Ince dal: yandan durdurur, ustunde durulur, altindan gecilir
    #[test]
    fn branch_blocks_and_carries_the_player() {
        let mut world = flat_world();
        // x = 3'te, z boyunca uzanan dal; goz hizasinda
        world.set(3, 22, 0, crate::blocks::BRANCH + 2);
        let mut p = standing(&world);
        run(&mut p, &world, input(true, false, false, false), 60);
        let gap = 3.0 - crate::world::BRANCH_THICK * 0.5 - HALF_W - p.pos.x;
        assert!((0.0..0.05).contains(&gap), "{gap}");
        // Bas hizasinin ustundeki dalin altindan gecer
        world.set(3, 22, 0, crate::AIR);
        world.set(3, 24, 0, crate::blocks::BRANCH + 2);
        run(&mut p, &world, input(true, false, false, false), 40);
        assert!(p.pos.x > 5.0);
        // Dalin ustune duser, orada durur ve egilince kenarindan dusmez
        p.place(vec3(3.0, 27.0, 0.0));
        run(&mut p, &world, MoveInput::default(), 40);
        assert!(p.on_ground && (p.pos.y - 24.0 - crate::world::BRANCH_THICK * 0.5).abs() < 0.001, "{}", p.pos.y);
        run(&mut p, &world, input(true, false, true, false), 60);
        assert!(p.on_ground && p.pos.y > 24.0);
        run(&mut p, &world, input(true, false, false, false), 40);
        assert_eq!(p.pos.y, 20.5, "dalin ucundan yere iner");
    }

    /// x = 2'den baslayan `high` blokluk duvarin dibinde durur
    fn at_wall(high: i32) -> (World, Player) {
        let mut world = flat_world();
        for (x, y, z) in (2..=4).flat_map(|x| (21..21 + high).flat_map(move |y| (-3..=3).map(move |z| (x, y, z)))) {
            world.set(x, y, z, crate::STONE);
        }
        let mut p = standing(&world);
        run(&mut p, &world, input(true, false, false, false), 20);
        assert!(p.on_ground && p.pos.x < 1.5);
        (world, p)
    }

    /// Ziplar, `wait` tik sonra havada yeniden basar, sonra `ticks` tik bekler
    fn jump_twice(p: &mut Player, world: &World, god: bool, wait: usize, ticks: usize) {
        let press = MoveInput { jump_pressed: true, jump_down: true, ..Default::default() };
        for (inp, n) in [(press, 1), (MoveInput::default(), wait), (press, 1), (MoveInput::default(), ticks)] {
            for _ in 0..n {
                p.update(world, inp, god, Vec3::ZERO, TICK);
            }
        }
    }

    #[test]
    fn second_press_hangs_and_third_climbs() {
        for god in [false, true] {
            for (high, wait) in [(2, 1), (2, 4), (2, 8), (3, 1), (3, 4), (3, 7)] {
                let (world, mut p) = at_wall(high);
                let top = 20.5 + high as f32;
                jump_twice(&mut p, &world, god, wait, 4);
                // Eller tam blogun ust kenarinda (duvar x = 1.5'te baslar)
                assert!(p.grip().is_some_and(|g| g.y == top && (g.x - 1.56).abs() < 0.001), "{high} {wait} {:?}", p.grip());
                // Basilmadikca asili kalir
                rest(&mut p, &world, god, 60);
                assert!(p.grip().is_some() && !p.on_ground && (p.pos.y - top + 1.72).abs() < 0.01, "{:?}", p.pos);
                p.update(&world, MoveInput { jump_pressed: true, ..Default::default() }, god, Vec3::ZERO, TICK);
                rest(&mut p, &world, god, 24);
                assert!(p.on_ground && !p.flying && p.pos.y == top && p.pos.x > 1.5, "{high} {wait} {:?}", p.pos);
            }
        }
    }

    /// Bekler; hic bir tikte bloga girmez ve sicramaz
    fn rest(p: &mut Player, world: &World, god: bool, ticks: usize) {
        for _ in 0..ticks {
            let before = p.pos;
            p.update(world, MoveInput::default(), god, Vec3::ZERO, TICK);
            assert!(!collides(world, p.pos) && p.pos.distance(before) < 0.45, "{before} {}", p.pos);
        }
    }

    /// Bosta, dort blokluk duvarda ve arkasi donukken ikinci basis hicbir sey yapmaz
    #[test]
    fn second_press_does_nothing_without_a_ledge() {
        let top = |world: &World, p: &mut Player, second: bool| {
            let press = MoveInput { jump_pressed: true, jump_down: true, ..Default::default() };
            let mut high = 0f32;
            for i in 0..30 {
                let inp = if i == 0 || second && (i == 5 || i == 8) { press } else { MoveInput::default() };
                p.update(world, inp, false, Vec3::ZERO, TICK);
                high = high.max(p.pos.y);
                assert!(p.grip().is_none());
            }
            assert!(p.on_ground && p.pos.y == 20.5);
            high
        };
        let world = flat_world();
        let once = top(&world, &mut standing(&world), false);
        assert_eq!(once, top(&world, &mut standing(&world), true));
        let (world, mut p) = at_wall(4);
        assert_eq!(once, top(&world, &mut p, true));
        let (world, mut p) = at_wall(2);
        p.yaw = std::f32::consts::PI;
        assert_eq!(once, top(&world, &mut p, true));
        // Tek basis iki blokluk duvara cikarmaz
        p.yaw = 0.0;
        assert_eq!(once, top(&world, &mut p, false));
        // Ustunde durulacak yer yoksa da tutunmaz
        let (mut world, mut p) = at_wall(2);
        for z in -3..=3 {
            world.set(2, 24, z, crate::STONE);
        }
        assert_eq!(once, top(&world, &mut p, true));
    }

    /// Asiliyken A / D ile duvar boyunca kayar, gecilecek yer yoksa ucta durur, cikis bakisa bagli
    #[test]
    fn slides_along_the_ledge() {
        for (left, side) in [(true, -1.0), (false, 1.0)] {
            let (mut world, mut p) = at_wall(3);
            // Dis koseler kapali: duvarin uclarinda ust uste bloklar
            for (x, y, z) in (2..=4).flat_map(|x| (21..=25).flat_map(move |y| [(x, y, -4), (x, y, 4)])) {
                world.set(x, y, z, crate::STONE);
            }
            jump_twice(&mut p, &world, false, 4, 8);
            let start = p.grip().expect("tutunmadi");
            let push = MoveInput { left, right: !left, ..Default::default() };
            run(&mut p, &world, push, 20);
            // +x'e bakarken sag +z'dir
            let moved = (p.grip().unwrap().z - start.z) * side;
            assert!((0.8..1.6).contains(&moved), "{moved}");
            run(&mut p, &world, push, 100);
            let g = p.grip().expect("ucta dustu");
            assert!((g.x - start.x).abs() < 0.001 && (g.z.abs() - (3.5 - crate::ledge::HANDS)).abs() < 0.07, "{g}");
            assert!((p.pos.z - g.z).abs() < 0.001 && !collides(&world, p.pos));
            // Ustunde blok var: duvara bakarken cikmaz, acik tarafa bakinca kayip cikar
            let press = MoveInput { jump_pressed: true, ..Default::default() };
            let blocked = (3, 24, side as i32 * 3);
            world.set(blocked.0 - 1, blocked.1, blocked.2, crate::STONE);
            let hung = p.pos;
            run(&mut p, &world, press, 1);
            run(&mut p, &world, MoveInput::default(), 24);
            assert!(p.grip().is_some() && p.pos.distance(hung) < 0.001);
            for (look, climbs) in [(side, false), (-side, true)] {
                p.yaw = look * 0.6;
                run(&mut p, &world, press, 1);
                for _ in 0..40 {
                    p.update(&world, MoveInput::default(), false, Vec3::ZERO, TICK);
                    assert!(!collides(&world, p.pos), "{}", p.pos);
                }
                assert_eq!(p.on_ground && p.pos.y == 23.5, climbs, "{side} {}", p.pos);
            }
        }
    }

    /// Kenar bitince kose doner, caprazdaki / yandaki / yarim alcak bloga gecer
    #[test]
    fn crosses_to_corners_and_other_blocks() {
        // Tutulan blok (2, 0); D ile +z'ye gidilir. (bloklar, beklenen el yeri, bakilan yon)
        let cases: [(&[(i32, i32, i32)], Vec3, Vec3); 6] = [
            // Dis kose: blogun +z yuzu
            (&[], vec3(-1.0, 0.0, 0.44), Vec3::NEG_Z),
            // Onde caprazda blok: onun -z yuzu
            (&[(1, 23, 1)], vec3(-1.0, 0.0, 0.56), Vec3::Z),
            // Yanda bir blok yuksek, bir blok alcak
            (&[(2, 23, 1), (2, 24, 1)], vec3(1.56, 1.0, -1.0), Vec3::X),
            (&[(2, 22, 1)], vec3(1.56, -1.0, -1.0), Vec3::X),
            // Arada bir blok bosluk
            (&[(2, 23, 2)], vec3(1.56, 0.0, -1.0), Vec3::X),
            // Arkada caprazda blok: once kose, sonra onun -x yuzu
            (&[(3, 23, 1), (3, 24, 1)], vec3(2.56, 1.0, -1.0), Vec3::X),
        ];
        for (n, (blocks, hands, into)) in cases.into_iter().enumerate() {
            let mut world = flat_world();
            world.set(2, 23, 0, crate::STONE);
            blocks.iter().for_each(|&(x, y, z)| world.set(x, y, z, crate::STONE));
            let mut p = standing(&world);
            p.place(vec3(1.19, 21.8, 0.0));
            p.ledge = Ledge::find(&world, p.pos, 0.0, 20.5, false);
            assert!(p.grip().is_some(), "{n}");
            let push = MoveInput { right: true, ..Default::default() };
            let there = |p: &Player| {
                let g = p.grip().expect("dustu");
                let near = |want: f32, at: f32| want == -1.0 || (want - at).abs() < 0.001;
                near(hands.x, g.x) && near(hands.z, g.z) && (g.y - 23.5 - hands.y).abs() < 0.001
            };
            let mut done = false;
            for _ in 0..120 {
                let before = p.pos;
                p.update(&world, push, false, Vec3::ZERO, TICK);
                assert!(!collides(&world, p.pos) && p.pos.distance(before) < 0.45, "{n} {before} {}", p.pos);
                done = there(&p) && p.ledge.is_some_and(|l| vec3(l.wall_yaw().cos(), 0.0, l.wall_yaw().sin()).distance(into) < 0.01);
                if done {
                    break;
                }
            }
            assert!(done, "{n} {:?} {}", p.grip(), p.pos);
            // Bakis degismez; duvara bakinca ustune cikilir
            run(&mut p, &world, MoveInput::default(), 30);
            assert_eq!(p.yaw, 0.0, "{n}");
            p.yaw = into.z.atan2(into.x);
            run(&mut p, &world, MoveInput { jump_pressed: true, ..Default::default() }, 1);
            run(&mut p, &world, MoveInput::default(), 24);
            assert!(p.on_ground && p.pos.y > 22.0, "{n} {}", p.pos);
        }
    }

    /// Baska bir kenara bakip ziplama tusuna basinca oraya atlayip tutunur
    #[test]
    fn leaps_to_the_ledge_in_view() {
        use std::f32::consts::{FRAC_PI_2, PI};
        // Tutulan blok (2, 23, 0). (hedef blok, bakis, atlar mi)
        let cases = [
            ((2, 23, 4), FRAC_PI_2, true), // yanda, 3 blok bosluk
            ((-2, 23, 0), PI, true), // arkadaki duvar
            ((-1, 24, 0), PI, true), // arkada, bir blok yuksek
            ((-2, 22, 0), PI, true), // arkada, bir blok alcak
            ((-6, 23, 0), PI, false), // cok uzak
            ((-2, 26, 0), PI, false), // cok yuksek
            ((2, 23, 4), 0.0, false), // tuttugu duvara bakiyor
        ];
        for (n, (to, yaw, leaps)) in cases.into_iter().enumerate() {
            let mut world = flat_world();
            world.set(2, 23, 0, crate::STONE);
            world.set(to.0, to.1, to.2, crate::STONE);
            let mut p = standing(&world);
            p.place(vec3(1.19, 21.8, 0.0));
            p.ledge = Ledge::find(&world, p.pos, 0.0, 20.5, false);
            run(&mut p, &world, MoveInput::default(), 10);
            p.yaw = yaw;
            // Hedefin ust kenarina bakar
            let v = vec3(to.0 as f32, to.1 as f32 + 0.5, to.2 as f32) - (p.pos + Vec3::Y * 1.62);
            p.pitch = if yaw == 0.0 { 0.0 } else { (v.y / vec2(v.x, v.z).length()).atan() };
            let press = MoveInput { jump_pressed: true, ..Default::default() };
            let cost = p.update(&world, press, false, Vec3::ZERO, TICK).effort;
            for _ in 0..30 {
                let before = p.pos;
                p.update(&world, MoveInput::default(), false, Vec3::ZERO, TICK);
                assert!(!collides(&world, p.pos) && p.pos.distance(before) < 0.6, "{n} {before} {}", p.pos);
            }
            if leaps {
                let g = p.grip().unwrap_or_else(|| panic!("{n} tutunmadi {}", p.pos));
                assert!(g.y == to.1 as f32 + 0.5 && vec2(g.x - to.0 as f32, g.z - to.2 as f32).length() < 0.6, "{n} {g}");
                assert!(p.yaw == yaw && cost >= energy::LEAP_COST, "{n} {}", p.yaw);
            } else {
                assert!(p.grip().is_none() && p.on_ground && p.pos.y == 23.5, "{n} {}", p.pos);
            }
        }
    }

    /// D basili tutulunca tek blogun cevresi dolanilir
    #[test]
    fn goes_all_the_way_around_a_block() {
        let mut world = flat_world();
        world.set(2, 23, 0, crate::STONE);
        let mut p = standing(&world);
        p.place(vec3(1.19, 21.8, 0.0));
        p.ledge = Ledge::find(&world, p.pos, 0.0, 20.5, false);
        let mut sides = Vec::new();
        for _ in 0..200 {
            p.update(&world, MoveInput { right: true, ..Default::default() }, false, Vec3::ZERO, TICK);
            let yaw = (p.ledge.expect("dustu").wall_yaw().to_degrees().round() as i32).rem_euclid(360);
            if sides.last() != Some(&yaw) {
                sides.push(yaw);
            }
        }
        assert!(sides.len() >= 5 && sides[..5] == [0, 270, 180, 90, 0], "{sides:?}");
    }

    #[test]
    fn ledge_moves_cost_energy_and_need_it() {
        let (world, mut p) = at_wall(3);
        let press = MoveInput { jump_pressed: true, ..Default::default() };
        let go = |p: &mut Player, inp: MoveInput, n: usize| (0..n).map(|_| p.update(&world, inp, false, Vec3::ZERO, TICK).effort).sum::<f32>();
        assert_eq!(go(&mut p, press, 1), energy::JUMP_COST);
        assert_eq!(go(&mut p, MoveInput::default(), 4), 0.0);
        assert!(go(&mut p, press, 1) >= energy::GRAB_COST);
        assert!((go(&mut p, MoveInput::default(), 20) - energy::HANG_COST).abs() < 0.001);
        assert!((go(&mut p, press, 1) - energy::CLIMB_COST).abs() < 0.001);
        // Cikarken biten enerji yari yolda dusurmez
        go(&mut p, MoveInput { tired: true, ..Default::default() }, 24);
        assert!(p.on_ground && p.pos.y == 23.5);
        // Enerji bitince asiliyken duser, bitikken tutunamaz
        let (_, mut p) = at_wall(3);
        for (i, n) in [(press, 1), (MoveInput::default(), 4), (press, 1), (MoveInput::default(), 6)] {
            go(&mut p, i, n);
        }
        assert!(p.grip().is_some());
        go(&mut p, MoveInput { tired: true, ..Default::default() }, 20);
        assert!(p.grip().is_none() && p.on_ground);
        for (i, n) in [(press, 1), (MoveInput::default(), 4), (MoveInput { tired: true, ..press }, 1)] {
            go(&mut p, i, n);
        }
        assert!(p.grip().is_none());
    }

    /// Govdesinin ortasi boslukta duran kayip duser; blogun ustundeki yerinde kalir
    #[test]
    fn weight_over_the_edge_slips_off() {
        let (world, mut p) = at_wall(3);
        for (x, stays) in [(1.55, true), (1.45, true), (1.35, false), (1.25, false)] {
            p.place(vec3(x, 23.5, 0.0));
            run(&mut p, &world, MoveInput::default(), 40);
            assert_eq!(p.pos.y == 23.5, stays, "{x}: {}", p.pos);
            assert!(!stays || (p.pos.x - x).abs() < 0.02, "{x}: {}", p.pos);
        }
    }

    /// Egilen oyuncu kenarda blogun ustunde durur; sarkarken egilirse iceri kayar
    #[test]
    fn crouching_never_stands_on_air() {
        let (world, mut p) = at_wall(3);
        let crouch = MoveInput { crouch: true, ..Default::default() };
        for x in [2.0, 1.25] {
            p.place(vec3(x, 23.5, 0.0));
            p.yaw = std::f32::consts::PI;
            run(&mut p, &world, MoveInput::default(), 2);
            // Hem kenara dogru iterek hem birakarak
            run(&mut p, &world, MoveInput { forward: true, ..crouch }, 60);
            let edge = p.pos;
            assert!(p.on_ground && edge.y == 23.5 && (1.39..1.6).contains(&edge.x), "{x}: {edge}");
            run(&mut p, &world, crouch, 20);
            assert!(p.pos.distance(edge) < 0.02, "birakinca kaymaz {x}: {edge} {}", p.pos);
        }
        // Kenarda geri donup yuruyebilir
        run(&mut p, &world, MoveInput { backward: true, ..crouch }, 20);
        assert!(p.pos.x > 1.9, "{}", p.pos);
    }

    /// Blogun kosesinde egilirken ziplama tusu sarkitip tutturur, sonra cikilir
    #[test]
    fn crouched_jump_at_a_corner_hangs_below() {
        let press = MoveInput { jump_pressed: true, jump_down: true, crouch: true, ..Default::default() };
        let sneak = |back: bool| MoveInput { crouch: true, forward: !back, backward: back, ..Default::default() };
        for (god, back) in [(false, false), (true, false), (false, true)] {
            let (world, mut p) = at_wall(3);
            p.place(vec3(2.0, 23.5, 0.0));
            // Duvarin -x kosesine dogru: yuzu ya da sirti kenara donuk
            p.yaw = if back { 0.0 } else { std::f32::consts::PI };
            run(&mut p, &world, sneak(back), 60);
            assert!(p.on_ground && p.pos.x < 1.6, "{}", p.pos);
            p.update(&world, press, god, Vec3::ZERO, TICK);
            assert!(p.grip().is_some_and(|g| (g.x - 1.56).abs() < 0.001 && g.y == 23.5));
            for _ in 0..40 {
                p.update(&world, MoveInput { crouch: true, ..Default::default() }, god, Vec3::ZERO, TICK);
                assert!(!collides(&world, p.pos) && p.grip().is_some(), "{}", p.pos);
            }
            assert!((p.pos.y - 23.5 + 1.72).abs() < 0.01 && !p.flying && p.yaw.sin().abs() < 0.02 && p.yaw.cos() > 0.99, "{} {}", p.pos, p.yaw);
            run(&mut p, &world, MoveInput { jump_pressed: true, ..Default::default() }, 1);
            run(&mut p, &world, MoveInput::default(), 24);
            assert!(p.on_ground && p.pos.y == 23.5 && p.pos.x > 1.5);
        }
        // Kosede degilken ve asagida yer yokken normal ziplar
        for (high, x) in [(3, 3.0), (1, 1.6)] {
            let (world, mut p) = at_wall(high);
            p.place(vec3(x, 20.5 + high as f32, 0.0));
            p.yaw = std::f32::consts::PI;
            run(&mut p, &world, MoveInput { crouch: true, ..Default::default() }, 4);
            run(&mut p, &world, press, 1);
            assert!(p.grip().is_none() && p.vel.y > 0.0);
        }
    }

    /// Capraz bakarken ve tek blokluk direkte de eller blogun ustunde kalir
    #[test]
    fn hands_stay_on_the_block() {
        for (yaw, z) in [(0.6, 0.0), (-0.6, 0.0), (0.0, 0.45), (0.0, -0.45)] {
            let mut world = flat_world();
            world.set(2, 21, 0, crate::STONE);
            world.set(2, 22, 0, crate::STONE);
            let mut p = standing(&world);
            p.place(vec3(1.15, 20.5, z));
            run(&mut p, &world, MoveInput::default(), 2);
            p.yaw = yaw;
            jump_twice(&mut p, &world, false, 4, 8);
            let g = p.grip().expect("tutunmadi");
            assert!((g.x - 1.56).abs() < 0.001 && g.z.abs() <= 0.5 - crate::ledge::HANDS + 0.001, "{yaw} {z} {g}");
        }
    }

    #[test]
    fn ctrl_lets_go_of_the_ledge() {
        let (mut world, mut p) = at_wall(2);
        jump_twice(&mut p, &world, false, 3, 2);
        assert!(p.grip().is_some());
        run(&mut p, &world, MoveInput { let_go: true, ..Default::default() }, 1);
        run(&mut p, &world, MoveInput::default(), 20);
        assert!(p.grip().is_none() && p.on_ground && p.pos.y == 20.5);
        // Tutulan blok kirilinca da duser
        jump_twice(&mut p, &world, false, 3, 10);
        assert!(p.grip().is_some());
        for z in -3..=3 {
            world.set(2, 22, z, crate::AIR);
        }
        run(&mut p, &world, MoveInput::default(), 20);
        assert!(p.grip().is_none() && p.on_ground);
    }

    /// Merdiven: ileri basinca tepeye cikilir, birakinca hasarsiz kayilir,
    /// egilince asili kalinir
    #[test]
    fn ladder_is_climbed_held_and_slid_down() {
        let mut world = flat_world();
        for y in 21..=26 {
            for (x, z) in (3..=6).flat_map(|x| (-2..=2).map(move |z| (x, z))) {
                world.set(x, y, z, crate::STONE);
            }
            world.set(2, y, 0, crate::blocks::LADDER);
            world.set_facing(2, y, 0, 2);
        }
        let go = input(true, false, false, false);
        let mut p = standing(&world);
        run(&mut p, &world, go, 40);
        assert!(p.climbing && p.pos.y > 21.5 && p.pos.y < 25.0, "{}", p.pos);
        // Egilince yerinde durur
        run(&mut p, &world, input(false, false, true, false), 2);
        let held = p.pos.y;
        run(&mut p, &world, input(false, false, true, false), 40);
        assert!((p.pos.y - held).abs() < 0.001);
        // Tepeye cikar ve ustunde yurur
        let up = (0..60).any(|_| {
            run(&mut p, &world, go, 1);
            p.on_ground
        });
        run(&mut p, &world, go, 5);
        assert!(up && p.on_ground && !p.climbing && p.pos.x > 2.5 && p.pos.y == 26.5, "{}", p.pos);
        // Tepeden birakilan oyuncu hasarsiz iner; ziplama tusu da cikarir
        p.place(vec3(2.0, 26.4, 0.0));
        let hurt: i32 = (0..80).map(|_| p.update(&world, MoveInput::default(), false, Vec3::ZERO, TICK).fall_damage).sum();
        assert!(p.on_ground && hurt == 0 && p.pos.y == 20.5, "{hurt} {}", p.pos);
        run(&mut p, &world, input(false, false, false, true), 20);
        assert!(p.pos.y > 21.5);
    }

    /// Dogal tepeye ziplamadan cikilir ve inilir: basamak basamak, kosu bozulmadan
    #[test]
    fn natural_slopes_are_walked_without_jumping() {
        let mut world = World::new(1);
        for (cx, cz) in (-3..=3).flat_map(|cz| (-3..=3).map(move |cx| (cx, cz))) {
            let mut blocks = gen_chunk_data(cx, cz, 1.into()).blocks;
            // Agaclar yolu kapatmasin
            blocks.iter_mut().filter(|b| matches!(**b, crate::WOOD | crate::LEAVES) || crate::blocks::is_branch(**b)).for_each(|b| *b = crate::AIR);
            world.accept_generated(cx, cz, blocks);
        }
        let h = |x: i32, z: i32| terrain_height(x, z, 1.into());
        // Bir blok cikilan, sonra duz giden karadaki yer
        let (x, z) = (-40..40)
            .flat_map(|z| (-40..36).map(move |x| (x, z)))
            .find(|&(x, z)| h(x, z) > crate::SEA && (-1..=1).all(|d| h(x - 1, z + d) == h(x, z + d) && h(x + 1, z + d) == h(x, z) + 1 && h(x + 2, z + d) == h(x, z) + 1 && h(x, z + d) == h(x, z))
                && crate::world::solid_top(&world, vec3(x as f32 + 0.3, h(x, z) as f32 + 0.7, z as f32)).is_some())
            .expect("arazide basamak yok");
        let ground = h(x, z) as f32 + 0.5;
        let mut p = Player::new();
        p.yaw = 0.0;
        p.place(vec3(x as f32 - 0.8, ground, z as f32));
        run(&mut p, &world, MoveInput::default(), 5);
        let mut levels = vec![p.pos.y];
        for _ in 0..40 {
            let go = p.pos.x < x as f32 + 1.4;
            run(&mut p, &world, input(go, true, false, false), 1);
            assert!(p.on_ground && (p.render_pos().y - p.pos.y).abs() < 0.8);
            if levels.last() != Some(&p.pos.y) {
                levels.push(p.pos.y);
            }
        }
        assert_eq!(levels, [ground, ground + 0.5, ground + 1.0]);
        // Geri donus: dusmeden iner
        p.yaw = std::f32::consts::PI;
        levels = vec![p.pos.y];
        for _ in 0..40 {
            let go = p.pos.x > x as f32 - 0.4;
            run(&mut p, &world, input(go, false, false, false), 1);
            assert!(p.on_ground);
            if levels.last() != Some(&p.pos.y) {
                levels.push(p.pos.y);
            }
        }
        assert_eq!(levels, [ground + 1.0, ground + 0.5, ground]);
        // Yukselen blok kirilinca basamagi da kalkar
        let at = vec3(x as f32 + 0.3, ground + 0.2, z as f32);
        assert!(crate::world::solid_top(&world, at).is_some());
        for d in -1..=1 {
            world.set(x + 1, h(x, z) + 1, z + d, crate::AIR);
        }
        assert!(crate::world::solid_top(&world, at).is_none());
    }

    #[test]
    fn walk_sprint_sneak_speeds_match_minecraft() {
        let world = flat_world();
        for (sprint, crouch, expect) in [(false, false, 4.317), (true, false, 5.612), (false, true, 1.295)] {
            let mut p = standing(&world);
            run(&mut p, &world, input(true, sprint, crouch, false), 40);
            let x0 = p.pos.x;
            run(&mut p, &world, input(true, sprint, crouch, false), 20);
            let speed = p.pos.x - x0; // 20 tik = 1 sn
            assert!((speed - expect).abs() < 0.05, "hiz {speed}, beklenen {expect}");
        }
    }

    #[test]
    fn jump_height_and_airtime_match_minecraft() {
        let world = flat_world();
        let mut p = standing(&world);
        let ground = p.pos.y;
        let mut peak = ground;
        let mut ticks = 0;
        run(&mut p, &world, input(false, false, false, true), 1);
        while !p.on_ground && ticks < 40 {
            run(&mut p, &world, MoveInput::default(), 1);
            peak = peak.max(p.pos.y);
            ticks += 1;
        }
        // Yukseklik Minecraft'taki gibi ~1.25 blok; dusus daha hizli
        assert!((peak - ground - 1.25).abs() < 0.05, "yukseklik {}", peak - ground);
        assert!((9..=11).contains(&ticks), "havada {ticks} tik");
        run(&mut p, &world, MoveInput::default(), 1);
        p.smooth_camera(LAND_DIP_SECS * 0.25, 70.0);
        assert!((0.08..0.15).contains(&(ground + EYE_STAND - p.eye().y)), "kamera coker");
        p.smooth_camera(1.0, 70.0);
        assert!((ground + EYE_STAND - p.eye().y).abs() < 0.01, "sonra dogrulur");
    }

    /// Ziplama basili tutulunca her iniste kisa bir an yerde kalir ve yavaslar
    #[test]
    fn holding_jump_does_not_bunny_hop() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, true, false, false), 40);
        let (mut on_ground, mut hops) = (0, 0);
        let x0 = p.pos.x;
        for _ in 0..60 {
            let was = p.on_ground;
            run(&mut p, &world, input(true, true, false, true), 1);
            on_ground += p.on_ground as i32;
            hops += (was && !p.on_ground) as i32;
        }
        assert!((3..=5).contains(&hops), "{hops} ziplama");
        assert!(on_ground >= hops * 2, "{on_ground} tik yerde");
        let speed = (p.pos.x - x0) / 3.0;
        assert!((4.5..7.0).contains(&speed), "hiz {speed}");
    }

    #[test]
    fn releasing_keys_slides_a_little_and_air_keeps_momentum() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, false, false, false), 40);
        let x0 = p.pos.x;
        run(&mut p, &world, MoveInput::default(), 40);
        let slide = p.pos.x - x0;
        // Yururken birakinca ~0.3-0.5 blok kayar, tak diye durmaz
        assert!((0.25..0.55).contains(&slide), "kayma {slide}");
        assert_eq!(p.vel.x, 0.0, "sonunda durmali");
        // Kosarak ziplama: havada yavaslamadan ileri gider (Minecraft'taki gibi daha hizli)
        let mut p = standing(&world);
        run(&mut p, &world, input(true, true, false, false), 40);
        let before = p.vel.x;
        run(&mut p, &world, input(true, true, false, true), 1);
        assert!(p.vel.x > before, "kosarak ziplama itisi");
    }

    #[test]
    fn speeding_up_and_turning_take_time() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, false, false, false), 2);
        let early = (p.pos.x - p.prev_pos.x) / TICK;
        assert!((1.0..3.0).contains(&early), "2 tikte {early}");
        run(&mut p, &world, input(true, false, false, false), 10);
        assert!((p.pos.x - p.prev_pos.x) / TICK > 4.1);
        // Geri donunce once yavaslar, hemen ters yone gitmez
        p.yaw = std::f32::consts::PI;
        run(&mut p, &world, input(true, false, false, false), 1);
        assert!(p.pos.x > p.prev_pos.x, "bir tikte ters yone dondu");
        run(&mut p, &world, input(true, false, false, false), 12);
        assert!((p.pos.x - p.prev_pos.x) / TICK < -4.0);
    }

    /// 20 tiklik (1 sn) +x / -x hizi
    fn speed_over_second(p: &mut Player, world: &World, inp: MoveInput) -> f32 {
        let x0 = p.pos.x;
        run(p, world, inp, 20);
        (p.pos.x - x0).abs()
    }

    #[test]
    fn sprint_stays_latched_after_key_release_until_forward_released() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, true, false, false), 40);
        assert!(p.sprinting);
        // Tus birakildi, ileri hala basili: kosma surer
        run(&mut p, &world, input(true, false, false, false), 20);
        assert!(p.sprinting, "tus birakilinca kosma surmeli");
        let speed = speed_over_second(&mut p, &world, input(true, false, false, false));
        assert!((speed - 5.612).abs() < 0.05, "kosma hizi {speed}");
        // Ileri birakildi: kosma biter; tekrar ileri (tussuz) -> yurume
        run(&mut p, &world, MoveInput::default(), 1);
        assert!(!p.sprinting, "ileri birakilinca kosma bitmeli");
        p.yaw = std::f32::consts::PI; // test dunyasinin kenarina varmamak icin geri don
        run(&mut p, &world, input(true, false, false, false), 40);
        assert!(!p.sprinting);
        let speed = speed_over_second(&mut p, &world, input(true, false, false, false));
        assert!((speed - 4.317).abs() < 0.05, "yurume hizi {speed}");
    }

    #[test]
    fn low_gap_needs_crawling_and_stands_after() {
        let mut world = flat_world();
        // x 3..=5: tavani 1 blok yukarida olan gecit (ayak 21. hucrede)
        for x in 3..=5 {
            for z in -1..=1 {
                for y in 22..=23 {
                    world.set(x, y, z, crate::STONE);
                }
            }
        }
        // Yuruyerek de egilerek de girilmez, surunme kendiliginden baslamaz
        let mut p = standing(&world);
        run(&mut p, &world, input(true, false, false, false), 60);
        run(&mut p, &world, input(true, false, true, false), 40);
        assert!(p.pos.x < 2.5 && !p.crawling);
        // Yatinca girer; icerdeyken kalkmak istense de kalkmaz, ziplamaz
        let press = MoveInput { crouch: true, crawl_pressed: true, ..Default::default() };
        run(&mut p, &world, press, 1);
        run(&mut p, &world, input(true, false, false, false), 40);
        assert!(p.crawling && p.pos.x > 3.0, "x {}", p.pos.x);
        run(&mut p, &world, press, 1);
        run(&mut p, &world, input(false, false, false, true), 5);
        assert!(p.crawling && p.on_ground);
        // Obur uctan cikinca kendiliginden kalkar
        run(&mut p, &world, input(true, false, false, false), 100);
        assert!(p.pos.x > 6.0 && !p.crawling, "x {}", p.pos.x);
        assert!(!collides(&world, p.pos));
        // Tam duvara egilerek yurumek surundurmez
        world.set(9, 21, 0, crate::STONE);
        world.set(9, 22, 0, crate::STONE);
        p.place(vec3(8.0, 20.5, 0.0));
        run(&mut p, &world, input(true, false, true, false), 40);
        assert!(!p.crawling);
    }

    #[test]
    fn crawl_key_toggles_anywhere() {
        let world = flat_world();
        let mut p = standing(&world);
        let press = MoveInput { crouch: true, crawl_pressed: true, ..Default::default() };
        run(&mut p, &world, press, 1);
        // Tuslar birakilinca da yatik kalir ve ilerler
        let x = p.pos.x;
        run(&mut p, &world, input(true, false, false, false), 20);
        assert!(p.crawling && p.pos.x > x + 0.5);
        // Ayni tus kaldirir; egilme hala basiliyken de
        run(&mut p, &world, press, 1);
        run(&mut p, &world, input(false, false, true, false), 2);
        assert!(!p.crawling);
        // Ziplama da kaldirir
        run(&mut p, &world, press, 1);
        assert!(p.crawling);
        run(&mut p, &world, MoveInput { jump_pressed: true, ..Default::default() }, 1);
        assert!(!p.crawling);
    }

    #[test]
    fn crouch_cancels_latched_sprint() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, true, false, false), 40);
        assert!(p.sprinting);
        run(&mut p, &world, input(true, false, true, false), 1);
        assert!(!p.sprinting, "egilince kosma bitmeli");
        // Egilme birakildi, tus yok: yurumeye doner
        run(&mut p, &world, input(true, false, false, false), 40);
        assert!(!p.sprinting);
        let speed = speed_over_second(&mut p, &world, input(true, false, false, false));
        assert!((speed - 4.317).abs() < 0.05, "yurume hizi {speed}");
    }

    #[test]
    fn wall_cancels_sprint() {
        let mut world = flat_world();
        // x=6'da 2 blok yuksek duvar
        for z in -4..=4 {
            for y in 21..=22 {
                world.set(6, y, z, crate::STONE);
            }
        }
        let mut p = standing(&world);
        run(&mut p, &world, input(true, true, false, false), 60);
        assert!(p.pos.x < 6.0, "duvardan gecmemeli");
        assert!(!p.sprinting, "duvara dayaninca kosma bitmeli");
        // Tus basili kalsa da duvara dayaliyken yeniden baslamaz
        run(&mut p, &world, input(true, true, false, false), 10);
        assert!(!p.sprinting);
        // Geri don, tussuz ileri: yurume hizi
        p.yaw = std::f32::consts::PI;
        run(&mut p, &world, input(true, false, false, false), 40);
        let speed = speed_over_second(&mut p, &world, input(true, false, false, false));
        assert!((speed - 4.317).abs() < 0.05, "yurume hizi {speed}");
        // place kosmayi sifirlar
        p.sprinting = true;
        p.place(vec3(0.0, 21.5, 0.0));
        assert!(!p.sprinting);
    }

    #[test]
    fn backward_cancels_sprint() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, true, false, false), 40);
        assert!(p.sprinting);
        let ws = MoveInput { backward: true, ..input(true, false, false, false) };
        run(&mut p, &world, ws, 1);
        assert!(!p.sprinting, "W+S kosmayi bitirmeli");
        // Tus basili olsa da W+S ile baslamaz
        let ws_key = MoveInput { backward: true, ..input(true, true, false, false) };
        run(&mut p, &world, ws_key, 5);
        assert!(!p.sprinting);
    }

    #[test]
    fn flying_descend_keeps_sprint() {
        let world = flat_world();
        let mut p = Player::new();
        p.yaw = 0.0;
        p.place(vec3(-12.0, 30.0, 0.0));
        p.flying = true;
        let fly = |p: &mut Player, inp: MoveInput, ticks: usize| {
            for _ in 0..ticks {
                p.update(&world, inp, true, Vec3::ZERO, TICK);
            }
        };
        fly(&mut p, input(true, true, false, false), 8);
        assert!(p.flying && p.sprinting);
        // Ucarken egilme = asagi in: kosma surer
        let y0 = p.pos.y;
        fly(&mut p, input(true, false, true, false), 4);
        assert!(p.flying, "yere inmemeli");
        assert!(p.pos.y < y0, "asagi inmeli");
        assert!(p.sprinting, "ucarken inis kosmayi bozmamali");
        // Inerken de baslatilabilir
        p.sprinting = false;
        fly(&mut p, input(true, true, true, false), 1);
        assert!(p.sprinting, "ucarken inerken kosma baslamali");
    }

    #[test]
    fn sprint_jump_onto_one_block_step_keeps_sprint() {
        let mut world = flat_world();
        // x=4'te 1 blokluk basamak
        for z in -4..=4 {
            world.set(4, 21, z, crate::STONE);
        }
        // Farkli baslangic uzakliklari: en az birinde havadayken basamagin
        // yanina carpilmali (yoksa test bir sey olcmez)
        let mut side_hits = 0;
        for i in 0..10 {
            let mut p = standing(&world);
            p.place(vec3(-1.0 - i as f32 * 0.13, 21.0, 0.0));
            run(&mut p, &world, MoveInput::default(), 20);
            run(&mut p, &world, input(true, true, false, false), 3);
            assert!(p.sprinting);
            // Ziplayarak kos (ziplama basili): basamagin ustune cik
            for _ in 0..40 {
                let vx = p.vel.x;
                run(&mut p, &world, input(true, false, false, true), 1);
                if !p.on_ground && vx > 0.05 && p.vel.x == 0.0 {
                    side_hits += 1;
                }
                assert!(p.sprinting, "basamakta kosma bitti: x {} y {}", p.pos.x, p.pos.y);
            }
            assert!(p.pos.x > 4.5, "basamagi asmali: {:?}", p.pos);
        }
        assert!(side_hits > 0, "hic yan carpisma olmadi");
    }

    /// `height` blok yukaridan (ayak) birakilan oyuncunun yere carpinca aldigi
    /// hasar (puan; sinirlamayi cagiran yapar)
    fn drop_damage(world: &World, height: f32, god_mode: bool, flying: bool) -> i32 {
        let mut p = Player::new();
        p.place(vec3(0.0, 20.5 + height, 0.0));
        p.flying = flying;
        let mut total = 0;
        for _ in 0..200 {
            total += p.update(world, MoveInput::default(), god_mode, Vec3::ZERO, TICK).fall_damage;
            if p.on_ground {
                break;
            }
        }
        assert!(p.on_ground, "yere inmedi");
        assert_eq!(p.pos.y, 20.5, "ayak tam blok ustunde durmali");
        total
    }

    #[test]
    fn fall_damage_starts_at_four_blocks_two_points_each() {
        let world = flat_world();
        assert_eq!(drop_damage(&world, 1.0, false, false), 0);
        assert_eq!(drop_damage(&world, 3.0, false, false), 0);
        assert_eq!(drop_damage(&world, 3.9, false, false), 0);
        assert_eq!(drop_damage(&world, 4.0, false, false), 2);
        assert_eq!(drop_damage(&world, 6.0, false, false), 6);
        assert_eq!(drop_damage(&world, 8.0, false, false), 10);
        // Uzun dususlerde (tikte ~3 blok) zemin atlanmaz, mesafe tam olculur
        assert_eq!(drop_damage(&world, 9.0, false, false), 12);
        assert_eq!(drop_damage(&world, 30.0, false, false), 54);
    }

    /// Derinde basinc yuzmeyi agirlastirir: 15 blokta yuzeydekinin ~%60'i
    #[test]
    fn deep_water_slows_swimming() {
        let mut world = World::new(0);
        world.accept_generated(0, 0, vec![crate::AIR; gen_chunk_data(0, 0, 0.into()).blocks.len()]);
        for (x, z) in (0..256).map(|i| (i % 16, i / 16)) {
            (10..=30).for_each(|y| world.set(x, y, z, WATER));
        }
        let swim = |y: f32| {
            let mut p = Player::new();
            p.place(vec3(2.0, y, 8.0));
            p.yaw = 0.0;
            for _ in 0..20 {
                p.update(&world, input(true, false, false, false), false, Vec3::ZERO, TICK);
            }
            p.pos.x - 2.0
        };
        let (top, deep) = (swim(29.5), swim(15.5));
        assert!(top > 1.0 && (0.5..0.7).contains(&(deep / top)), "{top} {deep}");
    }

    /// Suda titreme yok: dipte ayak zeminden oynamaz; yuzeyde ziplama tusuyla
    /// govde suda, goz disarida sakince yuzer
    #[test]
    fn water_does_not_shake_the_player() {
        let mut world = World::new(0);
        world.accept_generated(0, 0, vec![crate::AIR; gen_chunk_data(0, 0, 0.into()).blocks.len()]);
        for (x, z) in (0..256).map(|i| (i % 16, i / 16)) {
            world.set(x, 9, z, crate::STONE);
            (10..=20).for_each(|y| world.set(x, y, z, WATER));
        }
        let range = |jump: bool, y: f32| {
            let mut p = Player::new();
            p.place(vec3(8.0, y, 8.0));
            let input = MoveInput { jump_down: jump, ..Default::default() };
            let mut seen = Vec::new();
            for i in 0..600 {
                p.update(&world, input, false, Vec3::ZERO, TICK);
                if i >= 300 {
                    seen.push(p.pos.y);
                }
            }
            (seen.iter().copied().fold(f32::MAX, f32::min), seen.iter().copied().fold(f32::MIN, f32::max))
        };
        assert_eq!(range(false, 9.6), (9.5, 9.5), "dipte");
        let (low, high) = range(true, 18.0);
        assert!(high - low < 0.01, "yuzeyde {low}..{high}");
        let submerged = 20.4 - low;
        assert!((1.0..1.45).contains(&submerged), "{submerged}");
    }

    /// Bir blokluk sudan ziplayarak, derin sudan kiyiya dayanarak cikilir
    #[test]
    fn player_climbs_out_of_water() {
        for depth in [1, 5] {
            let mut world = World::new(0);
            world.accept_generated(0, 0, vec![crate::AIR; gen_chunk_data(0, 0, 0.into()).blocks.len()]);
            for (x, z) in (0..256).map(|i| (i % 16, i / 16)) {
                for y in 5..=20 {
                    world.set(x, y, z, if x < 8 && y > 20 - depth { WATER } else { crate::STONE });
                }
            }
            let mut p = Player::new();
            p.place(vec3(4.0, 20.5 - depth as f32, 8.0));
            p.yaw = 0.0;
            for _ in 0..200 {
                p.update(&world, MoveInput { jump_down: true, ..input(true, false, false, false) }, false, Vec3::ZERO, TICK);
            }
            assert!(p.pos.x > 8.0 && p.pos.y > 20.4, "derinlik {depth}: {}", p.pos);
        }
    }

    #[test]
    fn water_and_flying_cancel_fall_damage() {
        let mut world = flat_world();
        // 2 blok derin havuz (y 19..20), ustu y = 20.5
        for z in -2..=2 {
            for x in -2..=2 {
                world.set(x, 20, z, WATER);
                world.set(x, 19, z, WATER);
            }
        }
        let mut p = Player::new();
        p.place(vec3(0.0, 35.0, 0.0));
        let mut total = 0;
        for _ in 0..200 {
            total += p.update(&world, MoveInput::default(), false, Vec3::ZERO, TICK).fall_damage;
        }
        assert_eq!(total, 0, "suya dusmek hasar vermez");
        // Ucarken (tanri modu) yere inmek hasar vermez
        let world = flat_world();
        let mut p = Player::new();
        p.place(vec3(0.0, 30.0, 0.0));
        p.flying = true;
        let down = MoveInput { crouch: true, ..Default::default() };
        let mut total = 0;
        for _ in 0..200 {
            total += p.update(&world, down, true, Vec3::ZERO, TICK).fall_damage;
        }
        assert!(p.on_ground && !p.flying);
        assert_eq!(total, 0);
    }

    #[test]
    fn walking_into_wall_stops_flush_against_it() {
        let mut world = flat_world();
        // x = 6 hucresi duvar: bati yuzu x = 5.5
        for z in -4..=4 {
            for y in 21..=22 {
                world.set(6, y, z, crate::STONE);
            }
        }
        // Negatif yonde de: x = -6 hucresi, dogu yuzu x = -5.5
        for z in -4..=4 {
            for y in 21..=22 {
                world.set(-6, y, z, crate::STONE);
            }
        }
        for (yaw, face) in [(0.0, 5.5 - HALF_W), (std::f32::consts::PI, -5.5 + HALF_W)] {
            let mut p = standing(&world);
            p.yaw = yaw;
            run(&mut p, &world, input(true, true, false, false), 60);
            assert!((p.pos.x - face).abs() < 0.01, "duvara yaslanmali: {} (yuz {})", p.pos.x, face);
            assert!(!collides(&world, p.pos));
        }
    }

    #[test]
    fn contact_finds_first_block_boundary() {
        // On yuz 0.1 + 0.3 = 0.4; ilk sinir 0.5: kutu 0.199'da degiyor
        assert_eq!(contact(0.1, 0.25), Some(0.5 - HALF_W - WALL_GAP));
        assert_eq!(contact(0.1, 0.05), None, "sinira ulasmiyor");
        assert_eq!(contact(-0.1, -0.25), Some(-0.5 + HALF_W + WALL_GAP));
        assert_eq!(contact(-3.1, -0.25), Some(-3.5 + HALF_W + WALL_GAP));
        assert_eq!(contact(1.0, 0.0), None);
    }

    #[test]
    fn camera_interpolates_between_ticks() {
        let world = flat_world();
        let mut p = standing(&world);
        run(&mut p, &world, input(true, false, false, false), 30);
        // Yarim tik: kamera iki tikin arasinda
        p.update(&world, input(true, false, false, false), false, Vec3::ZERO, TICK * 0.5);
        let r = p.render_pos();
        assert!(r.x > p.prev_pos.x && r.x < p.pos.x);
    }
}
