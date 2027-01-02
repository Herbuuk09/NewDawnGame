//! Yonetici paneli (F12): oyun modu, zaman ve canli dogurma. Dunyanin ustunde
//! acilir; oyun arkada islemeye devam eder.
use crate::daytime;
use crate::mobs::{models, MobKind};
use crate::theme;
use crate::ui::{slider, tooltip, ui_button, Tone, UI_MUTED};
use crate::touch::mouse_wheel;
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AdminAction {
    None,
    Close,
    GodMode(bool),
    Freeze(bool),
    SetTime(f32),
    Spawn(MobKind),
}

/// Hazir saatler
const TIMES: [(&str, f32); 4] = [
    ("Sabah", daytime::MORNING_HOUR),
    ("Öğle", 5.0),
    ("Akşam", 9.8),
    ("Gece", 15.0),
];

const W: f32 = 400.0;
const PAD: f32 = 18.0;
const GAP: f32 = 8.0;
const ROW: f32 = 44.0;
/// Panelin ustunden canli listesine kadar olan yukseklik
const HEAD: f32 = 370.0;
const HOST_ONLY: &str = "Bunu sadece sunucuyu açan kişi yapabilir.";
const FREEZE_TIP: &str = "Oyun ve çizim seçimi durur, kamera serbest gezer. O an görünmediği için çizilmeyen yerler boş kalır.";
const FREEZE_ONLINE: &str = "Çok oyunculuda dondurulamaz.";

#[derive(Default)]
pub struct AdminPanel {
    dragging: bool,
    /// Canli listesinde ilk gorunen satir
    scroll: usize,
}

/// Dogurulabilen canlilar: inek, koyun, zombi ve modeli olan digerleri
/// (oyuncu ile iskelet modelleri canli degildir)
pub fn spawnable() -> Vec<(String, MobKind)> {
    let mut out = vec![("İnek".to_string(), MobKind::Cow), ("Koyun".to_string(), MobKind::Sheep), ("Zombi".to_string(), MobKind::Zombie)];
    for (i, m) in models::registry().iter().enumerate() {
        let name = match m.name.as_str() {
            "cow" | "sheep" | models::ZOMBIE_NAME | models::PLAYER_NAME | models::SKELETON_NAME => continue,
            "chicken" => "Tavuk".to_string(),
            other => other.to_string(),
        };
        out.push((name, MobKind::Custom(i as u8)));
    }
    out
}

/// Ekrana sigan canli satiri sayisi (en az 1)
fn visible_rows(total: usize, screen_h: f32) -> usize {
    let free = screen_h - 140.0 - HEAD - PAD;
    ((free / (ROW + GAP)).floor().max(1.0) as usize).min(total.max(1))
}

impl AdminPanel {
    pub fn close(&mut self) {
        self.dragging = false;
    }

