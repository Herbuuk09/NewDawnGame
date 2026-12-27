//! Ana menu (logo + dugmeler), Hakkinda penceresi ve yukleme ekrani.
use crate::theme::{self, Style};
use crate::ui::{button, centered_text, panel, progress_bar, UI_ACCENT, UI_MUTED};
use crate::blocks::TORCH;
use crate::character::{clear_light_tint, set_light_tint, Pose};
use crate::ui::{draw_portrait, PortraitCamera};
use macroquad::prelude::*;
use std::collections::HashMap;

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

    /// Dugmeler solda alt alta; sagda, ufuktan dogan logo gunesinin onunde
    /// oyuncunun 3B karakteri (gunesi `theme::draw_menu_backdrop` cizer).
    pub fn draw(
        &mut self,
        player_name: &str,
        textures: &HashMap<(u8, u8), Texture2D>,
        mouse: Vec2,
        clicked: bool,
    ) -> MainMenuAction {
        let mut action = MainMenuAction::None;
        // Hakkinda acikken arkadaki dugmeler tiklanmasin
        let menu_click = clicked && !self.about_open;
        let (sw, sh) = (screen_width(), screen_height());
        let k = theme::menu_scale();
        draw_hero(k, textures);

        let x = 72.0 * k;
        let w = 430.0 * k;
        let half = (w - 10.0 * k) / 2.0;
        let right = x + w - half;
        let row = 48.0 * k;
        let step = 58.0 * k;
        // Sutun ufkun ustunde dikey ortali
        let top = ((sh * 0.80 - 536.0 * k) / 2.0).max(16.0);
        let logo_px = w / theme::logo_width("NEW DAWN", 1.0);
        theme::draw_logo("NEW DAWN", x + w / 2.0, top, logo_px);

        let b = |label: &str, x: f32, y: f32, w: f32, h: f32, s: Style| {
            theme::draw_button(label, x, y, w, h, mouse, menu_click, s, true)
        };
        let y = top + 132.0 * k;
        if b("Maceraya başla!", x, y, w, 76.0 * k, Style::Hero) {
            action = MainMenuAction::Singleplayer;
        }
        if b("Çok Oyunculu", x, y + 88.0 * k, w, 62.0 * k, Style::Normal) {
            action = MainMenuAction::Multiplayer;
        }
        let y = y + 170.0 * k;
        if b("Ayarlar", x, y, half, row, Style::Normal) {
            action = MainMenuAction::Settings;
        }
        if b("Modlar", right, y, half, row, Style::Normal) {
            action = MainMenuAction::Mods;
        }
        if b("Kaynak Paketleri", x, y + step, half, row, Style::Normal) {
            action = MainMenuAction::ResourcePacks;
        }
        if b("Hakkında", right, y + step, half, row, Style::Normal) {
            self.about_open = true;
        }
        if b("Doku Paketi Editörü", x, y + step * 2.0, w, row, Style::Normal) {
            action = MainMenuAction::TextureEditor;
        }
        if b("Oyundan Çık", x, y + step * 3.0 + 12.0 * k, w, row, Style::Danger) {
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

/// Gunesin onunde, elinde mesaleyle duran karakter: menuye dogru bakar,
/// nefes alir.
fn draw_hero(k: f32, textures: &HashMap<(u8, u8), Texture2D>) {
    let sun = theme::menu_sun();
    let feet = vec2(sun.base.x + 10.0 * k, sun.base.y + 34.0 * k);
    // Ayak altinda yumusak golge
    for i in 0..5 {
        let half = (75.0 + i as f32 * 14.0) * k;
        draw_rectangle(feet.x - half, feet.y - 8.0 * k, half * 2.0, 8.0 * k, Color::new(0.0, 0.0, 0.0, 0.10));
    }
    // Kamera 2.4 blokluk bir yuksekligi gosterir; model ~1.87 blok
    let view = PortraitCamera { distance: 8.0, center_y: 0.95, fov_deg: 2.0 * (1.2f32 / 8.0).atan().to_degrees() };
    let side = 330.0 / 1.87 * 2.4 * k;
    let area = Rect::new(feet.x - side / 2.0, feet.y - side * (0.95 + 1.2) / 2.4, side, side);
    let pose = Pose {
        body_yaw: std::f32::consts::FRAC_PI_2 + 0.42,
        time: get_time() as f32,
        held: Some(TORCH),
        ..Default::default()
    };
    // Aksam isigi
    set_light_tint(Color::new(0.95, 0.83, 0.78, 1.0));
    draw_portrait(area, view, &pose, textures);
    clear_light_tint();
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
