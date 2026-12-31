//! Dunya kurma: yeni / kayitli dunyaya giris ve yukleme ekrani.
use super::*;

/// Yeni / kayitli dunyaya giris: yukleme ekrani bunu kare kare isler
pub enum PendingLoad {
    New { name: String, seed: u32, god_mode: bool },
    Existing(SaveSummary),
}

/// Yukleme ekraninda senkron hazirlanan alanin yaricapi (chunk)
const LOAD_RADIUS: i32 = 3;

pub fn scramble(s: u32) -> u32 {
    let mut h = s.wrapping_mul(2654435761);
    h ^= h >> 15;
    h = h.wrapping_mul(2246822519);
    h ^= h >> 13;
    h
}

/// Yazilan seed'i dunya seed'ine cevirir. Bos ise rastgele.
/// Sayi girilirse AYNEN kullanilir: dunya listesinde gorunen seed'i yazan
/// kisi birebir ayni dunyayi elde eder. Yazi girilirse hash'lenir.
pub fn resolve_seed(s: &str) -> u32 {
    let t = s.trim();
    if t.is_empty() {
        return random_seed();
    }
    if let Ok(n) = t.parse::<i64>() {
        return n as u32;
    }
    let mut h = 0u32;
    for b in t.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u32);
    }
    scramble(h)
}

/// Saatten turetilen rastgele seed
pub fn random_seed() -> u32 {
    scramble(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u32)
            .unwrap_or(12345),
    )
}

/// Dunyanin kendi dogus noktasi (yatak secilmediyse)
pub fn world_spawn(terrain: Terrain) -> Vec3 {
    let (x, z) = find_spawn(terrain);
    vec3(x as f32, terrain_height(x, z, terrain) as f32 + 1.0, z as f32)
}

/// `at` bir yapinin icinde kaldiysa ustundeki ilk bos yer (yuklenmemis yerde aynen)
pub fn clear_of_blocks(world: &World, mut at: Vec3) -> Vec3 {
    let c = cell_of(at);
    if !world.is_full(c.0.div_euclid(16), c.2.div_euclid(16)) {
        return at;
    }
    let solid = |p: Vec3| {
        let c = cell_of(p);
        is_solid(world.get(c.0, c.1, c.2))
    };
    while solid(at + vec3(0.0, 0.25, 0.0)) || solid(at + vec3(0.0, 1.25, 0.0)) {
        at.y += 1.0;
    }
    at
}

pub fn start_world(terrain: Terrain) -> (World, Vec3) {
    let mut world = World::new(terrain.seed);
    world.rivers = terrain.rivers;
    world.tall_trees = terrain.tall_trees;
    world.wild_grass = terrain.wild_grass;
    let spawn = world_spawn(terrain);
    prepare_spawn(&mut world, spawn);
    (world, spawn)
}

/// Oyuncunun etrafindaki kucuk alani senkron hazirlar; gerisini arka plan
/// iscileri doldurur.
fn prepare_spawn(world: &mut World, at: Vec3) {
    let pc = cell_of(at);
    prepare_area(world, pc.0.div_euclid(16), pc.2.div_euclid(16), 2);
}

impl App {
    /// Dunya yukleme (once "yukleniyor" yazisi cizilir, sonraki karede uretilir)
    pub(super) fn step_loading(&mut self) {
        if self.state != State::Loading {
            return;
        }
        if self.net.joining.is_some() {
            self.step_joining();
            return;
        }
        if let Some(load) = self.game.pending_load.take() {
            self.begin_load(load);
        } else if let Some(loader) = self.game.area_loader.as_mut() {
            // Her karede ~12 ms is: pencere donmaz, cubuk akici ilerler
            if loader.step(&mut self.game.world, Duration::from_millis(12)) {
                self.game.area_loader = None;
                // Olcumde hicbir sey kaydedilmez (saves klasoru temiz kalir)
                if self.game.loading_new && self.bench.is_none() {
                    let _ = self.game.save_now(&self.settings.player_name, false);
                }
                let g = &mut self.game;
                g.thumb_timer = if self.bench.is_some() || has_thumbnail(&g.world_info.folder) {
                    None
                } else {
                    Some(3.0)
                };
                g.save_timer = 0.0;
                g.in_game = true;
                self.state = State::Playing;
                if g.loading_new && self.bench.is_none() {
                    g.intro = Some(crate::intro::Intro::new());
                    g.camera_view = CameraView::FirstPerson;
                    self.state = State::Intro;
                }
                self.grab_mouse();
            }
        } else {
            self.state = State::WorldSelect;
        }
    }

