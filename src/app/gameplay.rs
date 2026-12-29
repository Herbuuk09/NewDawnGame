//! Oyun mantigi: oyuncu, envanter, firinlar, chunk akisi.
//!
//! Envanter / sohbet acikken oyun DURMAZ: fizik (yercekimi, su) islemeye devam
//! eder, sadece klavye ve fare girdisi oyuncuyu hareket ettirmez. Cok oyunculuda
//! ESC menusu de dunyayi dondurmaz.
use super::*;

/// Hizli erisim yuvalarinin tuslari: ilk uc yuva Z, X, C; sonrakiler 1'den
/// baslar (4. yuva 1 ... 12. yuva 9, 13. yuva 0)
pub(super) const HOTBAR_KEYS: [KeyCode; HOTBAR_SLOTS] = [
    KeyCode::Z,
    KeyCode::X,
    KeyCode::C,
    KeyCode::Key1,
    KeyCode::Key2,
    KeyCode::Key3,
    KeyCode::Key4,
    KeyCode::Key5,
    KeyCode::Key6,
    KeyCode::Key7,
    KeyCode::Key8,
    KeyCode::Key9,
    KeyCode::Key0,
];

/// Shift + tik firin acikken: pisirilecek esya girdiye, yakit yakita gider.
/// Bir sey tasindiysa true.
fn move_to_furnace(g: &mut Game, slot: usize) -> bool {
    let Some(stack) = g.inventory.slots[slot] else {
        return false;
    };
    let Some(fur) = g.open_furnace.and_then(|c| g.world.furnaces.get_mut(&c)) else {
        return false;
    };
    let dest = if smelt_result(stack.id).is_some() {
        &mut fur.input
    } else if fuel_time(stack.id).is_some() {
        &mut fur.fuel
    } else {
        return false;
    };
    let room = match dest {
        None => max_stack(stack.id),
        Some(d) if d.id == stack.id => max_stack(stack.id).saturating_sub(d.count),
        Some(_) => 0,
    };
    let n = room.min(stack.count);
    if n == 0 {
        return false;
    }
    let have = dest.map_or(0, |d| d.count);
    *dest = Some(stack.with_count(have + n));
    g.inventory.slots[slot] = (stack.count > n).then_some(stack.with_count(stack.count - n));
    g.world.unsaved_changes = true;
    true
}

/// Elden atilacak kisim: sol tik (`one` false) tum yigin, sag tik bir tane.
/// Atilan kisim elden CIKARILIR (kalan elde kalir): esya kopyalanmaz / kaybolmaz.
fn take_from_cursor(cursor: &mut Option<Stack>, one: bool) -> Option<Stack> {
    let c = cursor.as_mut()?;
    let n = if one { 1 } else { c.count };
    let out = c.with_count(n.min(c.count));
    c.count -= out.count;
    if c.count == 0 {
        *cursor = None;
    }
    (out.count > 0).then_some(out)
}

/// Ctrl + Q: secili yuvadaki yiginin tamami alinir. Yuva bossa None.
fn take_stack_from_slot(inv: &mut Inventory, slot: usize) -> Option<Stack> {
    inv.slots.get_mut(slot)?.take()
}

/// Secili yuvadan bir tane alir (Q). Yuva bossa None.
fn take_one_from_slot(inv: &mut Inventory, slot: usize) -> Option<Stack> {
    let s = inv.slots.get(slot).copied().flatten()?;
    inv.consume(slot);
    Some(s.with_count(1))
}

/// Q basili: bu karede esya atilsin mi? Ilk basista hemen, sonra
/// DROP_REPEAT_DELAY bekleyip DROP_REPEAT_INTERVAL'de bir (karede en fazla bir).
fn drop_key_fires(repeat: &mut Option<f32>, held: bool, dt: f32) -> bool {
    if !held {
        *repeat = None;
        return false;
    }
    match repeat {
        None => {
            *repeat = Some(items::DROP_REPEAT_DELAY);
            true
        }
        Some(t) => {
            *t -= dt;
            if *t <= 0.0 {
                *t = items::DROP_REPEAT_INTERVAL;
                true
            } else {
                false
            }
        }
    }
}

/// Acik sandigin ya da cesedin icerigi
fn open_box(world: &mut World, chest: Option<Cell>, corpse: Option<u64>) -> Option<&mut Chest> {
    match (chest, corpse) {
        (Some(cell), _) => world.chests.get_mut(&cell),
        (None, Some(id)) => world.corpses.iter_mut().find(|c| c.id == id).map(|c| &mut c.chest),
        _ => None,
    }
}

