//! Dunya secme ekrani ve kayitli dunya listesi.
use crate::saves::{
    backup_save, delete_save, format_date, format_play_time, list_saves, load_thumbnail,
    rename_save, SaveSummary, MAX_WORLD_NAME,
};
use crate::screens::name_input;
use crate::theme;
use crate::ui::{
    centered_text, draw_world_logo_fallback, hit, panel, text_field, ui_button, TextInput, Tone, UI_ACCENT,
    UI_DANGER, UI_EDGE, UI_MUTED,
};
use crate::touch::mouse_wheel;
use macroquad::prelude::*;
use std::collections::HashMap;
/// Kayitli dunyalar ve logolari (son ekran goruntuleri)
#[derive(Default)]
pub struct WorldList {
    pub saves: Vec<SaveSummary>,
    pub thumbs: HashMap<String, Texture2D>,
}

impl WorldList {
    /// Listeyi ve logolari diskten yeniden okur
    pub fn refresh(&mut self) {
        self.saves = list_saves();
        self.thumbs = self
            .saves
            .iter()
            .filter_map(|s| load_thumbnail(&s.folder).map(|t| (s.folder.clone(), t)))
            .collect();
    }
}

// ======================= DUNYA SECME =======================
pub enum WorldSelectAction {
    None,
    Play(SaveSummary),
    NewWorld,
    Back,
}

pub struct WorldSelectScreen {
    selected: Option<usize>,
    scroll: usize,
    /// (dunya, tiklama ani): cift tiklama ile oyna
    last_click: (usize, f64),
    /// Acik "yeniden adlandir" penceresindeki yazi
    rename_input: Option<TextInput>,
    confirm_delete: bool,
    /// Alt bilgi mesaji ve kalan gosterim suresi
    message: (String, f32),
}

impl Default for WorldSelectScreen {
    fn default() -> Self {
        WorldSelectScreen {
            selected: None,
            scroll: 0,
            last_click: (usize::MAX, 0.0),
            rename_input: None,
            confirm_delete: false,
            message: (String::new(), 0.0),
        }
    }
}

impl WorldSelectScreen {
    /// Ekran acilirken: ilk dunya secili, pencereler kapali
    pub fn open(&mut self, list: &WorldList) {
        *self = WorldSelectScreen {
            selected: if list.saves.is_empty() { None } else { Some(0) },
            message: std::mem::take(&mut self.message),
            ..Default::default()
        };
    }

    pub fn show_message(&mut self, text: String, secs: f32) {
        self.message = (text, secs);
    }

    /// ESC: acik pencere varsa onu kapatir (true), yoksa false
    pub fn close_modal(&mut self) -> bool {
        let had = self.rename_input.is_some() || self.confirm_delete;
        self.rename_input = None;
        self.confirm_delete = false;
        had
    }

    /// Yeniden adlandirma penceresine yazi
    pub fn handle_typing(&mut self, typed: &[char]) {
        if let Some(input) = self.rename_input.as_mut() {
            input.handle_keys(typed);
        }
    }

