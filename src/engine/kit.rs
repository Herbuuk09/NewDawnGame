//! Engine panellerinin ortak parcalari: kare girdisi, panelin ana donguye
//! bildirdikleri (Out), sik ve kucuk duz gri araclar (dugme, simge dugmesi,
//! yazi kutusu, surgu, panel basligi, kucuk pencere, kirpma).
use super::changes::Category;
use super::icons::{self, Icon};
use crate::engine_link::Change;
use crate::theme::{self, flat, Style};
use crate::ui::hit;
use macroquad::prelude::*;

/// Normal yazi boyu (~14 px)
pub const FS: f32 = 16.0;
/// Kucuk yazi (~13 px)
pub const FS_SMALL: f32 = 15.0;
/// Liste / ozellik satiri yuksekligi
pub const ROW_H: f32 = 22.0;

/// Bir karenin girdisi
pub struct Input {
    pub mouse: Vec2,
    pub clicked: bool,
    pub typed: Vec<char>,
    pub wheel: f32,
    pub dt: f32,
}

impl Input {
    /// Ust pencere / menu acikken arkadaki panel fareyi gormez
    pub fn blocked(&self) -> Input {
        Input { mouse: vec2(-1.0e5, -1.0e5), clicked: false, typed: Vec::new(), wheel: 0.0, dt: self.dt }
    }

    /// Fare bu alanin icinde mi
    pub fn over(&self, r: Rect) -> bool {
        hit(self.mouse, r.x, r.y, r.w, r.h)
    }
}

/// Panelin ana donguye bildirdikleri (kare sonunda uygulanir)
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

/// Yaziyi `mid` yuksekligine dikey ortalar
pub fn text_mid(s: &str, x: f32, mid: f32, size: f32, color: Color) {
    theme::text(s, x, (mid + theme::cap_height(size) / 2.0).round(), size, color);
}

/// Sigmazsa "..." ile kirpilan, dikey ortali yazi
pub fn text_fit(s: &str, x: f32, mid: f32, max_w: f32, size: f32, color: Color) {
    if max_w > 8.0 {
        text_mid(&theme::fit_text(s, max_w, size), x, mid, size, color);
    }
}

/// Duz dugme + ipucu
#[allow(clippy::too_many_arguments)]
pub fn button(label: &str, r: Rect, input: &Input, out: &mut Out, style: Style, enabled: bool, tip: &str) -> bool {
    let pressed = theme::draw_button(label, r.x, r.y, r.w, r.h, input.mouse, input.clicked, style, enabled);
    if !tip.is_empty() {
        out.tip_if(input.mouse, r, tip);
    }
    pressed
}

/// Yaziya gore genislik: dugme icin
pub fn button_w(label: &str) -> f32 {
    (theme::text_width(label, 14.0) + 22.0).ceil()
}

/// Simge dugmesi (arac cubugu). `active`: basili (ac / kapa) gorunur.
#[allow(clippy::too_many_arguments)]
pub fn tool_button(icon: Icon, r: Rect, input: &Input, out: &mut Out, enabled: bool, active: bool, tip: &str) -> bool {
    let over = enabled && input.over(r);
    if active {
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.20, 0.42, 0.63, 0.55));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, flat::SECTION_HOVER);
    } else if over {
        let down = is_mouse_button_down(MouseButton::Left);
        draw_rectangle(r.x, r.y, r.w, r.h, if down { Color::new(0.0, 0.0, 0.0, 0.25) } else { flat::DOCK_HOVER });
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(1.0, 1.0, 1.0, 0.10));
    }
    let s = (r.w.min(r.h) - 8.0).clamp(10.0, 18.0).floor();
    icons::draw(icon, (r.x + (r.w - s) / 2.0).round(), (r.y + (r.h - s) / 2.0).round(), s, flat::TEXT, enabled);
    if !tip.is_empty() {
        out.tip_if(input.mouse, r, tip);
    }
    over && input.clicked
}

/// Arac cubugu ayiricisi (dikey ince cizgi)
pub fn separator(x: f32, y: f32, h: f32) {
    draw_rectangle(x, y + 4.0, 1.0, h - 8.0, flat::DOCK_LINE);
    draw_rectangle(x + 1.0, y + 4.0, 1.0, h - 8.0, Color::new(1.0, 1.0, 1.0, 0.05));
}