impl App {
    /// Oyuncu oldu: olum basina tam bir kez cagrilir (bkz. Health::take_death).
    /// Esyalar oldugun yere dusen cesette kalir, acik ekranlar kapanir, fare serbest kalir
    /// (Yeniden Dog butonu hemen tiklanabilsin).
    pub(super) fn on_death(&mut self, cause: DeathCause) {
        let g = &mut self.game;
        // Bosluga dusulduyse ceset dogus noktasina (bosluktan alinamaz)
        let in_void = cause == DeathCause::Void || g.player.pos.y < VOID_Y;
        let at = if in_void { g.spawn } else { g.player.pos };
        // Tum esyalar (elde tutulan ve uretim izgarasindaki dahil) cesette
        // kalir. Tek oyunculu: hemen yerel olarak. Cok oyunculu: asagidaki TEK
        // olum mesajiyla (host dogrular, herkese Corpse gonderir).
        let mut stacks = g.inventory.drain_all();
        stacks.extend(g.craft_grid.drain());
        let (corpse, rest) = Corpse::new(at, g.body_yaw, &self.settings.player_name, super::net::local_skin(), stacks);
        let (yaw, slots) = (corpse.yaw, corpse.chest.to_net());
        if self.net.session.is_none() {
            push_corpse(&mut g.world.corpses, corpse);
        }
        // Cesede sigmayan (envanter ve izgara birlikte tikabasa) yere duser
        for s in rest {
            let vel = g.dropped.roll_velocity(6.0);
            items::spawn_stack_with_velocity(&mut g.dropped, self.net.session.as_mut(), at + vec3(0.0, 1.0, 0.0), vel, s, 2.0);
        }
        g.inv_drag = None;
        g.inventory_open = false;
        g.close_containers(None);
        g.breaking = None;
        if g.map_open {
            g.map_open = false;
            self.menus.map.close();
            self.menus.mob_map.close();
        }
        g.admin_open = false;
        self.menus.admin.close();
        self.chat.close();
        grab_cursor(false);
        show_mouse(true);
        // AG: olum mesaji ve cesedin icerigi. Satiri host yazar ve HERKESE (bize
        // de) System olarak gelir: burada ayrica sohbete yazilmaz. Olu bayragi
        // da hemen gider (model herkeste gizlenir); konum gercek konumdur.
        if self.net.session.is_some() {
            self.send_player_state();
        }
        // Ceset dogus noktasindaysa sebep bosluk sayilir (host dogus
        // noktasindaki cesedi sadece bosluk olumunde kabul eder)
        let cause = if in_void { DeathCause::Void } else { cause };
        if let Some(session) = self.net.session.as_mut() {
            session.send_died(cause, at.to_array(), yaw, slots);
        }
        // Hemen kaydet: oyun olum ekraninda kapatilsa (ya da engine'den
        // durdurulsa) da oyuncu tam can / toklukla dogar, esyalar cesette kalir
        if self.bench.is_none() && self.game.in_game {
            self.game.world.unsaved_changes = true;
            if self.game.save_now(&self.settings.player_name, true).is_ok() {
                self.game.world.unsaved_changes = false;
            }
        }
    }

    /// Dunya simulasyonu bu karede isliyor mu? (oyunda ya da cok oyunculu menude)
    pub(super) fn world_ticking(&self, f: &Frame) -> bool {
        // Acilis yazilari surerken dunya bekler, uyaninca isler
        let awake = self.state == State::Intro && self.game.intro.as_ref().is_some_and(|i| i.wake_time().is_some());
        self.game.in_game && (self.state == State::Playing || awake || f.mp_menu_open)
    }

