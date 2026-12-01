//! 3B onizleme: duzenlenen blok, oyundaki kup cizicisiyle
//! (character::draw_block_cube_faces, dunya mesh'iyle ayni UV) kendi
//! derinlikli render hedefine cizilir. Fareyle her yone (360 derece)
//! dondurulur.
use super::canvas::{face_key_color, face_label};
use crate::resource_packs::block_net::{face_for_dir, DIR_COUNT};
use crate::theme;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

pub const DEFAULT_YAW: f32 = 0.62;
pub const DEFAULT_PITCH: f32 = 0.48;
pub const DEFAULT_DIST: f32 = 3.0;
const MIN_DIST: f32 = 1.7;
const MAX_DIST: f32 = 7.0;
/// Fare surukleme: piksel basina aci
const DRAG_SPEED: f32 = 0.011;
const SUPERSAMPLE: f32 = 2.0;
const FOV_DEG: f32 = 32.0;

/// Kameranin blogun etrafindaki konumu
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit { yaw: DEFAULT_YAW, pitch: DEFAULT_PITCH, dist: DEFAULT_DIST }
    }
}

/// Aciyi (-PI, PI] araligina getirir
fn wrap(a: f32) -> f32 {
    let w = (a + PI).rem_euclid(TAU) - PI;
    if w <= -PI {
        w + TAU
    } else {
        w
    }
}

impl Orbit {
    /// yaw 0, pitch 0: kamera +Z'de (ON yuzun karsisinda). yaw artinca kamera
    /// +X'e (SAG yuze), pitch artinca yukari (UST yuze) gider. Kutuplarda
    /// takilmamasi icin "yukari" yonu de dondurulur: tam tur atilabilir.
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch)
    }

    pub fn eye(&self) -> Vec3 {
        self.rotation() * vec3(0.0, 0.0, self.dist)
    }

    pub fn up(&self) -> Vec3 {
        self.rotation() * Vec3::Y
    }

    /// Fare surukleme (piksel): saga cekince blok saga doner, asagi cekince
    /// ust yuzu one gelir
    pub fn drag(&mut self, d: Vec2) {
        self.yaw = wrap(self.yaw - d.x * DRAG_SPEED);
        self.pitch = wrap(self.pitch + d.y * DRAG_SPEED);
    }

    pub fn zoom(&mut self, wheel: f32) {
        let k = if wheel > 0.0 { 0.88 } else { 1.0 / 0.88 };
        self.dist = (self.dist * k).clamp(MIN_DIST, MAX_DIST);
    }

    pub fn camera(&self, aspect: f32, target: Option<RenderTarget>) -> Camera3D {
        Camera3D {
            position: self.eye(),
            target: Vec3::ZERO,
            up: self.up(),
            fovy: FOV_DEG.to_radians(),
            aspect: Some(aspect),
            render_target: target,
            z_near: 0.1,
            z_far: 50.0,
            ..Default::default()
        }
    }
}

/// Dunya yonunun normali (0 ust, 1 alt, 2 +X, 3 -X, 4 +Z, 5 -Z)
pub fn dir_normal(dir: usize) -> Vec3 {
    match dir {
        0 => Vec3::Y,
        1 => -Vec3::Y,
        2 => Vec3::X,
        3 => -Vec3::X,
        4 => Vec3::Z,
        _ => -Vec3::Z,
    }
}

