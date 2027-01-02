//! Ayarlar ekraninin sekmeleri: her sekme kendi cizim fonksiyonunda. Hepsi
//! SettingsScreen::draw icinden, ayni sirayla cagrilir.
use super::{
    display_columns, right_row_y, tips, Hover, SettingsAction, SettingsScreen, TAB_CULLING,
};
use crate::display::{apply_display, resolution_label, DISPLAY_MODE_NAMES};
use crate::render::{AA_MAX, AA_NAMES, MIPMAP_MAX, MIPMAP_NAMES, SHADOW_MAX, SHADOW_NAMES};
use crate::resource_packs::ResourcePack;
use crate::settings::{binding_key, key_name, Settings, MAX_FOV, MAX_VOICE_VOLUME, MIN_FOV};
use crate::theme;
use crate::touch::mouse_wheel;
use crate::ui::{button, centered_text, slider};
use crate::{
    CHUNK_LOADING_NAMES, FPS_SLIDER_MAX, MAX_MOB_RADIUS, MAX_LOD_DISTANCE, MAX_VIEW_DISTANCE,
    MIN_MOB_RADIUS, MIN_FPS_LIMIT,
    MIN_LOD_DISTANCE, MIN_VIEW_DISTANCE, QUALITY_NAMES,
};
use macroquad::prelude::*;