    /// Bakis, hareket, fizik, can, olum, hizli erisim secimi
    pub(super) fn simulate_player(&mut self, f: &mut Frame) {
        f.mp_menu_open = self.net.session.is_some()
            && (self.state == State::Pause
                || (self.state == State::Settings && self.settings_from == State::Pause));
        let g = &mut self.game;
        let input_blocked = self.mouse_free
            || self.chat.open
            || g.inventory_open
            || g.map_open
            || g.admin_open
            || g.health.dead
            || self.state != State::Playing;
        if !(g.in_game && (matches!(self.state, State::Playing | State::Intro) || f.mp_menu_open)) {
            return;
        }
        // Bakis
        // Engine'e gomuluyken ham fare girdisi gelmez: hareket imlecin
        // kaymasindan olculur (bkz. embed_clip.rs)
        let embedded = paths::launch_args().embedded;
        let delta = if crate::panel::active() {
            crate::panel::take_look_delta().into()
        } else if embedded {
            crate::embed_clip::take_look_delta().map_or(Vec2::ZERO, |(x, y)| vec2(x, y))
        } else {
            f.mouse - self.last_mouse
        };
        if !input_blocked {
            if self.skip_look {
                self.skip_look = false;
            } else {
                g.player.look(delta);
            }
        }
        // Menu kapaninca kamera ziplamasin
        self.last_mouse = f.mouse;

        // Hareket ve fizik (menu acikken girdi yok ama yercekimi isler)
        let input = if input_blocked {
            MoveInput::default()
        } else {
            MoveInput::read(&self.settings)
        };
        // Olcum (--bench-survival): yaratici mod kapali (can cubugu cizilsin) ama
        // fizik yaratici moddaki gibi (ucar) ve hasar hic alinmaz
        let bench_survival = self.bench.as_ref().is_some_and(|b| b.survival());
        if bench_survival {
            g.god_mode = false;
        }
        let moved = g.player.update(&g.world, input, g.god_mode || bench_survival, g.spawn, f.dt);
        if let Some(nth) = self.bench.as_mut().and_then(|b| b.fell_now()) {
            let c = cell_of(g.spawn);
            if let Some((x, h, z)) = find_tree(c.0, c.2, g.world.terrain(), nth) {
                g.world.set(x, h + 1, z, AIR);
                let cells = cut_tree(&g.world, (x, h + 1, z));
                g.falling.fell(&mut g.world, (x, h + 1, z), vec2(0.6, 0.8), &cells, Some(2));
            }
        }
        // Olcum: kamera sabit rotada ucar (fizik/girdi yok sayilir)
        if let Some(b) = &self.bench {
            let (pos, yaw, pitch) = b.camera_at(g.spawn);
            g.player.place(pos);
            g.player.yaw = yaw;
            g.player.pitch = pitch;
            // --bench-shot: gorsel kontrol icin istenen gorunum hep acik
            match b.shot() {
                bench::BenchShot::World | bench::BenchShot::Mobs | bench::BenchShot::Poses(_) | bench::BenchShot::Water | bench::BenchShot::River(_) | bench::BenchShot::Tree(_) | bench::BenchShot::Fell(_) => {}
                bench::BenchShot::Inventory => {
                    if !g.inventory_open {
                        g.inventory_open = true;
                        grab_cursor(false);
                        show_mouse(true);
                    }
                }
                bench::BenchShot::Back => g.camera_view = CameraView::ThirdBack,
                bench::BenchShot::Front => g.camera_view = CameraView::ThirdFront,
                // Durum Playing kalir (olcum ve ekran goruntusu Playing'de
                // isler); Ayarlar ekrani HUD yerine cizilir (bkz. draw_hud)
                bench::BenchShot::Settings => {}
                bench::BenchShot::Admin => g.admin_open = true,
                bench::BenchShot::Corpse => {
                    if g.world.corpses.is_empty() {
                        let stacks = (0..38).map(|i| Stack::new([COBBLESTONE, IRON_INGOT, TORCH, COOKED_MUTTON, STONE_PICKAXE][i % 5], 1)).collect();
                        let (mut c, _) = Corpse::new(g.player.pos, 0.0, "Oyuncu", super::net::local_skin(), stacks);
                        c.age = protocol::CORPSE_SKELETON_SECS;
                        g.open_corpse = Some(c.id);
                        g.world.corpses.push(c);
                    }
                    g.world.corpses[0].pos = g.player.pos;
                    g.inventory_open = true;
                }
                bench::BenchShot::Chest | bench::BenchShot::Table => {
                    // Oyuncunun altina sandik / masa; ekran acik
                    let c = cell_of(g.player.pos);
                    let cell = (c.0, c.1 - 1, c.2);
                    let chest = b.shot() == bench::BenchShot::Chest;
                    let id = if chest { CHEST } else { CRAFTING_TABLE };
                    if g.world.get(cell.0, cell.1, cell.2) != id {
                        g.world.set(cell.0, cell.1, cell.2, id);
                    }
                    if chest {
                        let ch = g.world.chests.entry(cell).or_default();
                        for (i, (it, n)) in [(COBBLESTONE, 64), (IRON_INGOT, 12), (TORCH, 20), (STONE_PICKAXE, 1), (DOOR, 3)].into_iter().enumerate() {
                            ch.slots[i * 3] = Some(Stack::new(it, n));
                        }
                        g.open_chest = Some(cell);
                    } else if g.open_table.is_none() {
                        g.open_table = Some(cell);
                        g.craft_grid = CraftGrid::new(3);
                        for (i, it) in [(0, IRON_INGOT), (1, IRON_INGOT), (2, IRON_INGOT), (4, STICK), (7, STICK)] {
                            g.craft_grid.cells[i] = Some(Stack::new(it, 1));
                        }
                    }
                    g.inventory_open = true;
                }
            }
        }
        // Cizilen konumla: tikler (20 Hz) arasinda da ayaklar yere sabit kalsin
        g.player_anim.update(g.player.render_pos(), g.player.on_ground, f.dt);
        g.player_anim.crawl_to(g.player.crawling, f.dt);
        // Govde yonu: birinci sahiste bakisa kilitli (F5'e basinca hizali baslar),
        // ucuncu sahiste kafa 45 dereceye kadar govdeden bagimsiz doner.
        g.body_yaw = if g.camera_view.is_third_person() {
            let heading = crate::character::heading(g.player.yaw, g.player_anim.velocity);
            crate::character::follow_body_yaw(g.body_yaw, g.player.yaw, heading, f.dt)
        } else {
            g.player.yaw
        };
        g.player_anim.step_feet(g.body_yaw, g.player.on_ground, f.dt);
        // Olum nedeni: bu karede olduren hasarin kaynagi
        let mut cause = DeathCause::Other;
        if bench_survival {
            // Olcumde can hep dolu: ekran goruntusunde dolu cubuk
            g.health.reset();
        } else if !g.god_mode {
            if g.health.damage(moved.fall_damage) {
                cause = DeathCause::Fall;
            }
            if moved.in_void && g.health.damage(MAX_HEALTH) {
                cause = DeathCause::Void; // bosluga dusmek oldurur
            }
            // Bogulma: kafa suyun altinda nefes biter, sonra can gider
            let depth = if g.health.dead { 0.0 } else { g.world.water_depth(g.player.eye()) };
            let pressure = (depth > 0.0).then(|| crate::world::water::pressure_at(depth));
            if g.health.damage(g.breath.tick(f.dt, pressure)) {
                cause = DeathCause::Drown;
            }
        } else {
            g.breath.reset();
        }

        // Hayatta kalma: can yenilenmesi (tokluk yeterliyse; her yenilenme tokluk yer)
        if g.god_mode {
            g.health.hurt_flash = 0.0;
            if g.health.hp < MAX_HEALTH {
                g.health.hp = MAX_HEALTH;
            }
        } else if g.health.tick(f.dt, g.hunger.can_regen()) && !bench_survival {
            g.hunger.add_exhaustion(REGEN_EXHAUST);
        }
        // Olum ani: hangi kaynaktan gelirse gelsin (dusme, bosluk, mod betigi...)
        // take_death olum basina tam bir kez true verir
        if g.health.take_death() {
            self.on_death(cause);
        }
        let g = &mut self.game;
        if g.health.dead && g.player.pos.y < VOID_Y {
            // Bosluktaysan olum ekraninda sonsuza dusme
            g.player.pos.y = VOID_Y;
            g.player.vel.y = 0.0;
        }

        // Hizli erisim secimi
        let old_sel = g.selected;
        if !input_blocked {
            // Egilme + C surunmedir, yuvayi degistirmez
            let crouch_down = is_key_down(self.settings.crouch);
            for (i, k) in HOTBAR_KEYS.iter().enumerate() {
                if is_key_pressed(*k) && !(crouch_down && *k == crate::player::CRAWL_KEY) {
                    g.selected = i;
                }
            }
            let (_, wheel) = mouse_wheel();
            if wheel > 0.0 {
                g.selected = (g.selected + HOTBAR_SLOTS - 1) % HOTBAR_SLOTS;
            } else if wheel < 0.0 {
                g.selected = (g.selected + 1) % HOTBAR_SLOTS;
            }
        }
        if g.selected != old_sel {
            g.name_timer = 2.0;
        }
        // Q: secili yuvadan bir esya ileri atilir; basili tutunca tek tek hizli.
        // Sohbet / envanter / harita / menu acikken ya da oluyken calismaz.
        // Ctrl + Q: secili yuvadaki yiginin tamami tek seferde atilir.
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let held = !input_blocked && is_key_down(self.settings.drop);
        if held && ctrl {
            if g.drop_repeat.is_none() {
                g.drop_repeat = Some(f32::INFINITY);
                if let Some(s) = take_stack_from_slot(&mut g.inventory, g.selected) {
                    let (at, vel) = items::throw_from(g.player.eye(), g.player.front());
                    items::spawn_stack_with_velocity(
                        &mut g.dropped,
                        self.net.session.as_mut(),
                        at,
                        vel,
                        s,
                        items::THROW_PICKUP_DELAY,
                    );
                    g.name_timer = g.name_timer.max(1.2);
                }
            }
        } else if drop_key_fires(&mut g.drop_repeat, held, f.dt) {
            if let Some(one) = take_one_from_slot(&mut g.inventory, g.selected) {
                let (at, vel) = items::throw_from(g.player.eye(), g.player.front());
                items::spawn_stack_with_velocity(
                    &mut g.dropped,
                    self.net.session.as_mut(),
                    at,
                    vel,
                    one,
                    items::THROW_PICKUP_DELAY,
                );
                g.name_timer = g.name_timer.max(1.2);
            }
        }
        if g.name_timer > 0.0 {
            g.name_timer -= f.dt;
        }
    }

