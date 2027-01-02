//! Arayuz: oyun ici gosterge ve menu ekranlari, ekranlardan gelen eylemler.
use super::*;

impl App {
    /// Aktif ekrani cizer ve eylemini uygular. `false`: oyundan cik.
    pub(super) async fn draw_screens(&mut self, f: &Frame) -> bool {
        let (mouse, clicked) = (f.mouse, f.clicked);
        match self.state {
            // Olcum (--bench-shot settings): dunyanin ustunde Ayarlar ekrani,
            // sahte fare VSync dugmesinde (ipucu ekran goruntusunde gorunsun).
            // Tiklama yok: hicbir ayar degismez.
            State::Playing if self.bench.as_ref().is_some_and(|b| b.shot() == bench::BenchShot::Settings) => {
                // NEW_DAWN_BENCH_UI=menu|create|select|multiplayer|pause|death|chat|editor|editor_key:
                // ayarlar yerine o menu cizilir (yazi / font gorsel kontrolu)
                if let Ok(which) = std::env::var("NEW_DAWN_BENCH_UI") {
                    self.draw_bench_ui(&which);
                    return true;
                }
                let view = SettingsView {
                    packs: &self.gfx.packs,
                    selected_pack: self.gfx.selected_pack_idx,
                    resolutions: &self.gfx.resolution_list,
                    over_world: true,
                };
                let screen = &mut self.menus.settings_screen;
                // --bench-fx ile: Isik sekmesi
                screen.tab = if self.settings.post().any() { TAB_LIGHT } else { 0 };
                screen.dragging_slider = None;
                screen.pending_binding = None;
                let _ = screen.draw(
                    &mut self.settings,
                    view,
                    &mut self.gfx.borderless_pending,
                    crate::screens::settings::bench_hover_point(),
                    false,
                );
            }
            // Yazilar ve goz kapaklari dunyayla cizilir (draw_world)
            State::Intro => {}
            State::Playing => self.draw_hud(f),
            State::Pause => return self.draw_pause_menu(f),
            State::Settings => {
                let view = SettingsView {
                    packs: &self.gfx.packs,
                    selected_pack: self.gfx.selected_pack_idx,
                    resolutions: &self.gfx.resolution_list,
                    over_world: f.show_world,
                };
                let action = self.menus.settings_screen.draw(
                    &mut self.settings,
                    view,
                    &mut self.gfx.borderless_pending,
                    mouse,
                    clicked,
                );
                match action {
                    SettingsAction::None => {}
                    SettingsAction::Back => self.state = self.settings_from,
                    SettingsAction::SelectPack(i) => {
                        if let Some(pack) = self.gfx.packs.get(i) {
                            self.gfx.selected_pack_idx = i;
                            self.gfx.textures = load_pack_textures(pack).await;
                            self.game.world.remesh_all();
                            self.settings.selected_pack = pack.folder.clone();
                            self.settings.request_save();
                        }
                    }
                }
            }
            State::MainMenu => match self.menus.main_menu.draw(&self.settings.player_name, &self.gfx.textures.blocks, mouse, clicked) {
                MainMenuAction::None => {}
                MainMenuAction::Singleplayer => {
                    self.menus.world_list.refresh();
                    self.menus.world_select.open(&self.menus.world_list);
                    self.state = State::WorldSelect;
                }
                MainMenuAction::Multiplayer => {
                    self.net.session = None;
                    self.net.port_mapper = None;
                    self.net.status.clear();
                    self.state = State::Multiplayer;
                }
                MainMenuAction::Settings => {
                    self.settings_from = State::MainMenu;
                    self.state = State::Settings;
                }
                MainMenuAction::ResourcePacks => {
                    self.settings_from = State::MainMenu;
                    self.menus.settings_screen.tab = TAB_PACKS;
                    self.state = State::Settings;
                }
                MainMenuAction::Mods => self.state = State::Mods,
                MainMenuAction::TextureEditor => {
                    let active = self.active_pack_folder();
                    self.menus.tex_editor.open(&active);
                    self.state = State::TexEditor;
                }
                MainMenuAction::Quit => return false,
            },
            State::TexEditor => {
                let active = self.active_pack_folder();
                let action = self.menus.tex_editor.draw(&active, mouse, clicked, f.dt);
                if !self.apply_editor_action(action).await {
                    return false;
                }
            }
            State::Mods => match self.menus.mods_screen.draw(mouse, clicked) {
                ModsAction::None => {}
                ModsAction::Reload => self.reload_mods_requested = true,
                ModsAction::Back => self.state = State::MainMenu,
                ModsAction::OpenFolder => {
                    let dir = mods::registry().dir.clone();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                }
            },
            State::WorldSelect => {
                let menus = &mut self.menus;
                match menus.world_select.draw(&mut menus.world_list, mouse, clicked, f.dt) {
                    WorldSelectAction::None => {}
                    WorldSelectAction::Play(save) => {
                        self.game.pending_load = Some(PendingLoad::Existing(save));
                        self.game.area_loader = None;
                        self.state = State::Loading;
                    }
                    WorldSelectAction::NewWorld => {
                        menus.world_create.open();
                        self.state = State::WorldCreate;
                    }
                    WorldSelectAction::Back => self.state = State::MainMenu,
                }
            }
            State::WorldCreate => match self.menus.world_create.draw(mouse, clicked) {
                WorldCreateAction::None => {}
                WorldCreateAction::Create { name, seed, god_mode } => {
                    self.game.pending_load = Some(PendingLoad::New {
                        name,
                        seed: resolve_seed(&seed),
                        god_mode,
                    });
                    self.game.area_loader = None;
                    self.state = State::Loading;
                }
                WorldCreateAction::Cancel => self.state = State::WorldSelect,
            },
            State::Multiplayer => self.draw_multiplayer_menu(f),
            State::Loading => {
                let g = &self.game;
                let (progress, phase) = match (&self.net.joining, &g.area_loader) {
                    (Some(join), _) => (if join.synced { 0.7 } else { 0.3 }, "Dünya sunucudan alınıyor"),
                    (None, Some(l)) => (l.progress(), l.phase()),
                    (None, None) => (0.0, "Hazırlanıyor"),
                };
                draw_loading(g.loading_new, &g.world_info.name, g.world.seed, progress, phase);
            }
        }
        true
    }

