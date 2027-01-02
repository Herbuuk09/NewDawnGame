//! Launcher'in yerlesimi ve ortak cizimleri. Tasarim 1280 x 720'ye gore
//! yapildi; pencere buyudukce `k` ile buyur, cerceve bosalan yeri doldurur.

use crate::{icons, theme};
use macroquad::prelude::*;

pub const SOFT: Color = Color::new(1.0, 0.92, 0.80, 1.0);
pub const FAINT: Color = Color::new(1.0, 1.0, 1.0, 0.6);
pub const GOOD: Color = Color::new(0.6, 1.0, 0.6, 1.0);
pub const BAD: Color = Color::new(1.0, 0.55, 0.5, 1.0);
const HIGHLIGHT: Color = Color::new(0.93, 0.50, 0.18, 0.6);
pub const FILL: Color = Color::new(0.93, 0.50, 0.18, 1.0);

pub struct Layout {
    /// Arayuz olcegi
    pub k: f32,
    pub side: Rect,
    /// Gorsellerin cercevesi
    pub frame: Rect,
    pub play: Rect,
    /// Oyna dugmesinin sag ucundaki surum dugmesi (daire): merkez ve yaricap
    pub knob: (Vec2, f32),
    /// Oyna dugmesinin iki yaninda kalan yer: durum yazisi ve guncelleme
    pub left: Rect,
    pub right: Rect,
}

pub fn layout(w: f32, h: f32) -> Layout {
    let k = (w / 1280.0).min(h / 720.0).max(0.5);
    let side = Rect::new(0.0, 0.0, 207.0 * k, h);
    let frame = Rect::new(side.w + 18.0 * k, 12.0 * k, w - side.w - 36.0 * k, h - 110.0 * k);
    let (pw, ph) = (312.0 * k, 70.0 * k);
    let play = Rect::new(frame.x + (frame.w - pw) / 2.0, h - 84.0 * k, pw, ph);
    let gap = 16.0 * k;
    Layout {
        k,
        side,
        frame,
        play,
        knob: (vec2(play.x + play.w - 38.0 * k, play.y + play.h / 2.0), 23.0 * k),
        left: Rect::new(frame.x, play.y, play.x - frame.x - gap, ph),
        right: Rect::new(play.x + play.w + gap, play.y, frame.x + frame.w - play.x - play.w - gap, ph),
    }
}

/// Bir katmanin cizimi: fare yalnizca etkin katmandaysa gorunur
#[derive(Clone, Copy)]
pub struct Ui {
    pub k: f32,
    pub mouse: Vec2,
    pub clicked: bool,
}

impl Ui {
    /// Altta kalan katman: fare yokmus gibi cizilir
    pub fn only_if(self, active: bool) -> Ui {
        if active {
            self
        } else {
            Ui { mouse: Vec2::splat(-1.0e5), clicked: false, ..self }
        }
    }

    pub fn text(&self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        let size = size * self.k;
        if size < 20.0 {
            // Kucuk yazida kalin golge harflerin icini doldurur, 3 ile 9 karisir
            theme::text(s, x + 1.0, y + 1.0, size, theme::TEXT_SHADOW);
            theme::text(s, x, y, size, color);
        } else {
            theme::shadow_text(s, x, y, size, color);
        }
    }

    pub fn width(&self, s: &str, size: f32) -> f32 {
        theme::text_width(s, size * self.k)
    }

    pub fn centered(&self, s: &str, cx: f32, y: f32, size: f32, color: Color) {
        self.text(s, cx - self.width(s, size) / 2.0, y, size, color);
    }

    pub fn right_text(&self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        self.text(s, x - self.width(s, size), y, size, color);
    }

    pub fn hover(&self, r: Rect) -> bool {
        r.contains(self.mouse)
    }

    pub fn hit(&self, r: Rect) -> bool {
        self.clicked && self.hover(r)
    }

    /// Tiklandiysa true doner
    pub fn button(&self, label: &str, r: Rect, style: theme::Style, enabled: bool) -> bool {
        theme::draw_button(label, r.x, r.y, r.w, r.h, self.mouse, self.clicked, style, enabled)
    }

    /// Solunda simgesi olan dugme
    pub fn icon_button(&self, icon: &[&str], label: &str, r: Rect, style: theme::Style) -> bool {
        let clicked = self.button("", r, style, true);
        let (size, mid) = (24.0, r.y + r.h / 2.0 - 2.0 * self.k);
        icons::draw(icon, vec2(r.x + 30.0 * self.k, mid), 27.0 * self.k, WHITE);
        let y = mid + theme::cap_height(size * self.k) / 2.0;
        self.text(label, r.x + 54.0 * self.k, y, size, WHITE);
        clicked
    }