    /// 10 sn'de bir (degisiklik varsa) arka planda kayit ve yeni dunyanin logosu
    pub(super) fn autosave(&mut self, f: &Frame) {
        // Onceki arka plan kaydi yazilamadiysa degisiklikler hala kaydedilmedi:
        // bir sonraki otomatik kayit tekrar dener
        if self.game.in_game && crate::saves::take_save_failed() {
            self.game.world.unsaved_changes = true;
        }
        if !(self.game.in_game && self.state == State::Playing) {
            return;
        }
        self.game.save_timer += f.dt;
        // Sadece degisiklik varsa ve dosya yazma arka planda: takilma yok.
        if self.game.save_timer >= 10.0 {
            self.game.save_timer = 0.0;
            if self.game.world.unsaved_changes && self.bench.is_none() && self.game.save_now(&self.settings.player_name, true).is_ok() {
                self.game.world.unsaved_changes = false;
            }
        }
        // Yeni dunyanin logosu: etraf yuklendikten birkac saniye sonra
        let g = &mut self.game;
        if let Some(t) = g.thumb_timer.as_mut() {
            *t -= f.dt;
            if *t <= 0.0 {
                g.thumb_timer = None;
                if !g.inventory_open && !self.chat.open {
                    if let Some(texture) = self.gfx.scene_target.texture() {
                        let _ = save_thumbnail(&g.world_info.folder, texture);
                    }
                } else {
                    g.thumb_timer = Some(2.0);
                }
            }
        }
    }

