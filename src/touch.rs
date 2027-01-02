//! Dokunmatik kontroller: solda yurume cubugu, sagda bakis ve dugmeler.
//! Parmaklar klavye ve fare girdisine cevrilir; oyun kodu girdiyi buradaki
//! `is_key_down`, `is_mouse_button_down`... ile okur. Menulerde macroquad
//! parmagi sol tik sayar, burada yalnizca kaydirma tekerlege cevrilir.
use crate::settings::Settings;
use crate::ui;
use macroquad::prelude as mq;
use macroquad::prelude::*;
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Jump,
    Crouch,
    Break,
    Place,
    Use,
    Bag,
    Pause,
}

const PLAY: [Button; 7] = [Button::Jump, Button::Crouch, Button::Break, Button::Place, Button::Use, Button::Bag, Button::Pause];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Stick,
    Look,
    Button(Button),
    /// Menude surukleme ya da hizli erisim yuvasi
    Other,
}

struct Finger {
    id: u64,
    role: Role,
    from: Vec2,
    at: Vec2,
}

#[derive(Default)]
struct Pad {
    playing: bool,
    /// Acik bir oyun penceresi var: kapatma dugmesi cizilir
    closable: bool,
    fingers: Vec<Finger>,
    keys: Vec<KeyCode>,
    keys_before: Vec<KeyCode>,
    /// Sol ve sag tik
    mouse: [bool; 2],
    mouse_before: [bool; 2],
    look: Vec2,
    wheel: f32,
    /// Egilme dugmesi basili kalir
    crouch: bool,
    slot: Option<usize>,
}

thread_local! {
    static PAD: RefCell<Pad> = RefCell::new(Pad::default());
}

/// Dokunmatik cihaz mi (bilgisayarda yalniz goruntu denemesi icin acilir)
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| cfg!(target_os = "android") || std::env::var_os("NEW_DAWN_TOUCH").is_some())
}

/// Dugme capi
fn unit(h: f32) -> f32 {
    h * 0.145
}

fn center(b: Button, w: f32, h: f32) -> Vec2 {
    let u = unit(h);
    let right = |x: f32, y: f32| vec2(w - x * u, h - y * u);
    match b {
        Button::Jump => right(0.85, 0.85),
        Button::Crouch => right(2.05, 0.85),
        Button::Break => right(0.85, 2.1),
        Button::Place => right(2.05, 2.1),
        Button::Use => right(0.85, 3.35),
        Button::Bag => right(2.05, 3.35),
        Button::Pause => vec2(0.85 * u, 0.7 * u),
    }
}

fn button_at(list: &[Button], p: Vec2, w: f32, h: f32) -> Option<Button> {
    list.iter().copied().find(|b| center(*b, w, h).distance(p) < unit(h) * 0.58)
}

/// Cubugun yonune gore basili tuslar: (ileri, geri, sol, sag, kosma)
fn stick(d: Vec2) -> [bool; 5] {
    if d.length() < 0.2 {
        return [false; 5];
    }
    let n = d.normalize();
    [n.y < -0.38, n.y > 0.38, n.x < -0.38, n.x > 0.38, n.y < -0.8 && d.length() > 1.0]
}

impl Pad {
    fn start(&mut self, id: u64, at: Vec2, w: f32, h: f32) {
        let role = if !self.playing {
            if self.closable && button_at(&[Button::Pause], at, w, h).is_some() {
                Role::Button(Button::Pause)
            } else {
                Role::Other
            }
        } else if let Some(b) = button_at(&PLAY, at, w, h) {
            if b == Button::Crouch {
                self.crouch = !self.crouch;
            }
            Role::Button(b)
        } else if let Some(slot) = ui::hotbar_slot_at(at, w, h) {
            self.slot = Some(slot);
            Role::Other
        } else if at.x < w * 0.4 {
            Role::Stick
        } else {
            Role::Look
        };
        self.fingers.push(Finger { id, role, from: at, at });
    }

    fn moved(&mut self, id: u64, at: Vec2, h: f32) {
        let Some(f) = self.fingers.iter_mut().find(|f| f.id == id) else {
            return;
        };
        let d = at - f.at;
        f.at = at;
        match f.role {
            // Kirarken ve koyarken de ayni parmakla bakilir
            Role::Look | Role::Button(Button::Break | Button::Place) => self.look += d * (1300.0 / h),
            Role::Other if !self.playing => {
                // Bir adim kaydirma: ekranin yirmide biri
                let step = h * 0.05;
                let steps = ((at.y - f.from.y) / step).trunc();
                if steps != 0.0 {
                    f.from.y += steps * step;
                    self.wheel = steps;
                }
            }
            _ => {}
        }
    }

