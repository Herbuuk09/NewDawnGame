//! Golge haritasi: dunya, Gunes'in (gece Ay'in) yonunden derinlik dokusuna
//! cizilir. Chunk shader'i yumusak golge ve isik gecirgenligi (yaprak, kar)
//! icin, son islem (postfx.rs) volumetrik isik icin okur.
use super::gles::{has_extensions, load};
use super::pass_complete;
use macroquad::miniquad;
use macroquad::prelude::*;

/// Ayarlar ekranindaki golge secenekleri (sira = ayar degeri)
pub const SHADOW_NAMES: [&str; 3] = ["Kapalı", "Düşük", "Yüksek"];
pub const SHADOW_MAX: usize = SHADOW_NAMES.len() - 1;

/// Isik yonunde haritanin yari derinligi (blok)
pub const SHADOW_DEPTH: f32 = 400.0;

/// Gokyuzundeki isik kaynagi (bkz. app/sky.rs `sky_light`)
#[derive(Clone, Copy, Debug)]
pub struct SkyLight {
    /// Kaynaga dogru birim vektor
    pub dir: Vec3,
    /// 0..1: ufka yakinken soner (golgeler o an kaybolur, yon Ay'a gecer)
    pub strength: f32,
    pub color: Vec3,
    /// Havadaki isik huzmelerinin parlakligi
    pub scatter: f32,
}

/// Iki harita yan yana ayni dokuda: 0 uzak (genis), 1 yakin (keskin)
pub const CASCADES: usize = 2;

/// Kalite ayarinin (bir haritanin boyu, uzak ve yakin yaricap (blok), ornek sayisi)
fn quality(level: usize) -> (u32, f32, f32, f32) {
    match level {
        2 => (2560, 128.0, 28.0, 20.0),
        _ => (1536, 80.0, 24.0, 10.0),
    }
}

/// Haritanin bir kenarindaki karo sayisi ve karolarin kumesi (bit basina bir karo)
const TILES: i32 = 8;
pub type Tiles = u64;

/// Bu karenin golge bilgisi (shader'lara gider)
#[derive(Clone, Copy)]
pub struct ShadowFrame {
    /// Cizim kokune gore konum -> uzak golge haritasi (-1..1)
    pub matrix: Mat4,
    /// Yakin harita = uzak * x + yz; w: yaricapi (blok)
    pub near: Vec4,
    /// [1 / harita boyu, yaricap, ornek sayisi, yari derinlik]
    pub params: Vec4,
    pub texture: miniquad::TextureId,
    /// Hangi haritalar bu karede yeniden cizilir (oteki onceki halinde durur)
    fresh: [bool; CASCADES],
    /// Yenilenenlerden arazisi hazir olanlar: uzerine yalnizca varliklar cizilir
    ready: [bool; CASCADES],
}

impl ShadowFrame {
    /// Bu karede cizilecek haritalar
    pub fn stale(&self) -> impl Iterator<Item = usize> {
        let fresh = self.fresh;
        (0..CASCADES).filter(move |&i| fresh[i])
    }

    /// Bu karede arazisi de cizilecek haritalar
    pub fn bare(&self) -> impl Iterator<Item = usize> {
        let ready = self.ready;
        self.stale().filter(move |&i| !ready[i])
    }

    /// `i` numarali haritanin matrisi
    pub fn cascade(&self, i: usize) -> Mat4 {
        if i == 0 {
            return self.matrix;
        }
        let n = self.near;
        Mat4::from_translation(vec3(n.y, n.z, 0.0)) * Mat4::from_scale(vec3(n.x, n.x, 1.0)) * self.matrix
    }

    /// Kutunun (dunya) golgesinin degebilecegi karolar. Kutular gorunurluk
    /// icindir, el ve kuyruk tasabilir: genis tutulur.
    pub fn tiles(&self, i: usize, min: Vec3, max: Vec3, rel: Vec3) -> Tiles {
        const ROOM: f32 = 2.0;
        let (min, max, matrix) = (min - rel - ROOM, max - rel + ROOM, self.cascade(i));
        let corner = |k: usize| {
            let pick = |bit: usize, low: f32, high: f32| if k >> bit & 1 == 0 { low } else { high };
            matrix.transform_point3(vec3(pick(0, min.x, max.x), pick(1, min.y, max.y), pick(2, min.z, max.z))).truncate()
        };
        let (low, high) = (1..8).map(corner).fold((corner(0), corner(0)), |(a, b), c| (a.min(c), b.max(c)));
        let cell = |v: f32| ((v * 0.5 + 0.5) * TILES as f32).floor();
        let span = |a: f32, b: f32| (cell(a).max(0.0) as i32, cell(b).min(TILES as f32 - 1.0) as i32);
        let ((x0, x1), (y0, y1)) = (span(low.x, high.x), span(low.y, high.y));
        let mut tiles = 0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                tiles |= 1 << (y * TILES + x);
            }
        }
        tiles
    }

    /// `i` numarali haritanin dokudaki yeri (piksel)
    pub fn viewport(&self, i: usize) -> (i32, i32, i32, i32) {
        let size = (1.0 / self.params.x).round() as i32;
        (size * i as i32, 0, size, size)
    }
}

