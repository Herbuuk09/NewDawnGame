//! Yeni dunyanin acilisi: karanlikta soldan saga beliren yazilar, sonra
//! oyuncunun yerde uyanmasi (goz kapaklari, dogrulup ayaga kalkma).
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use std::cell::RefCell;

/// Acilis yazisi: paragraflar > satirlar. Yildiz arasi (*...*) altin rengi yazilir.
const STORY: &[&[&str]] = &[
    &["*Güneş battı* ve uzun süre geri dönmedi."],
    &["Karanlık, yolları ve isimleri birer birer sildi.", "Geriye yalnızca *sessizlik* kaldı."],
    &["Ama bu sabah, *ufukta bir ışık* belirdi."],
    &["Gözlerini aç. *Yeni bir şafak* seni bekliyor..."],
];

pub const SWOOSH: &[u8] = include_bytes!("../assets/sounds/yazi.wav");

const BACKGROUND: Color = Color::new(0.102, 0.082, 0.075, 1.0);
const PLAIN: Color = Color::new(0.90, 0.85, 0.73, 1.0);
const BRIGHT: Color = Color::new(1.0, 0.83, 0.42, 1.0);

/// Ilk yazidan onceki karanlik (sn)
const LEAD_IN: f32 = 1.0;
const LINE_GAP: f32 = 0.3;
const PARAGRAPH_GAP: f32 = 0.8;
/// Son yazidan sonra okuma payi, sonra yazilarin sonmesi
const HOLD: f32 = 2.2;
const FADE_OUT: f32 = 1.4;

/// Bir satirin zamani ve yeri
struct Line {
    /// (yazi, parlak mi)
    spans: Vec<(String, bool)>,
    start: f32,
    secs: f32,
    /// Ustten satir sayisi (paragraf arasi 0.6 satir)
    row: f32,
}

fn spans(line: &str) -> Vec<(String, bool)> {
    line.split('*').enumerate().filter(|(_, s)| !s.is_empty()).map(|(i, s)| (s.to_string(), i % 2 == 1)).collect()
}

