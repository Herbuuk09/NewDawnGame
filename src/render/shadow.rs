//! Golge haritasi: dunya, Gunes'in (gece Ay'in) yonunden derinlik dokusuna
//! cizilir. Chunk shader'i yumusak golge ve isik gecirgenligi (yaprak, kar)
//! icin, son islem (postfx.rs) volumetrik isik icin okur.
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
    /// Uzak harita bu karede yeniden cizilir (yoksa onceki karedeki durur)
    far_fresh: bool,
}

impl ShadowFrame {
    /// Bu karede cizilecek haritalar
    pub fn stale(&self) -> impl Iterator<Item = usize> {
        (if self.far_fresh { 0 } else { 1 })..CASCADES
    }

    /// `i` numarali haritanin matrisi
    pub fn cascade(&self, i: usize) -> Mat4 {
        if i == 0 {
            return self.matrix;
        }
        let n = self.near;
        Mat4::from_translation(vec3(n.y, n.z, 0.0)) * Mat4::from_scale(vec3(n.x, n.x, 1.0)) * self.matrix
    }

    /// `i` numarali haritanin dokudaki yeri (piksel)
    pub fn viewport(&self, i: usize) -> (i32, i32, i32, i32) {
        let size = (1.0 / self.params.x).round() as i32;
        (size * i as i32, 0, size, size)
    }
}

/// Uzak haritanin cizildigi an: genis ve agir oldugu icin iki karede bir
/// cizilir, aradaki kare ayni matrisle okur
#[derive(Clone, Copy)]
struct FarMap {
    matrix: Mat4,
    dir: Vec3,
    camera: Vec3,
    rel: Vec3,
    reused: bool,
}

impl FarMap {
    /// Bu karede hala kullanilabilir mi: tek kare, kamera ve isik neredeyse yerinde
    fn holds(&self, dir: Vec3, camera: Vec3) -> bool {
        !self.reused && camera.distance_squared(self.camera) < 4.0 && dir.dot(self.dir) > 0.99999
    }

    /// Ayni harita, yeni cizim kokune gore
    fn matrix_from(&self, rel: Vec3) -> Mat4 {
        self.matrix * Mat4::from_translation(rel - self.rel)
    }
}

pub struct ShadowMap {
    pass: Option<miniquad::RenderPass>,
    depth: Option<miniquad::TextureId>,
    size: u32,
    failed: bool,
    far: Option<FarMap>,
    /// Golge yokken shader'a baglanan 1x1 beyaz doku
    white: miniquad::TextureId,
}