impl SettingsScreen {
    /// Sekme 0: Goruntu
    pub(super) fn draw_display_tab(
        &mut self,
        settings: &mut Settings,
        resolution_list: &[(u32, u32)],
        borderless_pending: &mut u32,
        content_y: f32,
        mouse: Vec2,
        clicked: bool,
        hover: &mut Hover,
    ) {
        let (left_x, right_x, panel_w) = display_columns();
        let setting_y = |i: f32| content_y + i * 70.0;
        let right_y = right_row_y;

        // ---- Sol sutun ----
        hover.track(
            mouse,
            left_x,
            setting_y(0.0),
            panel_w,
            62.0,
            tips::VIEW_DISTANCE,
        );
        hover.track(mouse, left_x, setting_y(1.0), panel_w, 52.0, tips::LOD);
        hover.track(
            mouse,
            left_x,
            setting_y(1.85),
            panel_w,
            62.0,
            if settings.lod_enabled {
                tips::LOD_DISTANCE
            } else {
                tips::LOD_DISTANCE_OFF
            },
        );
        hover.track(
            mouse,
            left_x,
            setting_y(2.85),
            panel_w,
            62.0,
            tips::FPS_LIMIT,
        );
        hover.track(
            mouse,
            left_x,
            setting_y(3.85),
            panel_w,
            62.0,
            tips::ENTITY_DISTANCE,
        );
        hover.track(
            mouse,
            right_x,
            right_y(0.0),
            panel_w,
            48.0,
            tips::DISPLAY_MODE,
        );
        hover.track(
            mouse,
            right_x,
            right_y(1.0),
            panel_w,
            48.0,
            tips::RESOLUTION,
        );
        hover.track(
            mouse,
            right_x,
            right_y(2.0),
            panel_w,
            48.0,
            tips::GRAPHICS_QUALITY,
        );
        // Yan yana iki yarim dugme: vsync ve ekran karti, kenar yumusatma ve mipmap
        let half_w = (panel_w - 8.0) / 2.0;
        hover.track(mouse, right_x, right_y(3.0), half_w, 48.0, tips::VSYNC);
        hover.track(mouse, right_x + half_w + 8.0, right_y(3.0), half_w, 48.0, &format!("{} Şu an: {}.", tips::GPU, crate::gpu::name().0));
        hover.track(mouse, right_x, right_y(5.0), half_w, 48.0, tips::ANTI_ALIASING);
        hover.track(mouse, right_x + half_w + 8.0, right_y(5.0), half_w, 48.0, tips::MIPMAP);
        hover.track(
            mouse,
            right_x,
            right_y(4.0),
            panel_w,
            48.0,
            tips::CULLING_TAB,
        );

        let mut view_value = settings.view_distance as f32;
        let mut view_dragging = self.dragging_slider == Some(1);
        if slider(
            "Chunk sayısı",
            left_x,
            setting_y(0.0),
            panel_w,
            MIN_VIEW_DISTANCE as f32,
            MAX_VIEW_DISTANCE as f32,
            &mut view_value,
            mouse,
            &mut view_dragging,
        ) {
            settings.view_distance = view_value.round() as i32;
            settings.request_save();
        }
        if view_dragging {
            self.dragging_slider = Some(1);
        } else if self.dragging_slider == Some(1) {
            self.dragging_slider = None;
        }

        let lod_label = format!(
            "LOD: {}",
            if settings.lod_enabled {
                "Açık"
            } else {
                "Kapalı"
            }
        );
        if button(
            &lod_label,
            left_x,
            setting_y(1.0),
            panel_w,
            52.0,
            mouse,
            clicked,
        ) {
            settings.lod_enabled = !settings.lod_enabled;
            settings.request_save();
        }

        if settings.lod_enabled {
            let mut lod_value = settings.lod_distance as f32;
            let mut lod_dragging = self.dragging_slider == Some(2);
            if slider(
                "LOD mesafesi (ek chunk)",
                left_x,
                setting_y(1.85),
                panel_w,
                MIN_LOD_DISTANCE as f32,
                MAX_LOD_DISTANCE as f32,
                &mut lod_value,
                mouse,
                &mut lod_dragging,
            ) {
                settings.lod_distance = lod_value.round() as i32;
                settings.request_save();
            }
            if lod_dragging {
                self.dragging_slider = Some(2);
            } else if self.dragging_slider == Some(2) {
                self.dragging_slider = None;
            }
        } else {
            // Aciklama ipucunda; burada yalnizca durum
            let y = setting_y(1.85);
            theme::draw_panel(left_x, y, panel_w, 62.0);
            theme::text("LOD mesafesi: Kapalı", left_x + 14.0, y + 38.0, 22.0, GRAY);
        }

        let mut fps_value = if settings.fps_limit == 0 {
            FPS_SLIDER_MAX
        } else {
            settings.fps_limit as f32
        };
        let mut fps_dragging = self.dragging_slider == Some(0);
        if slider(
            "FPS sınırı",
            left_x,
            setting_y(2.85),
            panel_w,
            MIN_FPS_LIMIT as f32,
            FPS_SLIDER_MAX,
            &mut fps_value,
            mouse,
            &mut fps_dragging,
        ) {
            settings.fps_limit = if fps_value >= FPS_SLIDER_MAX - 0.5 {
                0
            } else {
                fps_value.round() as u32
            };
            settings.request_save();
        }
        if fps_dragging {
            self.dragging_slider = Some(0);
        } else if self.dragging_slider == Some(0) {
            self.dragging_slider = None;
        }

        let mut entity_value = settings.mob_radius as f32;
        let mut entity_dragging = self.dragging_slider == Some(4);
        if slider(
            "Varlık mesafesi",
            left_x,
            setting_y(3.85),
            panel_w,
            MIN_MOB_RADIUS as f32,
            MAX_MOB_RADIUS as f32,
            &mut entity_value,
            mouse,
            &mut entity_dragging,
        ) {
            settings.mob_radius = entity_value.round() as i32;
            settings.request_save();
        }
        if entity_dragging {
            self.dragging_slider = Some(4);
        } else if self.dragging_slider == Some(4) {
            self.dragging_slider = None;
        }

        // ---- Sag sutun ----
        let mode_label = format!(
            "Ekran: {}",
            DISPLAY_MODE_NAMES[settings.display_mode.min(2)]
        );
        if button(
            &mode_label,
            right_x,
            right_y(0.0),
            panel_w,
            48.0,
            mouse,
            clicked,
        ) {
            settings.display_mode = (settings.display_mode + 1) % 3;
            settings.fullscreen = settings.display_mode != 2;
            *borderless_pending = apply_display(settings.display_mode, settings.resolution);
            settings.request_save();
        }

        // Cozunurluk: < deger >
        let ry = right_y(1.0);
        let arrow_w = 48.0;
        let res_index = resolution_list
            .iter()
            .position(|r| *r == settings.resolution)
            .unwrap_or(0);
        let mut new_index = res_index;
        if button("<", right_x, ry, arrow_w, 48.0, mouse, clicked) {
            new_index = if res_index == 0 {
                resolution_list.len() - 1
            } else {
                res_index - 1
            };
        }
        if button(
            ">",
            right_x + panel_w - arrow_w,
            ry,
            arrow_w,
            48.0,
            mouse,
            clicked,
        ) {
            new_index = (res_index + 1) % resolution_list.len();
        }
        let mid_x = right_x + arrow_w + 6.0;
        let mid_w = panel_w - arrow_w * 2.0 - 12.0;
        theme::draw_field(mid_x, ry, mid_w, 48.0, false, false);
        let res_text = resolution_label(resolution_list[res_index], settings.display_mode);
        let res_w = theme::text_width(&res_text, 24.0);
        theme::text(
            &res_text,
            mid_x + (mid_w - res_w) / 2.0,
            ry + 31.0,
            24.0,
            WHITE,
        );
        if new_index != res_index {
            settings.resolution = resolution_list[new_index];
            if settings.display_mode == 2 {
                apply_display(2, settings.resolution);
            }
            settings.request_save();
        }

        let graphics_label = format!(
            "Grafik kalitesi: {}",
            QUALITY_NAMES[settings.graphics_quality.min(2)]
        );
        if button(
            &graphics_label,
            right_x,
            right_y(2.0),
            panel_w,
            48.0,
            mouse,
            clicked,
        ) {
            settings.graphics_quality = (settings.graphics_quality + 1) % 3;
            settings.request_save();
        }

        let vsync_label = format!("VSync: {}", if settings.vsync { "Açık" } else { "Kapalı" });
        if button(
            &vsync_label,
            right_x,
            right_y(3.0),
            half_w,
            48.0,
            mouse,
            clicked,
        ) {
            settings.vsync = !settings.vsync;
            settings.request_save();
        }
        let gpu_label = format!("Kart: {}", if settings.integrated_gpu { "Dahili" } else { "Harici" });
        if button(&gpu_label, right_x + half_w + 8.0, right_y(3.0), half_w, 48.0, mouse, clicked) {
            settings.integrated_gpu = !settings.integrated_gpu;
            settings.request_save();
        }

        let aa_label = format!("AA: {}", AA_NAMES[settings.anti_aliasing.min(AA_MAX)]);
        if button(&aa_label, right_x, right_y(5.0), half_w, 48.0, mouse, clicked) {
            settings.anti_aliasing = (settings.anti_aliasing + 1) % (AA_MAX + 1);
            settings.request_save();
        }
        let mip_label = format!("Mipmap: {}", MIPMAP_NAMES[settings.mipmap.min(MIPMAP_MAX)]);
        if button(
            &mip_label,
            right_x + half_w + 8.0,
            right_y(5.0),
            half_w,
            48.0,
            mouse,
            clicked,
        ) {
            settings.mipmap = (settings.mipmap + 1) % (MIPMAP_MAX + 1);
            settings.request_save();
        }

        let culling_on = settings.frustum_culling as u8
            + settings.backface_culling as u8
            + settings.occlusion_culling as u8;
        let culling_label = format!("Culling ayarları ({}/3 açık)  >", culling_on);
        if button(
            &culling_label,
            right_x,
            right_y(4.0),
            panel_w,
            48.0,
            mouse,
            clicked,
        ) {
            self.tab = TAB_CULLING;
        }
    }

