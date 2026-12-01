//! Engine'in 3B onizlemeleri: fareyle dondurulen kamera ve derinlikli render
//! hedefi (bkz. editor/preview.rs). Her onizlemenin kendi hedefi (yuva) var.
use super::kit::Input;
use crate::ui::hit;
use macroquad::prelude::*;

const DRAG_SPEED: f32 = 0.01;
const PITCH_LIMIT: f32 = 1.45;
const FOV_DEG: f32 = 40.0;
const Z_NEAR: f32 = 0.05;
const Z_FAR: f32 = 400.0;

/// Hedef nokta etrafinda donen kamera
#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: Vec3,
    pub min_dist: f32,
    pub max_dist: f32,
    drag: Option<Vec2>,
}

impl Orbit {
    pub fn new(dist: f32, target: Vec3) -> Orbit {
        Orbit { yaw: 0.65, pitch: 0.42, dist, target, min_dist: 1.0, max_dist: 80.0, drag: None }
    }

    /// yaw 0, pitch 0: kamera +Z'de (canlinin onunde)
    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + vec3(cp * sy, sp, cp * cy) * self.dist
    }

    /// Surukleme ve tekerlek (alanin icindeyse)
    pub fn handle(&mut self, r: Rect, input: &Input) {
        let over = hit(input.mouse, r.x, r.y, r.w, r.h);
        if over && input.clicked {
            self.drag = Some(input.mouse);
        }
        if !is_mouse_button_down(MouseButton::Left) {
            self.drag = None;
        }
        if let Some(last) = self.drag {
            let d = input.mouse - last;
            self.yaw -= d.x * DRAG_SPEED;
            self.pitch = (self.pitch + d.y * DRAG_SPEED).clamp(-PITCH_LIMIT, PITCH_LIMIT);
            self.drag = Some(input.mouse);
        }
        if over && input.wheel != 0.0 {
            let k = if input.wheel > 0.0 { 0.88 } else { 1.0 / 0.88 };
            self.dist = (self.dist * k).clamp(self.min_dist, self.max_dist);
        }
    }

    /// Izdusum x gorus matrisi (Camera3D::matrix ile ayni; baglamsiz hesaplanir)
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_gl(FOV_DEG.to_radians(), aspect, Z_NEAR, Z_FAR) * Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    pub fn camera(&self, aspect: f32, target: Option<RenderTarget>) -> Camera3D {
        Camera3D {
            position: self.eye(),
            target: self.target,
            up: Vec3::Y,
            fovy: FOV_DEG.to_radians(),
            aspect: Some(aspect),
            render_target: target,
            z_near: Z_NEAR,
            z_far: Z_FAR,
            ..Default::default()
        }
    }
}

thread_local! {
    /// Yuva basina render hedefi; boyut degisince yenisi olusur. Kapanista
    /// macroquad baglami yokken Drop calismasin diye ManuallyDrop.
    static TARGETS: std::cell::RefCell<std::mem::ManuallyDrop<Vec<Option<(RenderTarget, (u32, u32))>>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(Vec::new())) };
}

fn target(slot: usize, w: u32, h: u32) -> RenderTarget {
    TARGETS.with(|cell| {
        let mut v = cell.borrow_mut();
        if v.len() <= slot {
            v.resize_with(slot + 1, || None);
        }
        match &v[slot] {
            Some((rt, size)) if *size == (w, h) => rt.clone(),
            _ => {
                let rt = render_target_ex(w, h, RenderTargetParams { sample_count: 1, depth: true });
                rt.texture.set_filter(FilterMode::Linear);
                v[slot] = Some((rt.clone(), (w, h)));
                rt
            }
        }
    })
}

/// `draw` sahnesini `r` alanina cizer. Donus: ekran izdusumu matrisi
/// (etiketler icin, bkz. `project`).
pub fn render(slot: usize, r: Rect, orbit: &Orbit, background: Color, draw: impl FnOnce()) -> Mat4 {
    let tw = r.w.round().clamp(16.0, 2048.0) as u32;
    let th = r.h.round().clamp(16.0, 2048.0) as u32;
    let rt = target(slot, tw, th);
    let aspect = tw as f32 / th as f32;
    set_camera(&orbit.camera(aspect, Some(rt.clone())));
    clear_background(background);
    draw();
    set_default_camera();
    draw_texture_ex(
        &rt.texture,
        r.x,
        r.y,
        WHITE,
        DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), flip_y: true, ..Default::default() },
    );
    orbit.matrix(aspect)
}

/// 3B noktanin `r` alanindaki ekran yeri (kameranin arkasindaysa None)
pub fn project(m: &Mat4, p: Vec3, r: Rect) -> Option<Vec2> {
    let clip = *m * p.extend(1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    Some(vec2(r.x + (ndc.x * 0.5 + 0.5) * r.w, r.y + (0.5 - ndc.y * 0.5) * r.h))
}

/// Yer izgarasi (y = 0, blok cizgileri)
pub fn ground_grid(half: i32) {
    let c = crate::theme::tone(Color::new(1.0, 0.85, 0.6, 0.16));
    let h = half as f32;
    for i in -half..=half {
        let f = i as f32;
        let col = if i == 0 { crate::theme::tone(Color::new(1.0, 0.85, 0.6, 0.35)) } else { c };
        draw_line_3d(vec3(f, 0.0, -h), vec3(f, 0.0, h), col);
        draw_line_3d(vec3(-h, 0.0, f), vec3(h, 0.0, f), col);
    }
}

/// Yere paralel ok (from -> to)
pub fn arrow(from: Vec3, to: Vec3, color: Color) {
    draw_line_3d(from, to, color);
    let d = (to - from).normalize_or_zero();
    let side = d.cross(Vec3::Y).normalize_or_zero() * 0.18;
    let back = to - d * 0.28;
    draw_line_3d(to, back + side, color);
    draw_line_3d(to, back - side, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_front_view_and_projection() {
        let mut o = Orbit::new(5.0, Vec3::ZERO);
        o.yaw = 0.0;
        o.pitch = 0.0;
        assert!((o.eye() - vec3(0.0, 0.0, 5.0)).length() < 1e-4);
        let m = o.matrix(2.0);
        let r = Rect::new(100.0, 50.0, 400.0, 200.0);
        // Hedef nokta alanin ortasina duser
        let c = project(&m, Vec3::ZERO, r).unwrap();
        assert!((c - vec2(300.0, 150.0)).length() < 0.5, "{c:?}");
        // Yukaridaki nokta ekranda yukarida
        assert!(project(&m, vec3(0.0, 1.0, 0.0), r).unwrap().y < c.y);
        // Kameranin arkasi
        assert!(project(&m, vec3(0.0, 0.0, 10.0), r).is_none());
    }
}