    pub fn draw(
        &mut self,
        list: &mut WorldList,
        mouse: Vec2,
        clicked: bool,
        dt: f32,
    ) -> WorldSelectAction {
        let mut action = WorldSelectAction::None;
        let (sw, sh) = (screen_width(), screen_height());
        let modal = self.rename_input.is_some() || self.confirm_delete;
        let click = clicked && !modal;
        let list_w = (sw - 60.0).min(920.0);
        let lx = (sw - list_w) / 2.0;
        centered_text("DÜNYALARIM", 60.0, 52, WHITE);
        centered_text(
            &format!("{} kayıtlı dünya", list.saves.len()),
            90.0,
            20,
            UI_MUTED,
        );
        let list_top = 112.0;
        let list_bottom = (sh - 150.0).max(list_top + 130.0);
        panel(lx, list_top, list_w, list_bottom - list_top);
        let card_h = 104.0;
        let card_gap = 8.0;
        let inner_top = list_top + 12.0;
        let visible = (((list_bottom - inner_top) / (card_h + card_gap)).floor() as usize).max(1);
        if !modal {
            let wheel = mouse_wheel().1;
            if wheel > 0.0 {
                self.scroll = self.scroll.saturating_sub(1);
            } else if wheel < 0.0 {
                self.scroll += 1;
            }
            if !list.saves.is_empty() {
                let last = list.saves.len() - 1;
                let mut moved = false;
                if is_key_pressed(KeyCode::Down) {
                    self.selected = Some(self.selected.map_or(0, |i| (i + 1).min(last)));
                    moved = true;
                }
                if is_key_pressed(KeyCode::Up) {
                    self.selected = Some(self.selected.map_or(0, |i| i.saturating_sub(1)));
                    moved = true;
                }
                if let (true, Some(i)) = (moved, self.selected) {
                    if i < self.scroll {
                        self.scroll = i;
                    } else if i >= self.scroll + visible {
                        self.scroll = i + 1 - visible;
                    }
                }
            }
        }
        self.scroll = self.scroll.min(list.saves.len().saturating_sub(visible));

        let mut play_index: Option<usize> = None;
        if list.saves.is_empty() {
            centered_text("Henüz bir dünyan yok", list_top + 90.0, 30, WHITE);
        }
        for (row, (i, save)) in list
            .saves
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(visible)
            .enumerate()
        {
            let cx = lx + 12.0;
            let cw = list_w
                - 24.0
                - if list.saves.len() > visible {
                    12.0
                } else {
                    0.0
                };
            let cy = inner_top + row as f32 * (card_h + card_gap);
            let is_sel = self.selected == Some(i);
            let hover = !modal && hit(mouse, cx, cy, cw, card_h);
            let bg = if is_sel {
                Color::new(0.42, 0.24, 0.16, 1.0)
            } else if hover {
                Color::new(0.28, 0.17, 0.15, 1.0)
            } else {
                Color::new(0.20, 0.13, 0.13, 1.0)
            };
            draw_rectangle(cx, cy, cw, card_h, bg);
            draw_rectangle_lines(
                cx,
                cy,
                cw,
                card_h,
                if is_sel { 2.0 } else { 1.0 },
                if is_sel { UI_ACCENT } else { UI_EDGE },
            );
            if is_sel {
                draw_rectangle(cx, cy, 5.0, card_h, UI_ACCENT);
            }
            // Dunyanin logosu (son goruntusu)
            let (iw, ih) = (160.0, 90.0);
            let (ix, iy) = (cx + 12.0, cy + 7.0);
            if let Some(tex) = list.thumbs.get(&save.folder) {
                draw_texture_ex(
                    tex,
                    ix,
                    iy,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(iw, ih)),
                        ..Default::default()
                    },
                );
                draw_rectangle_lines(ix, iy, iw, ih, 1.0, UI_EDGE);
            } else {
                draw_world_logo_fallback(ix, iy, iw, ih, save.seed);
            }
            let logo_hover = hover && hit(mouse, ix, iy, iw, ih);
            if logo_hover {
                draw_rectangle(ix, iy, iw, ih, Color::new(0.0, 0.0, 0.0, 0.45));
                let (mx, my) = (ix + iw / 2.0, iy + ih / 2.0);
                draw_triangle(
                    vec2(mx - 12.0, my - 16.0),
                    vec2(mx - 12.0, my + 16.0),
                    vec2(mx + 16.0, my),
                    WHITE,
                );
            }
            let tx = ix + iw + 18.0;
            theme::text(&save.name, tx, cy + 32.0, 28.0, WHITE);
            let mode = if save.god_mode {
                "Tanrı modu"
            } else {
                "Hayatta kalma"
            };
            let md = theme::measure(mode, 18.0);
            let badge_x = cx + cw - md.width - 26.0;
            draw_rectangle(
                badge_x,
                cy + 12.0,
                md.width + 14.0,
                24.0,
                if save.god_mode {
                    Color::new(0.38, 0.29, 0.08, 1.0)
                } else {
                    Color::new(0.10, 0.30, 0.20, 1.0)
                },
            );
            theme::text(mode, badge_x + 7.0, cy + 29.0, 18.0, WHITE);
            theme::text(
                &format!(
                    "Oluşturuldu: {}     Son oynama: {}",
                    format_date(save.created),
                    format_date(save.last_played)
                ),
                tx,
                cy + 60.0,
                19.0,
                UI_MUTED,
            );
            theme::text(
                &format!(
                    "Oynama süresi: {}     Seed: {}",
                    format_play_time(save.play_time),
                    save.seed
                ),
                tx,
                cy + 86.0,
                19.0,
                UI_MUTED,
            );
            if hover && click {
                let now = get_time();
                // Logoya tek tik ya da karta cift tik: oyna
                if logo_hover || (self.last_click.0 == i && now - self.last_click.1 < 0.4) {
                    play_index = Some(i);
                }
                self.selected = Some(i);
                self.last_click = (i, now);
            }
        }
        // Kaydirma cubugu
        if list.saves.len() > visible {
            let track_x = lx + list_w - 18.0;
            let track_h = list_bottom - inner_top - 12.0;
            draw_rectangle(
                track_x,
                inner_top,
                6.0,
                track_h,
                Color::new(0.1, 0.12, 0.16, 1.0),
            );
            let thumb_h = (track_h * visible as f32 / list.saves.len() as f32).max(24.0);
            let max_scroll = (list.saves.len() - visible) as f32;
            let thumb_y = inner_top + (track_h - thumb_h) * self.scroll as f32 / max_scroll;
            draw_rectangle(track_x, thumb_y, 6.0, thumb_h, UI_EDGE);
        }

        // Alt dugmeler
        let sel = self.selected.filter(|i| *i < list.saves.len());
        let has_sel = sel.is_some();
        let fy = list_bottom + 20.0;
        let half = (list_w - 12.0) / 2.0;
        let quarter = (list_w - 36.0) / 4.0;
        if ui_button(
            "Oyna",
            lx,
            fy,
            half,
            50.0,
            mouse,
            click,
            Tone::Accent,
            has_sel,
        ) || (has_sel && !modal && is_key_pressed(KeyCode::Enter))
        {
            play_index = sel;
        }
        if ui_button(
            "Yeni Dünya",
            lx + half + 12.0,
            fy,
            half,
            50.0,
            mouse,
            click,
            Tone::Normal,
            true,
        ) {
            action = WorldSelectAction::NewWorld;
        }
        let ry = fy + 62.0;
        if ui_button(
            "Yeniden Adlandır",
            lx,
            ry,
            quarter,
            46.0,
            mouse,
            click,
            Tone::Normal,
            has_sel,
        ) {
            if let Some(i) = sel {
                let mut input = name_input(MAX_WORLD_NAME, &list.saves[i].name);
                input.select_all();
                self.rename_input = Some(input);
            }
        }
        if ui_button(
            "Yedekle",
            lx + (quarter + 12.0),
            ry,
            quarter,
            46.0,
            mouse,
            click,
            Tone::Normal,
            has_sel,
        ) {
            if let Some(i) = sel {
                match backup_save(&list.saves[i]) {
                    Ok(name) => {
                        list.refresh();
                        self.message = (format!("Yedek oluşturuldu: {}", name), 3.5);
                    }
                    Err(error) => self.message = (format!("Yedeklenemedi: {}", error), 4.0),
                }
            }
        }
        if ui_button(
            "Sil",
            lx + (quarter + 12.0) * 2.0,
            ry,
            quarter,
            46.0,
            mouse,
            click,
            Tone::Danger,
            has_sel,
        ) {
            self.confirm_delete = true;
        }
        if ui_button(
            "Geri",
            lx + (quarter + 12.0) * 3.0,
            ry,
            quarter,
            46.0,
            mouse,
            click,
            Tone::Normal,
            true,
        ) {
            action = WorldSelectAction::Back;
        }
        if self.message.1 > 0.0 {
            self.message.1 -= dt;
            let a = self.message.1.clamp(0.0, 1.0);
            centered_text(
                &self.message.0,
                sh - 10.0,
                20,
                Color::new(1.0, 0.88, 0.45, a),
            );
        }

        if let Some(save) = play_index.and_then(|i| list.saves.get(i)) {
            action = WorldSelectAction::Play(save.clone());
        }

        // ---- Yeniden adlandirma penceresi ----
        if let Some(mut input) = self.rename_input.take() {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
            let (pw, ph) = (540.0f32.min(sw - 40.0), 214.0);
            let (px, py) = ((sw - pw) / 2.0, (sh - ph) / 2.0);
            panel(px, py, pw, ph);
            theme::text(
                "Dünyayı yeniden adlandır",
                px + 24.0,
                py + 42.0,
                28.0,
                WHITE,
            );
            text_field(
                "Yeni isim",
                &mut input,
                "Dünya adı",
                px + 24.0,
                py + 86.0,
                pw - 48.0,
                true,
                mouse,
                clicked,
            );
            let value = input.text().to_string();
            let valid = !value.trim().is_empty();
            let mut keep = true;
            let bw2 = (pw - 60.0) / 2.0;
            if ui_button(
                "Kaydet",
                px + 24.0,
                py + ph - 62.0,
                bw2,
                44.0,
                mouse,
                clicked,
                Tone::Accent,
                valid,
            ) || (valid && is_key_pressed(KeyCode::Enter))
            {
                if let Some(i) = sel {
                    match rename_save(&list.saves[i], &value) {
                        Ok(()) => {
                            let folder = list.saves[i].folder.clone();
                            list.refresh();
                            self.selected = list.saves.iter().position(|s| s.folder == folder);
                            self.message = ("İsim değiştirildi".to_string(), 2.5);
                        }
                        Err(error) => self.message = (error, 3.5),
                    }
                }
                keep = false;
            } else if ui_button(
                "İptal",
                px + 36.0 + bw2,
                py + ph - 62.0,
                bw2,
                44.0,
                mouse,
                clicked,
                Tone::Normal,
                true,
            ) {
                keep = false;
            }
            if keep {
                self.rename_input = Some(input);
            }
        }

        // ---- Silme onayi ----
        if self.confirm_delete {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
            let (pw, ph) = (540.0f32.min(sw - 40.0), 180.0);
            let (px, py) = ((sw - pw) / 2.0, (sh - ph) / 2.0);
            panel(px, py, pw, ph);
            draw_rectangle(px, py, pw, 3.0, UI_DANGER);
            let name = sel.map(|i| list.saves[i].name.clone()).unwrap_or_default();
            theme::text(
                &format!("\"{}\" silinsin mi?", name),
                px + 24.0,
                py + 46.0,
                28.0,
                WHITE,
            );
            theme::text(
                "Bu işlem geri alınamaz.",
                px + 24.0,
                py + 82.0,
                20.0,
                UI_MUTED,
            );
            let bw2 = (pw - 60.0) / 2.0;
            if ui_button(
                "Kalıcı Olarak Sil",
                px + 24.0,
                py + ph - 62.0,
                bw2,
                44.0,
                mouse,
                clicked,
                Tone::Danger,
                sel.is_some(),
            ) {
                if let Some(i) = sel {
                    match delete_save(&list.saves[i]) {
                        Ok(()) => self.message = (format!("\"{}\" silindi", name), 2.5),
                        Err(error) => self.message = (format!("Silinemedi: {}", error), 4.0),
                    }
                    list.refresh();
                    self.selected = if list.saves.is_empty() {
                        None
                    } else {
                        Some(i.min(list.saves.len() - 1))
                    };
                }
                self.confirm_delete = false;
            } else if ui_button(
                "Vazgeç",
                px + 36.0 + bw2,
                py + ph - 62.0,
                bw2,
                44.0,
                mouse,
                clicked,
                Tone::Normal,
                true,
            ) {
                self.confirm_delete = false;
            }
        }

        action
    }
}