    /// Firin ekraninin kapanmasi ve envanter tiklamalari
    pub(super) fn handle_inventory(&mut self, f: &mut Frame) {
        let g = &mut self.game;
        // Acik firin / sandik / masa kirildiysa (baska oyuncu) ya da cok
        // uzaklasildiysa ekran kapanir
        let gone = |cell: Option<Cell>, id: u8| {
            cell.is_some_and(|c| {
                let far = (vec3(c.0 as f32, c.1 as f32, c.2 as f32) - f.eye).length() > 8.0;
                far || g.world.get(c.0, c.1, c.2) != id
            })
        };
        let corpse_gone = g.open_corpse.is_some_and(|id| {
            g.world.corpses.iter().find(|c| c.id == id).is_none_or(|c| !c.within_open_range(g.player.pos, 1.0))
        });
        if corpse_gone || gone(g.open_furnace, FURNACE) || gone(g.open_chest, CHEST) || gone(g.open_table, CRAFTING_TABLE) {
            g.close_containers(self.net.session.as_mut());
            if g.inventory_open {
                g.inventory_open = false;
                g.return_cursor_item(self.net.session.as_mut());
                grab_cursor(!self.chat.open);
                show_mouse(self.chat.open);
            }
        }
        f.inventory_panel = if g.open_furnace.is_some() {
            InventoryPanel::Furnace
        } else if g.open_chest.is_some() {
            InventoryPanel::Chest
        } else if g.open_corpse.is_some() {
            InventoryPanel::Corpse
        } else if g.open_table.is_some() {
            InventoryPanel::Table
        } else if g.god_mode {
            InventoryPanel::Creative
        } else {
            InventoryPanel::Crafting
        };
        if let Some(size) = f.inventory_panel.grid_size() {
            g.craft_grid.size = size;
        }

        // Envanter ekrani (Minecraft'taki gibi):
        //  sol / sag tik: al, birak, yarisini al, tek birak
        //  Shift + tik: hizli tasi (cubuk <-> canta, firina, firindan)
        //  fare yuvanin ustundeyken Z, X, C, 1-9, 0: o cubuk yuvasiyla yer degistir
        //  elde yiginla surukle: sol esit boler, sag birer birakir
        //  cift tik: ayni esyalari ele topla
        if self.state != State::Playing || !g.inventory_open {
            g.inv_drag = None;
            return;
        }
        let target = inventory_target_at(f.mouse, f.inventory_panel);
        let hovered = match target {
            Some(InventoryTarget::Slot(i)) => Some(i),
            _ => None,
        };
        if let (Some(i), None) = (hovered, g.inventory.cursor) {
            for (k, key) in HOTBAR_KEYS.iter().enumerate() {
                if is_key_pressed(*key) {
                    g.inventory.swap_with_hotbar(i, k);
                }
            }
        }

        // Elde yiginla basili tutulan tik: birakilinca karar verilir
        if let Some((right, _)) = g.inv_drag {
            let button = if right { MouseButton::Right } else { MouseButton::Left };
            if is_mouse_button_down(button) {
                if let (Some(i), Some((_, slots))) = (hovered, g.inv_drag.as_mut()) {
                    if !slots.contains(&i) {
                        slots.push(i);
                    }
                }
                return;
            }
            let Some((right, slots)) = g.inv_drag.take() else {
                return;
            };
            if slots.len() > 1 {
                g.inventory.distribute(&slots, right);
            } else if let Some(&i) = slots.first() {
                let now = get_time();
                let double = !right && matches!(g.last_pickup, Some((s, t)) if s == i && now - t < 0.35);
                if double {
                    g.inventory.gather_to_cursor();
                    g.last_pickup = None;
                } else {
                    g.inventory.click(i, right);
                }
            }
            return;
        }

        let left = is_mouse_button_pressed(MouseButton::Left);
        let right = is_mouse_button_pressed(MouseButton::Right);
        if !(left || right) {
            return;
        }
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        // Degisen sandik / ceset: kaydedilir ve diger oyunculara gider
        let mut box_changed = false;
        match target {
            Some(InventoryTarget::Slot(i)) => {
                if shift && left {
                    if g.open_chest.is_some() || g.open_corpse.is_some() {
                        // Sandiga / cesede tasi
                        let open = open_box(&mut g.world, g.open_chest, g.open_corpse);
                        if let (Some(s), Some(chest)) = (g.inventory.slots[i], open) {
                            g.inventory.slots[i] = chest.insert(s);
                            box_changed = true;
                        }
                    } else if !move_to_furnace(g, i) {
                        g.inventory.quick_move(i);
                    }
                } else if g.inventory.cursor.is_some() {
                    g.inv_drag = Some((right, vec![i]));
                } else {
                    g.inventory.click(i, right);
                    if left && g.inventory.cursor.is_some() {
                        g.last_pickup = Some((i, get_time()));
                    }
                }
            }
            Some(InventoryTarget::Sort) => {
                if left {
                    g.inventory.sort_bag();
                }
            }
            Some(InventoryTarget::Palette(id)) => g.inventory.take_from_palette(id, right),
            Some(InventoryTarget::Recipe(i)) => {
                // Tarif kitabi: malzemeler envanterden izgaraya dizilir
                if left && g.inventory.cursor.is_none() {
                    if let Some(r) = recipes().get(i) {
                        if g.craft_grid.fill_from(&mut g.inventory, r) {
                            crate::ui::set_book_open(false);
                        }
                    }
                }
            }
            Some(InventoryTarget::Book) => {
                if left {
                    crate::ui::set_book_open(!crate::ui::book_open());
                }
            }
            Some(InventoryTarget::Grid(i)) => {
                let i = i as usize;
                if shift && left {
                    if let Some(s) = g.craft_grid.cells[i].take() {
                        g.craft_grid.cells[i] = g.inventory.add_stack(s);
                    }
                } else {
                    click_slot(&mut g.inventory.cursor, &mut g.craft_grid.cells[i], right);
                }
            }
            Some(InventoryTarget::GridOutput) => {
                if shift && left {
                    // Shift + tik: malzeme yettikce (en fazla bir yigin) uret, envantere
                    for _ in 0..64 {
                        let Some(out) = g.craft_grid.output(recipes()) else {
                            break;
                        };
                        if !g.inventory.can_accept(out.id) {
                            break;
                        }
                        if let Some(s) = g.craft_grid.take_output(recipes()) {
                            if let Some(rest) = g.inventory.add_stack(s) {
                                g.inventory.cursor = Some(rest);
                                break;
                            }
                        }
                    }
                    g.name_timer = g.name_timer.max(1.2);
                } else if left || right {
                    // Sonuc ele alinir (elde ayni esya varsa ustune, sigarsa)
                    if let Some(out) = g.craft_grid.output(recipes()) {
                        let fits = match g.inventory.cursor {
                            None => true,
                            Some(c) => c.id == out.id && c.wear == 0 && c.count + out.count <= max_stack(c.id),
                        };
                        if fits {
                            if let Some(s) = g.craft_grid.take_output(recipes()) {
                                match g.inventory.cursor.as_mut() {
                                    Some(c) => c.count += s.count,
                                    None => g.inventory.cursor = Some(s),
                                }
                            }
                        }
                    }
                }
            }
            Some(InventoryTarget::Chest(k)) => {
                let slot = open_box(&mut g.world, g.open_chest, g.open_corpse).and_then(|c| c.slots.get_mut(k as usize));
                if let Some(slot) = slot {
                    if shift && left {
                        if let Some(s) = slot.take() {
                            *slot = g.inventory.add_stack(s);
                        }
                    } else {
                        click_slot(&mut g.inventory.cursor, slot, right);
                    }
                    box_changed = true;
                }
            }
            Some(InventoryTarget::Furnace(k)) => {
                if let Some(fur) = g.open_furnace.and_then(|c| g.world.furnaces.get_mut(&c)) {
                    match k {
                        _ if shift && left => {
                            // Shift + tik: firin yuvasindaki her seyi envantere al
                            let slot = match k {
                                0 => &mut fur.input,
                                1 => &mut fur.fuel,
                                _ => &mut fur.output,
                            };
                            if let Some(s) = slot.take() {
                                let rest = g.inventory.add(s.id, s.count);
                                if k == 2 {
                                    g.xp += (s.count - rest) * XP_SMELT;
                                }
                                *slot = (rest > 0).then_some(s.with_count(rest));
                            }
                        }
                        0 => click_slot(&mut g.inventory.cursor, &mut fur.input, right),
                        1 => click_slot(&mut g.inventory.cursor, &mut fur.fuel, right),
                        _ => {
                            let before = fur.output.map_or(0, |s| s.count);
                            take_output(&mut g.inventory.cursor, &mut fur.output);
                            let after = fur.output.map_or(0, |s| s.count);
                            g.xp += (before - after) * XP_SMELT;
                        }
                    }
                    g.world.unsaved_changes = true;
                }
            }
            // Pencerenin disina tik: eldeki yigin (sol) ya da bir tanesi (sag)
            // yere atilir. Sadece eldeki yigin: firin icerigine dokunulmaz.
            None => {
                if !InventoryPanel::window_contains(f.mouse) {
                    if let Some(s) = take_from_cursor(&mut g.inventory.cursor, right) {
                        let (at, vel) = items::throw_from(f.eye, f.front);
                        items::spawn_stack_with_velocity(
                            &mut g.dropped,
                            self.net.session.as_mut(),
                            at,
                            vel,
                            s,
                            items::THROW_PICKUP_DELAY,
                        );
                    }
                }
            }
        }
        if box_changed {
            let g = &mut self.game;
            g.world.unsaved_changes = true;
            let slots = open_box(&mut g.world, g.open_chest, g.open_corpse).map(|c| c.to_net());
            if let (Some(session), Some(slots)) = (self.net.session.as_mut(), slots) {
                match (g.open_chest, g.open_corpse) {
                    (Some(cell), _) => session.send_chest(cell, slots),
                    (None, Some(id)) => session.send_corpse_slots(id, slots),
                    _ => {}
                }
            }
        }
    }