    /// Parmaklarin su anki yerinden basili tuslar
    fn press(&mut self, s: &Settings, h: f32) {
        self.keys.clear();
        self.mouse = [false; 2];
        for f in &self.fingers {
            match f.role {
                Role::Stick => {
                    let keys = [s.forward, s.backward, s.left, s.right, s.sprint];
                    let held = stick((f.at - f.from) / unit(h));
                    self.keys.extend(keys.into_iter().zip(held).filter_map(|(k, on)| on.then_some(k)));
                }
                Role::Button(Button::Jump) => self.keys.push(s.jump),
                Role::Button(Button::Use) => self.keys.push(s.interact),
                Role::Button(Button::Bag) => self.keys.push(KeyCode::Tab),
                Role::Button(Button::Pause) => self.keys.push(KeyCode::Escape),
                Role::Button(Button::Break) => self.mouse[0] = true,
                Role::Button(Button::Place) => self.mouse[1] = true,
                Role::Button(Button::Crouch) | Role::Look | Role::Other => {}
            }
        }
        if self.crouch && self.playing {
            self.keys.push(s.crouch);
        }
    }
}

/// Karenin basinda, girdi okunmadan once. `playing`: parmaklar oyunu yonetir
/// (menu, envanter, harita kapali); `closable`: oyunda acik bir pencere var.
pub fn frame(playing: bool, closable: bool, s: &Settings) {
    if !on() {
        return;
    }
    let (w, h) = (screen_width(), screen_height());
    PAD.with_borrow_mut(|p| {
        if p.playing != playing {
            // Pencere acilip kapaninca eski parmaklar bir sey yapmasin
            p.fingers.iter_mut().for_each(|f| f.role = Role::Other);
            p.crouch = false;
        }
        (p.playing, p.closable) = (playing, closable);
        p.keys_before = std::mem::take(&mut p.keys);
        p.mouse_before = p.mouse;
        (p.look, p.wheel, p.slot) = (Vec2::ZERO, 0.0, None);
        let touches = touches();
        p.fingers.retain(|f| touches.iter().any(|t| t.id == f.id && t.phase != TouchPhase::Started));
        for t in &touches {
            if p.fingers.iter().any(|f| f.id == t.id) {
                p.moved(t.id, t.position, h);
            } else if t.phase != TouchPhase::Cancelled {
                p.start(t.id, t.position, w, h);
            }
        }
        p.press(s, h);
        // Bu karede kalkan parmak basilmis sayilir, sonraki karede birakilir
        p.fingers.retain(|f| touches.iter().any(|t| t.id == f.id && !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled)));
    });
}

pub fn is_key_down(k: KeyCode) -> bool {
    mq::is_key_down(k) || PAD.with_borrow(|p| p.keys.contains(&k))
}

pub fn is_key_pressed(k: KeyCode) -> bool {
    mq::is_key_pressed(k) || PAD.with_borrow(|p| p.keys.contains(&k) && !p.keys_before.contains(&k))
}

fn pad_button(b: MouseButton) -> Option<(bool, bool)> {
    PAD.with_borrow(|p| {
        let i = match b {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            _ => return None,
        };
        p.playing.then(|| (p.mouse[i], p.mouse_before[i]))
    })
}

/// Oynarken yalnizca dugmeler tik sayilir: macroquad'in sol tigi her parmaktir
pub fn is_mouse_button_down(b: MouseButton) -> bool {
    pad_button(b).map_or_else(|| mq::is_mouse_button_down(b), |(now, _)| now)
}

pub fn is_mouse_button_pressed(b: MouseButton) -> bool {
    pad_button(b).map_or_else(|| mq::is_mouse_button_pressed(b), |(now, before)| now && !before)
}

pub fn mouse_wheel() -> (f32, f32) {
    let (x, y) = mq::mouse_wheel();
    (x, y + PAD.with_borrow(|p| p.wheel))
}

/// Bu karede bakisi donduren surukleme
pub fn look() -> Vec2 {
    PAD.with_borrow(|p| p.look)
}

/// Bu karede dokunulan hizli erisim yuvasi
pub fn tapped_slot() -> Option<usize> {
    PAD.with_borrow(|p| p.slot)
}