fn lines() -> Vec<Line> {
    let (mut t, mut row, mut out) = (LEAD_IN, 0.0, Vec::new());
    for paragraph in STORY {
        for text in *paragraph {
            let secs = (text.chars().count() as f32 * 0.06).clamp(1.8, 3.0);
            out.push(Line { spans: spans(text), start: t, secs, row });
            t += secs + LINE_GAP;
            row += 1.0;
        }
        t += PARAGRAPH_GAP - LINE_GAP;
        row += 0.6;
    }
    out
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Buyume belirmeden bu kat uzun surer: harf gorunurken de buyusun
const GROWTH: f32 = 1.6;

/// Harfin boyu; `shown`: 0 belirmeye basliyor, 1 tam gorunur
fn letter_scale(shown: f32) -> f32 {
    0.6 + 0.4 * smooth(shown / GROWTH)
}

/// (zaman, deger) noktalari arasinda yumusak gecis
fn track(keys: &[(f32, f32)], t: f32) -> f32 {
    if t <= keys[0].0 {
        return keys[0].1;
    }
    for k in keys.windows(2) {
        if t < k[1].0 {
            return k[0].1 + (k[1].1 - k[0].1) * smooth((t - k[0].0) / (k[1].0 - k[0].0));
        }
    }
    keys[keys.len() - 1].1
}

/// Uyanirken bir an: goz ve kapaklar
#[derive(Clone, Copy, Debug)]
pub struct Waking {
    /// Gozun ayaktan yuksekligi (blok)
    pub height: f32,
    /// Bas geride (yatarken), blok
    pub back: f32,
    /// Bakisa eklenen acilar (radyan)
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
    /// Goz acikligi: 0 kapali, 1 acik
    pub open: f32,
    /// Bulaniklik (ekran yuksekligine oranla)
    pub blur: f32,
    /// El ekranin ne kadar altinda
    pub hand_drop: f32,
}

pub const WAKE_SECS: f32 = 10.2;
/// El bu andan sonra gorunur
const HAND_AT: f32 = 9.2;

pub fn waking(t: f32, standing: f32) -> Waking {
    // Iki yarim acilis, sonra iki hizli kirpma; dogrulunca bir kez daha
    let open = track(
        &[
            (0.5, 0.0), (1.6, 0.26), (2.1, 0.22), (2.45, 0.0), (2.8, 0.0), (3.7, 0.55), (4.1, 0.55), (4.3, 0.0), (4.4, 0.0),
            (4.8, 0.85), (5.2, 0.85), (5.32, 0.0), (5.38, 0.0), (5.6, 1.0), (7.9, 1.0), (8.0, 0.0), (8.04, 0.0), (8.2, 1.0),
        ],
        t,
    );
    let rad = |keys: &[(f32, f32)]| track(keys, t).to_radians();
    Waking {
        height: track(&[(5.8, 0.28), (7.3, 0.85), (8.3, 0.80), (9.9, standing)], t),
        back: track(&[(5.8, 0.55), (7.3, 0.1), (9.9, 0.0)], t),
        pitch: rad(&[(0.0, 42.0), (3.0, 38.0), (5.8, 36.0), (7.2, -6.0), (8.3, -10.0), (9.9, 0.0)]),
        yaw: rad(&[(2.8, -5.0), (5.8, 4.0), (6.9, 0.0), (7.7, -13.0), (8.5, 9.0), (9.9, 0.0)]),
        roll: rad(&[(0.0, 16.0), (4.5, 11.0), (5.8, 11.0), (7.3, -3.0), (9.9, 0.0)]),
        open,
        blur: track(&[(0.0, 0.020), (2.6, 0.018), (4.2, 0.011), (5.3, 0.006), (7.2, 0.0)], t),
        hand_drop: track(&[(HAND_AT, 0.7), (WAKE_SECS, 0.0)], t),
    }
}

impl Waking {
    pub fn hand_visible(&self) -> bool {
        self.hand_drop < 0.7
    }

    /// Goz kapaklari: ustten ve alttan inen, kenari yumusak siyah kavisler
    pub fn draw_eyelids(&self) {
        if self.open >= 1.0 {
            return;
        }
        const COLUMNS: usize = 32;
        let (w, h) = (screen_width(), screen_height());
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
        for side in [-1.0, 1.0] {
            let base = mesh.vertices.len() as u16;
            for i in 0..=COLUMNS {
                let x = i as f32 / COLUMNS as f32;
                let gap = lid_gap(self.open, x * 2.0 - 1.0);
                for y in [1.0, (gap + LID_SOFT).clamp(0.0, 1.0), gap.clamp(0.0, 1.0)] {
                    let alpha = ((y - gap) / LID_SOFT).clamp(0.0, 1.0);
                    let at = vec3(x * w, (0.5 + side * y * 0.5) * h, 0.0);
                    mesh.vertices.push(Vertex::new2(at, Vec2::ZERO, Color::new(0.0, 0.0, 0.0, alpha)));
                }
                if i < COLUMNS {
                    let v = base + i as u16 * 3;
                    for r in [v, v + 1] {
                        mesh.indices.extend([r, r + 1, r + 3, r + 1, r + 4, r + 3]);
                    }
                }
            }
        }
        draw_mesh(&mesh);
    }
}

/// Kapak kenarinin yumusakligi (yarim ekran = 1)
const LID_SOFT: f32 = 0.22;

/// Ekranin ortasindan kapaga uzaklik (yarim ekran = 1); `x`: -1 sol, 1 sag
fn lid_gap(open: f32, x: f32) -> f32 {
    open * (1.65 + LID_SOFT) - LID_SOFT - 0.5 * x * x
}

pub struct Intro {
    lines: Vec<Line>,
    t: f32,
    /// Yazilarin sonmeye basladigi an
    leave_at: f32,
    /// Sesi baslayan satir sayisi
    sounded: usize,
    sound: Option<crate::sound::Player>,
}

impl Intro {
    pub fn new() -> Intro {
        let sound = crate::sound::Player::open(&[SWOOSH]).map_err(|e| eprintln!("Acilis sesi calinamadi: {e}")).ok();
        Intro::with_sound(sound)
    }

    fn with_sound(sound: Option<crate::sound::Player>) -> Intro {
        let lines = lines();
        let leave_at = lines.last().map_or(0.0, |l| l.start + l.secs) + HOLD;
        Intro { lines, t: 0.0, leave_at, sounded: 0, sound }
    }

    /// Bir kare ilerler; `false`: acilis bitti
    pub fn update(&mut self, dt: f32) -> bool {
        // Yukleme takilmasi yaziyi atlatmasin
        self.t += dt.min(0.05);
        while self.t < self.leave_at && self.lines.get(self.sounded).is_some_and(|l| self.t >= l.start) {
            if let Some(s) = &self.sound {
                // Her satirda biraz farkli: ayni ses tekrarlaniyor gibi olmasin
                let speed = [1.0, 0.94, 1.05, 0.97][self.sounded % 4];
                s.play(0, 0.5, speed, crate::sound::Pan::Sweep);
            }
            self.sounded += 1;
        }
        self.t < self.leave_at + FADE_OUT + WAKE_SECS
    }

    /// Yazilar gecilir; uyanirken basilirsa acilis biter
    pub fn skip(&mut self) {
        if self.t < self.leave_at {
            self.leave_at = self.t;
            if let Some(s) = &self.sound {
                s.fade_out();
            }
        } else if self.wake_time().is_some() {
            self.t = f32::INFINITY;
        }
    }

    /// Uyanmanin kacinci saniyesi (yazilar surerken None)
    pub fn wake_time(&self) -> Option<f32> {
        let t = self.t - self.leave_at - FADE_OUT;
        (t >= 0.0).then_some(t)
    }

    /// Karanlik ve yazilar
    pub fn draw_story(&self) {
        let gone = smooth((self.t - self.leave_at) / FADE_OUT);
        let (w, h) = (screen_width(), screen_height());
        // Uyanirkenki goz kapagi siyah: renk oraya kayar
        let bg = Color::new(BACKGROUND.r * (1.0 - gone), BACKGROUND.g * (1.0 - gone), BACKGROUND.b * (1.0 - gone), 1.0);
        draw_rectangle(0.0, 0.0, w, h, bg);
        with_font(|font| {
            let width = |l: &Line, px: u16| l.spans.iter().map(|(s, _)| measure_text(s, font, px, 1.0).width).sum::<f32>();
            let widest = |px: u16| self.lines.iter().map(|l| width(l, px)).fold(1.0, f32::max);
            let mut px = (h * 0.062).max(12.0);
            // Dar pencerede yazi ekrana sigar
            px *= (w * 0.86 / widest(px as u16)).min(1.0);
            let px = px as u16;
            let (full, step) = (widest(px), px as f32 * 1.3);
            let rows = self.lines.last().map_or(0.0, |l| l.row);
            let left = ((w - full) / 2.0).round();
            let top = (h - rows * step) / 2.0 + px as f32 * 0.3;
            let soft = full * 0.24;
            let material = material();
            for l in &self.lines {
                let k = (self.t - l.start) / l.secs;
                if k <= 0.0 {
                    continue;
                }
                let y = (top + l.row * step).round();
                let front = left + (width(l, px) + soft * GROWTH) * k.min(1.0);
                if let Some(m) = &material {
                    m.set_uniform("Wipe", vec4(front, soft, y - px as f32 * 0.7, px as f32 * 0.9));
                    gl_use_material(m);
                }
                // Once golge, sonra parlak yazinin hafif isimasi, en ustte yazi
                let unit = px as f32 / 48.0;
                // Her harf kendi yerinde, belirdikce buyur
                let mut letters = Vec::new();
                let mut x = left;
                for (span, bright) in &l.spans {
                    for c in span.chars() {
                        let c = c.to_string();
                        let advance = measure_text(&c, font, px, 1.0).width;
                        let scale = letter_scale((front - x - advance * 0.5) / soft);
                        let at = vec2(x + advance * (1.0 - scale) * 0.5, y - px as f32 * 0.25 * (1.0 - scale));
                        letters.push((c, *bright, at, scale));
                        x += advance;
                    }
                }
                let layer = |offset: Vec2, tint: &dyn Fn(bool) -> Option<Color>| {
                    for (c, bright, at, scale) in &letters {
                        if let Some(mut color) = tint(*bright) {
                            color.a *= 1.0 - gone;
                            let params = TextParams { font, font_size: px, font_scale: *scale, color, ..Default::default() };
                            draw_text_ex(c, at.x + offset.x, at.y + offset.y, params);
                        }
                    }
                };
                for (dx, dy, a) in [(2.0, 3.0, 0.5), (1.0, 4.0, 0.25), (3.0, 5.0, 0.2), (0.0, 2.0, 0.25)] {
                    layer(vec2(dx, dy) * unit, &|_| Some(Color::new(0.0, 0.0, 0.0, a)));
                }
                for i in 0..12 {
                    let r = if i % 2 == 0 { 2.5 } else { 5.0 } * unit;
                    let a = i as f32 * std::f32::consts::TAU / 12.0;
                    layer(Vec2::from_angle(a) * r, &|bright| bright.then_some(Color { a: 0.035, ..BRIGHT }));
                }
                layer(Vec2::ZERO, &|bright| Some(if bright { BRIGHT } else { PLAIN }));
            }
            gl_use_default_material();
        });
    }
}

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying highp vec2 uv;
varying highp vec2 at;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
    at = position.xy;
    color = color0 / 255.0;
}"#;