    /// Oyunda etkin paketin klasoru
    fn active_pack_folder(&self) -> String {
        self.gfx
            .packs
            .get(self.gfx.selected_pack_idx)
            .map_or_else(|| "Default".to_string(), |p| p.folder.clone())
    }

    /// Paket listesini diskten tazeler (editor yeni paket yazdi). Etkin paket
    /// ayarlardaki secimdir (yoksa Default); `reload` ya da etkin paket
    /// degistiyse dokulari yeniden yukler.
    pub(super) async fn refresh_pack_list(&mut self, reload: bool) {
        let before = self.active_pack_folder();
        let gfx = &mut self.gfx;
        gfx.packs = scan_resource_packs();
        gfx.known_pack_signature = pack_signature(&gfx.packs);
        gfx.selected_pack_idx = pack_index(&gfx.packs, &self.settings.selected_pack);
        if reload || self.active_pack_folder() != before {
            if let Some(pack) = self.gfx.packs.get(self.gfx.selected_pack_idx) {
                self.gfx.textures = load_pack_textures(pack).await;
                self.game.world.remesh_all();
            }
        }
    }

    /// Doku Paketi Editoru'nun eylemi. `false`: oyundan cik.
    async fn apply_editor_action(&mut self, action: crate::editor::EditorAction) -> bool {
        use crate::editor::EditorAction;
        match action {
            EditorAction::None => {}
            // Editor sadece ana menuden acilir: kaydedilecek dunya yok
            EditorAction::Quit => return false,
            EditorAction::Back => self.state = State::MainMenu,
            EditorAction::PacksChanged => self.refresh_pack_list(false).await,
            EditorAction::Saved { folder, leave } => {
                // Etkin paket kaydedildiyse oyun yeni dokuyu hemen kullanir
                let active = self.active_pack_folder() == folder;
                self.refresh_pack_list(active).await;
                if leave {
                    self.state = State::MainMenu;
                }
            }
            EditorAction::UsePack(folder) => {
                self.refresh_pack_list(false).await;
                if let Some(i) = self.gfx.packs.iter().position(|p| p.folder == folder) {
                    self.gfx.selected_pack_idx = i;
                    self.gfx.textures = load_pack_textures(&self.gfx.packs[i]).await;
                    self.game.world.remesh_all();
                    self.settings.selected_pack = folder;
                    self.settings.request_save();
                }
            }
        }
        true
    }