    /// Sekme 1: Kontroller
    pub(super) fn draw_controls_tab(
        &mut self,
        settings: &mut Settings,
        content_y: f32,
        mouse: Vec2,
        clicked: bool,
        hover: &mut Hover,
    ) {
        let control_names = [
            "İleri",
            "Geri",
            "Sola",
            "Sağa",
            "Zıplama / Yüzme",
            "Eğilme",
            "Koşma",
            "Eşya atma",
            "Etkileşim",
        ];
        let cw = 250.0;
        let cg = 20.0;
        let cx = (screen_width() - (cw * 2.0 + cg)) / 2.0;
        // Dugmeler: 2 sutun
        for action in 0..control_names.len() {
            let col = action % 2;
            let row = action / 2;
            let x = cx + col as f32 * (cw + cg);
            let y = content_y + row as f32 * 62.0;
            hover.track(
                mouse,
                x,
                y,
                cw,
                52.0,
                &format!("{}{}", tips::BINDINGS[action], tips::BINDING_HOW),
            );
            let label = if self.pending_binding == Some(action) {
                format!("{}: Bir tuşa bas...", control_names[action])
            } else {
                format!(
                    "{}: {}",
                    control_names[action],
                    key_name(binding_key(settings, action))
                )
            };
            if button(&label, x, y, cw, 52.0, mouse, clicked) {
                self.pending_binding = Some(action);
            }
        }
    }

