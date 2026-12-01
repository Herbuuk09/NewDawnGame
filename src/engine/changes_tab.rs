//! Degisiklikler sekmesi: izleyicinin (changes.rs) listesi, yeniden eskiye;
//! ture gore suzgec.
use super::changes::{Category, ChangeTracker, Kind, Source};
use super::kit::{self, Input, Out};
use super::tips;
use crate::theme::{self, Style};
use crate::ui::{hit, panel, UI_MUTED};
use macroquad::prelude::*;

const ROW_H: f32 = 34.0;

pub struct ChangesTab {
    /// None: hepsi
    filter: Option<Category>,
    scroll: usize,
    confirm_clear: bool,
}

impl ChangesTab {
    pub fn new() -> Self {
        ChangesTab { filter: None, scroll: 0, confirm_clear: false }
    }

    pub fn draw(&mut self, area: Rect, input: &Input, out: &mut Out, tracker: &mut ChangeTracker) {
        // Pencere acikken arkadaki liste fareyi gormez
        let blocked = input.blocked();
        let inp = if self.confirm_clear { &blocked } else { input };
        let top = Rect::new(area.x, area.y, area.w, 64.0);
        panel(top.x, top.y, top.w, top.h);
        theme::shadow_text("Değişiklikler", top.x + 18.0, top.y + 42.0, 30.0, theme::GOLD);
        let (bh, by) = (40.0, top.y + 11.0);
        // Suzgec sekmeleri
        let mut x = top.x + 18.0 + theme::text_width("Değişiklikler", 30.0) + 30.0;
        let filters: [(Option<Category>, &str, &str); 4] = [
            (None, "Tümü", tips::FILTER_ALL),
            (Some(Category::Pack), Category::Pack.label(), tips::FILTER_PACK),
            (Some(Category::Model), Category::Model.label(), tips::FILTER_MODEL),
            (Some(Category::Tuning), Category::Tuning.label(), tips::FILTER_TUNING),
        ];
        for (f, label, tip) in filters {
            let w = 100.0;
            if theme::draw_tab_button(label, x, by, w, bh, inp.mouse, inp.clicked, self.filter == f) {
                self.filter = f;
                self.scroll = 0;
            }
            out.tip_if(inp.mouse, Rect::new(x, by, w, bh), tip);
            x += w + 10.0;
        }
        let cr = Rect::new(top.x + top.w - 14.0 - 140.0, by, 140.0, bh);
        if kit::button("Temizle", cr, inp, out, Style::Danger, !tracker.entries.is_empty(), tips::CHANGES_CLEAR) {
            self.confirm_clear = true;
        }

        let body = Rect::new(area.x, top.y + top.h + 12.0, area.w, area.h - top.h - 12.0);
        panel(body.x, body.y, body.w, body.h);
        let inner = Rect::new(body.x + 14.0, body.y + 12.0, body.w - 28.0, body.h - 24.0);
        let cols = [inner.x + 8.0, inner.x + 190.0, inner.x + 300.0, inner.x + 390.0, inner.x + inner.w - 170.0];
        for (c, s) in cols.iter().zip(["Zaman", "Ne oldu", "Tür", "Dosya", "Kim"]) {
            kit::muted(s, *c, inner.y + 18.0, 160.0, 18.0);
        }
        let rows: Vec<_> = tracker
            .entries
            .iter()
            .rev()
            .filter(|e| self.filter.is_none() || e.category() == self.filter)
            .collect();
        let ly = inner.y + 30.0;
        let lh = inner.h - 30.0;
        let visible = ((lh / ROW_H).floor() as usize).max(1);
        let max_scroll = rows.len().saturating_sub(visible);
        if hit(inp.mouse, body.x, body.y, body.w, body.h) && inp.wheel != 0.0 {
            self.scroll = if inp.wheel > 0.0 { self.scroll.saturating_sub(3) } else { self.scroll + 3 };
        }
        self.scroll = self.scroll.min(max_scroll);
        if rows.is_empty() {
            kit::muted("Değişiklik yok", cols[0], ly + 28.0, inner.w, 20.0);
        }
        theme::begin_text_batch();
        for (k, e) in rows.iter().enumerate().skip(self.scroll).take(visible) {
            let y = ly + (k - self.scroll) as f32 * ROW_H;
            if k % 2 == 0 {
                draw_rectangle(inner.x, y, inner.w, ROW_H - 2.0, theme::tone(Color::new(0.0, 0.0, 0.0, 0.18)));
            }
            let base = y + ROW_H / 2.0 + 6.0;
            theme::text(&crate::saves::format_date(e.secs), cols[0], base, 18.0, UI_MUTED);
            let kc = match e.kind {
                Kind::Added => theme::tone(Color::new(0.55, 0.95, 0.55, 1.0)),
                Kind::Modified => theme::tone(theme::GOLD),
                Kind::Removed => theme::tone(Color::new(1.0, 0.5, 0.45, 1.0)),
            };
            theme::text(e.kind.label(), cols[1], base, 18.0, kc);
            theme::text(e.category().map_or("", |c| c.label()), cols[2], base, 18.0, theme::CREAM);
            let path = theme::fit_text(&e.path, cols[4] - cols[3] - 12.0, 18.0);
            theme::text(&path, cols[3], base, 18.0, WHITE);
            let sc = if e.source == Source::Engine { theme::tone(theme::GOLD) } else { theme::tone(theme::CREAM) };
            theme::text(e.source.label(), cols[4], base, 18.0, sc);
            if hit(inp.mouse, inner.x, y, inner.w, ROW_H) {
                out.tip = Some(if e.source == Source::Engine {
                    format!("{}\n{}", e.path, tips::SOURCE_ENGINE)
                } else {
                    format!("{}\n{}", e.path, tips::SOURCE_EXTERNAL)
                });
            }
        }
        theme::end_text_batch();
        if rows.len() > visible {
            let bar_h = lh * visible as f32 / rows.len() as f32;
            let t = self.scroll as f32 / max_scroll.max(1) as f32;
            draw_rectangle(body.x + body.w - 9.0, ly + (lh - bar_h) * t, 4.0, bar_h, theme::tone(Color::new(1.0, 0.85, 0.6, 0.4)));
        }

        if self.confirm_clear {
            let r = kit::modal_frame("Liste temizlensin mi?", 520.0, 160.0);
            let bw = (r.w - 60.0) / 2.0;
            let by = r.y + r.h - 64.0;
            // Pencerenin fareyi gormesi icin kare girdisi dogrudan kullanilir
            if theme::draw_button("Temizle", r.x + 24.0, by, bw, 44.0, input.mouse, input.clicked, Style::Danger, true) {
                tracker.clear();
                self.confirm_clear = false;
                self.scroll = 0;
            } else if theme::draw_button("Vazgeç", r.x + 36.0 + bw, by, bw, 44.0, input.mouse, input.clicked, Style::Normal, true)
                || is_key_pressed(KeyCode::Escape)
            {
                self.confirm_clear = false;
            }
        }
    }
}