    /// Oyun ici gosterge: can, hizli erisim, envanter, sohbet, F3. F1 ile
    /// gizlenince yalniz acilan pencereler ve yazilan sohbet gorunur.
    fn draw_hud(&mut self, f: &Frame) {
        let hidden = self.gfx.hud_hidden;
        let g = &mut self.game;
        if !g.god_mode {
            draw_hurt_overlay(g.health.hurt_flash);
        }
        if g.health.dead {
            draw_hotbar(&g.inventory, &self.gfx.textures.atlas, g.selected, 0.0);
            draw_health_bar(0, 0.0);
            draw_energy_bar(g.energy.level());
            draw_hunger_icon(g.hunger.food);
            if draw_death_screen(f.mouse, f.clicked) {
                // Yeniden dog: dogus noktasinda, tam can ve toklukla, bos envanterle
                g.health.reset();
                g.hunger.reset();
                g.energy = Energy::new();
                g.breath.reset();
                g.player.place(loading::clear_of_blocks(&g.world, g.spawn));
                self.grab_mouse();
            }
        } else if self.menus.mob_map.open {
            self.menus.mob_map.draw(&g.mobs, &g.mobs.players_buf, g.player.yaw, f.mouse);
        } else if g.map_open {
            self.menus.map.draw(&mut g.world.map, g.player.pos, g.player.yaw, f.mouse);
        } else if !g.inventory_open && !hidden {
            let pc = cell_of(g.player.pos);
            let biome = biome_name(pc.0, pc.2, g.world.terrain());
            let shown = {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut h = DefaultHasher::new();
                let minute = (g.world.time_of_day * 60.0 + 0.001) as u32;
                (biome, minute, g.world.day, g.selected, g.name_timer.clamp(0.0, 1.0).to_bits(), g.god_mode).hash(&mut h);
                g.inventory.slots[..crate::survival::HOTBAR_SLOTS].hash(&mut h);
                (g.health.hp, g.energy.level().to_bits(), g.hunger.food, g.breath.visible().then(|| g.breath.bubbles())).hash(&mut h);
                // Dusuk can ve biten enerji titrer, hasar yanip soner
                let still = g.god_mode || (g.health.hp > crate::survival::HEALTH_STEP && g.energy.level() > 0.0 && g.health.hurt_flash <= 0.0);
                still.then(|| h.finish())
            };
            self.gfx.kept_hud.draw(shown, || {
                draw_top_hud(biome, g.world.time_of_day, g.world.day);
                draw_hotbar(&g.inventory, &self.gfx.textures.atlas, g.selected, g.name_timer);
                if !g.god_mode {
                    draw_health_bar(g.health.hp, g.health.hurt_flash);
                    draw_energy_bar(g.energy.level());
                    draw_hunger_icon(g.hunger.food);
                    if g.breath.visible() {
                        draw_air_bar(g.breath.bubbles());
                    }
                }
            });
            // Ctrl+F ile serbest birakilan fare: oyun girdisi kapali
            let state = if self.mouse_free { Some("Fare serbest") } else { g.freeze.map(|_| "Donduruldu") };
            if let Some(t) = state {
                let w = theme::text_width(t, 20.0);
                theme::shadow_text(t, (screen_width() - w) / 2.0, top_hud_bottom() + 26.0, 20.0, theme::CREAM);
            } else if f.camera.show_crosshair && !g.admin_open {
                draw_crosshair();
            }
            if let Some((_, p, _)) = g.breaking {
                draw_break_progress(p);
            }
        } else if g.inventory_open {
            // Olcum (--bench-shot inventory): fare konumlanamaz; onizlemenin
            // sag ustune bakiyormus gibi yapilir (fareye bakma etkisi gorunsun)
            let mouse = match &self.bench {
                Some(b) if matches!(b.shot(), bench::BenchShot::Inventory | bench::BenchShot::Chest | bench::BenchShot::Corpse | bench::BenchShot::Table) => {
                    bench_preview_mouse()
                }
                _ => f.mouse,
            };
            // Surukleyerek dagitma: fare birakilmadan sonuc canli gorunur
            let preview = g.inv_drag.as_ref().filter(|(_, slots)| slots.len() > 1).map(|(right, slots)| {
                let mut inv = g.inventory.clone();
                inv.distribute(slots, *right);
                inv
            });
            draw_inventory(
                preview.as_ref().unwrap_or(&g.inventory),
                g.selected,
                mouse,
                f.inventory_panel,
                g.open_furnace.and_then(|c| g.world.furnaces.get(&c)),
                CraftView { pick: g.craft, table: g.open_table.is_some() },
                g.sort_mode,
                g.open_chest.and_then(|c| g.world.chests.get(&c)),
                g.open_corpse.and_then(|id| g.world.corpses.iter().find(|c| c.id == id)),
                PlayerStats {
                    hp: g.health.hp,
                    energy: g.energy.level(),
                    xp: g.xp,
                    survival: !g.god_mode,
                },
                g.inv_drag.as_ref().map_or(&[][..], |(_, slots)| slots.as_slice()),
                &self.gfx.textures.blocks,
                &self.gfx.textures.atlas,
            );
        }
        // Sesli sohbet: mikrofon acikken simge (konusurken parlar)
        if !hidden && self.voice.mic_on() && !self.game.inventory_open && !self.game.map_open {
            draw_mic_indicator(self.voice.transmitting());
        }
        if self.game.admin_open {
            let g = &self.game;
            let host = self.net.session.as_ref().is_none_or(|s| s.is_host());
            let action = self.menus.admin.draw(g.god_mode, g.freeze.is_some(), g.world.time_of_day, self.net.session.is_none(), host, f.mouse, f.clicked);
            self.apply_admin(action, f);
        }
        if !hidden || self.chat.open {
            self.chat.draw(chat_bottom());
        }
        if self.gfx.f3_open {
            let sys = self.gfx.diagnostics.update(f.dt);
            let g = &self.game;
            draw_debug_overlay(&DebugInfo {
                fps: get_fps(),
                frame_ms: get_frame_time() * 1000.0,
                pos: g.player.pos,
                process_ram_mb: sys.process_ram_mb,
                physical_memory_percent: sys.physical_memory_percent,
                gpu_percent: sys.gpu_percent,
                worker_threads: g.chunk_worker.threads,
                generation_ms: self.gfx.chunk_generation_ms,
                mesh_ms: self.gfx.mesh_generation_ms,
                main_chunk_ms: self.gfx.main_chunk_ms,
                jobs_in_flight: g.chunk_worker.in_flight(),
                loaded_chunks: g.world.chunks.len(),
                full_chunks: g.world.full_chunk_count(),
                stored_chunks: g.world.stored.len(),
                render: self.gfx.render_stats,
            });
        }
    }