    /// Firinlar acik olmasa da yanmaya / pisirmeye devam eder; gun ilerler
    pub(super) fn tick_world(&mut self, f: &Frame) {
        if !self.world_ticking(f) {
            return;
        }
        let world = &mut self.game.world;
        daytime::advance(&mut world.time_of_day, &mut world.day, f.dt);
        // Olcum: saat sabit (--bench-hour)
        if let Some(h) = self.bench.as_ref().and_then(|b| b.hour()) {
            world.time_of_day = h.rem_euclid(daytime::HOURS_PER_DAY);
        }
        let mut active = false;
        // Ekinleri host buyutur: istemciye yeni evre blok olarak gelir
        if self.net.session.as_ref().is_none_or(|s| s.is_host()) {
            active |= !world.crops.is_empty();
            for (c, id) in world.crops.tick(f.dt) {
                let gone = world.is_full(c.0.div_euclid(16), c.2.div_euclid(16)) && !is_wheat_crop(world.get(c.0, c.1, c.2));
                if gone {
                    world.crops.note(c, AIR);
                    continue;
                }
                world.set(c.0, c.1, c.2, id);
                if let Some(session) = self.net.session.as_mut() {
                    session.send_block(c.0, c.1, c.2, id);
                }
            }
        }
        for fur in world.furnaces.values_mut() {
            if fur.is_lit() || fur.input.is_some() {
                fur.tick(f.dt);
                active |= fur.is_lit();
            }
        }
        // Cesetler duser ve yaslanir (yasi kaydedilir)
        let mut corpses = std::mem::take(&mut world.corpses);
        for c in &mut corpses {
            active = true;
            c.tick(world, f.dt);
            if c.crumble() > 0.0 {
                self.game.particles.dust(f.dt, |along, side| c.body_point(along, side));
            }
        }
        // Kemikler icinde kalan esyalarla birlikte tozlasip yok olur
        corpses.retain(|c| !c.is_gone());
        world.corpses = corpses;
        if active {
            world.unsaved_changes = true;
        }
    }

