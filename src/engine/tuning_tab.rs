//! Oyun Degerleri sekmesi: `tuning::FIELDS`'ten kurulan form. Her satir:
//! ad, surgu, sayi kutusu (tiklayip yazilir), varsayilana dondurme.
use super::changes::Category;
use super::kit::{self, Input, Out};
use super::tips;
use crate::engine_link::Change;
use crate::theme::{self, Style};
use crate::tuning::{self, Field, Tuning, FIELDS};
use crate::ui::{hit, panel, UI_ACCENT, UI_MUTED};
use macroquad::prelude::*;

const ROW_H: f32 = 58.0;

/// Adima gore gosterilen ondalik basamak
pub fn decimals(step: f32) -> usize {
    if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    }
}

/// Degeri adima oturtur ve sinira ceker
pub fn snap(v: f32, f: &Field) -> f32 {
    let k = ((v - f.min) / f.step).round();
    let s = f.min + k * f.step;
    // Kayan nokta artiklarini temizle (0.1 + 0.2 = 0.30000001)
    let p = 10f32.powi(decimals(f.step) as i32 + 1);
    ((s * p).round() / p).clamp(f.min, f.max)
}

pub fn format_value(v: f32, f: &Field) -> String {
    format!("{:.*}", decimals(f.step), v)
}

/// Yazilan sayi (virgul de olur)
pub fn parse_value(s: &str) -> Option<f32> {
    s.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}

pub struct TuningTab {
    /// Formdaki degerler
    pub current: Tuning,
    /// Dosyadaki degerler
    saved: Tuning,
    dragging: Option<usize>,
    /// Yazilan sayi: (satir, yazi)
    editing: Option<(usize, String)>,
    scroll: f32,
    backspace: f32,
}

impl TuningTab {
    pub fn new() -> Self {
        let t = tuning::load_file();
        TuningTab { current: t, saved: t, dragging: None, editing: None, scroll: 0.0, backspace: 0.0 }
    }

    pub fn dirty(&self) -> bool {
        self.current != self.saved
    }

    /// Dosya disaridan degisti: kaydedilmemis degisiklik yoksa forma da gelir
    pub fn reload_from_file(&mut self) {
        let t = tuning::load_file();
        if !self.dirty() {
            self.current = t;
        }
        self.saved = t;
    }

    pub fn save(&mut self, out: &mut Out) -> bool {
        self.commit_edit();
        match tuning::save_file(&self.current) {
            Ok(()) => {
                self.current = self.current.clamped();
                self.saved = self.current;
                out.wrote(Category::Tuning, Change::Tuning);
                out.ok("Kaydedildi");
                true
            }
            Err(e) => {
                out.err(format!("Kaydedilemedi: {e}"));
                false
            }
        }
    }

    pub fn discard(&mut self) {
        self.current = self.saved;
        self.editing = None;
    }

