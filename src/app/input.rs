//! Kare basi, klavye kisayollari, sohbet / komutlar ve ESC.
use super::*;

impl App {
    /// Kare basi: zaman, fare, gorus mesafesi, kisayollar, sahne hedefi,
    /// resource pack klasorunun izlenmesi.
    pub(super) async fn begin_frame(&mut self) -> Frame {
        let started = Instant::now();
        let dt = get_frame_time().min(0.05);
        let hands = self.state == State::Playing && self.wants_cursor();
        let window = self.state == State::Playing && !hands && !self.game.health.dead;
        crate::touch::frame(hands, window, &self.settings);
        let mouse: Vec2 = mouse_position().into();
        // Yazi kutusunun sag tik menusu ustteyse tik ona aittir
        let clicked = is_mouse_button_pressed(MouseButton::Left) && !crate::ui::text_input::blocks_mouse(mouse);
        if self.gfx.borderless_pending > 0 {
            self.gfx.borderless_pending -= 1;
            if self.gfx.borderless_pending == 0 {
                make_borderless();
            }
        }

        if is_key_pressed(KeyCode::F11) {
            let s = &mut self.settings;
            s.display_mode = if s.display_mode == 2 { 0 } else { 2 };
            s.fullscreen = s.display_mode != 2;
            self.gfx.borderless_pending = apply_display(s.display_mode, s.resolution);
            s.request_save();
        }
        let playing = self.state == State::Playing;
        // F12: yonetici paneli
        if playing
            && !self.game.health.dead
            && !self.chat.open
            && !self.game.inventory_open
            && !self.game.map_open
            && is_key_pressed(KeyCode::F12)
        {
            let open = !self.game.admin_open;
            self.set_admin_open(open);
        }
        let admin_open = self.game.admin_open;
        // Baskalari dunyadayken oyun donamaz
        if self.net.session.is_some() && self.game.freeze.is_some() {
            self.game.thaw();
        }
        let frozen = self.game.freeze.is_some();
        // M: harita (envanter / sohbet acikken ya da olu iken acilmaz)
        if playing
            && !self.game.health.dead
            && !self.chat.open
            && !self.game.inventory_open
            && !admin_open
            && is_key_pressed(KeyCode::M)
        {
            let open = !self.game.map_open;
            self.set_map_open(open);
        }
        // F8: gizli canli haritasi
        if playing
            && !self.game.health.dead
            && !self.chat.open
            && !self.game.inventory_open
            && !admin_open
            && is_key_pressed(KeyCode::F8)
        {
            self.toggle_mob_map();
        }
        let map_open = self.game.map_open;
        // Etkilesim tusu (E) acik pencereyi kapatir; ayni karede bakilan blogu
        // yeniden acmasin diye o kare kilitlenir (bkz. interact_blocks)
        let close_with_e = self.game.inventory_open && is_key_pressed(self.settings.interact);
        if close_with_e {
            self.game.interact_lock = true;
        }
        if playing && !map_open && !admin_open && !frozen && !self.game.health.dead && !self.chat.open && (is_key_pressed(KeyCode::Tab) || close_with_e) {
            self.game.inventory_open = !self.game.inventory_open;
            self.game.close_containers();
            if !self.game.inventory_open {
                self.game.return_cursor_item(self.net.session.as_mut());
            }
            grab_cursor(!self.game.inventory_open && !self.chat.open);
            show_mouse(self.game.inventory_open || self.chat.open);
            if self.game.inventory_open {
                self.skip_look = true;
            }
        }
        if playing && !map_open && !frozen && !self.chat.open && !self.game.inventory_open && is_key_pressed(KeyCode::F5) {
            self.game.camera_view = self.game.camera_view.next();
            self.skip_look = true;
        }

        // Ic cizim cozunurlugu: tam ekran modlarinda secilen cozunurluk,
        // ustune grafik kalitesi olcegi (Performans 0.75x, Dengeli 1x, Kalite 2x).
        let s = &self.settings;
        let (base_w, base_h) = if s.display_mode != 2 && s.resolution != (0, 0) {
            (s.resolution.0 as f32, s.resolution.1 as f32)
        } else {
            (screen_width(), screen_height())
        };
        let mut scale = QUALITY_SCALES[s.graphics_quality.min(2)];
        if scale > 1.0 && base_w > 2560.0 {
            scale = 1.5; // 4K ekranda 2x cok agir
        }
        let target_size = (
            ((base_w * scale).round() as u32).clamp(320, 8192),
            ((base_h * scale).round() as u32).clamp(180, 8192),
        );
        // 3B sahne her zaman 32-bit derinlikli kendi hedefimize cizilir.
        // Kenar yumusatma (MSAA hedefi) ve atlas mipmap'i: degismediyse bir sey yapmaz.
        self.gfx.scene_target.ensure(target_size.0, target_size.1, s.anti_aliasing, scale, s.post().any());
        let mip_ok = self.gfx.chunk_renderer.mip_ok;
        self.gfx.textures.atlas.sync_mipmaps(s.mipmap, mip_ok);

        // Tam detay yaricapi + (LOD aciksa) dusuk detayli ek halka.
        // Launcher'da secilen RAM miktari yukleme mesafesini sinirlar; tam detay
        // ise ekranda gorulebilecegi mesafeyle sinirlanir (ufuk ayni kalir).
        let s = &self.settings;
        // Once ekran (kesilen tam detay LOD halkasina gecer), sonra RAM butcesi
        // (once ufuk kisalir).
        // Chunk detayi oyuncunun FOV ayarindan bagimsiz: FOV degisince uzak
        // chunk'lar yeniden kurulmaz (sabit bir referans aci kullanilir).
        const LOD_FOV: f32 = crate::settings::DEFAULT_FOV;
        let (view_eff, lod_eff) = cap_full_detail(s.view_distance, s.lod_distance, s.lod_enabled, target_size.1, LOD_FOV);
        let detail_r = full_detail_radius(target_size.1, LOD_FOV);
        let (view_eff, lod_eff) = paths::ram_limited_distances(view_eff, lod_eff, s.lod_enabled, detail_r);
        let radius = view_eff + if s.lod_enabled { lod_eff } else { 0 };

        if playing && !self.chat.open && !self.game.inventory_open {
            if is_key_pressed(KeyCode::T) && !self.game.health.dead && !map_open && !admin_open {
                self.chat.open();
                grab_cursor(false);
                show_mouse(true);
            }
            if is_key_pressed(KeyCode::F1) {
                self.gfx.hud_hidden = !self.gfx.hud_hidden;
            }
            if is_key_pressed(KeyCode::F3) {
                self.gfx.f3_open = !self.gfx.f3_open;
            }
            if is_key_pressed(KeyCode::F2) {
                self.gfx.screenshot_requested = true;
            }
        }

        self.refresh_packs(dt).await;

        Frame {
            started,
            dt,
            mouse,
            clicked,
            view_eff,
            lod_eff,
            radius,
            typed: Vec::new(),
            chat_just_closed: false,
            mp_menu_open: false,
            eye: Vec3::ZERO,
            front: Vec3::X,
            camera: CameraSetup::first_person(Vec3::ZERO, Vec3::X),
            target: None,
            held: None,
            inventory_panel: InventoryPanel::Crafting,
            chunk: (0, 0),
            show_world: false,
        }
    }