    /// Olcum ekran goruntusu (NEW_DAWN_BENCH_UI): tiklama yok, fare ekran disinda;
    /// hicbir ekranin eylemi uygulanmaz (sadece cizim).
    fn draw_bench_ui(&mut self, which: &str) {
        let away = vec2(-100.0, -100.0);
        let menu_bg = |t: f64| crate::theme::draw_backdrop(t as f32);
        match which {
            "menu" => {
                crate::theme::draw_menu_backdrop(get_time() as f32);
                let _ = self.menus.main_menu.draw("Şükrü_Çağ", &self.gfx.textures.blocks, away, false);
            }
            "create" => {
                menu_bg(get_time());
                let screen = &mut self.menus.world_create;
                screen.open();
                // Ayarlar acik gorunum: ozel harfli ad + seed + oyun modu
                screen.bench_fill("Güneşli Ağaçlık İçi");
                let _ = screen.draw(away, false);
            }
            "select" => {
                menu_bg(get_time());
                let menus = &mut self.menus;
                let _ = menus.world_select.draw(&mut menus.world_list, away, false, 0.0);
            }
            "multiplayer" => {
                menu_bg(get_time());
                let _ = self.net.menu.draw(false, "Bağlantı koptu: zaman aşımı", away, false);
            }
            "loading" => {
                menu_bg(get_time());
                draw_loading(true, "Güneşli Ağaçlık", 12345, 0.42, "Arazi üretiliyor");
            }
            "pause" => {
                let _ = draw_pause(&NetInfo::Client, "Kopyalandı: 85.105.1.2:5000", "12345", away, false);
            }
            "death" => {
                let _ = draw_death_screen(away, false);
            }
            // Doku Paketi Editoru: Default'un firini, donuk 3B gorunum
            // (turler: bkz. TexEditor::bench_prepare). Hicbir sey
            // kaydedilmez (tiklama yok).
            "editor" | "editor_key" | "editor_zoom" | "editor_copy" => {
                menu_bg(get_time());
                let editor = &mut self.menus.tex_editor;
                let mouse = editor.bench_prepare(which);
                let _ = editor.draw("Default", mouse, false, 0.0);
            }
            _ => {
                // "chat": HUD + sohbet satirlari
                if !self.chat.has_lines() {
                    self.chat.push_player("Şükrü: Merhaba! Çiğ köfte yiyelim mi? ÖÜİĞŞÇ ığüşöç", crate::character::Look::local());
                    self.chat.push_system("[Ölüm] Ayşe boşluğa düştü");
                    self.chat.push_system("[Ağ] Gülşen oyuna katıldı");
                    self.chat.push("[Sistem] Şafak Saati 07:30 (Gündüz) olarak ayarlandı.");
                    self.chat.push_player("Serdar: Bu çok uzun bir mesaj; sohbet kutusuna sığmazsa alt satıra geçmeli ve kutunun dışına taşmamalı, yazının hepsi okunabilmeli.", crate::character::Look::local());
                    // Acik yazi kutusu: uzun yazi (kaydirilmis), secili kelime
                    self.chat.bench_open("Yarın şafakta köprünün yanında buluşalım, Çağrı ve Gülşen de gelsin mi? Ağaçlığın içinden geçeriz.", "Çağrı");
                }
                self.game.name_timer = 2.0;
                let g = &self.game;
                let pc = cell_of(g.player.pos);
                draw_top_hud(biome_name(pc.0, pc.2, g.world.terrain()), g.world.time_of_day, g.world.day);
                draw_hotbar(&g.inventory, &self.gfx.textures.atlas, g.selected, g.name_timer);
                draw_health_bar(g.health.hp, 0.0);
                draw_energy_bar(g.energy.level());
                draw_hunger_icon(g.hunger.food);
                self.chat.draw(chat_bottom());
            }
        }
    }