// Wipe: x yazinin ulastigi yer, y gecisin genisligi, z satirin ustu, w boyu.
// Harfler asagi dogru biraz koyulasir.
const FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying highp vec2 at;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform vec4 Wipe;
void main() {
    float shown = smoothstep(0.0, 1.0, (Wipe.x - at.x) / Wipe.y);
    float down = clamp((at.y - Wipe.z) / Wipe.w, 0.0, 1.0);
    gl_FragColor = vec4(color.rgb * (1.0 - 0.26 * down), color.a * shown * texture2D(Texture, uv).a);
}"#;

thread_local! {
    static MATERIAL: RefCell<Option<Option<Material>>> = const { RefCell::new(None) };
    static FONT: RefCell<Option<Option<Font>>> = const { RefCell::new(None) };
}

fn material() -> Option<Material> {
    use miniquad::{BlendFactor, BlendState, BlendValue, Equation};
    MATERIAL.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| {
                load_material(
                    ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
                    MaterialParams {
                        uniforms: vec![UniformDesc::new("Wipe", UniformType::Float4)],
                        pipeline_params: PipelineParams {
                            color_blend: Some(BlendState::new(
                                Equation::Add,
                                BlendFactor::Value(BlendValue::SourceAlpha),
                                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                            )),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
                .map_err(|e| eprintln!("Acilis yazisi shader'i derlenemedi: {e:?}"))
                .ok()
            })
            .clone()
    })
}