/// Haritalarin en sik yenilenme araligi (sn; uzak, yakin). Yavas ekran
/// kartinda sirayla yenilenirler, hizlisinda islemci her kare ayni araziyi
/// yeniden gondermez.
const REDRAW: [f64; CASCADES] = [0.050, 0.025];
/// Kamera haritanin ortasindan bu kadar (blok) uzaklasinca beklenmez
const DRIFT: f32 = 2.0;
/// Isik bu kadar (radyan) donunce haritalar yeni yonle cizilir: 20 blok
/// yukaridaki bir kenarin golgesi 1 cm kayar
const TURN: f32 = 0.0005;

/// Haritanin cizildigi an; aradaki kareler ayni matrisle okur
#[derive(Clone, Copy)]
struct Drawn {
    matrix: Mat4,
    camera: Vec3,
    rel: Vec3,
    time: f64,
}

impl Drawn {
    /// Ayni harita, yeni cizim kokune gore
    fn matrix_from(&self, rel: Vec3) -> Mat4 {
        self.matrix * Mat4::from_translation(rel - self.rel)
    }

    /// Kamera haritanin ortasindan uzaklasti
    fn left_behind(&self, camera: Vec3) -> bool {
        camera.distance_squared(self.camera) > DRIFT * DRIFT
    }
}

/// Hangi haritalar yenilenir. Yalnizca sureleri dolmussa karede bir tanesi:
/// en cok geciken.
fn due(maps: &[Option<Drawn>; CASCADES], camera: Vec3, now: f64) -> [bool; CASCADES] {
    let must = maps.map(|m| m.is_none_or(|m| m.left_behind(camera)));
    if must.contains(&true) {
        return must;
    }
    let late = |i: usize| maps[i].map_or(0.0, |m| (now - m.time) / REDRAW[i]);
    let first = (late(1) >= late(0)) as usize;
    std::array::from_fn(|i| i == first && late(i) >= 1.0)
}

/// 16 bit derinlik: basamagi 1,2 cm, shader'in payi (`bias`) 3 cm. 32 bitin
/// yarisi kadar bellek okunur ve yazilir.
const MAP_FORMAT: u32 = if cfg!(target_os = "android") { super::DEPTH_FORMAT } else { 0x81A5 };

type CopyImage = unsafe extern "system" fn(u32, u32, i32, i32, i32, i32, u32, u32, i32, i32, i32, i32, i32, i32, i32);

/// Haritalarin, varliklar cizilmeden onceki karolari. Canlilar her yenilemede
/// kipirdar, arazi ayni durur: bastan cizilmez, canlilarin bastigi karolar
/// buradan geri konur (butun haritayi kopyalamak cizmekten ucuz degil).
struct Land {
    copy: CopyImage,
    texture: miniquad::TextureId,
    /// Haritadaki arazi hangi halindeyken cizildi (`pool::edits`)
    of: [Option<u32>; CASCADES],
    /// O araziden saklanan karolar
    saved: [Tiles; CASCADES],
    /// Son cizimde varliklarin degdigi karolar
    used: [Tiles; CASCADES],
}

pub struct ShadowMap {
    pass: Option<miniquad::RenderPass>,
    depth: Option<miniquad::TextureId>,
    size: u32,
    failed: bool,
    maps: [Option<Drawn>; CASCADES],
    /// Iki haritanin ortak yonu ve derinlik kokeni (bkz. `anchor`)
    light: Option<(Vec3, Vec3)>,
    /// Golge yokken shader'a baglanan 1x1 beyaz doku
    white: miniquad::TextureId,
    /// None: surucu doku kopyalayamiyor
    land: Option<Land>,
}