    /// `alone`: tek oyunculu (yalnizca orada dondurulur). `host`: saat ve canlilar degistirilebilir (cok oyunculuda misafir degil)
    pub fn draw(&mut self, god: bool, frozen: bool, hour: f32, alone: bool, host: bool, mouse: Vec2, clicked: bool) -> AdminAction {
        let mobs = spawnable();
        let rows = mobs.len().div_ceil(2);
        let shown = visible_rows(rows, screen_height());
        let h = HEAD + shown as f32 * (ROW + GAP) - GAP + PAD;
        let (px, py) = (24.0, ((screen_height() - 100.0 - h) / 2.0).max(16.0));
        let (x, w) = (px + PAD, W - PAD * 2.0);
        let mut action = AdminAction::None;

        theme::draw_panel(px, py, W, h);
        theme::shadow_text("Yönetici Paneli", x, py + 38.0, 28.0, theme::GOLD);
        if ui_button("X", px + W - PAD - 34.0, py + 13.0, 34.0, 34.0, mouse, clicked, Tone::Danger, true) {
            action = AdminAction::Close;
        }

        let label = |s: &str, y: f32| theme::shadow_text(s, x, y, 20.0, UI_MUTED);

        // Oyun modu: gecerli olan vurgulu
        label("Oyun modu", py + 74.0);
        let half = (w - GAP) / 2.0;
        for (i, (name, on)) in [("God Mode", true), ("Survival Mode", false)].into_iter().enumerate() {
            let bx = x + i as f32 * (half + GAP);
            if theme::draw_tab_button(name, bx, py + 82.0, half, ROW, mouse, clicked, god == on) && god != on {
                action = AdminAction::GodMode(on);
            }
        }

        let freeze_mouse = if alone { mouse } else { vec2(-1.0, -1.0) };
        if theme::draw_tab_button("Oyunu dondur", x, py + 134.0, w, ROW, freeze_mouse, clicked, frozen) {
            action = AdminAction::Freeze(!frozen);
        }

        // Zaman: hazir saatler ve surgu
        label(&format!("Zaman: {} ({})", daytime::clock_text(hour), daytime::phase_name(hour)), py + 206.0);
        let quarter = (w - GAP * 3.0) / 4.0;
        for (i, (name, at)) in TIMES.into_iter().enumerate() {
            let bx = x + i as f32 * (quarter + GAP);
            if ui_button(name, bx, py + 214.0, quarter, ROW, mouse, clicked, Tone::Normal, host) {
                action = AdminAction::SetTime(at);
            }
        }
        let mut value = hour;
        let slider_mouse = if host { mouse } else { vec2(-1.0, -1.0) };
        // En son 19:59: gun donmesin
        let last = daytime::HOURS_PER_DAY - 1.0 / 60.0;
        if slider("Saat", x, py + 266.0, w, 0.0, last, &mut value, slider_mouse, &mut self.dragging) {
            action = AdminAction::SetTime(value);
        }

        // Canlilar: iki sutun, sigmazsa tekerlekle kayar
        label("Canlı doğur", py + HEAD - 12.0);
        let over = crate::ui::hit(mouse, px, py, W, h);
        let wheel = mouse_wheel().1;
        if over && wheel < 0.0 {
            self.scroll += 1;
        } else if over && wheel > 0.0 {
            self.scroll = self.scroll.saturating_sub(1);
        }
        self.scroll = self.scroll.min(rows - shown);
        for (i, (name, kind)) in mobs.iter().skip(self.scroll * 2).take(shown * 2).enumerate() {
            let bx = x + (i % 2) as f32 * (half + GAP);
            let by = py + HEAD + (i / 2) as f32 * (ROW + GAP);
            let name = theme::fit_text(name, half - 20.0, 24.0);
            if ui_button(&name, bx, by, half, ROW, mouse, clicked, Tone::Normal, host) {
                action = AdminAction::Spawn(*kind);
            }
        }
        if crate::ui::hit(mouse, x, py + 134.0, w, ROW) {
            tooltip(if alone { FREEZE_TIP } else { FREEZE_ONLINE }, mouse);
        }
        if !host && crate::ui::hit(mouse, px, py + 192.0, W, h - 192.0) {
            tooltip(HOST_ONLY, mouse);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_list_has_animals_only() {
        let list = spawnable();
        assert_eq!(list[0].1, MobKind::Cow);
        assert_eq!(list[1].1, MobKind::Sheep);
        assert_eq!(list[2].1, MobKind::Zombie);
        assert!(list.iter().any(|(n, _)| n == "Tavuk"));
        for bad in [models::PLAYER_NAME, models::SKELETON_NAME, models::ZOMBIE_NAME, "cow", "sheep"] {
            assert!(list.iter().all(|(n, _)| n != bad), "{bad}");
        }
    }

    #[test]
    fn preset_hours_match_their_names() {
        for (name, hour) in TIMES {
            let want = match name {
                "Akşam" => "Alacakaranlık",
                "Gece" => "Gece",
                _ => "Gündüz",
            };
            assert_eq!(daytime::phase_name(hour), want, "{name}");
        }
    }

    #[test]
    fn list_always_shows_a_row() {
        assert_eq!(visible_rows(2, 1080.0), 2);
        assert_eq!(visible_rows(50, 200.0), 1);
        assert!(visible_rows(50, 1080.0) < 50);
    }
}