    /// Ag durumu (ESC menusunun altinda)
    fn net_info(&self) -> NetInfo {
        let net = &self.net;
        match &net.session {
            None => NetInfo::Offline,
            Some(session) if session.is_host() => NetInfo::Host {
                internet: match &net.last_nat_status {
                    Some(NatStatus::Mapped(addr)) => format!("İnternet adresi: {}", addr),
                    None | Some(NatStatus::Searching) => "İnternet adresi aranıyor...".to_string(),
                    Some(_) => "İnternet: otomatik açılamadı".to_string(),
                },
                lan: net.host_lan_address.map(|a| a.to_string()),
                players: session.player_count(),
            },
            Some(_) => NetInfo::Client,
        }
    }

    /// Cikmadan once: dunya logosu ve kayit (istemcide sadece oyuncu verisi)
    fn save_on_exit(&mut self) -> bool {
        for (at, id, count) in self.game.falling.finish() {
            self.drop_felled(at, id, count);
        }
        let is_client = self.game.world_info.client_of.is_some();
        if let Some(texture) = self.gfx.scene_target.texture().filter(|_| !is_client) {
            let _ = save_thumbnail(&self.game.world_info.folder, texture);
        }
        self.game.save_now(&self.settings.player_name, false).is_ok()
    }

    /// Ayarlarda kart degistiyse oyunu obur kartla yeniden acar. `true`: bu
    /// surec kapansin. Cok oyunculuda oturum bitene kadar bekler.
    pub(super) fn switch_gpu(&mut self) -> bool {
        let wanted = self.settings.integrated_gpu;
        let settled = !matches!(self.state, State::Loading | State::TexEditor) && self.net.session.is_none();
        if wanted == self.gpu_at_start || !settled || self.bench.is_some() || paths::launch_args().embedded {
            return false;
        }
        let in_game = self.game.in_game;
        let saved = !in_game || self.save_on_exit();
        crate::saves::wait_for_background_save();
        let world = in_game.then(|| self.game.world_info.folder.clone());
        if saved && crate::gpu::reopen(wanted, world.as_deref()).is_ok() {
            return true;
        }
        // Dunya kaydedilemedi ya da oyun acilamadi: bu kartla surer
        self.settings.integrated_gpu = self.gpu_at_start;
        self.settings.save();
        false
    }