impl Land {
    /// `i` numarali haritanin karolarini bir dokudan otekine kopyalar
    fn copy(&self, from: miniquad::TextureId, to: miniquad::TextureId, size: u32, i: usize, tiles: Tiles) {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let [from, to] = [from, to].map(|t| match unsafe { ctx.texture_raw_id(t) } {
            miniquad::RawId::OpenGl(id) => id,
        });
        let (left, side, flat) = ((size * i as u32) as i32, size as i32 / TILES, miniquad::gl::GL_TEXTURE_2D);
        for k in (0..TILES * TILES).filter(|k| tiles >> k & 1 == 1) {
            let (x, y) = (left + k % TILES * side, k / TILES * side);
            unsafe { (self.copy)(from, flat, 0, x, y, 0, to, flat, 0, x, y, 0, side, side, 1) };
        }
    }
}

impl ShadowMap {
    pub fn new() -> Self {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        ShadowMap {
            pass: None,
            depth: None,
            size: 0,
            failed: false,
            maps: [None; CASCADES],
            light: None,
            white: ctx.new_texture_from_rgba8(1, 1, &[255; 4]),
            land: None,
        }
    }

    pub fn pass(&self) -> Option<miniquad::RenderPass> {
        self.pass
    }

    /// Kullanilmiyorsa bellegi birakir
    pub fn release(&mut self) {
        if let Some(p) = self.pass.take() {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(p);
        }
        if let Some(l) = self.land.take() {
            unsafe { get_internal_gl() }.quad_context.delete_texture(l.texture);
        }
        self.depth = None;
        self.maps = [None; CASCADES];
        self.size = 0;
    }

    /// Golgesiz kare (butun etkiler kapali)
    pub fn disabled(&self) -> ShadowFrame {
        ShadowFrame { matrix: Mat4::IDENTITY, near: vec4(1.0, 0.0, 0.0, 1.0), params: vec4(1.0, 1.0, 0.0, SHADOW_DEPTH), texture: self.white, fresh: [false; CASCADES], ready: [false; CASCADES] }
    }

    /// Haritayi (gerekirse) kurar, temizler ve bu karenin matrisini dondurur
    pub fn begin(&mut self, level: usize, dir: Vec3, camera: Vec3, rel: Vec3) -> Option<ShadowFrame> {
        let (size, radius, near_radius, taps) = quality(level);
        if self.size != size && !self.failed {
            self.release();
            self.create(size);
        }
        let (pass, texture) = (self.pass?, self.depth?);
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        // Iki harita ayni yone ve derinlige bakmali (bkz. ShadowFrame::near)
        let origin = anchor(camera);
        if self.light.is_none_or(|l| l.0.distance(dir) > TURN || l.1 != origin) {
            self.light = Some((dir, origin));
            self.maps = [None; CASCADES];
        }
        let edits = super::pool::edits();
        let dir = self.light.map_or(dir, |l| l.0);
        let now = get_time();
        let fresh = due(&self.maps, camera, now);
        let mut ready = [false; CASCADES];
        for i in (0..CASCADES).filter(|&i| fresh[i]) {
            let Some(land) = &mut self.land else {
                break;
            };
            match &mut self.maps[i] {
                Some(map) if edits.is_some() && land.of[i] == edits && !map.left_behind(camera) => {
                    land.copy(land.texture, texture, size, i, land.used[i]);
                    map.time = now;
                    ready[i] = true;
                }
                _ => (land.of[i], land.saved[i]) = (edits, 0),
            }
            land.used[i] = 0;
        }
        // Dokunun tamami bir kerede cok daha ucuza temizlenir
        let all = (0..CASCADES).all(|i| fresh[i] && !ready[i]);
        // Haritalar kameranin cevresinde ortali: kafa cevirmek isigi degistirmez
        for (i, radius) in [radius, near_radius].into_iter().enumerate().filter(|m| fresh[m.0] && !ready[m.0]) {
            if i == 0 || !all {
                gl.quad_context.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                // miniquad gecis bitince siniri kapatir: acilmazsa temizlik oteki
                // haritayi da siler ve golgeler bir gorunup bir kaybolur
                if !all {
                    unsafe { miniquad::gl::glEnable(miniquad::gl::GL_SCISSOR_TEST) };
                    gl.quad_context.apply_scissor_rect((size * i as u32) as i32, 0, size as i32, size as i32);
                }
                // Renk eki hic okunmaz
                gl.quad_context.clear(None, Some(1.0), None);
                gl.quad_context.end_render_pass();
            }
            self.maps[i] = Some(Drawn { matrix: light_matrix(dir, camera, rel, radius, size), camera, rel, time: now });
        }
        let [matrix, close] = self.maps.map(|m| m.map_or(Mat4::IDENTITY, |m| m.matrix_from(rel)));
        let k = radius / near_radius;
        let near = vec4(k, close.w_axis.x - matrix.w_axis.x * k, close.w_axis.y - matrix.w_axis.y * k, near_radius);
        Some(ShadowFrame { matrix, near, params: vec4(1.0 / size as f32, radius, taps, SHADOW_DEPTH), texture, fresh, ready })
    }