    /// Ayarlar > Resource Packs acikken klasoru izler: yeni paket hemen gorunur
    async fn refresh_packs(&mut self, dt: f32) {
        let gfx = &mut self.gfx;
        gfx.pack_refresh_timer -= dt;
        let on_packs_tab = self.state == State::Settings && self.menus.settings_screen.tab == TAB_PACKS;
        if !on_packs_tab || gfx.pack_refresh_timer > 0.0 {
            return;
        }
        gfx.pack_refresh_timer = 0.75;
        let latest_packs = scan_resource_packs();
        let latest_signature = pack_signature(&latest_packs);
        if latest_signature == gfx.known_pack_signature {
            return;
        }
        gfx.packs = latest_packs;
        gfx.known_pack_signature = latest_signature;
        // Oyuncunun secimi (ayar) varsa o, yoksa Default. Ayar YAZILMAZ: yedek
        // paket secimin yerine kaydedilmez; paket duzelince secim geri gelir.
        gfx.selected_pack_idx = pack_index(&gfx.packs, &self.settings.selected_pack);
        if let Some(pack) = gfx.packs.get(gfx.selected_pack_idx) {
            gfx.textures = load_pack_textures(pack).await;
            // Delikli bloklar mesh'te isaretlidir
            self.game.world.remesh_all();
        }
    }