    /// Pencere kapatildi (X / Alt+F4; main'de prevent_quit acik): oyundaysa
    /// ESC menusundeki "Cik" gibi kaydeder. `true`: dongu bitsin.
    pub fn handle_quit_request(&mut self) -> bool {
        if !is_quit_requested() {
            return false;
        }
        // Doku editorunde kaydedilmemis degisiklik: once sorulur (Kaydet /
        // Kaydetme / Vazgec); cikis editorun Quit eylemiyle olur
        if self.state == State::TexEditor && self.menus.tex_editor.confirm_quit() {
            return false;
        }
        if self.game.in_game {
            self.shutdown_for_exit();
        }
        true
    }

    /// Oyundan cikis: kaydet (olcumde hic kaydedilmez) ve agi kapat
    fn shutdown_for_exit(&mut self) {
        if self.bench.is_none() {
            self.save_on_exit();
        }
        // Digerlerine "ayrildi" haberi gitsin
        drop(self.net.session.take());
        if let Some(mapper) = self.net.port_mapper.take() {
            mapper.shutdown();
        }
    }

    /// Dunyadan cik (kaydet, agi kapat) ve ana menuye don. ESC menusundeki
    /// "Ana menu" ve istemcide baglanti kopmasi (net.rs) bunu kullanir.
    /// Oturum burada DUSURULUR: host ise Drop herkese Disconnect gonderir.
    pub(super) fn leave_world(&mut self) {
        // Acik ekranlar kapanir; eldeki yigin envantere doner. Sigmayan kisim
        // elde kalir: kayda o da yazilir (to_saved), yuklenince geri gelir.
        let g = &mut self.game;
        g.close_containers();
        g.inventory.cursor = g.inventory.return_cursor();
        g.inventory_open = false;
        g.inv_drag = None;
        self.set_map_open(false);
        self.chat.close();
        self.save_on_exit();
        self.menus.world_list.refresh();
        let net = &mut self.net;
        net.session = None; // soketi kapat, 5000 portu serbest kalsin
        net.port_mapper = None; // modemdeki port kaydini sil
        net.clear_remotes();
        net.pending_blocks.clear();
        net.pending_facings.clear();
        net.pending_fells.clear();
        net.joining = None;
        net.status.clear();
        self.game.in_game = false;
        self.game.thaw();
        self.game.dropped.clear();
        self.game.world = World::new(0);
        self.gfx.occlusion.clear();
        self.state = State::MainMenu;
        grab_cursor(false);
        show_mouse(true);
    }

