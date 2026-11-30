//! Yeni dunya olusturma ekrani.
use crate::saves::{unique_folder, MAX_WORLD_NAME};
use crate::screens::edit_text;
use crate::ui::{centered_text, panel, text_field, ui_button, Tone, UI_MUTED};
use macroquad::prelude::*;
// ======================= YENI DUNYA =======================
pub enum WorldCreateAction {
    None,
    Create {
        name: String,
        seed: String,
        god_mode: bool,
    },
    Cancel,
}

#[derive(Default)]
pub struct WorldCreateScreen {
    name: String,
    seed: String,
    /// 0 = isim, 1 = seed
    focus: usize,
    settings_open: bool,
    god_mode: bool,
    backspace_timer: f32,
}

impl WorldCreateScreen {
    pub fn open(&mut self) {
        *self = WorldCreateScreen {
            name: "Yeni Dünya".to_string(),
            ..Default::default()
        };
    }

    /// Olcum ekran goruntusu: ad yazili, ayarlar acik, seed odakta
    pub fn bench_fill(&mut self, name: &str) {
        self.name = name.to_string();
        self.seed = "Çınar".to_string();
        self.settings_open = true;
        self.focus = 1;
    }

    fn create_action(&self) -> WorldCreateAction {
        let name = self.name.trim();
        WorldCreateAction::Create {
            name: if name.is_empty() { "Yeni Dünya" } else { name }.to_string(),
            seed: self.seed.clone(),
            god_mode: self.god_mode,
        }
    }

    /// Secili alana yazi; Tab alan degistirir
    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        let target = if self.focus == 0 {
            Some((&mut self.name, MAX_WORLD_NAME))
        } else if self.settings_open {
            Some((&mut self.seed, 24))
        } else {
            None
        };
        if let Some((text, max)) = target {
            edit_text(text, typed, max, &mut self.backspace_timer, dt);
        }
        if is_key_pressed(KeyCode::Tab) {
            self.focus = if self.focus == 0 && self.settings_open {
                1
            } else {
                0
            };
        }
    }

    pub fn draw(&mut self, mouse: Vec2, clicked: bool) -> WorldCreateAction {
        let mut action = WorldCreateAction::None;
        let (sw, sh) = (screen_width(), screen_height());
        let pw = 600.0f32.min(sw - 40.0);
        let ph = if self.settings_open { 434.0 } else { 280.0 };
        let px = (sw - pw) / 2.0;
        let py = ((sh - ph) / 2.0).max(90.0);
        centered_text("YENİ DÜNYA", py - 26.0, 48, WHITE);
        panel(px, py, pw, ph);
        let fx = px + 28.0;
        let fw = pw - 56.0;
        if text_field(
            "Dünya adı",
            &self.name,
            "Yeni Dünya",
            fx,
            py + 52.0,
            fw,
            self.focus == 0,
            mouse,
            clicked,
        ) {
            self.focus = 0;
        }
        let shown_name = if self.name.trim().is_empty() {
            "Yeni Dünya"
        } else {
            self.name.trim()
        };
        crate::theme::text(
            &format!("Kayıt klasörü: saves/{}", unique_folder(shown_name, 0)),
            fx,
            py + 118.0,
            18.0,
            UI_MUTED,
        );
        let toggle_y = py + 140.0;
        if ui_button(
            if self.settings_open {
                "Dünya ayarları   [-]"
            } else {
                "Dünya ayarları   [+]"
            },
            fx,
            toggle_y,
            fw,
            44.0,
            mouse,
            clicked,
            Tone::Normal,
            true,
        ) {
            self.settings_open = !self.settings_open;
            self.focus = if self.settings_open { 1 } else { 0 };
        }
        let mut by = toggle_y + 64.0;
        if self.settings_open {
            if text_field(
                "Seed (dünya kodu)",
                &self.seed,
                "",
                fx,
                by + 22.0,
                fw,
                self.focus == 1,
                mouse,
                clicked,
            ) {
                self.focus = 1;
            }
            if ui_button(
                if self.god_mode {
                    "Oyun modu: Tanrı"
                } else {
                    "Oyun modu: Hayatta kalma"
                },
                fx,
                by + 88.0,
                fw,
                44.0,
                mouse,
                clicked,
                Tone::Normal,
                true,
            ) {
                self.god_mode = !self.god_mode;
            }
            by += 152.0;
        }
        let half = (fw - 12.0) / 2.0;
        if ui_button(
            "Dünyayı Oluştur",
            fx,
            by,
            half,
            52.0,
            mouse,
            clicked,
            Tone::Accent,
            true,
        ) || is_key_pressed(KeyCode::Enter)
        {
            action = self.create_action();
        } else if ui_button(
            "İptal",
            fx + half + 12.0,
            by,
            half,
            52.0,
            mouse,
            clicked,
            Tone::Normal,
            true,
        ) {
            action = WorldCreateAction::Cancel;
        }
        action
    }
}
