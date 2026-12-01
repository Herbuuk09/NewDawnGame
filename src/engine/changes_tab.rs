//! "Degisiklikler" sekmesi (alt panel): izleyicinin (changes.rs) listesi,
//! yeniden eskiye; ture gore suzgec, temizleme.
use super::changes::{Category, ChangeTracker, Kind, Source};
use super::kit::{self, Input, Out};
use super::tips;
use crate::theme::{self, flat, Style};
use macroquad::prelude::*;

const ROW_H: f32 = 20.0;
const BAR_H: f32 = 30.0;

pub struct ChangesTab {
    /// None: hepsi
    filter: Option<Category>,
    scroll: f32,
    pub confirm_clear: bool,
}

impl ChangesTab {
    pub fn new() -> Self {
        ChangesTab { filter: None, scroll: 0.0, confirm_clear: false }
    }

    pub fn draw(&mut self, body: Rect, input: &Input, out: &mut Out, tracker: &ChangeTracker) {
        // Ust cubuk: suzgec ve Temizle
        let bar = Rect::new(body.x, body.y, body.w, BAR_H);
        draw_rectangle(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0, flat::DOCK_LINE);
        let filters: [(Option<Category>, &str, &str); 4] = [
            (None, "Tümü", tips::FILTER_ALL),
            (Some(Category::Pack), Category::Pack.label(), tips::FILTER_PACK),
            (Some(Category::Model), Category::Model.label(), tips::FILTER_MODEL),
            (Some(Category::Tuning), Category::Tuning.label(), tips::FILTER_TUNING),
        ];
        let mut x = bar.x + 6.0;
        for (f, label, tip) in filters {
            let w = kit::button_w(label).max(56.0);
            let r = Rect::new(x, bar.y + 4.0, w, 22.0);
            if theme::draw_tab_button(label, r.x, r.y, r.w, r.h, input.mouse, input.clicked, self.filter == f) {
                self.filter = f;
                self.scroll = 0.0;
            }
            out.tip_if(input.mouse, r, tip);
            x += w + 4.0;
        }
        let cw = 80.0;
        let cr = Rect::new((bar.x + bar.w - cw - 6.0).max(x + 6.0), bar.y + 4.0, cw, 22.0);
        if kit::button("Temizle", cr, input, out, Style::Danger, !tracker.entries.is_empty(), tips::CHANGES_CLEAR) {
            self.confirm_clear = true;
        }

        // Liste
        let head = Rect::new(body.x, bar.y + bar.h, body.w, ROW_H);
        draw_rectangle(head.x, head.y, head.w, head.h, Color::new(0.0, 0.0, 0.0, 0.12));
        let w = body.w;
        let cols = [body.x + 8.0, body.x + 130.0, body.x + 205.0, body.x + 290.0, body.x + w - 80.0];
        for (c, s) in cols.iter().zip(["Zaman", "Ne oldu", "Tür", "Dosya", "Kim"]) {
            kit::text_mid(s, *c, head.y + head.h / 2.0, kit::FS_SMALL, flat::TEXT_MUTED);
        }
        let area = Rect::new(body.x, head.y + head.h, body.w, (body.y + body.h - head.y - head.h).max(0.0));
        let rows: Vec<_> = tracker.entries.iter().rev().filter(|e| self.filter.is_none() || e.category() == self.filter).collect();
        let content_h = rows.len() as f32 * ROW_H + 4.0;
        self.scroll = kit::wheel_scroll(self.scroll, area, content_h, input, ROW_H * 3.0);
        kit::clip(Some(area));
        theme::begin_text_batch();
        if rows.is_empty() {
            kit::text_mid("Değişiklik yok", cols[0], area.y + 14.0, kit::FS_SMALL, flat::TEXT_MUTED);
        }
        for (k, e) in rows.iter().enumerate() {
            let y = area.y + k as f32 * ROW_H - self.scroll;
            if y + ROW_H < area.y || y > area.y + area.h {
                continue;
            }
            if k % 2 == 1 {
                draw_rectangle(area.x, y, area.w, ROW_H, Color::new(1.0, 1.0, 1.0, 0.025));
            }
            let mid = y + ROW_H / 2.0;
            kit::text_mid(&crate::saves::format_date(e.secs), cols[0], mid, kit::FS_SMALL, flat::TEXT_MUTED);
            let kc = match e.kind {
                Kind::Added => Color::new(0.55, 0.95, 0.55, 1.0),
                Kind::Modified => flat::TEXT_BRIGHT,
                Kind::Removed => Color::new(1.0, 0.5, 0.45, 1.0),
            };
            kit::text_mid(e.kind.label(), cols[1], mid, kit::FS_SMALL, kc);
            kit::text_mid(e.category().map_or("", |c| c.label()), cols[2], mid, kit::FS_SMALL, flat::TEXT);
            kit::text_fit(&e.path, cols[3], mid, cols[4] - cols[3] - 10.0, kit::FS_SMALL, flat::TEXT_BRIGHT);
            let sc = if e.source == Source::Engine { flat::TEXT_BRIGHT } else { flat::TEXT };
            kit::text_mid(e.source.label(), cols[4], mid, kit::FS_SMALL, sc);
            let rr = Rect::new(area.x, y, area.w, ROW_H);
            if input.over(rr) && input.over(area) {
                out.tip = Some(if e.source == Source::Engine {
                    format!("{}\n{}", e.path, tips::SOURCE_ENGINE)
                } else {
                    format!("{}\n{}", e.path, tips::SOURCE_EXTERNAL)
                });
            }
        }
        theme::end_text_batch();
        kit::clip(None);
        kit::scrollbar(area, content_h, self.scroll);
    }

    /// "Temizle" onayi (acikken). Ekranin ustunde cizilir.
    pub fn draw_confirm(&mut self, input: &Input, out: &mut Out, tracker: &mut ChangeTracker) {
        if !self.confirm_clear {
            return;
        }
        let body = kit::dialog("Liste temizlensin mi?", 400.0, 100.0);
        let b = kit::dialog_buttons(body, &["Temizle", "Vazgeç"]);
        if kit::button("Temizle", b[0], input, out, Style::Danger, true, "") {
            tracker.clear();
            self.confirm_clear = false;
            self.scroll = 0.0;
        } else if kit::button("Vazgeç", b[1], input, out, Style::Normal, true, "") || is_key_pressed(KeyCode::Escape) {
            self.confirm_clear = false;
        }
    }
}