    /// ESC menusu. `false`: oyundan cik.
    fn draw_pause_menu(&mut self, f: &Frame) -> bool {
        let net = self.net_info();
        match draw_pause(&net, &self.net.status, &self.game.seed_label, f.mouse, f.clicked) {
            PauseAction::None => {}
            PauseAction::Resume => {
                self.state = State::Playing;
                self.grab_mouse();
            }
            PauseAction::Settings => {
                self.settings_from = State::Pause;
                self.state = State::Settings;
            }
            PauseAction::OpenToInternet => {
                // Bu dunya (kayitli yapilariyla) baska bilgisayarlardan oynanabilir olur.
                // Katilanlar dunyanin kendi noktasinda dogar, host'un yataginda degil
                let terrain = self.game.world.terrain();
                let spawn = loading::world_spawn(terrain);
                match self.start_hosting(terrain, spawn) {
                    Ok(()) => {
                        self.state = State::Playing;
                        self.grab_mouse();
                    }
                    Err(error) => self.net.status = error,
                }
            }
            PauseAction::CopyAddress => {
                let net = &self.net;
                let address = net
                    .last_nat_status
                    .as_ref()
                    .and_then(|s| s.public_address())
                    .or(net.host_lan_address)
                    .map(|a| a.to_string());
                if let Some(address) = address {
                    macroquad::miniquad::window::clipboard_set(&address);
                    self.net.status = format!("Kopyalandı: {}", address);
                }
            }
            PauseAction::MainMenu => self.leave_world(),
            PauseAction::Quit => {
                self.shutdown_for_exit();
                return false;
            }
        }
        true
    }

    /// Cok oyunculu menusu: adresle katil ya da yeni dunya paylas
    fn draw_multiplayer_menu(&mut self, f: &Frame) {
        let connecting = self.net.session.is_some();
        let action = self.net.menu.draw(connecting, &self.net.status, f.mouse, f.clicked);
        match action {
            MultiplayerAction::None => {}
            MultiplayerAction::Join(address) => {
                match MultiplayerSession::join(address, &self.settings.player_name) {
                    Ok(mut session) => {
                        // Gorunum Hello ile gider (baglanmadan once ayarlanmali)
                        session.set_skin(net::local_skin());
                        self.net.session = Some(session);
                        self.net.wait_timer = 0.0;
                        self.net.status = format!("Bağlanıyor: {}", address);
                        self.net.menu.stop_editing();
                    }
                    Err(error) => self.net.status = error,
                }
            }
            MultiplayerAction::InvalidAddress(error) => self.net.status = error,
            MultiplayerAction::CancelJoin => {
                self.net.session = None;
                self.net.status = "İptal edildi".to_string();
            }
            MultiplayerAction::Back => {
                self.net.session = None;
                self.state = State::MainMenu;
            }
            MultiplayerAction::HostNewWorld => self.host_new_world(),
        }
    }

    /// Yeni bir dunya ac ve hemen paylas
    fn host_new_world(&mut self) {
        let seed = loading::random_seed();
        let (new_world, new_spawn) = start_world(seed.into());
        match open_host(seed.into(), new_spawn, &self.settings.player_name) {
            Ok((session, mapper, lan)) => {
                self.game.world = new_world;
                self.game.spawn = new_spawn;
                self.reset_for_new_world(new_spawn);
                let g = &mut self.game;
                g.seed_label = seed.to_string();
                // Host'un dunyasi normal bir kayit (listede gorunur). Eskiden
                // "multiplayer_<seed>" klasorune yaziliyordu; o onek artik eski
                // istemci kopyalarina ayrildi ve listede gizli (bkz. saves.rs).
                let name = format!("Paylaşılan Dünya {}", seed);
                g.world_info = SaveInfo {
                    folder: unique_folder(&name, seed),
                    name,
                    created: now_secs(),
                    play_time: 0,
                    client_of: None,
                };
                g.play_secs = 0.0;
                g.thumb_timer = Some(3.0);
                g.pvp = true;
                let _ = g.save_now(&self.settings.player_name, false);
                self.net.session = Some(session);
                self.net.port_mapper = mapper;
                self.net.host_lan_address = lan;
                if let Some(lan) = lan {
                    self.chat.push(format!("[Ağ] Aynı ağdakiler için: {}", lan));
                }
                self.game.in_game = true;
                self.state = State::Playing;
                self.grab_mouse();
            }
            Err(error) => self.net.status = error,
        }
    }
}