    /// Yazilan karakterler, sohbet ve komutlar
    pub(super) fn handle_text_and_chat(&mut self, f: &mut Frame) {
        while let Some(c) = get_char_pressed() {
            f.typed.push(c);
        }

        if self.state == State::Multiplayer {
            self.net.menu.handle_typing(&f.typed);
        }

        // Sohbet: yazma, Enter ile mesaj / komut
        let (chat_just_closed, submitted) = self.chat.handle_input(&f.typed);
        f.chat_just_closed = chat_just_closed;
        if chat_just_closed {
            grab_cursor(true);
            show_mouse(false);
            self.last_mouse = f.mouse;
            self.skip_look = true;
        }
        match submitted {
            Some(Submitted::Command(Command::GodMode)) => {
                self.set_god_mode(true);
                self.chat.push("[Sistem] God modu açıldı.");
            }
            Some(Submitted::Command(Command::Survival)) => {
                self.set_god_mode(false);
                self.chat.push("[Sistem] Survival moduna dönüldü.");
            }
            Some(Submitted::Command(Command::SetTime(Some(_))))
                if self.net.session.as_ref().is_some_and(|s| !s.is_host()) =>
            {
                self.chat.push("[Sistem] Saati sadece sunucuyu açan kişi değiştirebilir.");
            }
            Some(Submitted::Command(Command::Teleport(target))) => self.teleport(target),
            Some(Submitted::Command(Command::SetTime(Some(hour)))) => {
                self.set_hour(hour);
                self.chat.push(format!(
                    "[Sistem] Şafak Saati {} ({}) olarak ayarlandı.",
                    daytime::clock_text(hour),
                    daytime::phase_name(hour)
                ));
            }
            Some(Submitted::Command(Command::SetTime(None))) => {
                self.chat.push("[Sistem] Kullanım: /time set morning | night | 0-19 (gün 20 saat)");
            }
            Some(Submitted::Message(message)) if message.starts_with('/') => {
                self.handle_unknown_command(&message);
            }
            Some(Submitted::Message(message)) => {
                match self.net.session.as_mut() {
                    Some(session) => self.chat.push_player(session.send_chat(&message), crate::character::Look::local()),
                    None => self.chat.push(format!("{}: {}", self.settings.player_name, message)),
                }
            }
            None => {}
        }
        if self.chat.open {
            self.last_mouse = f.mouse;
        }

        if self.state == State::Settings {
            self.menus.settings_screen.capture_binding(&mut self.settings);
        }
    }

    /// Oyunun bilmedigi komut: once /reload ve /mods, sonra mod betikleri
    /// /tp: koordinata ya da (cok oyunculuda) baska bir oyuncunun yanina
    fn teleport(&mut self, target: Option<TpTarget>) {
        if !self.game.in_game || self.game.health.dead {
            return;
        }
        let here = self.game.player.pos.to_array();
        let (dest, label) = match target {
            Some(TpTarget::Pos(coords)) => {
                let p = TpTarget::resolve(coords, here);
                (Some(p), format!("{:.1} {:.1} {:.1}", p[0], p[1], p[2]))
            }
            Some(TpTarget::Player(name)) => {
                let found = self
                    .net
                    .remotes
                    .values()
                    .filter(|r| r.name.eq_ignore_ascii_case(&name))
                    .find_map(|r| r.state.as_ref().filter(|s| !s.dead).map(|s| s.p));
                match found {
                    Some(p) => (Some(p), name),
                    None => {
                        self.chat.push(format!("[Sistem] Oyuncu bulunamadı: {}", name));
                        return;
                    }
                }
            }
            None => (None, String::new()),
        };
        let Some(p) = dest.filter(|p| crate::protocol::valid_position(*p)) else {
            self.chat.push("[Sistem] Kullanım: /tp <x> <y> <z>  ya da  /tp <oyuncu>  (~ bulunduğun yere göre)");
            return;
        };
        let g = &mut self.game;
        g.player.place(vec3(p[0], p[1].clamp(-10.0, CH as f32 + 50.0), p[2]));
        g.breaking = None;
        self.chat.push(format!("[Sistem] Işınlanıldı: {}", label));
        if self.net.session.is_some() {
            self.send_player_state();
        }
    }