    /// Sekme 3: Culling
    pub(super) fn draw_culling_tab(
        &mut self,
        settings: &mut Settings,
        content_y: f32,
        mouse: Vec2,
        clicked: bool,
        hover: &mut Hover,
    ) {
        let panel_w = 480.0f32;
        let px = (screen_width() - panel_w) / 2.0;
        let row_h = 62.0f32;
        let items = ["Frustum Culling", "Backface Culling", "Occlusion Culling"];
        for (i, name) in items.iter().enumerate() {
            let on = match i {
                0 => settings.frustum_culling,
                1 => settings.backface_culling,
                _ => settings.occlusion_culling,
            };
            let row_y = content_y + i as f32 * row_h;
            let tip = [tips::FRUSTUM, tips::BACKFACE, tips::OCCLUSION][i];
            hover.track(mouse, px, row_y, panel_w, 52.0, tip);
            let label = format!("{}: {}", name, if on { "Açık" } else { "Kapalı" });
            if button(&label, px, row_y, panel_w, 52.0, mouse, clicked) {
                match i {
                    0 => settings.frustum_culling = !on,
                    1 => settings.backface_culling = !on,
                    _ => settings.occlusion_culling = !on,
                }
                settings.request_save();
            }
        }
    }

    /// Sekme 4: Detay
    pub(super) fn draw_detail_tab(
        &mut self,
        settings: &mut Settings,
        content_y: f32,
        mouse: Vec2,
        clicked: bool,
        hover: &mut Hover,
    ) {
        let panel_w = 420.0f32;
        let px = (screen_width() - panel_w) / 2.0;
        let row = |i: f32| content_y + i * 62.0;
        hover.track(mouse, px, row(0.0), panel_w, 52.0, tips::CHUNK_LOADING);
        hover.track(mouse, px, row(1.0), panel_w, 52.0, tips::PARTICLES);
        hover.track(mouse, px, row(2.0), panel_w, 52.0, tips::LEAF_QUALITY);
        hover.track(mouse, px, row(3.0), panel_w, 52.0, tips::WATER_QUALITY);
        hover.track(mouse, px, row(4.0), panel_w, 62.0, tips::FOV);
        let chunk_label = format!(
            "Chunk yükleme hızı: {}",
            CHUNK_LOADING_NAMES[settings.chunk_loading.min(2)]
        );
        if button(&chunk_label, px, row(0.0), panel_w, 52.0, mouse, clicked) {
            settings.chunk_loading = (settings.chunk_loading + 1) % 3;
            settings.request_save();
        }
        let particles_label = format!(
            "Parçacıklar: {}",
            if settings.particles { "Açık" } else { "Kapalı" }
        );
        if button(
            &particles_label,
            px,
            row(1.0),
            panel_w,
            52.0,
            mouse,
            clicked,
        ) {
            settings.particles = !settings.particles;
            settings.request_save();
        }
        let leaf_label = format!(
            "Yaprak kalitesi: {}",
            if settings.leaf_quality == 0 {
                "Düşük"
            } else {
                "Yüksek"
            }
        );
        if button(&leaf_label, px, row(2.0), panel_w, 52.0, mouse, clicked) {
            settings.leaf_quality = (settings.leaf_quality + 1) % 2;
            settings.request_save();
        }
        let water_label = format!(
            "Su kalitesi: {}",
            if settings.water_quality == 0 {
                "Düşük"
            } else {
                "Yüksek"
            }
        );
        if button(&water_label, px, row(3.0), panel_w, 52.0, mouse, clicked) {
            settings.water_quality = (settings.water_quality + 1) % 2;
            settings.request_save();
        }
        // Gorus acisi (dikey, derece). Kosarken biraz genisler.
        let mut fov_value = settings.fov;
        let mut fov_dragging = self.dragging_slider == Some(3);
        if slider(
            "Görüş açısı (FOV)",
            px,
            row(4.0),
            panel_w,
            MIN_FOV,
            MAX_FOV,
            &mut fov_value,
            mouse,
            &mut fov_dragging,
        ) {
            settings.fov = fov_value.round();
            settings.request_save();
        }
        if fov_dragging {
            self.dragging_slider = Some(3);
        } else if self.dragging_slider == Some(3) {
            self.dragging_slider = None;
        }
        // Yazi tipi: tiklayinca siradaki font
        let font_y = row(4.0) + 72.0;
        hover.track(mouse, px, font_y, panel_w, 52.0, tips::FONT);
        if button(&format!("Yazı tipi: {}", settings.font), px, font_y, panel_w, 52.0, mouse, clicked) {
            let choices = crate::theme::font_choices();
            let cur = choices.iter().position(|(n, _)| *n == settings.font);
            let next = cur.map_or(0, |i| (i + 1) % choices.len());
            settings.font = choices[next].0.clone();
            crate::theme::set_ui_font(&settings.font);
            settings.request_save();
        }
        // Vinyet: ekran kenarlarinin kararmasi (yuzde)
        let vig_y = font_y + 72.0;
        hover.track(mouse, px, vig_y, panel_w, 62.0, tips::VIGNETTE);
        let mut vig = settings.vignette;
        let mut vig_dragging = self.dragging_slider == Some(6);
        if slider("Vinyet (%)", px, vig_y, panel_w, 0.0, 100.0, &mut vig, mouse, &mut vig_dragging) {
            settings.vignette = vig.round();
            settings.request_save();
        }
        if vig_dragging {
            self.dragging_slider = Some(6);
        } else if self.dragging_slider == Some(6) {
            self.dragging_slider = None;
        }
    }