    /// Chunk uretimi / mesh guncelleme. Uretim ve mesh'leme arka plan
    /// thread'lerinde; ana thread sadece sonuclari alir ve yeni is dagitir.
    pub(super) fn stream_chunks(&mut self, f: &mut Frame) {
        let g = &mut self.game;
        let pc = cell_of(g.player.pos);
        f.chunk = (pc.0.div_euclid(16), pc.2.div_euclid(16));
        let started = Instant::now();
        g.chunk_worker.apply_results(&mut g.world);
        // Oyuncunun bulundugu ve gectigi yerler haritaya islenir
        // (olcumde sadece harita gorsel kontrolu istenirse)
        let explore = self.bench.as_ref().is_none_or(|b| b.wants_map());
        if g.in_game && explore {
            g.world.explore_map(f.chunk.0, f.chunk.1, f.dt);
        }
        self.gfx.chunk_generation_ms = g.chunk_worker.last_generation_ms;
        self.gfx.mesh_generation_ms = g.chunk_worker.last_mesh_ms;
        if g.in_game {
            let params = StreamParams {
                view: f.view_eff,
                radius: f.radius,
                lod_enabled: self.settings.lod_enabled,
                lod_distance: f.lod_eff,
                detail_radius: full_detail_radius(self.gfx.scene_target.size().1, crate::settings::DEFAULT_FOV),
                leaf_quality: self.settings.leaf_quality,
                loading_speed: self.settings.chunk_loading,
            };
            g.chunk_worker.tick(&mut g.world, f.chunk.0, f.chunk.1, &params);
        }
        self.gfx.main_chunk_ms = self.gfx.main_chunk_ms * 0.9 + started.elapsed().as_secs_f32() * 100.0;
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_CHUNKS, started);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_from_cursor_conserves_items() {
        let mut cursor = Some(Stack::new(STONE, 10));
        let one = take_from_cursor(&mut cursor, true).unwrap();
        assert_eq!((one.id, one.count), (STONE, 1));
        assert_eq!(cursor.map(|c| c.count), Some(9), "kalan elde");
        let rest = take_from_cursor(&mut cursor, false).unwrap();
        assert_eq!(rest.count, 9);
        assert!(cursor.is_none());
        assert!(take_from_cursor(&mut cursor, false).is_none(), "bos el: hicbir sey atilmaz");
        // Firin acikken: firin yuvalari degismez, sadece eldeki atilir
        let mut fur = Furnace { input: Some(Stack::new(WOOD, 4)), ..Default::default() };
        let mut cursor = Some(Stack::new(COAL, 2));
        let before = fur.input;
        let thrown = take_from_cursor(&mut cursor, true).unwrap();
        assert_eq!(fur.input, before);
        assert_eq!(thrown.count + cursor.map_or(0, |c| c.count), 2, "toplam korunur");
        assert!(fur.drain().iter().map(|s| s.count).sum::<u32>() == 4);
    }

