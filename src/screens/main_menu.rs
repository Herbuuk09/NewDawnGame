//! Ana menu (logo + dugmeler), Hakkinda penceresi ve yukleme ekrani.
use crate::theme::{self, Style};
use crate::ui::{button, centered_text, panel, progress_bar, UI_ACCENT, UI_MUTED};
use macroquad::prelude::*;

/// Hakkinda ekraninda gorunen yaratici adi (degistirmek icin sadece burayi duzenle)
const GAME_CREATOR: &str = "Serdar";

pub enum MainMenuAction {
    None,
    Singleplayer,
    Multiplayer,
    Settings,
    ResourcePacks,
    Mods,
    /// Doku Paketi Editoru
    TextureEditor,
    Quit,
}

#[derive(Default)]
pub struct MainMenu {
    about_open: bool,
}

impl MainMenu {
    /// ESC: Hakkinda penceresini kapatir
    pub fn escape(&mut self) {
        self.about_open = false;
    }

    pub fn draw(&mut self, player_name: &str, mouse: Vec2, clicked: bool) -> MainMenuAction {
        let mut action = MainMenuAction::None;
        // Hakkinda acikken arkadaki dugmeler tiklanmasin
        let menu_click = clicked && !self.about_open;
        let (sw, sh) = (screen_width(), screen_height());
        let menu_w = (sw - 40.0).min(620.0);
        let mx = (sw - menu_w) / 2.0;
        let row_h = 58.0;
        let gap = 12.0;
        let logo_px = (menu_w / 52.0).clamp(7.0, 13.0);
        let logo_h = logo_px * 8.0;
        // Logo gorseli (gunes) yazinin ustunde; kucuk ekranda kuculur
        let emblem_h = (sh * 0.24).clamp(70.0, 220.0);
        let emblem_gap = 14.0;
        let block_h = emblem_h + emblem_gap + logo_h + 50.0 + row_h * 3.0 + gap * 2.0;
        let emblem_top = ((sh - block_h) / 2.0 - 20.0).max(16.0);
        theme::draw_logo_image(sw / 2.0, emblem_top, emblem_h);
        let logo_top = emblem_top + emblem_h + emblem_gap;
        theme::draw_logo("NEW DAWN", sw / 2.0, logo_top, logo_px);
        let r0 = logo_top + logo_h + 50.0;
        let r1 = r0 + row_h + gap;
        let r2 = r1 + row_h + gap;
        let half = (menu_w - gap) / 2.0;
        // Ikinci satir: "Kaynak Paketleri" uzun, ona daha genis yer
        let unit = (menu_w - gap * 3.0) / 4.6;
        let quarter = unit;
        let packs_w = unit * 1.6;
        let b = |label: &str, x: f32, y: f32, w: f32, s: Style| {
            theme::draw_button(label, x, y, w, row_h, mouse, menu_click, s, true)
        };
        if b("Tek Oyunculu", mx, r0, half, Style::Normal) {
            action = MainMenuAction::Singleplayer;
        } else if b("Çok Oyunculu", mx + half + gap, r0, half, Style::Normal) {
            action = MainMenuAction::Multiplayer;
        } else if b("Ayarlar", mx, r1, quarter, Style::Normal) {
            action = MainMenuAction::Settings;
        } else if b(
            "Kaynak Paketleri",
            mx + quarter + gap,
            r1,
            packs_w,
            Style::Normal,
        ) {
            action = MainMenuAction::ResourcePacks;
        } else if b(
            "Modlar",
            mx + quarter + packs_w + gap * 2.0,
            r1,
            quarter,
            Style::Normal,
        ) {
            action = MainMenuAction::Mods;
        } else if b(
            "Hakkında",
            mx + quarter * 2.0 + packs_w + gap * 3.0,
            r1,
            quarter,
            Style::Normal,
        ) {
            self.about_open = true;
        } else if b("Doku Paketi Editörü", mx, r2, half, Style::Normal) {
            action = MainMenuAction::TextureEditor;
        } else if b("Oyundan Çık", mx + half + gap, r2, half, Style::Danger) {
            action = MainMenuAction::Quit;
        }

        // Alt bilgi: oyuncu adi (launcher'dan gelir) ve surum
        let footer = Color::new(1.0, 1.0, 1.0, 0.85);
        theme::shadow_text(
            &format!("Oyuncu: {}", player_name),
            14.0,
            sh - 14.0,
            20.0,
            footer,
        );
        let ver = format!("New Dawn {}", theme::game_version());
        let vw = theme::text_width(&ver, 20.0);
        theme::shadow_text(&ver, sw - vw - 14.0, sh - 14.0, 20.0, footer);

        if self.about_open {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
            let (pw, ph) = (520.0f32, 300.0f32);
            let px = (sw - pw) / 2.0;
            let py = sh / 2.0 - ph / 2.0;
            panel(px, py, pw, ph);
            centered_text("HAKKINDA", py + 55.0, 44, theme::GOLD);
            centered_text("New Dawn", py + 105.0, 32, LIGHTGRAY);
            centered_text(
                &format!("Sürüm: {}", theme::game_version()),
                py + 150.0,
                28,
                WHITE,
            );
            centered_text(
                &format!("Yaratıcı: {}", GAME_CREATOR),
                py + 190.0,
                28,
                WHITE,
            );
            if button(
                "Geri",
                px + (pw - 200.0) / 2.0,
                py + ph - 76.0,
                200.0,
                48.0,
                mouse,
                clicked,
            ) {
                self.about_open = false;
            }
        }
        action
    }
}

/// Dunya yukleme ekrani
pub fn draw_loading(creating: bool, world_name: &str, seed: u32, progress: f32, phase: &str) {
    let (sw, sh) = (screen_width(), screen_height());
    let bar_w = 560.0f32.min(sw - 60.0);
    let bar_x = (sw - bar_w) / 2.0;
    let bar_y = sh / 2.0;
    centered_text(
        if creating {
            "Dünya oluşturuluyor"
        } else {
            "Dünya yükleniyor"
        },
        bar_y - 70.0,
        44,
        WHITE,
    );
    centered_text(world_name, bar_y - 32.0, 24, UI_ACCENT);
    progress_bar(bar_x, bar_y, bar_w, 22.0, progress);
    theme::text(phase, bar_x, bar_y + 50.0, 20.0, UI_MUTED);
    let pct = format!("%{}", (progress * 100.0).floor() as i32);
    let pw = theme::text_width(&pct, 22.0);
    theme::text(&pct, bar_x + bar_w - pw, bar_y + 50.0, 22.0, WHITE);
    centered_text(
        &format!("Seed: {}", seed),
        bar_y + 96.0,
        18,
        Color::new(0.42, 0.47, 0.54, 1.0),
    );
}