    /// Sekme 5: Ses (sesli sohbet)
    pub(super) fn draw_voice_tab(&mut self, settings: &mut Settings, content_y: f32, mouse: Vec2, hover: &mut Hover) {
        let panel_w = 420.0f32;
        let px = (screen_width() - panel_w) / 2.0;
        let row = |i: f32| content_y + i * 72.0;
        hover.track(mouse, px, row(0.0), panel_w, 62.0, tips::VOICE_VOLUME);
        hover.track(mouse, px, row(1.0), panel_w, 62.0, tips::MIC_SENSITIVITY);
        let rows: [(&str, f32, usize); 2] = [
            ("Sesli sohbet sesi (%)", MAX_VOICE_VOLUME, 4),
            ("Mikrofon hassasiyeti", 100.0, 5),
        ];
        for (i, (label, max, id)) in rows.into_iter().enumerate() {
            let value_ref = if i == 0 { &mut settings.voice_volume } else { &mut settings.mic_sensitivity };
            let mut value = *value_ref;
            let mut dragging = self.dragging_slider == Some(id);
            if slider(label, px, row(i as f32), panel_w, 0.0, max, &mut value, mouse, &mut dragging) {
                *value_ref = value.round();
                settings.request_save();
            }
            if dragging {
                self.dragging_slider = Some(id);
            } else if self.dragging_slider == Some(id) {
                self.dragging_slider = None;
            }
        }
    }