    #[test]
    fn q_drops_one_per_fire_and_repeats_under_host_limit() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(STONE, 3), 0);
        let slot = (0..HOTBAR_SLOTS).find(|&s| inv.selected_block(s) == Some(STONE)).unwrap();
        let mut thrown = 0;
        let mut repeat = None;
        let mut fires = 0;
        // 2 sn basili, 60 FPS
        for _ in 0..120 {
            if drop_key_fires(&mut repeat, true, 1.0 / 60.0) {
                fires += 1;
                if take_one_from_slot(&mut inv, slot).is_some() {
                    thrown += 1;
                }
            }
        }
        assert_eq!(thrown, 3, "envanterdekinden fazla atilmaz");
        assert_eq!(inv.count_of(STONE), 0);
        // Ilk atis + 0.4 sn sonra 8 / sn: 2 sn'de ~14, host siniri (20 + 10 / sn) asilmaz
        assert!((13..=15).contains(&fires), "atis sayisi {fires}");
        // Birakinca sifirlanir: yeni basis hemen atar
        assert!(!drop_key_fires(&mut repeat, false, 0.016));
        // Ctrl + Q: yiginin tamami
        let mut inv2 = Inventory::new();
        inv2.slots[0] = Some(Stack::new(STONE, 37));
        assert_eq!(take_stack_from_slot(&mut inv2, 0).map(|s| s.count), Some(37));
        assert!(inv2.slots[0].is_none() && take_stack_from_slot(&mut inv2, 0).is_none());
        assert_eq!(HOTBAR_KEYS[0], KeyCode::Z);
        assert_eq!(HOTBAR_KEYS[3], KeyCode::Key1);
        assert!(drop_key_fires(&mut repeat, true, 0.016));
        // Cok uzun bir kare bile tek atis
        assert!(!drop_key_fires(&mut repeat, true, 0.1));
        assert!(drop_key_fires(&mut repeat, true, 5.0));
        assert!(!drop_key_fires(&mut repeat, true, 0.01));
    }
}