impl ShadowMap {
    pub fn new() -> Self {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        ShadowMap {
            pass: None,
            depth: None,
            size: 0,
            failed: false,
            far: None,
            white: ctx.new_texture_from_rgba8(1, 1, &[255; 4]),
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
        self.depth = None;
        self.far = None;
        self.size = 0;
    }

    /// Golgesiz kare (butun etkiler kapali)
    pub fn disabled(&self) -> ShadowFrame {
        ShadowFrame { matrix: Mat4::IDENTITY, near: vec4(1.0, 0.0, 0.0, 1.0), params: vec4(1.0, 1.0, 0.0, SHADOW_DEPTH), texture: self.white, far_fresh: false }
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
        let kept = self.far.filter(|f| f.holds(dir, camera));
        gl.quad_context.begin_pass(Some(pass), miniquad::PassAction::Nothing);
        if kept.is_some() {
            // miniquad gecis bitince siniri kapatir: acilmazsa temizlik uzak
            // haritayi da siler ve isik huzmeleri iki karede bir kaybolur
            unsafe { miniquad::gl::glEnable(miniquad::gl::GL_SCISSOR_TEST) };
            gl.quad_context.apply_scissor_rect(size as i32, 0, size as i32, size as i32);
        }
        // Renk eki hic okunmaz
        gl.quad_context.clear(None, Some(1.0), None);
        gl.quad_context.end_render_pass();
        // Haritalar kameranin cevresinde ortali: kafa cevirmek isigi degistirmez
        let far = match kept {
            Some(f) => FarMap { reused: true, ..f },
            None => FarMap { matrix: light_matrix(dir, camera, rel, radius, size), dir, camera, rel, reused: false },
        };
        self.far = Some(far);
        let matrix = far.matrix_from(rel);
        // Iki haritanin yonu ayni olmali: yakin yer, uzaktakinden hesaplanir
        let close = light_matrix(far.dir, camera, rel, near_radius, size);
        let k = radius / near_radius;
        let near = vec4(k, close.w_axis.x - matrix.w_axis.x * k, close.w_axis.y - matrix.w_axis.y * k, near_radius);
        Some(ShadowFrame {
            matrix,
            near,
            params: vec4(1.0 / size as f32, radius, taps, SHADOW_DEPTH),
            texture,
            far_fresh: kept.is_none(),
        })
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
        let depth = ctx.new_render_texture(miniquad::TextureParams {
            width: size * CASCADES as u32,
            height: size,
            format: miniquad::TextureFormat::Depth32,
            min_filter: miniquad::FilterMode::Nearest,
            mag_filter: miniquad::FilterMode::Nearest,
            ..Default::default()
        });
        if cfg!(target_os = "android") {
            super::size_depth_texture(ctx, depth, size * CASCADES as u32, size);
        }
        let pass = ctx.new_render_pass(color, Some(depth));
        if pass_complete(pass).0 {
            self.pass = Some(pass);
            self.depth = Some(depth);
            self.size = size;
        } else {
            eprintln!("Golge haritasi kurulamadi: golgeler kapali");
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
            self.failed = true;
        }
    }
}

/// Isigin dik (ortografik) matrisi. Merkez, dunya eksenine sabit bir texel
/// izgarasina oturur: kamera yururken golge kenarlari titremez. Mutlak
/// koordinatlar 64 bit (milyonlarda da izgara tam). Izgara kameraya yakin sabit
/// bir noktadan baslar: Gunes donerken golge kenarlari uzaktaki dunya
/// kokenine gore savrulup titremez, yavasca kayar.
fn light_matrix(dir: Vec3, center: Vec3, rel: Vec3, radius: f32, size: u32) -> Mat4 {
    let right = dir.cross(Vec3::Z).normalize();
    let up = right.cross(dir).normalize();
    let texel = (2.0 * radius / size as f32) as f64;
    let dot = |a: Vec3, b: Vec3| a.x as f64 * b.x as f64 + a.y as f64 * b.y as f64 + a.z as f64 * b.z as f64;
    let anchor = (center / 32.0).round() * 32.0;
    let snapped = |axis: Vec3| {
        let from = dot(axis, anchor);
        (((dot(axis, center) - from) / texel).round() * texel + from - dot(axis, rel)) as f32
    };
    let (cr, cu) = (snapped(right), snapped(up));
    let cl = (dot(dir, center) - dot(dir, rel)) as f32;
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
        assert!(p.x.abs() < 0.002 && p.y.abs() < 0.002 && p.z.abs() < 0.002, "{p}");
        // Isiga yakin olan daha kucuk derinlikte
        assert!(m.project_point3(c - rel + dir * 10.0).z < p.z);
        // 64 blok yana = haritanin kenari
        let right = dir.cross(Vec3::Z).normalize();
        assert!((m.project_point3(c - rel + right * 64.0).x - 1.0).abs() < 0.002);
    }

    /// Bir kare bekletilen harita, kok degisse de ayni yeri gosterir
    #[test]
    fn kept_far_map_points_at_the_same_place() {
        let dir = vec3(0.4, 0.8, 0.18).normalize();
        let (camera, rel) = (vec3(100.9, 40.0, -50.1), vec3(100.0, 0.0, -51.0));
        let far = FarMap { matrix: light_matrix(dir, camera, rel, 128.0, 2560), dir, camera, rel, reused: false };
        let (world, moved) = (vec3(110.0, 35.0, -60.0), vec3(101.0, 0.0, -50.0));
        let (a, b) = (far.matrix.project_point3(world - rel), far.matrix_from(moved).project_point3(world - moved));
        assert!((a - b).length() < 1e-5, "{a} {b}");
        assert!(far.holds(dir, camera + Vec3::X) && !far.holds(dir, camera + Vec3::X * 9.0));
        assert!(!far.holds(vec3(0.5, 0.8, 0.18).normalize(), camera) && !FarMap { reused: true, ..far }.holds(dir, camera));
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