/// Yazi kutusu. Tiklandiysa true. `placeholder` bosken soluk gorunur.
pub fn field(r: Rect, value: &str, placeholder: &str, focused: bool, input: &Input) -> bool {
    let over = input.over(r);
    let edge = if focused {
        flat::ACCENT_HOVER
    } else if over {
        flat::BUTTON_HOVER
    } else {
        flat::DOCK_LINE
    };
    draw_rectangle(r.x, r.y, r.w, r.h, edge);
    draw_rectangle(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, flat::DOCK_FIELD);
    let mid = r.y + r.h / 2.0;
    if value.is_empty() && !focused {
        text_fit(placeholder, r.x + 6.0, mid, r.w - 12.0, FS_SMALL, Color::new(0.45, 0.45, 0.45, 1.0));
    } else {
        let caret = if focused && (get_time() * 2.0) as i64 % 2 == 0 { "|" } else { "" };
        let shown = format!("{value}{caret}");
        // Uzun yazida sonu gorunur
        let mut s = shown.as_str();
        while theme::text_width(s, FS_SMALL) > r.w - 12.0 && !s.is_empty() {
            let mut it = s.chars();
            it.next();
            s = it.as_str();
        }
        text_mid(s, r.x + 6.0, mid, FS_SMALL, flat::TEXT_BRIGHT);
    }
    over && input.clicked
}

/// Tek satirlik yazi kutusu (her zaman odakli; kucuk pencereler icin)
pub fn text_box(r: Rect, value: &str) {
    let blocked = Input { mouse: vec2(-1.0e5, -1.0e5), clicked: false, typed: Vec::new(), wheel: 0.0, dt: 0.0 };
    field(r, value, "", true, &blocked);
}

/// Surgu cubugu (yalnizca cizim). `t`: 0..1
pub fn slider_bar(r: Rect, t: f32, hover: bool) {
    let t = t.clamp(0.0, 1.0);
    let (tx, tw) = (r.x + 5.0, r.w - 10.0);
    let ty = (r.y + r.h / 2.0 - 1.0).round();
    draw_rectangle(tx, ty, tw, 2.0, flat::DOCK_LINE);
    draw_rectangle(tx, ty, tw * t, 2.0, flat::SECTION_HOVER);
    let kx = (tx + tw * t - 3.0).round();
    let kh = (r.h - 6.0).min(14.0);
    let ky = (r.y + (r.h - kh) / 2.0).round();
    draw_rectangle(kx, ky, 6.0, kh, flat::DOCK_LINE);
    draw_rectangle(kx + 1.0, ky + 1.0, 4.0, kh - 2.0, if hover { flat::TEXT_BRIGHT } else { flat::BUTTON_HOVER });
}

/// Surgu: `t`'yi farenin yerine gore degistirir. `dragging`: surukleniyor mu.
/// Degistiyse true.
pub fn slider(r: Rect, t: &mut f32, input: &Input, dragging: &mut bool) -> bool {
    let over = input.over(r);
    if over && input.clicked {
        *dragging = true;
    }
    if !is_mouse_button_down(MouseButton::Left) {
        *dragging = false;
    }
    let old = *t;
    if *dragging {
        *t = ((input.mouse.x - (r.x + 5.0)) / (r.w - 10.0)).clamp(0.0, 1.0);
    }
    slider_bar(r, *t, over || *dragging);
    (*t - old).abs() > 1e-6
}

/// Panel: baslik seridi + govde. Doner: govdenin alani.
pub fn panel(r: Rect, title: &str) -> Rect {
    draw_rectangle(r.x, r.y, r.w, r.h, flat::DOCK_LINE);
    let th = super::dock::TITLE_H.min(r.h);
    draw_rectangle(r.x, r.y, r.w, th, flat::DOCK_TITLE);
    text_fit(title, r.x + 7.0, r.y + th / 2.0, r.w - 14.0, FS_SMALL, flat::TEXT);
    let body = Rect::new(r.x + 1.0, r.y + th, (r.w - 2.0).max(0.0), (r.h - th - 1.0).max(0.0));
    draw_rectangle(body.x, body.y, body.w, body.h, flat::DOCK_PANEL);
    body
}

/// Ekrani karartip ortada kucuk pencere cizer. Doner: govde alani.
pub fn dialog(title: &str, w: f32, h: f32) -> Rect {
    let (sw, sh) = (screen_width(), screen_height());
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.45));
    let pw = w.min(sw - 20.0).max(120.0);
    let ph = h.min(sh - 20.0).max(60.0);
    let r = Rect::new(((sw - pw) / 2.0).round(), ((sh - ph) / 2.0).round(), pw, ph);
    draw_rectangle(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0, flat::SECTION);
    draw_rectangle(r.x, r.y, r.w, 26.0, flat::DOCK_BG);
    text_fit(title, r.x + 10.0, r.y + 13.0, r.w - 20.0, FS, flat::TEXT_BRIGHT);
    let body = Rect::new(r.x, r.y + 26.0, r.w, r.h - 26.0);
    draw_rectangle(body.x, body.y, body.w, body.h, flat::DOCK_PANEL);
    body
}

