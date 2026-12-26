//! Oyuncu karakteri: Blockbench modeli (`models/player.bbmodel`), yurume /
//! kol sallama animasyonu ve birinci sahis kamerada gorunen el (yururken
//! sallanir).
//!
//! Modelin gruplari (kemikler) ada gore pivotlari etrafinda oynatilir; her
//! ucgen CPU'da donusturulup yuz yonune gore golgelendirilir, butun karakter
//! tek bir mesh olarak cizilir.
use super::blocks::{face_color, WOODEN_PICKAXE};
use super::mobs::builtin;
use super::mobs::models::{self, ModelDef};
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

// ======================= KARAKTER =======================
// Oyuncu modeli `models/player.bbmodel` (gomulu yedegi exe'de, bkz.
// mobs::models). Gruplar: body, head, arm_left, arm_right, hand_right
// (eldeki esya), leg_left, leg_right. Model yerel eksenleri:
// +Z = ileri, +Y = yukari, +X = karakterin solu.
/// Kol boyu (birinci sahiste eldeki esyanin yeri)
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

/// Poz animasyonu: grubun pivotu etrafindaki yerel donusumu (yurume,
/// kol vurusu, comelme, kafa bakisi). Bilinmeyen grup: None (durus).
fn player_part_pose(name: &str, pose: &Pose) -> Option<Mat4> {
    let crouch_drop = if pose.crouch { 0.18 } else { 0.0 };
    let lean = if pose.crouch { 0.45 } else { 0.0 };
    let swing = pose.walk_phase.sin() * 0.75 * pose.walk_amount.min(1.2);
    // Her adimda govde hafifce yukari kalkar
    let bounce = (pose.walk_phase * 2.0).sin().abs() * 0.03 * pose.walk_amount.min(1.0);
    // Bacaklar kalcadan doner; comelince kalca geri ve asagi
    let leg = |s: f32| {
        Mat4::from_translation(vec3(0.0, -crouch_drop * 0.5, if pose.crouch { -0.08 } else { 0.0 })) * Mat4::from_rotation_x(-s)
    };
    match name {
        "leg_left" => Some(leg(swing)),
        "leg_right" => Some(leg(-swing)),
        "body" => Some(Mat4::from_translation(vec3(0.0, -crouch_drop + bounce, 0.0)) * torso_lean(lean)),
        // Kollar karsi bacakla birlikte sallanir, hafif yana acik
        "arm_left" => Some(Mat4::from_rotation_x(swing * 0.9) * Mat4::from_rotation_z(0.06)),
        "arm_right" => {
            let mut rot_x = -swing * 0.9;
            let mut rot_z = -0.06;
            if pose.swing > 0.0 {
                let s = (pose.swing * PI).sin();
                rot_x -= s * 1.6;
                rot_z -= s * 0.35;
            }
            Some(Mat4::from_rotation_x(rot_x) * Mat4::from_rotation_z(rot_z))
        }
        "head" => Some(head_rotation(pose, lean)),
        _ => None,
    }
}

/// Oyuncu modelinin parca donusumleri. `feet` ayaklarin ortasi.
fn player_mats(def: &ModelDef, feet: Vec3, pose: &Pose) -> Vec<Mat4> {
    // Model +Z'si oyuncunun bakis yonune (cos yaw, sin yaw) donsun
    let root = Mat4::from_translation(feet) * body_rotation(pose.body_yaw) * def.anchor();
    models::pose_parts(def, &root, |n| player_part_pose(n, pose))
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
    /// Gorunum renkleriyle boyanmis palet dokulari (gorunum basina bir kez)
    static LOOK_TEXTURES: std::cell::RefCell<HashMap<([u8; 18], bool), Texture2D>> = std::cell::RefCell::new(HashMap::new());
}