    fn set_god_mode(&mut self, on: bool) {
        self.game.god_mode = on;
        self.game.player.stop_flying();
        self.game.world.unsaved_changes = true;
    }

    fn set_hour(&mut self, hour: f32) {
        self.game.world.time_of_day = hour;
        self.game.world.unsaved_changes = true;
    }

    /// Oyuncunun onunde canli dogurur
    fn summon(&mut self, kind: crate::mobs::MobKind) {
        let g = &mut self.game;
        let f = g.player.front();
        let dir = vec3(f.x, 0.0, f.z).normalize_or_zero();
        let mut pos = g.player.pos + dir * 2.5 + vec3(0.0, 0.5, 0.0);
        // Yamacta blogun icine dogmasin: bos yere kadar yukari
        if let Some(up) = (0..=8).map(|i| pos.y.floor() + i as f32 + 0.05).find(|y| {
            *y >= pos.y - 0.5 && !crate::mobs::ai::collides(&g.world, vec3(pos.x, *y, pos.z), kind)
        }) {
            pos.y = up;
        }
        let yaw = (-dir.z).atan2(-dir.x);
        g.mobs.spawn(kind, pos, yaw);
    }

    /// Yonetici panelindeki dugme
    pub(super) fn apply_admin(&mut self, action: crate::screens::admin::AdminAction, f: &Frame) {
        use crate::screens::admin::AdminAction;
        match action {
            AdminAction::None => {}
            AdminAction::Close => self.set_admin_open(false),
            // Dondurunca panel kapanir: kamera hemen ucurulabilsin
            AdminAction::Freeze(true) => {
                self.freeze(f);
                self.set_admin_open(false);
            }
            AdminAction::Freeze(false) => self.game.thaw(),
            AdminAction::GodMode(on) => self.set_god_mode(on),
            AdminAction::SetTime(hour) => self.set_hour(hour),
            AdminAction::Spawn(kind) => self.summon(kind),
        }
    }