/// Kucuk pencerenin sag altindaki dugmelerin yerleri (sagdan sola)
pub fn dialog_buttons(body: Rect, labels: &[&str]) -> Vec<Rect> {
    let h = 24.0;
    let y = body.y + body.h - h - 10.0;
    let mut x = body.x + body.w - 10.0;
    let mut out: Vec<Rect> = labels
        .iter()
        .map(|l| {
            let w = button_w(l).max(84.0);
            x -= w;
            let r = Rect::new(x, y, w, h);
            x -= 6.0;
            r
        })
        .collect();
    out.reverse();
    out
}

/// 2B cizim kirpma alani (None: kirpma yok). Biriken yazilar once cizilir.
pub fn clip(r: Option<Rect>) {
    theme::flush_text_batch();
    let rect = r.map(|r| (r.x.floor() as i32, r.y.floor() as i32, r.w.ceil().max(0.0) as i32, r.h.ceil().max(0.0) as i32));
    unsafe {
        get_internal_gl().quad_gl.scissor(rect);
    }
}

/// Ince kaydirma cubugu
pub fn scrollbar(track: Rect, content_h: f32, scroll: f32) {
    if content_h <= track.h || track.h <= 0.0 {
        return;
    }
    let bar_h = (track.h * track.h / content_h).max(18.0);
    let t = scroll / (content_h - track.h);
    draw_rectangle(track.x + track.w - 5.0, track.y + (track.h - bar_h) * t.clamp(0.0, 1.0), 3.0, bar_h, Color::new(1.0, 1.0, 1.0, 0.22));
}

/// Tekerlekle kaydirma: yeni kaydirma (0..icerik - gorunen)
pub fn wheel_scroll(scroll: f32, r: Rect, content_h: f32, input: &Input, step: f32) -> f32 {
    let mut s = scroll;
    if input.over(r) && input.wheel != 0.0 {
        s -= input.wheel.signum() * step;
    }
    s.clamp(0.0, (content_h - r.h).max(0.0))
}

/// Altta sekme seridi (Varliklar / Degisiklikler / Cikti). Tiklanan sekme.
pub fn bottom_tabs(r: Rect, labels: &[&str], active: usize, input: &Input) -> Option<usize> {
    draw_rectangle(r.x, r.y, r.w, r.h, flat::DOCK_TITLE);
    let mut x = r.x + 2.0;
    let mut picked = None;
    for (i, l) in labels.iter().enumerate() {
        let w = theme::text_width(l, FS_SMALL) + 16.0;
        let tr = Rect::new(x, r.y, w, r.h - 1.0);
        let over = input.over(tr);
        if i == active {
            draw_rectangle(tr.x, tr.y, tr.w, tr.h, flat::DOCK_SELECT);
        } else if over {
            draw_rectangle(tr.x, tr.y, tr.w, tr.h, flat::DOCK_HOVER);
        }
        let c = if i == active { flat::TEXT_BRIGHT } else { flat::TEXT };
        text_mid(l, tr.x + 8.0, tr.y + tr.h / 2.0, FS_SMALL, c);
        if over && input.clicked {
            picked = Some(i);
        }
        x += w + 2.0;
    }
    picked
}

/// Arama / suzgec icin yazi: kucuk harf, Turkce harfler Latin'e (kosma ~ Koşma)
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' | 'î' => 'i',
            'ç' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ş' => 's',
            'ü' | 'û' => 'u',
            'â' => 'a',
            c => c,
        })
        .collect()
}

/// `text` aramaya uyuyor mu (bos arama her seye uyar)
pub fn matches(query: &str, text: &str) -> bool {
    let q = fold(query.trim());
    q.is_empty() || fold(text).contains(&q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_filter_matching_folds_turkish_letters() {
        assert!(matches("", "her şey"));
        assert!(matches("  ", "her şey"));
        assert!(matches("kosma", "Koşma hızı"));
        assert!(matches("HIZ", "Yürüme hızı"));
        assert!(matches("İkon", "ikonlar"));
        assert!(matches("ikon", "İKONLAR"));
        assert!(matches("cim", "Çimen"));
        assert!(matches("yercekimi", "Yerçekimi"));
        assert!(!matches("tavuk", "inek"));
        assert_eq!(fold("Işık Ğ Ü Ö"), "isik g u o");
    }
}
