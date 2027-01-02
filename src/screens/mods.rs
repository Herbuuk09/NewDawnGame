//! Modlar ekrani: yuklu modlar, durumlari (yuklendi / uyari / hata), mods
//! klasorunu acma ve oyunu kapatmadan yeniden yukleme.
use crate::mods::registry;
use crate::theme::{self, Style};
use crate::touch::mouse_wheel;
use macroquad::prelude::*;

pub enum ModsAction {
    None,
    Back,
    OpenFolder,
    /// mods klasorunu yeniden tara
    Reload,
}

#[derive(Default)]
pub struct ModsScreen {
    scroll: usize,
    /// Son yeniden yuklemenin sonucu ve zamani (birkac saniye gorunur)
    status: Option<(String, f64)>,
}

const CARD_H: f32 = 92.0;

impl ModsScreen {
    /// Yeniden yukleme bitince ekranda kisa sure gosterilecek mesaj
    pub fn show_status(&mut self, text: String) {
        self.status = Some((text, get_time()));
    }

    pub fn draw(&mut self, mouse: Vec2, clicked: bool) -> ModsAction {
        let reg = registry();
        let (sw, sh) = (screen_width(), screen_height());
        let w = (sw - 60.0).min(760.0);
        let x = (sw - w) / 2.0;
        let top = 30.0;
        let h = sh - top - 30.0;
        theme::draw_panel(x, top, w, h);
        theme::centered_shadow_text("MODLAR", sw / 2.0, top + 52.0, 40.0, theme::GOLD);
        let sub = format!("{} mod yüklü  -  {} mod klasörde", reg.loaded_count(), reg.mods.len());
        theme::centered_shadow_text(&sub, sw / 2.0, top + 80.0, 16.0, Color::new(1.0, 0.92, 0.8, 0.85));

        let list_top = top + 100.0;
        let list_h = h - 100.0 - 80.0;
        let visible = ((list_h / (CARD_H + 8.0)).floor() as usize).max(1);
        let max_scroll = reg.mods.len().saturating_sub(visible);
        let wheel = mouse_wheel().1;
        if wheel < 0.0 {
            self.scroll = (self.scroll + 1).min(max_scroll);
        } else if wheel > 0.0 {
            self.scroll = self.scroll.saturating_sub(1);
        }
        self.scroll = self.scroll.min(max_scroll);

        if reg.mods.is_empty() {
            theme::centered_shadow_text("Hiç mod yok.", sw / 2.0, list_top + 60.0, 20.0, WHITE);
        }
        for (row, m) in reg.mods.iter().skip(self.scroll).take(visible).enumerate() {
            let cy = list_top + row as f32 * (CARD_H + 8.0);
            let cx = x + 24.0;
            let cw = w - 48.0;
            theme::draw_field(cx, cy, cw, CARD_H, false, false);
            let (status, color) = match (&m.error, m.warnings.is_empty()) {
                (Some(_), _) => ("HATA", Color::new(1.0, 0.45, 0.40, 1.0)),
                (None, false) => ("UYARI", Color::new(1.0, 0.80, 0.35, 1.0)),
                (None, true) => ("YÜKLENDİ", Color::new(0.55, 1.0, 0.55, 1.0)),
            };
            let title = if m.version.is_empty() {
                m.name.clone()
            } else {
                format!("{}  {}", m.name, m.version)
            };
            let title = if title.is_empty() { m.id.clone() } else { title };
            theme::shadow_text(&title, cx + 14.0, cy + 28.0, 24.0, WHITE);
            let stw = theme::text_width(status, 18.0);
            theme::shadow_text(status, cx + cw - stw - 14.0, cy + 26.0, 18.0, color);
            let line2 = match &m.error {
                Some(e) => e.clone(),
                None => {
                    let mut s = format!(
                        "{} blok, {} eşya, {} tarif{}",
                        m.blocks,
                        m.items,
                        m.recipes,
                        if m.script.is_some() { ", betik" } else { "" }
                    );
                    if !m.author.is_empty() {
                        s = format!("Yapan: {}  -  {}", m.author, s);
                    }
                    s
                }
            };
            theme::text(&theme::fit_text(&line2, cw - 28.0, 17.0), cx + 14.0, cy + 52.0, 17.0, Color::new(0.9, 0.85, 0.8, 1.0));
            let line3 = if let Some(wr) = m.warnings.first() {
                format!("Uyarı: {}{}", wr, if m.warnings.len() > 1 { format!(" (+{} daha)", m.warnings.len() - 1) } else { String::new() })
            } else {
                m.description.clone()
            };
            theme::text(&theme::fit_text(&line3, cw - 28.0, 16.0), cx + 14.0, cy + 76.0, 16.0, Color::new(0.75, 0.72, 0.70, 1.0));
        }
        if max_scroll > 0 {
            let t = format!("{}/{}", self.scroll + 1, max_scroll + 1);
            theme::shadow_text(&t, x + 24.0, top + h - 86.0, 16.0, Color::new(1.0, 1.0, 1.0, 0.7));
        }

        let by = top + h - 70.0;
        let bw = (w - 48.0 - 24.0) / 3.0;
        let col = |i: f32| x + 24.0 + i * (bw + 12.0);
        let mut action = ModsAction::None;
        if theme::draw_button("Klasörü Aç", col(0.0), by, bw, 50.0, mouse, clicked, Style::Normal, true) {
            action = ModsAction::OpenFolder;
        }
        if theme::draw_button("Yeniden Yükle", col(1.0), by, bw, 50.0, mouse, clicked, Style::Normal, true) {
            action = ModsAction::Reload;
        }
        if theme::draw_button("Geri", col(2.0), by, bw, 50.0, mouse, clicked, Style::Primary, true) {
            action = ModsAction::Back;
        }
        // Son yeniden yuklemenin sonucu birkac saniye gorunur
        if let Some((text, at)) = &self.status {
            if get_time() - at < 4.0 {
                theme::centered_shadow_text(text, sw / 2.0, top + h - 8.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.95));
            }
        }
        action
    }
}