    /// Varliklar `i` numarali haritanin bu karolarina cizilecek: altlari saklanir
    pub fn save(&mut self, i: usize, tiles: Tiles) {
        if let (Some(land), Some(depth)) = (&mut self.land, self.depth) {
            land.copy(depth, land.texture, self.size, i, tiles & !land.saved[i]);
            land.saved[i] |= tiles;
            land.used[i] = tiles;
        }
    }

    fn create(&mut self, size: u32) {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        // macroquad sadece derinlikli gecise cizemez: 1 baytlik renk eki de var
        let color = ctx.new_render_texture(miniquad::TextureParams {
            width: size * CASCADES as u32,
            height: size,
            format: miniquad::TextureFormat::Alpha,
            ..Default::default()
        });
        let map = |ctx: &mut dyn miniquad::RenderingBackend| {
            let depth = ctx.new_render_texture(miniquad::TextureParams {
                width: size * CASCADES as u32,
                height: size,
                format: miniquad::TextureFormat::Depth32,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            super::size_texture(ctx, depth, size * CASCADES as u32, size, MAP_FORMAT, miniquad::gl::GL_DEPTH_COMPONENT);
            depth
        };
        let depth = map(ctx);
        let pass = ctx.new_render_pass(color, Some(depth));
        if pass_complete(pass).0 {
            self.pass = Some(pass);
            self.depth = Some(depth);
            self.size = size;
            let copy = load(c"glCopyImageSubData");
            if !copy.is_null() && has_extensions(&["GL_ARB_copy_image"]) {
                let copy = unsafe { std::mem::transmute::<*const std::ffi::c_void, CopyImage>(copy) };
                self.land = Some(Land { copy, texture: map(ctx), of: [None; CASCADES], saved: [0; CASCADES], used: [0; CASCADES] });
            }
        } else {
            eprintln!("Golge haritasi kurulamadi: golgeler kapali");
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
            self.failed = true;
        }
    }
}

/// Golge izgarasinin ve derinliginin basladigi yer: kameraya yakin, sabit bir nokta
fn anchor(center: Vec3) -> Vec3 {
    (center / 32.0).round() * 32.0
}

/// Isigin dik (ortografik) matrisi. Merkez, dunya eksenine sabit bir texel
/// izgarasina oturur: kamera yururken golge kenarlari titremez. Mutlak
/// koordinatlar 64 bit (milyonlarda da izgara tam). Izgara kameraya yakin sabit
/// bir noktadan baslar: Gunes donerken golge kenarlari uzaktaki dunya
/// kokenine gore savrulup titremez, yavasca kayar. Derinlik de ondan olculur:
/// ayri anlarda cizilen iki haritanin derinligi ayni olur.
fn light_matrix(dir: Vec3, center: Vec3, rel: Vec3, radius: f32, size: u32) -> Mat4 {
    let right = dir.cross(Vec3::Z).normalize();
    let up = right.cross(dir).normalize();
    let texel = (2.0 * radius / size as f32) as f64;
    let dot = |a: Vec3, b: Vec3| a.x as f64 * b.x as f64 + a.y as f64 * b.y as f64 + a.z as f64 * b.z as f64;
    let anchor = anchor(center);
    let snapped = |axis: Vec3| {
        let from = dot(axis, anchor);
        (((dot(axis, center) - from) / texel).round() * texel + from - dot(axis, rel)) as f32
    };
    let (cr, cu) = (snapped(right), snapped(up));
    let cl = (dot(dir, anchor) - dot(dir, rel)) as f32;
    let (k, d) = (1.0 / radius, 1.0 / SHADOW_DEPTH);
    // Satirlar: x = sag, y = yukari, z = isiktan uzaklasma
    Mat4::from_cols(
        vec4(right.x * k, up.x * k, -dir.x * d, 0.0),
        vec4(right.y * k, up.y * k, -dir.y * d, 0.0),
        vec4(right.z * k, up.z * k, -dir.z * d, 0.0),
        vec4(-cr * k, -cu * k, cl * d, 1.0),
    )
}

/// Varliklari golge haritasina cizen macroquad kamerasi: matris ve haritanin
/// dokudaki yeri
pub struct ShadowCamera(pub Mat4, pub (i32, i32, i32, i32));

impl Camera for ShadowCamera {
    fn matrix(&self) -> Mat4 {
        self.0
    }
    fn depth_enabled(&self) -> bool {
        true
    }
    fn render_pass(&self) -> Option<macroquad::texture::RenderPass> {
        None
    }
    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        Some(self.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_matrix_maps_center_and_depth_order() {
        let dir = vec3(0.4, 0.8, 0.18).normalize();
        let c = vec3(100_000.3, 40.0, -5000.7);
        let rel = vec3(100_000.0, 0.0, -5001.0);
        let m = light_matrix(dir, c, rel, 64.0, 1536);
        let p = m.project_point3(c - rel);
        assert!(p.x.abs() < 0.002 && p.y.abs() < 0.002 && p.z.abs() < 0.08, "{p}");
        // Isiga yakin olan daha kucuk derinlikte
        assert!(m.project_point3(c - rel + dir * 10.0).z < p.z);
        // 64 blok yana = haritanin kenari
        let right = dir.cross(Vec3::Z).normalize();
        assert!((m.project_point3(c - rel + right * 64.0).x - 1.0).abs() < 0.002);
    }

    #[test]
    fn box_covers_its_tiles() {
        let (dir, camera, rel) = (vec3(0.4, 0.8, 0.18).normalize(), vec3(100.9, 40.0, -50.1), vec3(100.0, 0.0, -51.0));
        let matrix = light_matrix(dir, camera, rel, 128.0, 2560);
        let frame = ShadowFrame { matrix, near: vec4(1.0, 0.0, 0.0, 1.0), params: Vec4::ONE, texture: miniquad::TextureId::from_raw_id(miniquad::RawId::OpenGl(0)), fresh: [true; 2], ready: [true; 2] };
        // Haritanin ortasi dort karonun birlestigi yer
        assert_eq!(frame.tiles(0, camera, camera, rel), 0b11 << 27 | 0b11 << 35);
        assert_eq!(frame.tiles(0, camera + 900.0 * dir.cross(Vec3::Z), camera + 900.0 * dir.cross(Vec3::Z), rel), 0);
        assert_eq!(frame.tiles(0, camera - 400.0, camera + 400.0, rel), !0);
    }

    /// Bekletilen harita, kok degisse de ayni yeri gosterir
    #[test]
    fn kept_map_points_at_the_same_place() {
        let dir = vec3(0.4, 0.8, 0.18).normalize();
        let (camera, rel) = (vec3(100.9, 40.0, -50.1), vec3(100.0, 0.0, -51.0));
        let map = |time: f64| Drawn { matrix: light_matrix(dir, camera, rel, 128.0, 2560), camera, rel, time };
        let (world, moved) = (vec3(110.0, 35.0, -60.0), vec3(101.0, 0.0, -50.0));
        let (a, b) = (map(0.0).matrix.project_point3(world - rel), map(0.0).matrix_from(moved).project_point3(world - moved));
        assert!((a - b).length() < 1e-5, "{a} {b}");
        // Kamera biraz oynasa da derinlik ayni: yakin harita uzaktakinin derinligiyle okunur
        let other = light_matrix(dir, camera + Vec3::X, rel, 28.0, 2560).project_point3(world - rel);
        assert!((a.z - other.z).abs() < 1e-6);
        // Sureleri dolunca sirayla, kamera uzaklasinca hemen
        assert_eq!(due(&[None; 2], camera, 0.0), [true; 2]);
        let maps = [Some(map(0.0)), Some(map(0.0))];
        assert_eq!(due(&maps, camera, 0.01), [false; 2]);
        assert_eq!(due(&maps, camera, 0.05), [false, true]);
        assert_eq!(due(&[maps[0], Some(map(0.05))], camera, 0.06), [true, false]);
        assert_eq!(due(&maps, camera + Vec3::X * 9.0, 0.01), [true; 2]);
    }

    #[test]
    fn light_matrix_is_stable_while_camera_moves() {
        // Sabit bir nokta, kamera hareket edince tam sayi texel kadar kayar
        let dir = vec3(0.4, 0.8, 0.18).normalize();
        let world = vec3(12.3, 20.0, 7.7);
        let texel = |cam: Vec3| {
            let rel = vec3(cam.x.floor(), 0.0, cam.z.floor());
            light_matrix(dir, cam, rel, 64.0, 1536).project_point3(world - rel).x * 768.0
        };
        let d = texel(vec3(3.13, 30.0, 4.4)) - texel(vec3(5.71, 31.0, 2.9));
        assert!((d - d.round()).abs() < 0.02, "{d}");
    }
}
