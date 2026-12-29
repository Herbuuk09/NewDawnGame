//! Dondurma (F12): oyun ve cizilecek yerlerin secimi oldugu anda kalir, kamera
//! serbest ucar. Gorus disinda ya da tepenin arkasinda oldugu icin cizilmeyen
//! chunk'lar, arka yuzler ve canlilar boylece disaridan bos gorunur.
use super::*;

/// Serbest kameranin hizi (blok / sn): yuruyerek ve kosma tusuyla
const SPEED: f32 = 14.0;
const FAST: f32 = 60.0;

/// Dondurulan andaki gorunum: cizilecek her sey buna gore secilir
#[derive(Clone, Copy)]
pub struct Seen {
    pub camera: Vec3,
    /// Mutlak konumlu kamera matrisi (gorus alani)
    pub view_proj: Mat4,
    pub chunk: (i32, i32),
    pub radius: i32,
}

#[derive(Clone, Copy)]
pub struct Freeze {
    pub seen: Seen,
    eye: Vec3,
    yaw: f32,
    pitch: f32,
}

impl Freeze {
    fn front(&self) -> Vec3 {
        vec3(self.yaw.cos() * self.pitch.cos(), self.pitch.sin(), self.yaw.sin() * self.pitch.cos())
    }

    fn look(&mut self, delta: Vec2) {
        self.yaw += delta.x * 0.003;
        self.pitch = (self.pitch - delta.y * 0.003).clamp(-1.5, 1.5);
    }

    /// Bakilan yone ucar; ziplama yukari, egilme asagi. Bloklar durdurmaz.
    fn fly(&mut self, input: &MoveInput, fast: bool, dt: f32) {
        let on = |a: bool, b: bool| a as i32 as f32 - b as i32 as f32;
        let right = vec3(-self.yaw.sin(), 0.0, self.yaw.cos());
        let way = self.front() * on(input.forward, input.backward) + right * on(input.right, input.left) + Vec3::Y * on(input.jump_down, input.crouch);
        self.eye += way.normalize_or_zero() * (if fast { FAST } else { SPEED } * dt);
    }
}

impl App {
    /// Bu karenin gorunumunden dondurur
    pub(super) fn freeze(&mut self, f: &Frame) {
        if self.game.freeze.is_some() || self.net.session.is_some() {
            return;
        }
        let to = (f.camera.target - f.camera.position).normalize_or(Vec3::X);
        self.game.freeze = Some(Freeze {
            seen: Seen { camera: f.camera.position, view_proj: self.gfx.view_proj, chunk: f.chunk, radius: f.radius },
            eye: f.camera.position,
            yaw: to.z.atan2(to.x),
            pitch: to.y.asin().clamp(-1.5, 1.5),
        });
        self.game.breaking = None;
        crate::clock::stop();
    }

    /// Donmus karede oyuncunun ve dunyanin yerine yalnizca kamera isler
    pub(super) fn fly_frozen(&mut self, f: &mut Frame) {
        let delta = self.look_delta(f);
        let g = &mut self.game;
        let Some(z) = g.freeze.as_mut() else {
            return;
        };
        if self.state == State::Playing && !(self.mouse_free || self.chat.open || g.map_open || g.admin_open) {
            if !std::mem::take(&mut self.skip_look) {
                z.look(delta);
            }
            z.fly(&MoveInput::read(&self.settings), is_key_down(self.settings.sprint), f.dt);
        }
        if self.bench.is_some() {
            // Olcum: donan gorus alanina arkadan, yukaridan bakilir
            let to = z.seen.view_proj.row(3).truncate();
            let back = vec3(to.x, 0.0, to.z).normalize_or(Vec3::X);
            z.eye = z.seen.camera - back * 70.0 + Vec3::Y * 90.0;
            (z.yaw, z.pitch) = (back.z.atan2(back.x), -0.65);
        }
        (f.eye, f.front) = (z.eye, z.front());
        f.camera = CameraSetup { draw_model: true, draw_hand: false, show_crosshair: false, ..CameraSetup::first_person(f.eye, f.front) };
        (f.chunk, f.radius) = (z.seen.chunk, z.seen.radius);
        f.held = g.inventory.selected_block(g.selected);
    }
}

impl Game {
    /// Donmayi cozer: oyun kaldigi yerden surer
    pub fn thaw(&mut self) {
        self.freeze = None;
        crate::clock::run();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_camera_moves_but_what_is_drawn_stays() {
        let seen = Seen { camera: vec3(1.0, 50.0, 2.0), view_proj: Mat4::IDENTITY, chunk: (0, 0), radius: 8 };
        let mut z = Freeze { seen, eye: seen.camera, yaw: 0.0, pitch: 0.0 };
        let input = MoveInput { forward: true, ..Default::default() };
        z.fly(&input, false, 1.0);
        assert!((z.eye - vec3(1.0 + SPEED, 50.0, 2.0)).length() < 1e-3, "{}", z.eye);
        // Sag: +x'e bakarken +z
        z.fly(&MoveInput { right: true, ..Default::default() }, true, 0.5);
        assert!((z.eye.z - 2.0 - FAST * 0.5).abs() < 1e-3);
        z.look(vec2(0.0, -10_000.0));
        assert!(z.pitch <= 1.5 && z.seen.camera == seen.camera);
    }
}