    /// Sekme 6: Isik efektleri
    pub(super) fn draw_light_tab(
        &mut self,
        settings: &mut Settings,
        content_y: f32,
        mouse: Vec2,
        clicked: bool,
        hover: &mut Hover,
    ) {
        // Uc sutun: butun efektler kucuk pencerede de sigar
        let gap = 12.0f32;
        let panel_w = ((screen_width() - gap * 4.0) / 3.0).min(310.0);
        let left = (screen_width() - panel_w * 3.0 - gap * 2.0) / 2.0;
        // Alti satir: kucuk pencerede "Geri" dugmesinin ustunde bitsin
        let pitch = ((screen_height() - 94.0 - content_y) / 6.0).clamp(34.0, 62.0);
        let bh = pitch - 10.0;
        let cell = |i: usize| (left + (i % 3) as f32 * (panel_w + gap), content_y + (i / 3) as f32 * pitch);
        let (px, py) = cell(0);
        hover.track(mouse, px, py, panel_w, bh, tips::SHADOWS);
        let label = format!("Gölgeler: {}", SHADOW_NAMES[settings.shadows.min(SHADOW_MAX)]);
        if button(&label, px, py, panel_w, bh, mouse, clicked) {
            settings.shadows = (settings.shadows + 1) % (SHADOW_MAX + 1);
            settings.request_save();
        }
        // Goz uyumu olculen pozlamaya, isiga / karanliga alisma goz uyumuna dayanir
        let auto = settings.auto_exposure;
        let eye = auto && settings.eye_adaptation;
        let toggles = [
            ("Ambient occlusion", tips::AMBIENT_OCCLUSION, &mut settings.ambient_occlusion, true),
            ("Volumetrik ışık", tips::VOLUMETRIC, &mut settings.volumetric, true),
            ("Subsurface scattering", tips::SUBSURFACE, &mut settings.subsurface, true),
            ("ACES tone mapping", tips::ACES, &mut settings.aces, true),
            ("Bloom", tips::BLOOM, &mut settings.bloom, true),
            ("Glow", tips::GLOW, &mut settings.glow, true),
            ("Auto exposure", tips::AUTO_EXPOSURE, &mut settings.auto_exposure, true),
            ("Eye adaptation", tips::EYE_ADAPTATION, &mut settings.eye_adaptation, auto),
            ("Light adaptation", tips::LIGHT_ADAPTATION, &mut settings.light_adaptation, eye),
            ("Dark adaptation", tips::DARK_ADAPTATION, &mut settings.dark_adaptation, eye),
            ("Global illumination", tips::GLOBAL_ILLUMINATION, &mut settings.global_illumination, true),
            ("SSGI", tips::SSGI, &mut settings.ssgi, true),
            ("Contact shadows", tips::CONTACT_SHADOWS, &mut settings.contact_shadows, true),
            ("Volumetrik sis", tips::VOLUMETRIC_FOG, &mut settings.volumetric_fog, true),
            ("Atmospheric scattering", tips::SCATTERING, &mut settings.atmospheric_scattering, true),
            ("Ray tracing (su)", tips::RAY_TRACING, &mut settings.ray_tracing, true),
        ];
        let mut changed = false;
        for (i, (name, tip, on, enabled)) in toggles.into_iter().enumerate() {
            let (px, y) = cell(i + 1);
            hover.track(mouse, px, y, panel_w, bh, tip);
            let label = format!("{}: {}", name, if *on && enabled { "Açık" } else { "Kapalı" });
            if theme::draw_button(&label, px, y, panel_w, bh, mouse, clicked, theme::Style::Normal, enabled) {
                *on = !*on;
                changed = true;
            }
        }
        if changed {
            settings.request_save();
        }
    }