    fn commit_edit(&mut self) {
        if let Some((i, text)) = self.editing.take() {
            let f = &FIELDS[i];
            if let (Some(v), Some(slot)) = (parse_value(&text), self.current.value_mut(f.key)) {
                *slot = snap(v, f);
            }
        }
    }

    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        let Some((_, text)) = &mut self.editing else {
            return;
        };
        for &c in typed {
            if (c.is_ascii_digit() || c == '.' || c == ',' || c == '-') && text.len() < 12 {
                text.push(c);
            }
        }
        crate::screens::edit_text(text, &[], 12, &mut self.backspace, dt);
    }

    pub fn draw(&mut self, area: Rect, input: &Input, out: &mut Out) {
        // Klavye: Enter sayiyi uygular, Esc vazgecer, Ctrl+S kaydeder
        if self.editing.is_some() {
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                self.commit_edit();
            } else if is_key_pressed(KeyCode::Escape) {
                self.editing = None;
            }
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if ctrl && is_key_pressed(KeyCode::S) {
            self.save(out);
        }

        let top = Rect::new(area.x, area.y, area.w, 64.0);
        panel(top.x, top.y, top.w, top.h);
        theme::shadow_text("Oyun Değerleri", top.x + 18.0, top.y + 42.0, 30.0, theme::GOLD);
        let title_w = theme::text_width("Oyun Değerleri", 30.0);
        let (bh, by) = (40.0, top.y + 11.0);
        let mut bx = top.x + top.w - 14.0;
        let dirty = self.dirty();
        bx -= 130.0;
        if kit::button("Kaydet", Rect::new(bx, by, 130.0, bh), input, out, Style::Primary, dirty, tips::TUNING_SAVE) {
            self.save(out);
        }
        bx -= 150.0;
        if kit::button("Geri al", Rect::new(bx, by, 140.0, bh), input, out, Style::Normal, dirty, tips::TUNING_REVERT) {
            self.discard();
        }
        bx -= 220.0;
        let all_default = self.current == Tuning::default();
        if kit::button("Varsayılana dön", Rect::new(bx, by, 210.0, bh), input, out, Style::Danger, !all_default, tips::TUNING_DEFAULTS) {
            self.editing = None;
            self.current = Tuning::default();
        }
        let status = if dirty { "Kaydedilmedi *" } else { "Kayıtlı" };
        let sx = top.x + 18.0 + title_w + 24.0;
        if bx - sx > 60.0 {
            let c = if dirty { theme::tone(UI_ACCENT) } else { theme::tone(UI_MUTED) };
            theme::shadow_text(&theme::fit_text(status, bx - sx - 10.0, 22.0), sx, top.y + 40.0, 22.0, c);
        }

        // Form
        let body = Rect::new(area.x, top.y + top.h + 12.0, area.w, area.h - top.h - 12.0);
        panel(body.x, body.y, body.w, body.h);
        let inner = Rect::new(body.x + 16.0, body.y + 14.0, body.w - 32.0, body.h - 28.0);
        let content_h = FIELDS.len() as f32 * ROW_H;
        let max_scroll = (content_h - inner.h).max(0.0);
        if hit(input.mouse, body.x, body.y, body.w, body.h) && input.wheel != 0.0 {
            self.scroll -= input.wheel.signum() * ROW_H;
        }
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        let def = Tuning::default();
        let label_w = (inner.w * 0.26).clamp(170.0, 280.0);
        let value_w = 110.0;
        let reset_w = 150.0;
        let slider_x = inner.x + label_w + 12.0;
        let slider_w = (inner.w - label_w - value_w - reset_w - 48.0).max(80.0);
        let mut clicked_value = None;
        unsafe {
            get_internal_gl().quad_gl.scissor(Some((inner.x as i32, inner.y as i32, inner.w as i32, inner.h as i32)));
        }
        for (i, f) in FIELDS.iter().enumerate() {
            let y = inner.y + i as f32 * ROW_H - self.scroll;
            if y + ROW_H < inner.y || y > inner.y + inner.h {
                continue;
            }
            // Gorunur alanin disindaki satirlar fareyi gormez
            let visible_row = y >= inner.y - 1.0 && y + ROW_H <= inner.y + inner.h + 1.0;
            let blocked;
            let inp = if visible_row {
                input
            } else {
                blocked = input.blocked();
                &blocked
            };
            let v = self.current.value(f.key).unwrap_or(0.0);
            let d = def.value(f.key).unwrap_or(0.0);
            let s = self.saved.value(f.key).unwrap_or(0.0);
            if i % 2 == 0 {
                draw_rectangle(inner.x, y + 2.0, inner.w, ROW_H - 4.0, theme::tone(Color::new(0.0, 0.0, 0.0, 0.15)));
            }
            let mid = y + ROW_H / 2.0;
            let changed = (v - s).abs() > 1e-6;
            let label_c = if changed { theme::tone(UI_ACCENT) } else { WHITE };
            let label = if changed { format!("{} *", f.label) } else { f.label.to_string() };
            theme::shadow_text(&theme::fit_text(&label, label_w, 22.0), inner.x + 8.0, mid + 8.0, 22.0, label_c);
            out.tip_if(inp.mouse, Rect::new(inner.x, y, label_w, ROW_H), f.tip);

            // Surgu
            let sr = Rect::new(slider_x, y + 8.0, slider_w, ROW_H - 16.0);
            let mut t = (v - f.min) / (f.max - f.min);
            let mut drag = self.dragging == Some(i);
            if kit::slider(sr, &mut t, inp, &mut drag) {
                if let Some(slot) = self.current.value_mut(f.key) {
                    *slot = snap(f.min + t * (f.max - f.min), f);
                }
                self.editing = None;
            }
            if drag {
                self.dragging = Some(i);
            } else if self.dragging == Some(i) {
                self.dragging = None;
            }
            out.tip_if(inp.mouse, sr, f.tip);

            // Sayi kutusu
            let vr = Rect::new(sr.x + sr.w + 12.0, y + 8.0, value_w, ROW_H - 16.0);
            let editing = self.editing.as_ref().filter(|(k, _)| *k == i).map(|(_, t)| t.clone());
            let over_v = hit(inp.mouse, vr.x, vr.y, vr.w, vr.h);
            theme::draw_field(vr.x, vr.y, vr.w, vr.h, editing.is_some(), over_v);
            let shown = match &editing {
                Some(t) => format!("{t}{}", if (get_time() * 2.0) as i64 % 2 == 0 { "_" } else { "" }),
                None => format_value(v, f),
            };
            theme::text(&theme::fit_text(&shown, vr.w - 16.0, 20.0), vr.x + 10.0, vr.y + vr.h / 2.0 + 7.0, 20.0, WHITE);
            if over_v {
                out.tip = Some(format!("{} ({} - {})", tips::TUNING_VALUE, format_value(f.min, f), format_value(f.max, f)));
                if inp.clicked {
                    clicked_value = Some(i);
                }
            }

            // Varsayilan
            let rr = Rect::new(vr.x + vr.w + 12.0, y + 8.0, reset_w, ROW_H - 16.0);
            let is_def = (v - d).abs() < 1e-6;
            let tip = format!("{}: {}", tips::TUNING_RESET, format_value(d, f));
            if kit::button("Varsayılan", rr, inp, out, Style::Normal, !is_def, &tip) {
                if let Some(slot) = self.current.value_mut(f.key) {
                    *slot = d;
                }
                self.editing = None;
            }
        }
        unsafe {
            get_internal_gl().quad_gl.scissor(None);
        }
        if max_scroll > 0.0 {
            let bar_h = inner.h * inner.h / content_h;
            let t = self.scroll / max_scroll;
            draw_rectangle(body.x + body.w - 9.0, inner.y + (inner.h - bar_h) * t, 4.0, bar_h, theme::tone(Color::new(1.0, 0.85, 0.6, 0.4)));
        }
        // Sayi kutusuna tiklandi: yazmaya basla; baska yere tiklandi: uygula
        if let Some(i) = clicked_value {
            if self.editing.as_ref().map(|e| e.0) != Some(i) {
                self.commit_edit();
                let f = &FIELDS[i];
                self.editing = Some((i, format_value(self.current.value(f.key).unwrap_or(0.0), f)));
            }
        } else if input.clicked && self.editing.is_some() {
            self.commit_edit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_snap_and_format() {
        let f = &FIELDS[0]; // walk_speed 0.1..5, adim 0.05
        assert!((snap(1.03, f) - 1.05).abs() < 1e-5);
        assert_eq!(snap(99.0, f), f.max);
        assert_eq!(snap(-3.0, f), f.min);
        assert_eq!(format_value(1.0, f), "1.00");
        let day = FIELDS.iter().find(|f| f.key == "day_minutes").unwrap();
        assert_eq!(format_value(60.0, day), "60");
        assert_eq!(snap(60.4, day), 60.0);
        assert_eq!(decimals(0.1), 1);
        // Varsayilanlar adima oturmus olmali (Varsayilan dugmesi ile surgu uyusur)
        let def = Tuning::default();
        for f in &FIELDS {
            let v = def.value(f.key).unwrap();
            assert!((snap(v, f) - v).abs() < 1e-4, "{}", f.key);
        }
    }

    #[test]
    fn typed_numbers_parse() {
        assert_eq!(parse_value("1,5"), Some(1.5));
        assert_eq!(parse_value(" 2.25 "), Some(2.25));
        assert_eq!(parse_value("abc"), None);
        assert_eq!(parse_value(""), None);
    }
}