    pub fn field(&self, r: Rect, focused: bool) {
        theme::draw_field(r.x, r.y, r.w, r.h, focused, self.hover(r));
    }

    /// Listenin satir zemini: uzerindeyken ve seciliyken belirgin
    pub fn row(&self, r: Rect, selected: bool, hover: bool) {
        if hover {
            draw_rectangle(r.x, r.y, r.w, r.h, HIGHLIGHT);
        } else if selected {
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1.0, 1.0, 1.0, 0.10));
        }
    }

    /// Kaydirma cubugu: `first`ten baslayan `shown` satir, toplam `count`
    pub fn scrollbar(&self, list: Rect, first: usize, shown: usize, count: usize) {
        if count > shown {
            let thumb = list.h * shown as f32 / count as f32;
            let y = list.y + (list.h - thumb) * first as f32 / (count - shown) as f32;
            draw_rectangle(list.x + list.w + 3.0 * self.k, y, 4.0 * self.k, thumb, Color::new(1.0, 1.0, 1.0, 0.4));
        }
    }

    /// Fare tekerlegi listeyi kaydirir; sinirlari asmaz
    pub fn scroll(&self, area: Rect, first: &mut usize, shown: usize, count: usize) {
        let wheel = if self.hover(area) { mouse_wheel().1 } else { 0.0 };
        if wheel > 0.0 {
            *first = first.saturating_sub(1);
        } else if wheel < 0.0 {
            *first += 1;
        }
        *first = (*first).min(count.saturating_sub(shown));
    }

    /// Cercevenin ortasinda baslikli panel. Icinin basladigi yer ve kapatma
    /// dugmesine basildi mi.
    pub fn panel(&self, frame: Rect, title: &str, w: f32, h: f32) -> (Rect, bool) {
        let (w, h) = (w * self.k, h * self.k);
        let r = Rect::new(frame.x + (frame.w - w) / 2.0, frame.y + (frame.h - h) / 2.0, w, h);
        theme::draw_panel(r.x, r.y, r.w, r.h);
        self.centered(title, r.x + r.w / 2.0, r.y + 44.0 * self.k, 30.0, WHITE);
        let close = Rect::new(r.x + r.w - 50.0 * self.k, r.y + 16.0 * self.k, 34.0 * self.k, 34.0 * self.k);
        icons::draw(icons::CLOSE, close.center(), 21.0 * self.k, if self.hover(close) { WHITE } else { theme::GOLD });
        (r, self.hit(close))
    }
}

/// Imlecin yaninda aciklama kutusu
pub fn tooltip(ui: &Ui, text: &str) {
    let (pad, size) = (10.0 * ui.k, 17.0);
    let (w, h) = (ui.width(text, size) + pad * 2.0, 34.0 * ui.k);
    let x = (ui.mouse.x + 14.0).min(screen_width() - w - 6.0).max(0.0);
    let y = (ui.mouse.y - h - 8.0).max(0.0);
    theme::draw_panel_keyed("tooltip", x, y, w, h);
    ui.text(text, x + pad, y + h / 2.0 + theme::cap_height(size * ui.k) / 2.0, size, SOFT);
}

/// Yaziyi kelimelerinden `max_w` genisligine boler
pub fn wrap(text: &str, max_w: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} {word}")) <= max_w => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps_at_any_window_size() {
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (1024.0, 768.0), (900.0, 500.0), (2560.0, 1080.0), (1000.0, 1400.0)] {
            let l = layout(w, h);
            let inside = |r: Rect| r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w + 0.01 && r.y + r.h <= h + 0.01 && r.w > 0.0 && r.h > 0.0;
            for r in [l.side, l.frame, l.play, l.left, l.right] {
                assert!(inside(r), "{w}x{h} {r:?}");
            }
            assert!(l.frame.x >= l.side.w && l.frame.y + l.frame.h <= l.play.y, "{w}x{h}");
            assert!(l.left.x + l.left.w <= l.play.x && l.play.x + l.play.w <= l.right.x, "{w}x{h}");
            let (c, r) = l.knob;
            assert!(l.play.contains(c + r) && l.play.contains(c - r));
        }
    }

    #[test]
    fn long_messages_are_split_between_words() {
        let w = |s: &str| s.chars().count() as f32;
        assert_eq!(wrap("bir iki uc dort", 7.0, w), ["bir iki", "uc dort"]);
        assert_eq!(wrap("cokuzunkelime a", 5.0, w), ["cokuzunkelime", "a"]);
        assert!(wrap("", 5.0, w).is_empty());
    }
}