/// Cubugu ve dugmeleri cizer (gostergenin ustune)
pub fn draw() {
    if !on() {
        return;
    }
    let (w, h) = (screen_width(), screen_height());
    PAD.with_borrow(|p| {
        if p.playing {
            let u = unit(h);
            let finger = p.fingers.iter().find(|f| f.role == Role::Stick);
            let base = finger.map_or(vec2(1.5 * u, h - 1.5 * u), |f| f.from);
            let knob = finger.map_or(Vec2::ZERO, |f| (f.at - f.from).clamp_length_max(u));
            draw_circle(base.x, base.y, u, Color::new(0.0, 0.0, 0.0, 0.18));
            draw_circle_lines(base.x, base.y, u, h * 0.004, Color::new(1.0, 1.0, 1.0, 0.35));
            draw_circle(base.x + knob.x, base.y + knob.y, u * 0.42, Color::new(1.0, 1.0, 1.0, 0.4));
            for b in PLAY {
                let held = p.fingers.iter().any(|f| f.role == Role::Button(b)) || (b == Button::Crouch && p.crouch);
                draw_button(b, held, w, h);
            }
        } else if p.closable {
            let (c, r) = (center(Button::Pause, w, h), unit(h) * 0.2);
            plate(c, unit(h) * 0.5, false);
            draw_line(c.x - r, c.y - r, c.x + r, c.y + r, r * 0.35, INK);
            draw_line(c.x - r, c.y + r, c.x + r, c.y - r, r * 0.35, INK);
        }
    });
}

const INK: Color = Color::new(1.0, 1.0, 1.0, 0.85);

fn plate(c: Vec2, r: f32, held: bool) {
    draw_circle(c.x, c.y, r, if held { Color::new(1.0, 1.0, 1.0, 0.35) } else { Color::new(0.0, 0.0, 0.0, 0.3) });
    draw_circle_lines(c.x, c.y, r, r * 0.06, Color::new(1.0, 1.0, 1.0, 0.45));
}

fn draw_button(b: Button, held: bool, w: f32, h: f32) {
    let (c, r) = (center(b, w, h), unit(h) * 0.5);
    plate(c, r, held);
    let at = |x: f32, y: f32| c + vec2(x, y) * r;
    let line = |a: Vec2, b: Vec2, t: f32| draw_line(a.x, a.y, b.x, b.y, t * r, INK);
    let arrow = |s: f32| {
        draw_triangle(at(0.0, -0.45 * s), at(-0.42, 0.05 * s), at(0.42, 0.05 * s), INK);
        line(at(0.0, 0.0), at(0.0, 0.42 * s), 0.26);
    };
    let bx = |x: f32, y: f32, s: f32| {
        let p = at(x, y);
        (p.x, p.y, s * r)
    };
    match b {
        Button::Jump => arrow(1.0),
        Button::Crouch => arrow(-1.0),
        // Kazma
        Button::Break => {
            line(at(-0.35, 0.45), at(0.22, -0.22), 0.15);
            line(at(-0.25, -0.42), at(0.2, -0.3), 0.17);
            line(at(0.2, -0.3), at(0.45, 0.2), 0.17);
        }
        // Konan blok
        Button::Place => {
            let (x, y, s) = bx(-0.3, -0.3, 0.6);
            draw_rectangle(x, y, s, s, INK);
        }
        // Acilan kapi
        Button::Use => {
            let (x, y, s) = bx(-0.25, -0.42, 0.5);
            draw_rectangle_lines(x, y, s, s * 1.68, 0.16 * r, INK);
            let k = at(0.1, 0.02);
            draw_circle(k.x, k.y, 0.07 * r, INK);
        }
        // Canta
        Button::Bag => {
            let (x, y, s) = bx(-0.36, -0.12, 0.72);
            draw_rectangle(x, y, s, s * 0.7, INK);
            let (x, y, s) = bx(-0.2, -0.38, 0.4);
            draw_rectangle_lines(x, y, s, s, 0.16 * r, INK);
        }
        Button::Pause => {
            line(at(-0.17, -0.32), at(-0.17, 0.32), 0.17);
            line(at(0.17, -0.32), at(0.17, 0.32), 0.17);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_points_to_keys() {
        assert_eq!(stick(Vec2::ZERO), [false; 5]);
        assert_eq!(stick(vec2(0.0, -0.5)), [true, false, false, false, false]);
        assert_eq!(stick(vec2(0.0, -1.2)), [true, false, false, false, true]);
        assert_eq!(stick(vec2(0.5, -0.5)), [true, false, false, true, false]);
        assert_eq!(stick(vec2(-0.6, 0.6)), [false, true, true, false, false]);
    }

    #[test]
    fn buttons_stay_apart_and_off_the_hotbar() {
        for (w, h) in [(2400.0, 1080.0), (1920.0, 1080.0), (2340.0, 1080.0), (1600.0, 720.0)] {
            for (i, a) in PLAY.iter().enumerate() {
                let c = center(*a, w, h);
                let r = unit(h) * 0.5;
                assert!(c.x > r && c.y > r && c.x < w - r && c.y < h - r, "{a:?} ekranda");
                assert!(PLAY[i + 1..].iter().all(|b| center(*b, w, h).distance(c) > 2.0 * r), "{a:?} ayri");
                assert!(ui::hotbar_slot_at(c, w, h).is_none(), "{a:?} yuvanin ustunde");
            }
        }
    }
}