/// Gorunumun dokusu (onbellekten); `old`: eski modelin 16x16 paleti
fn look_texture(look: &Look, old: bool) -> Texture2D {
    let mut key = [0u8; 18];
    for (k, c) in [look.skin, look.hair, look.shirt, look.pants, look.shoes, look.eyes].iter().enumerate() {
        key[k * 3..k * 3 + 3].copy_from_slice(&[c.r, c.g, c.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    let key = (key, old);
    LOOK_TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        if let Some(tex) = t.get(&key) {
            return tex.clone();
        }
        if t.len() > 64 {
            t.clear();
        }
        let (side, px) = if old {
            (builtin::PALETTE_SIDE as u16, builtin::palette_rgba(&builtin::player_palette(look)))
        } else {
            (builtin::PLAYER_TEX_SIDE as u16, builtin::player_skin_rgba(look))
        };
        let tex = Texture2D::from_rgba8(side, side, &px);
        tex.set_filter(FilterMode::Nearest);
        t.insert(key, tex.clone());
        tex
    })
}

/// Oyuncu dokusu: dosyadaki doku varsayilan paletse oyuncunun renkleriyle
/// boyanir; kullanici dokuyu degistirdiyse dosyanin dokusu (None)
fn player_texture(def: &ModelDef, look: &Look) -> Option<Texture2D> {
    def.default_texture.then(|| look_texture(look, def.old_palette))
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
    let texture = player_texture(def, look);
    let all: Vec<Option<Mat4>> = mats.iter().copied().map(Some).collect();
    let mut batch = CubeBatch::new();
    models::add_parts(&mut batch, pi, &all, pose.hurt, brightness, texture.as_ref());
    batch.flush();
    hand_matrix(def, &mats)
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
/// `m` donusumunde (orijin = esyanin merkezi) eldeki esyayi cizer
pub fn draw_held_item(m: Mat4, id: u8, textures: &HashMap<(u8, u8), Texture2D>, scale: f32) {
    // Donusum GPU'da (model matrisi): kenar pikselleri eskisiyle birebir ayni
    unsafe {
        get_internal_gl().quad_gl.push_model_matrix(m * Mat4::from_scale(Vec3::splat(scale)));
    }
    let mut batch = CubeBatch::new();
    if id == crate::blocks::TORCH {
        // Sap ileri dogru, alev ucunda
        batch.color_cube(&Mat4::IDENTITY, Vec3::ZERO, vec3(0.09, 0.09, 0.44), Color::new(0.45, 0.30, 0.14, 1.0));
        batch.flush();
        let tip = Mat4::from_translation(vec3(0.0, 0.0, 0.26)) * Mat4::from_rotation_x(FRAC_PI_2);
        let tint = LIGHT_TINT.with(|t| t.replace([1.0, 1.0, 1.0]));
        crate::render::add_flame(&mut batch, &tip, Vec3::ZERO, 0.12);
        LIGHT_TINT.with(|t| t.set(tint));
        crate::render::flush_flames(&mut batch);
    } else {
        add_held_item(&mut batch, id, textures);
        batch.flush();
    }
    unsafe {
        get_internal_gl().quad_gl.pop_model_matrix();
    }
}

/// Eldeki esyayi (esya merkezi orijinde) biriktiriciye ekler
fn add_held_item(batch: &mut CubeBatch, id: u8, textures: &HashMap<(u8, u8), Texture2D>) {
    let m = Mat4::IDENTITY;
    if is_tool_or_item(id) {
        let color = face_color(id, 1, 1.0, 1.0);
        use crate::survival::{tool_info, ToolKind};
        let head = crate::ui::tool_head_colors(id).0;
        let _ = WOODEN_PICKAXE;
        if let Some((kind, _)) = tool_info(id) {
            match kind {
                // Sap ileri dogru, bas ustte
                ToolKind::Pickaxe => {
                    batch.color_cube(&m, vec3(0.0, 0.0, 0.0), vec3(0.06, 0.06, 0.45), color);
                    batch.color_cube(&m, vec3(0.0, 0.04, 0.2), vec3(0.36, 0.07, 0.07), head);
                }
                // Bas sapin ucunda tek yana
                ToolKind::Axe => {
                    batch.color_cube(&m, vec3(0.0, 0.0, 0.0), vec3(0.06, 0.06, 0.45), color);
                    batch.color_cube(&m, vec3(0.08, 0.04, 0.17), vec3(0.14, 0.05, 0.16), head);
                }
                // Sapin ucunda yassi agiz
                ToolKind::Shovel => {
                    batch.color_cube(&m, vec3(0.0, 0.0, 0.0), vec3(0.05, 0.05, 0.42), color);
                    batch.color_cube(&m, vec3(0.0, 0.0, 0.26), vec3(0.14, 0.03, 0.14), head);
                }
            }
        } else if id == crate::blocks::STICK {
            batch.color_cube(&m, vec3(0.0, 0.0, 0.0), vec3(0.05, 0.05, 0.42), color);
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

    // Sag kol (ve alt gruplari) oyuncu modelinden: omuz = `arm` orijini
    let reg = models::registry();
    let pi = models::index_in(&reg, models::PLAYER_NAME);
    if let Some((pi, def, i)) = pi.and_then(|pi| reg.get(pi as usize).and_then(|d| Some((pi, d, d.part("arm_right")?)))) {
        let mats = models::subtree(def, i, arm * Mat4::from_translation(-def.parts[i].pivot));
        let texture = player_texture(def, look);
        let mut batch = CubeBatch::new();
        models::add_parts(&mut batch, pi, &mats, 0.0, brightness, texture.as_ref());
        batch.flush();
    }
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

    /// Eski kutu modelinin (draw_character) sag el donusumu
    fn old_hand(feet: Vec3, pose: &Pose) -> Mat4 {
        let crouch_drop = if pose.crouch { 0.18 } else { 0.0 };
        let lean = if pose.crouch { 0.45 } else { 0.0 };
        let swing = pose.walk_phase.sin() * 0.75 * pose.walk_amount.min(1.2);
        let bounce = (pose.walk_phase * 2.0).sin().abs() * 0.03 * pose.walk_amount.min(1.0);
        let root = Mat4::from_translation(feet) * body_rotation(pose.body_yaw);
        let torso = root * Mat4::from_translation(vec3(0.0, 0.72 - crouch_drop + bounce, 0.0)) * torso_lean(lean);
        let mut rot_x = -swing * 0.9;
        let mut rot_z = -0.06;
        if pose.swing > 0.0 {
            let s = (pose.swing * PI).sin();
            rot_x -= s * 1.6;
            rot_z -= s * 0.35;
        }
        let shoulder = torso
            * Mat4::from_translation(vec3(-(0.23 + 0.095), 0.66 - 0.04, 0.0))
            * Mat4::from_rotation_x(rot_x)
            * Mat4::from_rotation_z(rot_z);
        shoulder * Mat4::from_translation(vec3(0.0, -ARM_H + 0.06, 0.12))
    }

    #[test]
    fn player_model_poses_like_old_box_model() {
        let def = models::parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/player.bbmodel")).unwrap(), "player").unwrap();
        let feet = vec3(3.0, 20.0, -7.0);
        for crouch in [false, true] {
            let pose = Pose { body_yaw: 0.7, head_yaw: 0.3, head_pitch: -0.4, walk_phase: 1.1, walk_amount: 0.9, swing: 0.4, crouch, hurt: 0.0 };
            let mats = player_mats(&def, feet, &pose);
            let (new, old) = (hand_matrix(&def, &mats), old_hand(feet, &pose));
            assert!(new.abs_diff_eq(old, 1e-4), "crouch={crouch}: {new:?} != {old:?}");
            // Kafanin yuzu bakis yonunde (eski zincirle ayni)
            let head = def.part("head").unwrap();
            let face = mats[head].transform_vector3(Vec3::Z);
            let want = (body_rotation(pose.body_yaw) * torso_lean(if crouch { 0.45 } else { 0.0 }) * head_rotation(&pose, if crouch { 0.45 } else { 0.0 }))
                .transform_vector3(Vec3::Z);
            assert!((face - want).length() < 1e-4);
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
