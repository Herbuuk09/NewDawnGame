//! Engine sekmelerinin ortak parcalari: kare girdisi, sekmenin ana donguye
//! bildirdikleri (Out), surgu, kucuk pencere, yazi kutusu.
use super::changes::Category;
use crate::engine_link::Change;
use crate::theme::{self, Style};
use crate::ui::{hit, panel, UI_ACCENT, UI_MUTED};
use macroquad::prelude::*;

/// Bir karenin girdisi
pub struct Input {
    pub mouse: Vec2,
    pub clicked: bool,
    pub typed: Vec<char>,
    pub wheel: f32,
    pub dt: f32,
}

impl Input {
    /// Ust pencere acikken arkadaki sekme fareyi gormez
    pub fn blocked(&self) -> Input {
        Input { mouse: vec2(-1.0e5, -1.0e5), clicked: false, typed: Vec::new(), wheel: 0.0, dt: self.dt }
    }
}

/// Sekmenin ana donguye bildirdikleri (kare sonunda uygulanir)
#[derive(Default)]
pub struct Out {
    /// Durum mesaji: (yazi, hata mi)
    pub toast: Option<(String, bool)>,
    /// Farenin ustundeki seyin ipucu
    pub tip: Option<String>,
    /// Engine bu turde dosya yazdi
    pub wrote: Vec<Category>,
    /// Acik oyuna bildirilecekler
    pub notify: Vec<Change>,
}

impl Out {
    pub fn ok(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), false));
    }

    pub fn err(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), true));
    }

    pub fn tip_if(&mut self, mouse: Vec2, r: Rect, text: &str) {
        if hit(mouse, r.x, r.y, r.w, r.h) {
            self.tip = Some(text.to_string());
        }
    }

    /// Dosya yazildi: degisiklik listesinde "Engine" gorunsun, oyun yeniden yuklesin
    pub fn wrote(&mut self, c: Category, change: Change) {
        self.wrote.push(c);
        self.notify.push(change);
    }
}

/// Tema dugmesi + ipucu
#[allow(clippy::too_many_arguments)]
pub fn button(label: &str, r: Rect, input: &Input, out: &mut Out, style: Style, enabled: bool, tip: &str) -> bool {
    let pressed = theme::draw_button(label, r.x, r.y, r.w, r.h, input.mouse, input.clicked, style, enabled);
    out.tip_if(input.mouse, r, tip);
    pressed
}

/// Surgu cubugu (yalnizca cizim). `t`: 0..1
pub fn slider_bar(r: Rect, t: f32, hover: bool) {
    let t = t.clamp(0.0, 1.0);
    let (tx, ty, tw, th) = (r.x + 8.0, r.y + r.h / 2.0 - 4.0, r.w - 16.0, 8.0);
    if !theme::draw_skin("slider_track", tx, ty, tw, th) {
        draw_rectangle(tx, ty, tw, th, theme::tone(theme::MAROON));
    }
    if t > 0.0 && !theme::draw_skin("slider_fill", tx, ty, tw * t, th) {
        draw_rectangle(tx, ty, tw * t, th, theme::tone(theme::GOLD));
    }
    let kx = tx + tw * t;
    let (kw, kh) = (14.0, 22.0);
    if !theme::draw_skin("slider_knob", kx - kw / 2.0, r.y + (r.h - kh) / 2.0, kw, kh) {
        draw_rectangle(kx - kw / 2.0, r.y + (r.h - kh) / 2.0, kw, kh, theme::tone(theme::MAROON));
        let c = if hover { WHITE } else { theme::tone(theme::CREAM) };
        draw_rectangle(kx - 4.0, r.y + (r.h - kh) / 2.0 + 3.0, 8.0, kh - 6.0, c);
    }
}

/// Surgu: `t`'yi farenin yerine gore degistirir. `dragging`: surukleniyor mu.
/// Degistiyse true.
pub fn slider(r: Rect, t: &mut f32, input: &Input, dragging: &mut bool) -> bool {
    let over = hit(input.mouse, r.x, r.y, r.w, r.h);
    if over && input.clicked {
        *dragging = true;
    }
    if !is_mouse_button_down(MouseButton::Left) {
        *dragging = false;
    }
    let old = *t;
    if *dragging {
        *t = ((input.mouse.x - (r.x + 8.0)) / (r.w - 16.0)).clamp(0.0, 1.0);
    }
    slider_bar(r, *t, over || *dragging);
    (*t - old).abs() > 1e-6
}

/// Ekrani karartip ortada panel cizer; panelin alani
pub fn modal_frame(title: &str, w: f32, h: f32) -> Rect {
    let (sw, sh) = (screen_width(), screen_height());
    draw_rectangle(0.0, 0.0, sw, sh, theme::tone(Color::new(0.0, 0.0, 0.0, 0.6)));
    let pw = w.min(sw - 40.0);
    let r = Rect::new((sw - pw) / 2.0, (sh - h) / 2.0, pw, h);
    panel(r.x, r.y, r.w, r.h);
    draw_rectangle(r.x, r.y, r.w, 3.0, theme::tone(UI_ACCENT));
    theme::shadow_text(&theme::fit_text(title, r.w - 48.0, 28.0), r.x + 24.0, r.y + 48.0, 28.0, WHITE);
    r
}

/// Tek satirlik yazi kutusu (her zaman odakli)
pub fn text_box(r: Rect, value: &str) {
    theme::draw_field(r.x, r.y, r.w, r.h, true, false);
    let caret = if (get_time() * 2.0) as i64 % 2 == 0 { "_" } else { "" };
    let s = theme::fit_text(&format!("{value}{caret}"), r.w - 24.0, 22.0);
    theme::text(&s, r.x + 12.0, r.y + r.h / 2.0 + 8.0, 22.0, WHITE);
}

/// Kucuk soluk yazi
pub fn muted(s: &str, x: f32, y: f32, max_w: f32, size: f32) {
    theme::text(&theme::fit_text(s, max_w, size), x, y, size, UI_MUTED);
}