thread_local! {
    /// Onizleme render hedefi: TEK tane. Boyut degisince eskisi birakilir
    /// (GPU bellegi geri verilir), yenisi olusur. Son hedef ManuallyDrop:
    /// kapanista macroquad baglami yokken Drop calismasin.
    static TARGET: std::cell::RefCell<std::mem::ManuallyDrop<Option<(RenderTarget, (u32, u32))>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

fn target(w: u32, h: u32) -> RenderTarget {
    TARGET.with(|cell| {
        let mut slot = cell.borrow_mut();
        match &**slot {
            Some((rt, size)) if *size == (w, h) => rt.clone(),
            _ => {
                let rt = render_target_ex(w, h, RenderTargetParams { sample_count: 1, depth: true });
                rt.texture.set_filter(FilterMode::Linear);
                // Eskisi (varsa) burada dusurulur: baglam acik, guvenli
                **slot = Some((rt.clone(), (w, h)));
                rt
            }
        }
    })
}

/// Blogu (x, y, w, h) alanina cizer. `tiles`: dunya yonlerindeki dokular.
/// Gorunen yuzlerin ortasina yuzun adi yazilir (sablondaki renkle).
pub fn draw_block(x: f32, y: f32, w: f32, h: f32, orbit: &Orbit, tiles: &[Texture2D; DIR_COUNT], labels: bool) {
    let tw = (w * SUPERSAMPLE).round().clamp(16.0, 2048.0) as u32;
    let th = (h * SUPERSAMPLE).round().clamp(16.0, 2048.0) as u32;
    let rt = target(tw, th);
    let camera = orbit.camera(tw as f32 / th as f32, Some(rt.clone()));
    set_camera(&camera);
    clear_background(theme::tone(Color::new(0.0, 0.0, 0.0, 0.0)));
    // Kup yuzlerinin sirasi: +X, -X, ust, alt, +Z, -Z
    let faces = [&tiles[2], &tiles[3], &tiles[0], &tiles[1], &tiles[4], &tiles[5]];
    crate::character::draw_block_cube_faces(Vec3::ZERO, Vec3::ONE, faces, WHITE);
    // Tamamen saydam yuz de blogun sinirini gostersin
    draw_cube_wires(Vec3::ZERO, Vec3::splat(1.004), theme::tone(Color::new(1.0, 0.9, 0.6, 0.35)));
    set_default_camera();
    draw_texture_ex(
        &rt.texture,
        x,
        y,
        WHITE,
        DrawTextureParams { dest_size: Some(vec2(w, h)), flip_y: true, ..Default::default() },
    );
    if !labels {
        return;
    }
    let m = orbit.camera(w / h, None).matrix();
    let eye = orbit.eye();
    for dir in 0..DIR_COUNT {
        let n = dir_normal(dir);
        let center = n * 0.5;
        // Arkaya bakan yuzun adi yazilmaz
        let facing = n.dot((eye - center).normalize_or_zero());
        if facing < 0.25 {
            continue;
        }
        let clip = m * center.extend(1.0);
        if clip.w <= 1e-4 {
            continue;
        }
        let ndc = clip.truncate() / clip.w;
        let sx = x + (ndc.x * 0.5 + 0.5) * w;
        let sy = y + (0.5 - ndc.y * 0.5) * h;
        let face = face_for_dir(dir);
        let k = face_key_color(face);
        let label = face_label(face);
        let size = 18.0;
        let tw = theme::text_width(label, size);
        let a = ((facing - 0.25) / 0.35).clamp(0.0, 1.0);
        draw_rectangle(sx - tw / 2.0 - 5.0, sy - 12.0, tw + 10.0, 20.0, theme::tone(Color::new(0.0, 0.0, 0.0, 0.55 * a)));
        draw_rectangle_lines(sx - tw / 2.0 - 5.0, sy - 12.0, tw + 10.0, 20.0, 2.0, Color::from_rgba(k[0], k[1], k[2], (255.0 * a) as u8));
        theme::text(label, sx - tw / 2.0, sy + 4.0, size, Color::new(1.0, 1.0, 1.0, a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn orbit_sees_the_expected_faces() {
        // Baslangic: kamera +Z (ON), +X (SAG) ve +Y (UST) tarafinda
        let o = Orbit::default();
        let e = o.eye();
        assert!(e.x > 0.0 && e.y > 0.0 && e.z > 0.0, "{e:?}");
        // yaw 0, pitch 0: tam ON yuzun karsisi
        let front = Orbit { yaw: 0.0, pitch: 0.0, dist: 3.0 };
        assert!(close(front.eye(), vec3(0.0, 0.0, 3.0)));
        assert!(close(front.up(), Vec3::Y));
        // Ustten bakis: up yonu takilmadan doner (tam tur mumkun)
        let top = Orbit { yaw: 0.0, pitch: PI / 2.0, dist: 3.0 };
        assert!(close(top.eye(), vec3(0.0, 3.0, 0.0)));
        assert!(close(top.up(), vec3(0.0, 0.0, -1.0)));
        // Yan: SAG (+X) yuz
        let right = Orbit { yaw: PI / 2.0, pitch: 0.0, dist: 3.0 };
        assert!(close(right.eye(), vec3(3.0, 0.0, 0.0)));
    }

    #[test]
    fn dragging_wraps_full_circle() {
        let mut o = Orbit { yaw: 0.0, pitch: 0.0, dist: 3.0 };
        // Asagi cekmek yukari cikarir (ust yuz gorunur)
        o.drag(vec2(0.0, 10.0));
        assert!(o.pitch > 0.0 && o.eye().y > 0.0);
        // Cok uzun surukleme: aci sinirli kalir ama kesilmez (tam tur)
        for _ in 0..1000 {
            o.drag(vec2(37.0, 53.0));
            assert!(o.yaw > -PI - 1e-4 && o.yaw <= PI + 1e-4);
            assert!(o.pitch > -PI - 1e-4 && o.pitch <= PI + 1e-4);
        }
        let mut z = Orbit::default();
        for _ in 0..100 {
            z.zoom(1.0);
        }
        assert!((z.dist - MIN_DIST).abs() < 1e-4);
        for _ in 0..100 {
            z.zoom(-1.0);
        }
        assert!((z.dist - MAX_DIST).abs() < 1e-4);
    }

    #[test]
    fn normals_match_world_directions() {
        // Mesh yon sirasi: 0 ust, 1 alt, 2 +X, 3 -X, 4 +Z, 5 -Z
        use crate::resource_packs::block_net::NetFace;
        assert_eq!(face_for_dir(4), NetFace::Front);
        assert_eq!(dir_normal(4), Vec3::Z);
        assert_eq!(face_for_dir(2), NetFace::Right);
        assert_eq!(dir_normal(2), Vec3::X);
        assert_eq!(dir_normal(0), Vec3::Y);
    }
}