    /// Sekme 2: Resource Packs
    pub(super) fn draw_packs_tab(
        &mut self,
        packs: &[ResourcePack],
        selected_pack_idx: usize,
        content_y: f32,
        mouse: Vec2,
        clicked: bool,
        hover: &mut Hover,
        action: &mut SettingsAction,
    ) {
        let panel_y = content_y;
        let panel_h = 330.0;
        let panel_gap = 18.0;
        let panel_w = 360.0;
        let left_x = (screen_width() - panel_w * 2.0 - panel_gap) / 2.0;
        let right_x = left_x + panel_w + panel_gap;
        theme::draw_panel(left_x, panel_y, panel_w, panel_h);
        theme::draw_panel(right_x, panel_y, panel_w, panel_h);
        theme::shadow_text(
            "Ekli Resource Pack'ler",
            left_x + 18.0,
            panel_y + 32.0,
            24.0,
            theme::GOLD,
        );
        theme::shadow_text(
            "Seçili Paket",
            right_x + 18.0,
            panel_y + 32.0,
            24.0,
            theme::GOLD,
        );
        // 5'ten fazla paket varsa liste tekerlekle kayar
        const VISIBLE: usize = 5;
        let over_list = mouse.x >= left_x
            && mouse.x <= left_x + panel_w
            && mouse.y >= panel_y
            && mouse.y <= panel_y + panel_h;
        if over_list {
            let wheel = mouse_wheel().1;
            if wheel > 0.0 {
                self.pack_scroll = self.pack_scroll.saturating_sub(1);
            } else if wheel < 0.0 {
                self.pack_scroll += 1;
            }
        }
        self.pack_scroll = self.pack_scroll.min(packs.len().saturating_sub(VISIBLE));
        for (row, (i, pack)) in packs
            .iter()
            .enumerate()
            .skip(self.pack_scroll)
            .take(VISIBLE)
            .enumerate()
        {
            let item_y = panel_y + 45.0 + row as f32 * 55.0;
            let selected_pack = i == selected_pack_idx;
            let description = pack.manifest.description.trim();
            let tip = if description.is_empty() {
                tips::PACK.to_string()
            } else {
                format!("{} - {}", pack.manifest.name, description)
            };
            hover.track(mouse, left_x + 12.0, item_y, panel_w - 24.0, 44.0, &tip);
            let bg = if selected_pack {
                Color::new(0.45, 0.28, 0.16, 1.0)
            } else {
                Color::new(0.24, 0.16, 0.15, 1.0)
            };
            draw_rectangle(left_x + 12.0, item_y, panel_w - 24.0, 44.0, bg);
            draw_rectangle_lines(
                left_x + 12.0,
                item_y,
                panel_w - 24.0,
                44.0,
                2.0,
                if selected_pack {
                    theme::GOLD
                } else {
                    theme::MAROON
                },
            );
            theme::text(
                &theme::fit_text(&pack.manifest.name, panel_w - 48.0, 22.0),
                left_x + 24.0,
                item_y + 28.0,
                22.0,
                WHITE,
            );
            if clicked
                && mouse.x >= left_x + 12.0
                && mouse.x <= left_x + panel_w - 12.0
                && mouse.y >= item_y
                && mouse.y <= item_y + 44.0
                && i != selected_pack_idx
            {
                *action = SettingsAction::SelectPack(i);
            }
        }
        if let Some(pack) = packs.get(selected_pack_idx) {
            theme::text(
                &theme::fit_text(&pack.manifest.name, panel_w - 36.0, 30.0),
                right_x + 18.0,
                panel_y + 82.0,
                30.0,
                theme::GOLD,
            );
            theme::text(
                &theme::fit_text(&pack.manifest.description.replace('\n', " "), panel_w - 36.0, 18.0),
                right_x + 18.0,
                panel_y + 118.0,
                18.0,
                LIGHTGRAY,
            );
            theme::text(
                &format!("Yazar: {}", pack.manifest.author),
                right_x + 18.0,
                panel_y + 156.0,
                18.0,
                LIGHTGRAY,
            );
            theme::text(
                &format!("Sürüm: {}", pack.manifest.version),
                right_x + 18.0,
                panel_y + 184.0,
                18.0,
                LIGHTGRAY,
            );
            centered_text("Aktif paket", panel_y + 275.0, 22, GREEN);
        } else {
            centered_text("Resource Pack bulunamadı", panel_y + 150.0, 22, LIGHTGRAY);
        }
    }
}
