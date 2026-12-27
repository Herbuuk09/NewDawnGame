//! Mod betikleri: calistirma, isteklerini uygulama, yeniden yukleme, her kare.
use super::*;

impl App {
    /// Mod betigi calistirir ve isteklerini oyuna uygular
    pub fn run_scripts(
        &mut self,
        look: Vec3,
        call: impl FnOnce(&mut ScriptHost, &GameView) -> Vec<ModAction>,
    ) {
        let actions = {
            let view = GameView {
                world: &self.game.world,
                player: self.game.player.pos,
                look,
                player_name: &self.settings.player_name,
                god_mode: self.game.god_mode,
            };
            call(&mut self.scripts, &view)
        };
        self.apply_mod_actions(actions);
    }

    /// Mod betiklerinin isteklerini oyuna uygular (blok, esya, mesaj, isinlanma...)
    pub fn apply_mod_actions(&mut self, actions: Vec<ModAction>) {
        let g = &mut self.game;
        for action in actions {
            match action {
                ModAction::SetBlock(x, y, z, id) => {
                    if !(0..CH).contains(&y) || g.world.get(x, y, z) == id {
                        continue;
                    }
                    let spilled = g.set_block_with_furnace(x, y, z, id);
                    let at = vec3(x as f32, y as f32, z as f32);
                    for s in spilled {
                        spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, s.id, s.count, 3.0, 0.4);
                    }
                    g.world.unsaved_changes = true;
                    if let Some(s) = self.net.session.as_mut() {
                        s.send_block(x, y, z, id);
                    }
                }
                ModAction::Give(id, count) => {
                    let left = g.inventory.add(id, count);
                    let at = g.player.pos + vec3(0.0, 1.2, 0.0);
                    spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, id, left, 2.0, 0.4);
                }
                ModAction::Say(text) => self.chat.push(text),
                ModAction::Teleport(p) => {
                    if p.is_finite() {
                        g.player.place(vec3(p.x, p.y.clamp(-10.0, CH as f32 + 50.0), p.z));
                    }
                }
                // Kalp cinsinden (bkz. scripting.rs heal / damage)
                ModAction::Heal(n) => g.health.heal(n),
                ModAction::Damage(n) => {
                    // God modunda hasar yok (dusme / bosluk hasari gibi;
                    // simulate_player). Olum ani dongu sonunda take_death ile
                    // tek yerden islenir.
                    if !g.god_mode {
                        g.health.damage(n);
                    }
                }
                ModAction::SetTime(h) => {
                    if h.is_finite() {
                        g.world.time_of_day = h.rem_euclid(daytime::HOURS_PER_DAY);
                        g.world.unsaved_changes = true;
                    }
                }
                ModAction::SpawnItem(p, id, count) => {
                    if p.is_finite() {
                        spawn_drop(&mut g.dropped, self.net.session.as_mut(), p, id, count, 2.0, 0.0);
                    }
                }
            }
        }
        // Betik hasari olduruduyse olum hemen islenir (simulate_player de
        // ayni kontrolu yapar; take_death sayesinde ikisi birden calismaz)
        if self.game.health.take_death() {
            self.on_death(DeathCause::Other);
        }
    }

    /// Modlari oyunu kapatmadan yeniden yukle: kayit, betikler, dokular,
    /// simgeler ve dunyanin mesh'leri (mod bloklarinin atlas yeri degisebilir).
    /// NewDawn Engine'de kaydedilen degisiklikler acik oyuna yansir: oyun
    /// degerleri (dosya saniyede bir kontrol edilir), kaynak paketi, modeller.
    pub(super) async fn poll_engine(&mut self) {
        if self.tuning_checked.elapsed().as_secs_f32() >= 1.0 {
            self.tuning_checked = Instant::now();
            crate::tuning::reload_if_changed();
            // Isik kaynaklari degisti: isik mesh'lerde, dunya yeniden mesh'lenir
            if crate::tuning::reload_lights_if_changed() {
                self.game.world.remesh_all();
            }
        }
        let mut changes = self.engine_watch.poll();
        for i in self.panel_watch.as_mut().map(|w| w.poll()).unwrap_or_default() {
            changes.push(if i == 0 { crate::engine_link::Change::Models } else { crate::engine_link::Change::Pack });
        }
        for change in changes {
            match change {
                crate::engine_link::Change::Pack => {
                    // Engine'de "Paketi Kullan" secildiyse acik oyun da o pakete gecer
                    let chosen = Settings::load().selected_pack;
                    if chosen != self.settings.selected_pack {
                        self.settings.selected_pack = chosen;
                    }
                    self.refresh_pack_list(true).await;
                    self.game.world.remesh_all();
                }
                crate::engine_link::Change::Models => crate::mobs::models::reload(),
                crate::engine_link::Change::Tuning => {
                    crate::tuning::reload_if_changed();
                    if crate::tuning::reload_lights_if_changed() {
                        self.game.world.remesh_all();
                    }
                }
            }
        }
    }

    pub(super) async fn reload_mods_if_requested(&mut self) {
        if !std::mem::take(&mut self.reload_mods_requested) {
            return;
        }
        let reg = mods::reload();
        clear_mod_icons();
        self.scripts = ScriptHost::new();
        if let Some(pack) = self.gfx.packs.get(self.gfx.selected_pack_idx) {
            self.gfx.textures = load_pack_textures(pack).await;
        }
        self.game.world.remesh_all();
        let broken = reg.mods.iter().filter(|m| !m.ok()).count();
        let summary = format!(
            "Modlar yeniden yüklendi: {} yüklü{}",
            reg.loaded_count(),
            if broken > 0 {
                format!(", {} hatalı", broken)
            } else {
                String::new()
            }
        );
        self.menus.mods_screen.show_status(summary.clone());
        if self.game.in_game {
            self.chat.push(format!("[Sistem] {}", summary));
            if self.net.session.is_some() {
                self.chat.push("[Sistem] Uyarı: sadece sende değişti; çok oyunculuda herkeste aynı modlar olmalı.");
            }
            // Asagidaki "dunyaya giris" asamasi hatalari listeler ve on_load'u cagirir
            self.game.was_in_game = false;
        }
    }

    /// Mod betikleri: dunyaya giris (on_load), her kare (on_tick), hatalar
    pub(super) fn tick_mods(&mut self, f: &Frame) {
        let in_game = self.game.in_game;
        if in_game && !self.game.was_in_game {
            for m in mods::registry().mods.iter() {
                if let Some(e) = &m.error {
                    self.chat.push(format!("[Mod] {} yüklenemedi: {}", m.id, e));
                }
                for w in m.warnings.iter().take(3) {
                    self.chat.push(format!("[Mod {}] uyarı: {}", m.name, w));
                }
            }
            self.run_scripts(f.front, |s, view| s.on_load(view));
        }
        self.game.was_in_game = in_game;
        if in_game && self.state == State::Playing && !self.scripts.is_empty() {
            let dt = f.dt;
            self.run_scripts(f.front, |s, view| s.on_tick(dt, view));
        }
        // Betik hatalari sohbette gorunsun (menudeyken oyuna girince)
        if in_game {
            for m in self.scripts.messages.drain(..) {
                self.chat.push(m);
            }
        }
    }
}