    /// Yeni dunyanin acilisi: bitince oyun baslar. Bosluk / Enter / Esc gecer.
    pub(super) fn step_intro(&mut self, f: &Frame) {
        if self.state != State::Intro {
            return;
        }
        let going = self.game.intro.as_mut().is_some_and(|i| {
            if [KeyCode::Space, KeyCode::Enter, KeyCode::Escape].into_iter().any(is_key_pressed) {
                i.skip();
            }
            i.update(f.dt)
        });
        if !going {
            self.game.intro = None;
            self.state = State::Playing;
            self.skip_look = true;
        }
    }

    /// Ilk kare: dunyayi kur, spawn'i bul, yuklenecek alani belirle
    fn begin_load(&mut self, load: PendingLoad) {
        // Onceki dunyanin basarisiz otomatik kaydi yeni dunyayi "kaydedilmedi" yapmasin
        let _ = crate::saves::take_save_failed();
        let mut start_player: Option<PlayerState> = None;
        // Kayittaki yerdeki esyalar (asagida temizlikten sonra konur)
        let mut saved_items: Option<Vec<u8>> = None;
        let g = &mut self.game;
        match load {
            PendingLoad::New { name, seed, god_mode } => {
                g.loading_new = true;
                g.world = World::new(seed);
                g.spawn = world_spawn(seed.into());
                g.world_info = SaveInfo {
                    folder: unique_folder(&name, seed),
                    name,
                    created: now_secs(),
                    play_time: 0,
                    client_of: None,
                };
                g.play_secs = 0.0;
                g.god_mode = god_mode;
                g.pvp = true;
                g.mobs.load_saved(g.world.id, Vec::new());
            }
            PendingLoad::Existing(save) => {
                g.loading_new = false;
                match load_world(&save, &self.settings.player_name) {
                    Ok(loaded) => {
                        g.world = loaded.world;
                        g.spawn = loaded.spawn;
                        g.god_mode = loaded.god_mode;
                        g.pvp = loaded.pvp;
                        start_player = loaded.player;
                        // Hayvanlar yeni World'e baglanir: bind_world silmez
                        g.mobs.load_bytes(g.world.id, &loaded.animals);
                        let dir = crate::saves::saves_dir().join(&save.folder);
                        saved_items = std::fs::read(dir.join(DROPPED_ITEMS_FILE)).ok();
                        // Yonlu bloklar (dosya yok / bozuk: hepsi donmemis)
                        let facings: Vec<(i32, i32, i32, u8)> = std::fs::read(dir.join(FACING_FILE))
                            .ok()
                            .and_then(|b| serde_json::from_slice(&b).ok())
                            .unwrap_or_default();
                        for (x, y, z, r) in crate::protocol::sanitize_facings(facings) {
                            g.world.store_facing(x, y, z, r);
                        }
                        g.world_info = SaveInfo {
                            folder: save.folder.clone(),
                            name: save.name.clone(),
                            created: save.created,
                            play_time: save.play_time,
                            client_of: None,
                        };
                        g.play_secs = save.play_time as f64;
                    }
                    Err(error) => {
                        self.menus
                            .world_select
                            .show_message(format!("Dünya açılamadı: {}", error), 4.0);
                        self.state = State::WorldSelect;
                        return;
                    }
                }
            }
        }

        g.seed_label = g.world.seed.to_string();
        g.breaking = None;
        g.open_furnace = None;
        g.map_open = false;
        g.admin_open = false;
        g.thaw();
        g.dropped.clear();
        if let Some(b) = saved_items {
            g.dropped.load_saved(&b);
        }
        g.particles.clear();
        g.falling.clear();
        g.drop_repeat = None;
        // Bu ADIN kaydi: ciktigi yer, bakis, can, envanter, secili yuva. Bu
        // dunyada yeni bir ad (ya da yeni dunya): bos envanterle dogus noktasinda.
        g.apply_player_save(start_player.take(), self.net.session.as_mut());
        let g = &mut self.game;
        g.name_timer = 2.0;
        self.gfx.occlusion.clear();
        let pc = cell_of(g.player.pos);
        g.area_loader = Some(AreaLoader::new(
            pc.0.div_euclid(16),
            pc.2.div_euclid(16),
            LOAD_RADIUS,
        ));
    }
}
