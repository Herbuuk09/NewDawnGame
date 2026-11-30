//! Oyuncu karakteri: golgelendirilmis bloklu insan modeli, yurume / kol sallama
//! animasyonu ve birinci sahis kamerada gorunen el (yururken sallanir).
//!
//! Model kendi kutularindan olusur (macroquad'in `draw_cube`'u donemez ve
//! isiklandirma yapmaz): her kutu bir donusum matrisiyle cevrilip yuz yonune
//! gore golgelendirilir, butun karakter tek bir mesh olarak cizilir.
use super::blocks::{face_color, WOODEN_PICKAXE};
use super::survival::is_tool_or_item;
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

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
    /// Yerel oyuncu: gun dogumu turuncusu ceket, haki pantolon (New Dawn temasi).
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
    /// Sag kol vurusu (0..1, 0 = vurmuyor)
    pub swing: f32,
    pub crouch: bool,
    /// Hasar kizarmasi (0..1, 0 = yok): model kirmiziya boyanir
    pub hurt: f32,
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
}

impl Animator {
    /// Her karede bir kez. `grounded` havadayken bacak sallanmasin diye.
    pub fn update(&mut self, pos: Vec3, grounded: bool, dt: f32) {
        let dt = dt.max(1e-4);
        let moved = match self.prev {
            Some(p) => vec2(pos.x - p.x, pos.z - p.z).length(),
            None => 0.0,
        };
        self.prev = Some(pos);
        // Isinlanma / yeniden dogma animasyonu bozmasin
        let speed = if moved / dt > 25.0 { 0.0 } else { moved / dt };
        self.speed += (speed - self.speed) * (dt * 12.0).min(1.0);
        let target = if grounded { (self.speed / 4.5).min(1.25) } else { 0.15 };
        self.amount += (target - self.amount) * (dt * 10.0).min(1.0);
        if grounded {
            // Bir adim ~0.9 blok: bacak dongusu hiza bagli
            self.phase = (self.phase + moved.min(1.0) * 3.4) % (PI * 2.0);
        }
        if self.swinging {
            self.swing_t += dt / 0.28;
            if self.swing_t >= 1.0 {
                self.swing_t = 0.0;
                self.swinging = false;
            }
        }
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
                let moving = self.anim.speed > 0.3;
                self.yaw = follow_body_yaw(self.yaw, new_yaw, moving, dt);
            }
            (None, _) => {
                if d.length() > 0.02 {
                    let want = d.y.atan2(d.x);
                    self.yaw += wrap_angle(want - self.yaw) * (dt * 10.0).min(1.0);
                }
            }
        }
    }

    pub fn pose(&self) -> Pose {
        let (head_yaw, head_pitch) = match self.look {
            Some((yaw, pitch)) => (head_yaw_for(self.yaw, yaw), pitch),
            None => (0.0, 0.0),
        };
        Pose {
            body_yaw: self.yaw,
            head_yaw,
            head_pitch,
            walk_phase: self.anim.phase,
            walk_amount: self.anim.amount,
            swing: self.anim.swing_progress(),
            crouch: self.crouch,
            hurt: (self.hurt / HURT_FLASH_SECS).clamp(0.0, 1.0),
        }
    }
}

pub fn wrap_angle(a: f32) -> f32 {
    (a + PI).rem_euclid(PI * 2.0) - PI
}

/// Kafanin govdeye gore en fazla donebildigi aci (45 derece)
pub const HEAD_TURN_LIMIT: f32 = PI / 4.0;

/// Govde yonu bakis yonunu gecikmeli izler (Minecraft gibi): bakis govdeden
/// 45 dereceden az saparsa govde durur, fazlasinda govde siniri koruyacak
/// kadar suruklenir. Yururken govde yumusakca bakis yonune doner.
pub fn follow_body_yaw(body: f32, look: f32, moving: bool, dt: f32) -> f32 {
    let mut body = body;
    if moving {
        let k = 1.0 - (-dt.max(0.0) * 6.0).exp();
        body += wrap_angle(look - body) * k;
    }
    let d = wrap_angle(look - body);
    if d > HEAD_TURN_LIMIT {
        body = look - HEAD_TURN_LIMIT;
    } else if d < -HEAD_TURN_LIMIT {
        body = look + HEAD_TURN_LIMIT;
    }
    wrap_angle(body)
}

/// Kafanin govdeye gore donusu (`Pose::head_yaw`): kafa `look` yonune baksin.
/// Modelde yaw'lar ters isaretle uygulandigi icin (root: PI/2 - body_yaw)
/// head_yaw = body - look olur.
pub fn head_yaw_for(body: f32, look: f32) -> f32 {
    wrap_angle(body - look)
}