    fn handle_unknown_command(&mut self, message: &str) {
        let name = message.split_whitespace().next().unwrap_or("").to_lowercase();
        if name == "/reload" || name == "/yenile" {
            self.reload_mods_requested = true;
        } else if name == "/mods" || name == "/modlar" {
            let reg = mods::registry();
            self.chat.push(format!("[Sistem] {} mod yüklü:", reg.loaded_count()));
            for m in &reg.mods {
                self.chat.push(match &m.error {
                    None => format!("  {} {} ({} blok, {} eşya)", m.name, m.version, m.blocks, m.items),
                    Some(e) => format!("  {} HATA: {}", m.id, e),
                });
            }
        } else if (name == "/summon" || name == "/cagir" || name == "/çağır") && self.game.in_game {
            // /summon <canli>: .bbmodel modelli (ya da inek / koyun) canli cagirir
            let models = crate::mobs::models::registry();
            let arg = message.split_whitespace().nth(1).map(|a| a.to_lowercase());
            let kind = match arg.as_deref() {
                Some("cow" | "inek") => Some(crate::mobs::MobKind::Cow),
                Some("sheep" | "koyun") => Some(crate::mobs::MobKind::Sheep),
                Some("zombie" | "zombi") => Some(crate::mobs::MobKind::Zombie),
                Some(a) => crate::mobs::models::find(a).map(crate::mobs::MobKind::Custom),
                None => None,
            };
            let is_client = self.net.session.as_ref().is_some_and(|s| !s.is_host());
            match kind {
                _ if is_client => self.chat.push("[Sistem] Canlıları sadece sunucuyu açan kişi çağırabilir."),
                Some(kind) => {
                    self.summon(kind);
                    self.chat.push(format!("[Sistem] Çağrıldı: {}", arg.unwrap_or_default()));
                }
                None => {
                    let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
                    self.chat.push(format!("[Sistem] Kullanım: /summon <canlı>  (inek, koyun, zombi, {})", names.join(", ")));
                }
            }
        } else if name == "/pvp" && self.game.in_game {
            // /pvp on | off (sadece host / tek oyunculu); arguman yoksa durumu yazar
            let arg = message.split_whitespace().nth(1).map(|a| a.to_lowercase());
            let wanted = match arg.as_deref() {
                Some("on" | "ac" | "acik" | "aç" | "açık") => Some(true),
                Some("off" | "kapat" | "kapali" | "kapalı") => Some(false),
                _ => None,
            };
            let is_client = self.net.session.as_ref().is_some_and(|s| !s.is_host());
            match wanted {
                Some(_) if is_client => self.chat.push("[Sistem] PvP ayarını sadece host değiştirebilir."),
                Some(on) => {
                    self.game.pvp = on;
                    self.game.world.unsaved_changes = true;
                    match self.net.session.as_mut() {
                        // Host: herkese Pvp mesaji ve System satiri (bize de gelir)
                        Some(session) => session.set_pvp(on, true),
                        None => self.chat.push(protocol::pvp_text(on)),
                    }
                }
                None => self.chat.push(protocol::pvp_text(self.game.pvp)),
            }
        } else if self.game.in_game {
            let look = self.game.player.front();
            let mut handled = false;
            self.run_scripts(look, |scripts, view| {
                let (ok, actions) = scripts.on_command(message, view);
                handled = ok;
                actions
            });
            if !handled {
                self.chat.push(format!("[Sistem] Bilinmeyen komut: {}", name));
            }
        }
    }

    /// ESC: bir ust ekrana don
    pub(super) fn handle_escape(&mut self, f: &Frame) {
        if !is_key_pressed(KeyCode::Escape) || f.chat_just_closed {
            return;
        }
        match self.state {
            State::Playing => {
                if self.game.admin_open {
                    self.set_admin_open(false);
                } else if self.game.map_open {
                    self.set_map_open(false);
                } else if self.game.inventory_open {
                    self.game.inventory_open = false;
                    self.game.close_containers();
                    self.game.return_cursor_item(self.net.session.as_mut());
                    grab_cursor(true);
                    show_mouse(false);
                } else {
                    self.state = State::Pause;
                    grab_cursor(false);
                    show_mouse(true);
                }
            }
            State::Pause => {
                self.state = State::Playing;
                // Olum ekranindaysa fare serbest kalsin (Yeniden Dog butonu)
                grab_cursor(!self.game.health.dead);
                show_mouse(self.game.health.dead);
                self.skip_look = true;
            }
            State::Settings => self.state = self.settings_from,
            State::WorldCreate => self.state = State::WorldSelect,
            State::Mods => self.state = State::MainMenu,
            State::WorldSelect => {
                if !self.menus.world_select.close_modal() {
                    self.state = State::MainMenu;
                }
            }
            State::Multiplayer => {
                self.net.session = None; // yarim kalan baglanti girisimini iptal et
                self.state = State::MainMenu;
            }
            State::MainMenu => self.menus.main_menu.escape(),
            _ => {}
        }
    }

    /// Dunya adi / seed / yeniden adlandirma yazma ve oynanma suresi
    pub(super) fn handle_world_name_typing(&mut self, f: &Frame) {
        match self.state {
            State::WorldCreate => self.menus.world_create.handle_typing(&f.typed),
            State::WorldSelect => self.menus.world_select.handle_typing(&f.typed),
            State::TexEditor => self.menus.tex_editor.handle_typing(&f.typed),
            _ => {}
        }
        // Oynanma suresi (tek oyunculuda duraklatma sayilmaz)
        if self.game.in_game && (self.state == State::Playing || self.net.session.is_some()) {
            self.game.play_secs += get_frame_time().min(1.0) as f64;
        }
    }
}