/// Tirnakli kitap yazisi: Windows'un kendi fontu, yoksa oyunun fontu
fn with_font(f: impl FnOnce(Option<&Font>)) {
    FONT.with(|slot| {
        let mut slot = slot.borrow_mut();
        let font = slot.get_or_insert_with(|| {
            let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
            let system = ["times.ttf", "georgia.ttf"].iter().find_map(|n| load_ttf_font_from_bytes(&std::fs::read(dir.join(n)).ok()?).ok());
            let mut font = system.or_else(|| load_ttf_font_from_bytes(crate::theme::UI_FONT_TTF).ok())?;
            font.set_filter(FilterMode::Linear);
            Some(font)
        });
        f(font.as_ref());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_come_one_after_another() {
        let l = lines();
        assert_eq!(l.len(), STORY.iter().map(|p| p.len()).sum::<usize>());
        for p in l.windows(2) {
            assert!(p[1].start >= p[0].start + p[0].secs && p[1].row >= p[0].row + 1.0);
        }
        assert_eq!(spans("a *b* c"), [("a ".into(), false), ("b".into(), true), (" c".into(), false)]);
        assert!(STORY.iter().flat_map(|p| p.iter()).all(|s| s.matches('*').count() % 2 == 0));
    }

    #[test]
    fn wakes_with_closed_eyes_and_ends_standing() {
        let a = waking(0.0, 1.62);
        assert!(a.open == 0.0 && a.height < 0.4 && !a.hand_visible());
        let b = waking(WAKE_SECS, 1.62);
        assert!(b.open == 1.0 && b.height == 1.62 && b.blur == 0.0 && b.hand_drop == 0.0);
        assert!(b.pitch == 0.0 && b.yaw == 0.0 && b.roll == 0.0 && b.back == 0.0);
        // Kapaliyken orta bile kapali, acikken kose bile acik
        assert!(lid_gap(0.0, 0.0) + LID_SOFT <= 0.0 && lid_gap(1.0, 1.0) >= 1.0);
        // En az uc kez kirpar
        let shut = |i: i32| waking(i as f32 * 0.01, 1.62).open < 0.02;
        assert!((1..1020).filter(|i| shut(*i) && !shut(i - 1)).count() >= 3);
    }

    #[test]
    fn letters_grow_to_full_size() {
        assert!(letter_scale(-1.0) < 0.75 && letter_scale(GROWTH) == 1.0);
        assert!((1..=170).all(|i| (0.0..0.01).contains(&(letter_scale(i as f32 * 0.01) - letter_scale((i - 1) as f32 * 0.01)))));
    }

    #[test]
    fn skipping_goes_to_waking_then_ends() {
        let mut i = Intro::with_sound(None);
        while i.t < 3.0 {
            assert!(i.update(0.016));
        }
        i.skip();
        assert!(i.wake_time().is_none());
        while i.wake_time().is_none() {
            assert!(i.update(0.016));
        }
        i.skip();
        assert!(!i.update(0.016));
    }
}