// ======================= MESH OLUSTURUCU =======================
/// Isik yonu (gunes: yukaridan, hafif yandan)
fn light_dir() -> Vec3 {
    vec3(0.35, 1.0, 0.45).normalize()
}

pub struct ModelBuilder {
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
    /// Isik carpani (gece daha karanlik olsun diye disaridan ayarlanabilir)
    pub brightness: f32,
    /// Kirmizi boyama (0..1): vurulan oyuncu
    pub red: f32,
}

impl ModelBuilder {
    pub fn new() -> Self {
        ModelBuilder {
            vertices: Vec::with_capacity(1024),
            indices: Vec::with_capacity(1536),
            brightness: 1.0,
            red: 0.0,
        }
    }

    /// `m` ile donusturulmus, `min`..`max` arasindaki kutu
    pub fn add_box(&mut self, m: &Mat4, min: Vec3, max: Vec3, color: Color) {
        // macroquad tek cizimde bundan fazlasini sessizce kirpar (main.rs)
        if self.vertices.len() + 24 > crate::MAX_DRAW_VERTICES - 64 {
            self.flush();
        }
        let l = light_dir();
        // (normal, 4 kose)
        let faces: [(Vec3, [Vec3; 4]); 6] = [
            (Vec3::X, [vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, max.y, max.z), vec3(max.x, min.y, max.z)]),
            (Vec3::NEG_X, [vec3(min.x, min.y, max.z), vec3(min.x, max.y, max.z), vec3(min.x, max.y, min.z), vec3(min.x, min.y, min.z)]),
            (Vec3::Y, [vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(max.x, max.y, max.z), vec3(max.x, max.y, min.z)]),
            (Vec3::NEG_Y, [vec3(min.x, min.y, max.z), vec3(min.x, min.y, min.z), vec3(max.x, min.y, min.z), vec3(max.x, min.y, max.z)]),
            (Vec3::Z, [vec3(max.x, min.y, max.z), vec3(max.x, max.y, max.z), vec3(min.x, max.y, max.z), vec3(min.x, min.y, max.z)]),
            (Vec3::NEG_Z, [vec3(min.x, min.y, min.z), vec3(min.x, max.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, min.y, min.z)]),
        ];
        for (n, corners) in faces {
            let wn = m.transform_vector3(n).normalize_or_zero();
            let diffuse = wn.dot(l).max(0.0);
            // Alt yuzler biraz daha koyu, ust yuzler parlak
            let shade = (0.55 + 0.45 * diffuse + wn.y.max(0.0) * 0.06) * self.brightness;
            let red = self.red.clamp(0.0, 1.0) * 0.6;
            let c = Color::new(
                (color.r * shade).min(1.0) * (1.0 - red) + red,
                (color.g * shade).min(1.0) * (1.0 - red),
                (color.b * shade).min(1.0) * (1.0 - red),
                color.a,
            );
            let base = self.vertices.len() as u16;
            for (k, p) in corners.iter().enumerate() {
                let uv = [vec2(0.0, 1.0), vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0)][k];
                self.vertices.push(Vertex::new2(m.transform_point3(*p), uv, c));
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// Biriken geometriyi tek seferde cizer
    pub fn flush(&mut self) {
        if self.indices.is_empty() {
            return;
        }
        let mesh = Mesh {
            vertices: std::mem::take(&mut self.vertices),
            indices: std::mem::take(&mut self.indices),
            texture: None,
        };
        draw_mesh(&mesh);
        self.vertices = mesh.vertices;
        self.indices = mesh.indices;
        self.vertices.clear();
        self.indices.clear();
    }
}

impl Drop for ModelBuilder {
    fn drop(&mut self) {
        self.flush();
    }
}

// ======================= KARAKTER =======================
// Olculer blok cinsinden; toplam boy ~1.82. Model yerel eksenleri:
// +Z = ileri, +Y = yukari, +X = karakterin solu.
const LEG_H: f32 = 0.72;
const LEG_W: f32 = 0.22;
const BODY_H: f32 = 0.66;
const BODY_W: f32 = 0.46;
const BODY_D: f32 = 0.25;
const ARM_W: f32 = 0.19;
const ARM_H: f32 = 0.66;
const HEAD: f32 = 0.44;

/// Kol modeli (omuz = orijin, kol -Y yonune sarkar). Birinci sahiste de kullanilir.
pub fn add_arm(b: &mut ModelBuilder, m: &Mat4, look: &Look, sleeve: bool) {
    let w = ARM_W;
    let sleeve_h = if sleeve { 0.30 } else { 0.0 };
    if sleeve {
        b.add_box(m, vec3(-w * 0.5 - 0.01, -sleeve_h, -w * 0.5 - 0.01), vec3(w * 0.5 + 0.01, 0.02, w * 0.5 + 0.01), look.shirt);
        // Kol agzi (koyu serit)
        b.add_box(
            m,
            vec3(-w * 0.5 - 0.012, -sleeve_h, -w * 0.5 - 0.012),
            vec3(w * 0.5 + 0.012, -sleeve_h + 0.04, w * 0.5 + 0.012),
            darken(look.shirt, 0.75),
        );
    }
    b.add_box(m, vec3(-w * 0.5, -ARM_H + 0.12, -w * 0.5), vec3(w * 0.5, -sleeve_h, w * 0.5), look.skin);
    // El: biraz daha koyu ve hafif genis
    b.add_box(
        m,
        vec3(-w * 0.5 - 0.004, -ARM_H, -w * 0.5 - 0.004),
        vec3(w * 0.5 + 0.004, -ARM_H + 0.12, w * 0.5 + 0.004),
        darken(look.skin, 0.93),
    );
}

fn darken(c: Color, f: f32) -> Color {
    Color::new(c.r * f, c.g * f, c.b * f, c.a)
}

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

/// Bloklu insan karakteri. `feet` ayaklarin ortasi.
/// Sag elde tutulan esyanin donusumunu dondurur (esya cizimi icin).
pub fn draw_character(feet: Vec3, pose: &Pose, look: &Look, brightness: f32) -> Mat4 {
    let mut b = ModelBuilder::new();
    b.brightness = brightness;
    b.red = pose.hurt;
    // Model +Z'si oyuncunun bakis yonune (cos yaw, sin yaw) donsun
    let root = Mat4::from_translation(feet) * body_rotation(pose.body_yaw);
    let crouch_drop = if pose.crouch { 0.18 } else { 0.0 };
    let lean = if pose.crouch { 0.45 } else { 0.0 };

    let swing = (pose.walk_phase).sin() * 0.75 * pose.walk_amount.min(1.2);
    // Her adimda govde hafifce yukari kalkar
    let bounce = (pose.walk_phase * 2.0).sin().abs() * 0.03 * pose.walk_amount.min(1.0);

    // ---- Bacaklar (kalcadan doner) ----
    for (side, s) in [(1.0f32, swing), (-1.0, -swing)] {
        let hip = root
            * Mat4::from_translation(vec3(side * LEG_W * 0.52, LEG_H - crouch_drop * 0.5, if pose.crouch { -0.08 } else { 0.0 }))
            * Mat4::from_rotation_x(-s);
        let w = LEG_W;
        // Pantolon
        b.add_box(&hip, vec3(-w * 0.5, -LEG_H + 0.13, -w * 0.5), vec3(w * 0.5, 0.0, w * 0.5), look.pants);
        // Ayakkabi (one dogru biraz uzun)
        b.add_box(&hip, vec3(-w * 0.5 - 0.008, -LEG_H, -w * 0.5 - 0.008), vec3(w * 0.5 + 0.008, -LEG_H + 0.13, w * 0.5 + 0.04), look.shoes);
    }

    // ---- Govde (kalcadan one egilir) ----
    let torso = root
        * Mat4::from_translation(vec3(0.0, LEG_H - crouch_drop + bounce, 0.0))
        * torso_lean(lean);
    b.add_box(&torso, vec3(-BODY_W * 0.5, 0.0, -BODY_D * 0.5), vec3(BODY_W * 0.5, BODY_H, BODY_D * 0.5), look.shirt);
    // Kemer
    b.add_box(
        &torso,
        vec3(-BODY_W * 0.5 - 0.01, 0.0, -BODY_D * 0.5 - 0.01),
        vec3(BODY_W * 0.5 + 0.01, 0.07, BODY_D * 0.5 + 0.01),
        Color::new(0.26, 0.17, 0.10, 1.0),
    );
    b.add_box(&torso, vec3(-0.04, 0.012, BODY_D * 0.5), vec3(0.04, 0.058, BODY_D * 0.5 + 0.02), Color::new(0.85, 0.72, 0.35, 1.0));
    // Yaka (V seklinde ten rengi)
    b.add_box(&torso, vec3(-0.07, BODY_H - 0.08, BODY_D * 0.5), vec3(0.07, BODY_H, BODY_D * 0.5 + 0.006), look.skin);
    b.add_box(&torso, vec3(-0.035, BODY_H - 0.13, BODY_D * 0.5), vec3(0.035, BODY_H - 0.08, BODY_D * 0.5 + 0.006), look.skin);

    // ---- Kollar (omuzdan doner) ----
    let mut held = Mat4::IDENTITY;
    for side in [1.0f32, -1.0] {
        // side = -1: sag kol. Kollar karsi bacakla birlikte sallanir.
        let mut rot_x = if side > 0.0 { swing } else { -swing } * 0.9;
        let mut rot_z = side * 0.06;
        if side < 0.0 && pose.swing > 0.0 {
            let s = (pose.swing * PI).sin();
            rot_x -= s * 1.6;
            rot_z -= s * 0.35;
        }
        let shoulder = torso
            * Mat4::from_translation(vec3(side * (BODY_W * 0.5 + ARM_W * 0.5), BODY_H - 0.04, 0.0))
            * Mat4::from_rotation_x(rot_x)
            * Mat4::from_rotation_z(rot_z);
        add_arm(&mut b, &shoulder, look, true);
        if side < 0.0 {
            held = shoulder * Mat4::from_translation(vec3(0.0, -ARM_H + 0.06, 0.12));
        }
    }

    // ---- Kafa (boyundan doner) ----
    let head = torso * Mat4::from_translation(vec3(0.0, BODY_H, 0.0)) * head_rotation(pose, lean);
    let h = HEAD;
    b.add_box(&head, vec3(-h * 0.5, 0.0, -h * 0.5), vec3(h * 0.5, h, h * 0.5), look.skin);
    // Sac: ust, arka ve yanlar (kafadan biraz buyuk), onde perce
    let e = 0.02;
    b.add_box(&head, vec3(-h * 0.5 - e, h - 0.1, -h * 0.5 - e), vec3(h * 0.5 + e, h + e, h * 0.5 + e), look.hair);
    b.add_box(&head, vec3(-h * 0.5 - e, 0.1, -h * 0.5 - e), vec3(h * 0.5 + e, h - 0.1, -h * 0.5 + 0.08), look.hair);
    for side in [1.0f32, -1.0] {
        b.add_box(
            &head,
            vec3(if side > 0.0 { h * 0.5 - 0.02 } else { -h * 0.5 - e }, h * 0.55, -h * 0.5),
            vec3(if side > 0.0 { h * 0.5 + e } else { -h * 0.5 + 0.02 }, h - 0.1, h * 0.5 - 0.1),
            look.hair,
        );
    }
    b.add_box(&head, vec3(-h * 0.5 - e, h - 0.15, h * 0.5 - 0.02), vec3(h * 0.5 + e, h - 0.08, h * 0.5 + e), look.hair);
    // Yuz: gozler (beyaz + iris), kaslar, agiz
    let fz = h * 0.5;
    for side in [1.0f32, -1.0] {
        let cx = side * 0.1;
        b.add_box(&head, vec3(cx - 0.055, 0.19, fz), vec3(cx + 0.055, 0.25, fz + 0.008), WHITE);
        let ix = cx - side * 0.022;
        b.add_box(&head, vec3(ix - 0.03, 0.19, fz + 0.004), vec3(ix + 0.03, 0.25, fz + 0.012), look.eyes);
        b.add_box(&head, vec3(cx - 0.06, 0.275, fz), vec3(cx + 0.06, 0.3, fz + 0.01), darken(look.hair, 0.9));
    }
    b.add_box(&head, vec3(-0.03, 0.14, fz), vec3(0.03, 0.19, fz + 0.03), darken(look.skin, 0.9)); // burun
    b.add_box(&head, vec3(-0.07, 0.075, fz), vec3(0.07, 0.1, fz + 0.008), Color::new(0.55, 0.30, 0.26, 1.0));
    drop(b);
    held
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

    fn quad(&mut self, texture: Option<&Texture2D>, m: &Mat4, corners: [Vec3; 4], uv: [[f32; 2]; 4], color: Color) {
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
/// `m` donusumunde (orijin = esyanin merkezi) eldeki esyayi cizer
pub fn draw_held_item(m: Mat4, id: u8, textures: &HashMap<(u8, u8), Texture2D>, scale: f32) {
    // Donusum GPU'da (model matrisi): kenar pikselleri eskisiyle birebir ayni
    unsafe {
        get_internal_gl().quad_gl.push_model_matrix(m * Mat4::from_scale(Vec3::splat(scale)));
    }
    let mut batch = CubeBatch::new();
    add_held_item(&mut batch, id, textures);
    batch.flush();
    unsafe {
        get_internal_gl().quad_gl.pop_model_matrix();
    }
}

/// Eldeki esyayi (esya merkezi orijinde) biriktiriciye ekler
fn add_held_item(batch: &mut CubeBatch, id: u8, textures: &HashMap<(u8, u8), Texture2D>) {
    let m = Mat4::IDENTITY;
    if is_tool_or_item(id) {
        let color = face_color(id, 1, 1.0, 1.0);
        if id == WOODEN_PICKAXE {
            // Sap ileri dogru, bas ustte
            batch.color_cube(&m, vec3(0.0, 0.0, 0.0), vec3(0.06, 0.06, 0.45), color);
            batch.color_cube(&m, vec3(0.0, 0.04, 0.2), vec3(0.36, 0.07, 0.07), Color::new(0.72, 0.53, 0.28, 1.0));
        } else {
            batch.color_cube(&m, Vec3::ZERO, vec3(0.06, 0.24, 0.28), color);
        }
    } else {
        let size = Vec3::splat(0.3);
        match block_cube_textures(textures, id) {
            Some(t) => batch.block_cube(&m, Vec3::ZERO, size, t, WHITE),
            None => batch.color_cube(&m, Vec3::ZERO, size, face_color(id, 1, 1.0, 1.0)),
        }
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
    time: f32,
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
    // Dururken hafif nefes alma
    let breathe = (time * 1.6).sin() * 0.006;
    let s = anim.swing_progress();
    let hit = (s * PI).sin();
    let hit2 = (s.sqrt() * PI).sin();

    // Omuz ekranin sag altinin disinda; kol yukari-ileri uzanir, el sag altta gorunur.
    // Vurusta kol ileri-asagi ve biraz ice dogru savrulur.
    let tx = 0.27 + bob_x - hit2 * 0.12;
    let ty = -0.29 + bob_y + breathe + hit * 0.05;
    let tz = 0.32 + hit * 0.08;
    let arm = frame
        * Mat4::from_translation(vec3(tx, ty, tz))
        * Mat4::from_scale(Vec3::splat(0.58))
        * Mat4::from_rotation_y(-0.12 - hit * 0.45)
        * Mat4::from_rotation_x(-1.85 - hit * 0.30)
        * Mat4::from_rotation_z(0.10 + hit * 0.2);

    let mut b = ModelBuilder::new();
    b.brightness = brightness;
    add_arm(&mut b, &arm, look, true);
    b.flush();
    if let Some(id) = held {
        let item = arm
            * Mat4::from_translation(vec3(0.0, -ARM_H + 0.02, 0.20))
            * Mat4::from_rotation_x(FRAC_PI_2 - 0.2)
            * Mat4::from_rotation_y(0.7);
        draw_held_item(item, id, textures, 0.62);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        wrap_angle(a - b).abs() < 1e-4
    }

    #[test]
    fn body_stays_within_limit() {
        let body = 0.3;
        assert!(close(follow_body_yaw(body, body + 0.5, false, 0.016), body));
        assert!(close(follow_body_yaw(body, body - 0.7, false, 0.016), body));
    }

    #[test]
    fn body_dragged_to_limit() {
        let b = follow_body_yaw(0.0, 1.5, false, 0.016);
        assert!(close(b, 1.5 - HEAD_TURN_LIMIT));
        let b = follow_body_yaw(0.0, -1.5, false, 0.016);
        assert!(close(b, -1.5 + HEAD_TURN_LIMIT));
        // Fark tam 45 derece olur
        assert!((wrap_angle(1.5 - follow_body_yaw(0.0, 1.5, false, 0.016)).abs() - HEAD_TURN_LIMIT).abs() < 1e-4);
    }

    #[test]
    fn wraps_around_pi() {
        // Govde +170 derece, bakis -170 derece: fark sadece 20 derece
        let body = 170f32.to_radians();
        let look = -170f32.to_radians();
        assert!(close(follow_body_yaw(body, look, false, 0.016), body));
        // Govde +170, bakis -100: fark 90 derece, govde -145'e cekilir
        let look = -100f32.to_radians();
        let b = follow_body_yaw(body, look, false, 0.016);
        assert!(close(b, (-145f32).to_radians()));
        assert!(b.abs() <= PI);
    }

    #[test]
    fn moving_converges_to_look() {
        let mut body = 0.0;
        let look = 0.6;
        let mut last = wrap_angle(look - body).abs();
        for _ in 0..120 {
            body = follow_body_yaw(body, look, true, 1.0 / 60.0);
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
