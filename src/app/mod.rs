//! Oyunun calisma zamani: butun durum ve her karede sirayla calisan asamalar.
//!
//! Eskiden hepsi `main()` icinde 1.750 satir ve 78 degiskendi. Simdi durum
//! anlamli gruplarda (`Game`, `Net`, `Gfx`, `Menus`) ve her asama kendi
//! dosyasinda:
//!
//! | Dosya          | Asama                                                    |
//! |----------------|----------------------------------------------------------|
//! | `input.rs`     | kare basi, kisayollar, sohbet ve komutlar, ESC           |
//! | `loading.rs`   | dunya kurma / yukleme ekrani                             |
//! | `net.rs`       | cok oyunculu ag olaylari                                 |
//! | `gameplay.rs`  | oyuncu, envanter, firin, chunk                           |
//! | `interact.rs`  | bakilan blok, blok kirma/koyma, firin acma               |
//! | `scripts.rs`   | mod betikleri (calistirma, yeniden yukleme, her kare)    |
//! | `items.rs`     | yere esya birakma (spawn_drop), yerdeki esyalar          |
//! | `mobs.rs`      | hayvanlar: dogma, yapay zeka, vurma, et dusurme          |
//! | `hunger.rs`    | aclik: tokluk azalmasi, aclik hasari, yemek yeme         |
//! | `camera.rs`    | birinci / ucuncu sahis kamerasi, uyanma                  |
//! | `freeze.rs`    | dondurma (F12): serbest kamera, kilitli cizim secimi     |
//! | `draw.rs`      | 3B dunya ve ekran efektleri                              |
//! | `screens.rs`   | arayuz ve menu eylemleri                                 |
//! | `sky.rs`       | Gunes, yildiz, bulut, sis, mesale; varliklarin isigi     |
//! | `bench_scenes.rs` | olcum modunun gorsel kontrol sahneleri                |
//! | `voice_chat.rs`| sesli sohbet: P tusu, ses gonderme, uzakliga gore ses    |
//!
//! Asamalarin SIRASI onemlidir (or. ag olaylari oyuncu hareketinden once,
//! cizim en sonda); `frame` bu sirayi tek bakista gosterir.
mod bench_scenes;
mod camera;
mod draw;
mod freeze;
mod gameplay;
mod hunger;
mod input;
mod interact;
mod items;
mod loading;
mod mobs;
mod net;
mod screens;
mod scripts;
mod sky;
mod voice_chat;
mod water;

pub use loading::{resolve_seed, start_world, PendingLoad};
pub use net::open_host;
pub use items::spawn_drop;
use net::RemotePlayer;

// Dokunmatik de ayni yoldan gelsin diye girdi buradan okunur (alt dosyalar da)
use crate::touch::{is_key_down, is_key_pressed, is_mouse_button_down, is_mouse_button_pressed, mouse_wheel};
use crate::*;
use crate::render::timing::mark;

/// Kamera gorunumu: F5 sirayla birinci sahis -> arkadan -> onden -> birinci sahis
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CameraView {
    FirstPerson,
    /// Ucuncu sahis, oyuncunun arkasindan
    ThirdBack,
    /// Ucuncu sahis, oyuncunun onunden yuzune bakar
    ThirdFront,
}

impl CameraView {
    /// F5'te bir sonraki gorunum
    pub fn next(self) -> CameraView {
        match self {
            CameraView::FirstPerson => CameraView::ThirdBack,
            CameraView::ThirdBack => CameraView::ThirdFront,
            CameraView::ThirdFront => CameraView::FirstPerson,
        }
    }

    pub fn is_third_person(self) -> bool {
        self != CameraView::FirstPerson
    }
}

/// Bu karenin kamerasi ve ona bagli cizim kararlari (tek yerden: camera::camera_setup)
#[derive(Clone, Copy, Debug)]
pub struct CameraSetup {
    pub position: Vec3,
    pub target: Vec3,
    /// Yerel oyuncunun modeli cizilsin mi (ucuncu sahis)
    pub draw_model: bool,
    /// Birinci sahis el cizilsin mi
    pub draw_hand: bool,
    /// El bu kadar asagida (uyanirken yerine cikar)
    pub hand_drop: f32,
    /// Kameranin tepesi (uyanirken bas yana yatik)
    pub up: Vec3,
    /// Nisangah gosterilsin mi (onden gorunumde gizli)
    pub show_crosshair: bool,
}

impl CameraSetup {
    pub fn first_person(eye: Vec3, front: Vec3) -> CameraSetup {
        CameraSetup {
            position: eye,
            target: eye + front,
            draw_model: false,
            draw_hand: true,
            hand_drop: 0.0,
            up: Vec3::Y,
            show_crosshair: true,
        }
    }
}

/// Oynanan dunya ve oyuncu
pub struct Game {
    pub world: World,
    pub chunk_worker: ChunkWorker,
    pub in_game: bool,
    /// Bir onceki karede oyunda miydik? (dunyaya giris olayi icin)
    pub was_in_game: bool,
    pub spawn: Vec3,
    /// `spawn` bu oyuncunun yatagi mi (istemcide kendi kaydina yazilir)
    pub own_bed: bool,
    pub player: Player,
    /// Karakter animasyonu (yerel oyuncu)
    pub player_anim: Animator,
    /// Baslayan her kol vurusunda bir artar (sarmali); PlayerState ile gider,
    /// digerleri deger degisince vurusu oynatir
    pub swing_seq: u8,
    /// Kamera gorunumu (F5 ile degisir)
    pub camera_view: CameraView,
    /// Karakter govdesinin yonu: bakis yonunu gecikmeli izler (kafa 45 dereceye
    /// kadar govdeden bagimsiz doner). Sadece cizim icin, aga gonderilmez.
    pub body_yaw: f32,
    /// Ucuncu sahis kamerasinin izledigi nokta (bkz. camera::follow_eye)
    pub camera_eye: Vec3,
    /// Arkadan gorunume gecis (bkz. camera::zoom_out)
    pub camera_zoom: f32,
    /// Secili hizli erisim yuvasi
    pub selected: usize,
    /// Secili esyanin adinin gorunme suresi
    pub name_timer: f32,
    pub seed_label: String,
    /// Oynanan dunyanin kaydi (klasor, isim, tarih, sure)
    pub world_info: SaveInfo,
    pub play_secs: f64,
    pub save_timer: f32,
    /// Dunya logosu: yeni dunyada birkac saniye sonra cekilir
    pub thumb_timer: Option<f32>,
    pub god_mode: bool,
    /// Oyuncular birbirine vurabilir mi (dunya ayari; istemcide host'unki)
    pub pvp: bool,
    /// Vurus bekleme suresi (sn): 0 olunca yeniden vurulabilir
    pub attack_cooldown: f32,
    /// Oyuncuya / hayvana vuruldu, sol tus henuz birakilmadi (blok kirilmaz)
    pub attack_latch: bool,
    /// Q basili tutuluyor: sonraki tek esya atisina kalan sure (sn)
    pub drop_repeat: Option<f32>,
    pub health: Health,
    /// Tokluk (aclik sistemi)
    pub hunger: Hunger,
    pub energy: Energy,
    /// Su altinda nefes (bogulma)
    pub breath: Breath,
    /// Hayvanlar (inek, koyun)
    pub mobs: crate::mobs::Mobs,
    /// Toplam tecrube puani
    pub xp: u32,
    pub inventory: Inventory,
    pub inventory_open: bool,
    /// Harita (M) acik mi
    pub map_open: bool,
    /// Yonetici paneli (F12) acik: fare serbest, oyun girdisi kapali
    pub admin_open: bool,
    /// Dondurulmus oyun (F12); None: oyun isliyor
    pub freeze: Option<freeze::Freeze>,
    /// Envanterde elde yiginla basili tutulan tik: (sag tus mu, gezilen yuvalar)
    pub inv_drag: Option<(bool, Vec<usize>)>,
    /// Son yigin alma (cift tikla toplama icin): (yuva, zaman)
    pub last_pickup: Option<(usize, f64)>,
    /// Envanter ekrani bir firin icin acildiysa firinin konumu
    pub open_furnace: Option<Cell>,
    /// Acik sandik
    pub open_chest: Option<Cell>,
    /// Acik ceset (numarasi)
    pub open_corpse: Option<u64>,
    /// Acik calisma masasi (3x3 izgara)
    pub open_table: Option<Cell>,
    /// Uretim izgarasi (envanterde 2x2, masada 3x3); kapaninca bosalir
    /// Uretim kartinda secili tarif ve adet
    pub craft: CraftPick,
    /// Cantanin son duzenlenme bicimi
    pub sort_mode: Option<SortMode>,
    /// Bu karede E ile pencere kapandi: E bakilan blogu acmasin
    pub interact_lock: bool,
    pub dropped: DroppedItems,
    /// Su halkalari: gecen sure ve govdelerin son yeri (app/water.rs)
    pub wake_timer: f32,
    pub wake_from: Vec<Vec3>,
    pub particles: Particles,
    /// Kesilip devrilen agaclar
    pub falling: crate::falling::FallingTrees,
    /// (kirilan blok, ilerleme 0..1, baslarken eldeki). Eldeki degisince
    /// kirma bastan baslar: kazmaya gecince yarim kalan blok aninda kirilmaz.
    pub breaking: Option<(Cell, f32, Option<u8>)>,
    pub break_cooldown: f32,
    /// Sag tus basili tutulurken iki blok koyma arasi kalan sure
    pub place_cooldown: f32,
    /// Yukleme ekrani: kurulacak dunya ve kare kare hazirlanan alan
    pub pending_load: Option<PendingLoad>,
    pub area_loader: Option<AreaLoader>,
    pub loading_new: bool,
    /// Yeni dunyanin acilisi (State::Intro)
    pub intro: Option<crate::intro::Intro>,
}

impl Game {
    fn new() -> Self {
        Game {
            world: World::new(0),
            chunk_worker: ChunkWorker::new(),
            in_game: false,
            was_in_game: false,
            spawn: Vec3::ZERO,
            own_bed: false,
            player: Player::new(),
            player_anim: Animator::default(),
            swing_seq: 0,
            camera_view: CameraView::FirstPerson,
            body_yaw: 0.0,
            camera_eye: Vec3::ZERO,
            camera_zoom: 0.0,
            selected: 0,
            name_timer: 0.0,
            seed_label: String::new(),
            world_info: SaveInfo::default(),
            play_secs: 0.0,
            save_timer: 0.0,
            thumb_timer: None,
            god_mode: false,
            pvp: true,
            attack_cooldown: 0.0,
            attack_latch: false,
            drop_repeat: None,
            health: Health::new(),
            hunger: Hunger::new(),
            energy: Energy::new(),
            breath: Breath::new(),
            mobs: crate::mobs::Mobs::new(),
            xp: 0,
            inventory: Inventory::new(),
            inventory_open: false,
            map_open: false,
            admin_open: false,
            freeze: None,
            inv_drag: None,
            last_pickup: None,
            open_furnace: None,
            open_chest: None,
            open_corpse: None,
            open_table: None,
            craft: CraftPick::default(),
            sort_mode: None,
            interact_lock: false,
            dropped: DroppedItems::new(),
            wake_timer: 0.0,
            wake_from: Vec::new(),
            particles: Particles::new(),
            falling: Default::default(),
            breaking: None,
            break_cooldown: 0.0,
            place_cooldown: 0.0,
            pending_load: None,
            area_loader: None,
            loading_new: true,
            intro: None,
        }
    }

    /// Bu oyuncunun kaydedilecek durumu
    pub fn player_save(&self) -> PlayerState {
        PlayerState {
            // Olu kaydedilirse dogus noktasinda dogar
            pos: Some(if self.health.dead { self.spawn } else { self.player.pos }),
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            health: if self.health.dead { MAX_HEALTH } else { self.health.hp },
            inventory: self.inventory.to_saved(),
            inventory_layout: INVENTORY_LAYOUT,
            xp: self.xp,
            flying: self.player.flying,
            selected: self.selected,
            // Olu kaydedilirse yeniden dogmus gibi tam
            hunger: if self.health.dead { MAX_FOOD } else { self.hunger.food },
            energy: if self.health.dead { MAX_ENERGY as f32 } else { self.energy.level() },
            spawn: (self.own_bed && self.world_info.client_of.is_some()).then_some(self.spawn),
        }
    }

    /// Kaydi her yerde ayni sekilde yazar (oynanma suresi dahil). Oyuncu
    /// verisi `player_name` ile (saves::player_key) yazilir.
    pub fn save_now(&mut self, player_name: &str, background: bool) -> Result<std::path::PathBuf, String> {
        self.world_info.play_time = self.play_secs as u64;
        // Cok oyunculu istemci: dunya host'un; sadece kendi oyuncu verisi yazilir
        if let Some(seed) = self.world_info.client_of {
            return save_client_player(seed, player_name, &self.player_save(), self.world_info.play_time);
        }
        let flags = WorldFlags { god_mode: self.god_mode, pvp: self.pvp };
        let animals = self.mobs.save_bytes();
        let path = save_world(&self.world, self.spawn, &self.player_save(), player_name, &self.world_info, flags, animals, background)?;
        // Yerdeki esyalar (Q ile atilip hemen cikilsa da kaybolmasin)
        let _ = std::fs::create_dir_all(&path);
        let _ = std::fs::write(path.join(DROPPED_ITEMS_FILE), self.dropped.save_bytes());
        // Yonlu bloklar (x, y, z, donme)
        let facings = self.world.facing_list();
        let _ = std::fs::write(path.join(FACING_FILE), serde_json::to_vec(&facings).unwrap_or_default());
        Ok(path)
    }

    /// Kayittaki oyuncu durumunu uygular (dunyaya giris). None: yeni oyuncu
    /// (bos envanter, dogus noktasi). Yeni duzende sigmayan esyalar yanina duser.
    pub fn apply_player_save(&mut self, saved: Option<PlayerState>, session: Option<&mut MultiplayerSession>) {
        self.health.reset();
        self.hunger.reset();
        self.energy = Energy::new();
        self.breath.reset();
        match saved {
            Some(p) => {
                self.hunger.set_food(p.hunger);
                self.energy = Energy::from_saved(p.energy);
                if let Some(bed) = p.spawn {
                    self.spawn = bed;
                    self.own_bed = true;
                }
                let at = p.pos.unwrap_or(self.spawn);
                self.player.spawn_at(at, p.yaw, p.pitch);
                // God modunda ucarken cikildiysa ucmaya devam (yere dusmesin)
                self.player.flying = self.god_mode && p.flying;
                self.xp = p.xp;
                self.health.hp = p.health.clamp(1, MAX_HEALTH);
                self.selected = p.selected.min(HOTBAR_SLOTS - 1);
                let (inv, overflow) = Inventory::from_saved(&p.inventory, p.inventory_layout);
                self.inventory = inv;
                let at = self.player.pos + vec3(0.0, 1.0, 0.0);
                let mut session = session;
                for s in overflow {
                    let vel = self.dropped.roll_velocity(2.0);
                    items::spawn_stack_with_velocity(&mut self.dropped, session.as_deref_mut(), at, vel, s, 1.0);
                }
            }
            None => {
                self.player.spawn_at(self.spawn, 1.18, 0.0);
                self.inventory.clear();
                self.xp = 0;
                self.selected = 0;
            }
        }
    }

    /// Blogu degistirir ve firin kayitlarini gunceller: yeni konan firina bos
    /// kayit acilir; yerine baska blok konan firinin icindekiler DONDURULUR.
    /// Yere sacmak cagiranin isi (`spawn_drop`): firin icerigi ag ile
    /// eslenmedigi icin her oyuncu kendi kopyasindakini sacar (bkz. net.rs).
    /// Ag'a GONDERMEZ (mod betigi gonderir, uzaktan gelen degisiklik gondermez).
    #[must_use]
    pub fn set_block_with_furnace(&mut self, x: i32, y: i32, z: i32, id: u8) -> Vec<Stack> {
        // World::set dunya disini yazmaz: hayali firin kaydi da acilmasin
        if !(0..CH).contains(&y) {
            return Vec::new();
        }
        let cell = (x, y, z);
        let mut spilled = Vec::new();
        // Sandik agla eslenir: kiran oyuncu sacar, digerleri kaydi siler
        if id != CHEST && self.world.chests.remove(&cell).is_some() {
            self.world.unsaved_changes = true;
        }
        if id != FURNACE {
            if let Some(mut f) = self.world.furnaces.remove(&cell) {
                spilled = f.drain();
                self.world.unsaved_changes = true;
            }
        }
        self.world.set(x, y, z, id);
        if id == FURNACE {
            self.world.furnaces.entry(cell).or_default();
        }
        spilled
    }

    /// Acik ekran (firin, sandik, masa) kapanir
    pub fn close_containers(&mut self) {
        self.open_furnace = None;
        self.open_chest = None;
        self.open_corpse = None;
        self.open_table = None;
    }

    /// Elde tutulan yigin envantere doner, sigmazsa yere duser
    pub fn return_cursor_item(&mut self, session: Option<&mut MultiplayerSession>) {
        if let Some(rest) = self.inventory.return_cursor() {
            let at = self.player.pos + vec3(0.0, 1.2, 0.0);
            spawn_drop(&mut self.dropped, session, at, rest.id, rest.count, 3.0, 1.5);
        }
    }
}

/// Cok oyunculu oturum ve diger oyuncular
pub struct Net {
    pub session: Option<MultiplayerSession>,
    pub menu: MultiplayerMenu,
    pub status: String,
    pub wait_timer: f32,
    /// Host iken: modemde port acan UPnP yardimcisi ve gosterilen adresler
    pub port_mapper: Option<PortMapper>,
    pub last_nat_status: Option<NatStatus>,
    pub host_lan_address: Option<SocketAddr>,
    /// Diger oyuncular (ad, gorunum, son durum, cizim modeli): tek harita,
    /// silmek / temizlemek icin `remove_remote` / `clear_remotes`
    pub remotes: HashMap<u64, RemotePlayer>,
    /// Agdan gelen, dunyaya uygulanacak blok degisiklikleri
    pub pending_blocks: Vec<(i32, i32, i32, u8)>,
    /// Agdan gelen blok yonleri (bloklardan sonra uygulanir)
    pub pending_facings: Vec<(i32, i32, i32, u8)>,
    /// Baskalarinin devirdigi agaclar: (kesilen blok, yon, bloklar)
    pub pending_fells: Vec<(Cell, [f32; 2], Vec<(i8, i8, i8)>)>,
    pub position_timer: f32,
    /// Host: yerdeki esyalarin konumunu bildirme zamanlayicisi
    pub item_report_timer: f32,
    /// Sunucuya giris suruyor: host'un degisiklikleri gelene dek yukleme ekrani
    pub joining: Option<net::Joining>,
}

impl Net {
    fn new() -> Self {
        Net {
            session: None,
            menu: MultiplayerMenu::default(),
            status: String::new(),
            wait_timer: 0.0,
            port_mapper: None,
            last_nat_status: None,
            host_lan_address: None,
            remotes: HashMap::new(),
            pending_blocks: Vec::new(),
            pending_facings: Vec::new(),
            pending_fells: Vec::new(),
            position_timer: 0.0,
            item_report_timer: 0.0,
            joining: None,
        }
    }
}

/// Grafik: dokular, sahne hedefi, cizici ve istatistikler
pub struct Gfx {
    pub packs: Vec<ResourcePack>,
    pub selected_pack_idx: usize,
    pub textures: PackTextures,
    pub pack_refresh_timer: f32,
    pub known_pack_signature: String,
    pub scene_target: SceneTarget,
    /// Tepelerin arkasinda kalan chunk'lar (cizilmez)
    pub occlusion: OcclusionCache,
    pub probe: crate::render::Probe,
    /// Son secilen arazi (bkz. scene.rs)
    pub selection: Option<crate::scene::Selection>,
    pub(crate) sight: crate::sight::Sight,
    pub chunk_renderer: ChunkRenderer,
    /// Bu karenin isik ayarlari (gun isigi, mesale; bkz. draw_scene)
    pub scene_light: crate::render::SceneLight,
    pub shadow_map: crate::render::ShadowMap,
    /// Son islemin bu kareki kamerasi ve isigi (draw_scene doldurur)
    pub post_frame: Option<crate::render::PostFrame>,
    /// Gozun alistigi pozlama (0: ilk kare, hemen hedefe gecer)
    pub exposure: f32,
    /// Mesale halelerinin yumusak gorunurlugu
    pub flame_fade: super::app::sky::FlameFade,
    /// Kameranin gokyuzunu gormesi 0..1 (yumusatilmis): kapali yerde huzme yok
    pub sky_open: f32,
    /// Kamera bir seyin golgesinde 0..1 (yumusatilmis): huzmeler yalnizca orada
    pub sun_cover: f32,
    /// Kameranin altindaki yerin yumusatilmis yuksekligi (sis buraya oturur)
    pub fog_ground: f32,
    pub clouds: super::app::sky::CloudMap,
    pub cloud_mesh: crate::render::Clouds,
    pub sky_mesh: crate::render::SkyMesh,
    pub kept_hud: crate::ui::KeptHud,
    /// Cevredeki bloklarin rengi ve isigi: seken isik, sis, sudaki yansima
    pub voxels: crate::render::VoxelVolume,
    /// Akinti ve halka dokulari
    pub water: crate::render::WaterMaps,
    /// Kamera su yuzeyinin altinda (su efekti acikken)
    pub under_water: bool,
    pub view_proj: Mat4,
    pub render_stats: RenderStats,
    pub diagnostics: Diagnostics,
    pub f3_open: bool,
    /// F1: oyun ici gostergeler gizli
    pub hud_hidden: bool,
    pub screenshot_requested: bool,
    /// Pencereli tam ekranla baslatildiysa pencere olustuktan sonra cercevesiz yap
    pub borderless_pending: u32,
    pub resolution_list: Vec<(u32, u32)>,
    pub chunk_generation_ms: f32,
    pub mesh_generation_ms: f32,
    pub main_chunk_ms: f32,
}

/// Menu ekranlari
pub struct Menus {
    pub main_menu: MainMenu,
    /// Oyun ici harita (M)
    pub map: MapScreen,
    pub mob_map: MobMapScreen,
    /// Yonetici paneli (F12)
    pub admin: crate::screens::admin::AdminPanel,
    pub mods_screen: ModsScreen,
    pub settings_screen: SettingsScreen,
    pub world_list: WorldList,
    pub world_select: WorldSelectScreen,
    pub world_create: WorldCreateScreen,
    /// Doku Paketi Editoru
    pub tex_editor: crate::editor::TexEditor,
}

pub struct App {
    pub settings: Settings,
    /// Oyun acilirken secili kart: dahili mi (bkz. `switch_gpu`)
    pub gpu_at_start: bool,
    pub scripts: ScriptHost,
    pub chat: Chat,
    pub state: State,
    /// Ayarlar ekranindan donulecek ekran
    pub settings_from: State,
    pub bench: Option<bench::Bench>,
    /// Modlar ekranindaki dugme ya da /reload: kare icinde tek yerde yapilir
    pub reload_mods_requested: bool,
    /// Ctrl+F: fare serbest (bakis, hareket ve tiklama oyuna gitmez;
    /// baska pencerelerle calisilabilir). Tekrar Ctrl+F: oyuna don.
    pub mouse_free: bool,
    /// NewDawn Engine'den gelen "yeniden yukle" sinyalleri
    pub engine_watch: crate::engine_link::SignalWatcher,
    /// Panel modunda izlenen klasorler: 0 modeller, 1 kaynak paketleri
    pub panel_watch: Option<crate::panel::Watch>,
    /// Oyun degerleri dosyasina son bakilan an
    pub tuning_checked: Instant,
    pub last_mouse: Vec2,
    /// Menu kapaninca kamera ziplamasin diye bir kare bakis yok sayilir
    pub skip_look: bool,
    pub last_frame: Instant,
    pub game: Game,
    pub net: Net,
    /// Sesli sohbet (mikrofon, hoparlor, karistirici); olcum modunda kapali
    pub voice: crate::voice::VoiceChat,
    pub block_sounds: crate::sound::BlockSounds,
    pub gfx: Gfx,
    pub menus: Menus,
}

/// Bir kare boyunca asamalar arasinda tasinan degerler
pub struct Frame {
    pub started: Instant,
    pub dt: f32,
    pub mouse: Vec2,
    pub clicked: bool,
    /// Tam detay yaricapi ve LOD halkasi (RAM sinirina gore)
    pub view_eff: i32,
    pub lod_eff: i32,
    pub radius: i32,
    pub typed: Vec<char>,
    pub chat_just_closed: bool,
    pub mp_menu_open: bool,
    pub eye: Vec3,
    pub front: Vec3,
    /// Kamera ve gorunume bagli cizim kararlari (`aim` asamasinda hesaplanir)
    pub camera: CameraSetup,
    pub target: Option<(Cell, Cell)>,
    pub held: Option<u8>,
    pub inventory_panel: InventoryPanel,
    pub chunk: (i32, i32),
    pub show_world: bool,
}

/// Dunya klasorunde yerdeki esyalarin dosyasi
pub const DROPPED_ITEMS_FILE: &str = "yerdeki_esyalar.json";
/// Dunya klasorunde yonlu bloklarin dosyasi
pub const FACING_FILE: &str = "blok_yonleri.json";

impl App {
    pub async fn new() -> Self {
        // Modlar her seyden once: bloklar, dokular ve tarifler bu kayda bakar
        mods::init();
        crate::item_models::prepare();
        let scripts = ScriptHost::new();
        let settings = Settings::load();
        crate::theme::set_font_dir(crate::paths::game_dir().join("fonts"));
        crate::theme::set_ui_font(&settings.font);
        let mut packs = scan_resource_packs();
        if packs.is_empty() {
            packs = scan_resource_packs();
        }
        // Secili paket yoksa / bozuksa Default (ayardaki secim korunur)
        let selected_pack_idx = pack_index(&packs, &settings.selected_pack);
        let textures = if let Some(pack) = packs.get(selected_pack_idx) {
            load_pack_textures(pack).await
        } else {
            PackTextures {
                blocks: HashMap::new(),
                atlas: BlockAtlas::build(&[]),
            }
        };
        let known_pack_signature = pack_signature(&packs);
        let borderless_pending = if settings.display_mode == 1 { 3 } else { 0 };
        let gfx = Gfx {
            packs,
            selected_pack_idx,
            textures,
            pack_refresh_timer: 0.0,
            known_pack_signature,
            scene_target: SceneTarget::new(),
            occlusion: OcclusionCache::new(),
            probe: Default::default(),
            selection: None,
            sight: Default::default(),
            chunk_renderer: ChunkRenderer::new(),
            cloud_mesh: crate::render::Clouds::new(),
            sky_mesh: crate::render::SkyMesh::new(),
            kept_hud: crate::ui::KeptHud::new(),
            scene_light: crate::render::SceneLight::default(),
            shadow_map: crate::render::ShadowMap::new(),
            post_frame: None,
            exposure: 0.0,
            flame_fade: Default::default(),
            sky_open: 0.0,
            sun_cover: 0.0,
            fog_ground: -1000.0,
            clouds: Default::default(),
            voxels: Default::default(),
            water: Default::default(),
            under_water: false,
            view_proj: Mat4::IDENTITY,
            render_stats: RenderStats::default(),
            diagnostics: Diagnostics::new(),
            f3_open: false,
            hud_hidden: false,
            screenshot_requested: false,
            borderless_pending,
            resolution_list: available_resolutions(),
            chunk_generation_ms: 0.0,
            mesh_generation_ms: 0.0,
            main_chunk_ms: 0.0,
        };
        let mut app = App {
            gpu_at_start: settings.integrated_gpu,
            settings,
            scripts,
            chat: Chat::default(),
            state: State::MainMenu,
            settings_from: State::MainMenu,
            bench: paths::launch_args().bench.clone().map(bench::Bench::new),
            reload_mods_requested: false,
            mouse_free: false,
            engine_watch: crate::engine_link::SignalWatcher::new(),
            panel_watch: crate::panel::active().then(|| {
                let dir = paths::game_dir();
                crate::panel::Watch::new(vec![dir.join("assets").join("models"), dir.join("ResourcePack")])
            }),
            tuning_checked: Instant::now(),
            last_mouse: mouse_position().into(),
            skip_look: true,
            last_frame: Instant::now(),
            game: Game::new(),
            net: Net::new(),
            voice: crate::voice::VoiceChat::new(paths::launch_args().bench.is_none() && !crate::panel::active()),
            block_sounds: Default::default(),
            gfx,
            menus: Menus {
                main_menu: MainMenu::default(),
                map: MapScreen::default(),
                mob_map: MobMapScreen::default(),
                admin: Default::default(),
                mods_screen: ModsScreen::default(),
                settings_screen: SettingsScreen::default(),
                world_list: WorldList::default(),
                world_select: WorldSelectScreen::default(),
                world_create: WorldCreateScreen::default(),
                tex_editor: crate::editor::TexEditor::default(),
            },
        };
        // Performans olcumu: menuleri atla, sabit dunyaya gir (bkz. src/bench.rs)
        if app.bench.is_some() {
            app.game.pending_load = Some(PendingLoad::New {
                name: "bench".to_string(),
                seed: bench::SEED,
                god_mode: true,
            });
            app.state = State::Loading;
        } else if let Some(save) = paths::launch_args().resume.as_ref().and_then(|f| crate::saves::list_saves().into_iter().find(|s| s.folder == *f)) {
            app.game.pending_load = Some(PendingLoad::Existing(save));
            app.state = State::Loading;
        } else if crate::panel::active() {
            let world = crate::saves::list_saves().into_iter().find(|s| s.name == crate::panel::WORLD_NAME);
            app.game.pending_load = Some(match world {
                Some(save) => PendingLoad::Existing(save),
                None => PendingLoad::New {
                    name: crate::panel::WORLD_NAME.to_string(),
                    seed: bench::SEED,
                    god_mode: true,
                },
            });
            app.state = State::Loading;
        } else if paths::launch_args().direct {
            // Engine'den: dogrudan en son oynanan dunya (cok oyunculu kopyalar haric)
            let last = crate::saves::list_saves().into_iter().find(|s| !s.folder.starts_with("multiplayer_"));
            app.game.pending_load = Some(match last {
                Some(save) => PendingLoad::Existing(save),
                None => PendingLoad::New {
                    name: "Engine Testi".to_string(),
                    seed: loading::scramble(get_time().to_bits() as u32 ^ std::process::id()),
                    god_mode: true,
                },
            });
            app.state = State::Loading;
        }
        app
    }

    /// Bir kare. `false` donerse oyun kapanir.
    pub async fn frame(&mut self) -> bool {
        mark("kare_basi");
        let mut f = self.begin_frame().await;
        self.handle_text_and_chat(&mut f);
        self.toggle_mouse_free();
        self.handle_escape(&f);
        self.step_loading();
        self.step_intro(&f);
        self.tick_network(&f);
        self.tick_voice();
        self.handle_world_name_typing(&f);
        let frozen = self.game.freeze.is_some();
        if frozen {
            self.fly_frozen(&mut f);
        } else {
            mark("oyuncu");
            self.simulate_player(&mut f);
            self.autosave(&f);
            self.aim(&mut f);
            self.handle_inventory(&mut f);
            mark("dunya");
            self.tick_world(&f);
            self.tick_mobs(&mut f);
            mark("bloklar");
            self.interact_blocks(&mut f);
            self.tick_hunger(&mut f);
        }
        self.reload_mods_if_requested().await;
        self.poll_engine().await;
        // Engine'e gomuluyken fare oyun alanindan kacmasin
        if paths::launch_args().embedded {
            let playing = self.wants_cursor();
            crate::embed_clip::focus_on_click(
                is_mouse_button_pressed(MouseButton::Left) || is_mouse_button_pressed(MouseButton::Right),
            );
            crate::embed_clip::keep_cursor_inside(playing);
            crate::embed_clip::debug_log(playing, self.game.player.yaw, self.game.player.pitch);
        }
        if !frozen {
            self.tick_mods(&f);
            self.tick_items(&f);
            self.tick_water(&f);
            mark("chunk_akisi");
            self.stream_chunks(&mut f);
        }
        mark("cizim_hazirlik");
        self.draw_world(&mut f);
        if !self.draw_screens(&f).await {
            return false;
        }
        self.end_frame(&f)
    }

    /// Oyuncu oynuyor: fare bakisa ait (menu, envanter, harita kapali)
    fn wants_cursor(&self) -> bool {
        let g = &self.game;
        g.in_game
            && !self.mouse_free
            && matches!(self.state, State::Playing | State::Intro)
            && !self.chat.open
            && !g.inventory_open
            && !g.map_open
            && !g.admin_open
            && !g.health.dead
    }

    /// Kare sonu: ekran goruntusu, ayar kaydi, olcum
    fn end_frame(&mut self, f: &Frame) -> bool {
        crate::touch::draw();
        // Yazi kutularinin sag tik menusu her seyin ustunde
        crate::ui::text_input::draw_overlay();
        crate::panel::publish(self.wants_cursor());
        if self.gfx.screenshot_requested {
            let _ = save_screenshot();
            self.gfx.screenshot_requested = false;
        }
        // Ayar degisiklikleri: surgu birakilinca tek seferde diske
        if self.menus.settings_screen.dragging_slider.is_none() {
            self.settings.flush_save();
        }
        if self.switch_gpu() {
            return false;
        }
        // Olcum: sure dolunca sonucu yaz ve cik
        let (mut open_map, mut open_mobs, mut freeze) = (false, false, false);
        if let Some(b) = self.bench.as_mut() {
            crate::render::timing::finish(b.warm());
            b.add(bench::S_FRAME, f.started);
            let playing = self.game.in_game && self.state == State::Playing;
            open_mobs = playing && b.shot() == bench::BenchShot::Mobs && b.elapsed() >= 3.0 && !self.game.map_open;
            freeze = playing && b.shot() == bench::BenchShot::Frozen && b.elapsed() >= 3.5;
            open_map = playing && b.wants_map() && b.elapsed() >= 3.5 && !self.game.map_open;
            if playing {
                b.maybe_screenshot();
            }
            if playing && b.frame() {
                b.write(bench::Report {
                    stats: &self.gfx.render_stats,
                    loaded_chunks: self.game.world.chunks.len(),
                    full_chunks: self.game.world.full_chunk_count(),
                    stored_chunks: self.game.world.stored.len(),
                    regions: self.game.world.regions.len(),
                    geometry: geometry_totals(&self.game.world),
                    split: {
                        let w = &self.game.world;
                        let verts = |lod0: bool| -> usize {
                            w.chunks
                                .values()
                                .filter(|c| (c.mesh_lod == 0) == lod0)
                                .filter_map(|c| c.mesh.as_ref())
                                .map(|m| m.vertex_count)
                                .sum()
                        };
                        let regions = w.regions.values().filter_map(|r| r.mesh.as_ref()).map(|m| m.vertex_count).sum();
                        (verts(true), verts(false), regions)
                    },
                });
                return false;
            }
        }
        if freeze {
            self.freeze(f);
        }
        if open_map {
            self.set_map_open(true);
        }
        if open_mobs {
            self.toggle_mob_map();
        }
        true
    }

    /// Cok oyunculu yeni bir dunyaya geciste oyuncunun her seyi sifirlanir
    pub fn reset_for_new_world(&mut self, spawn_at: Vec3) {
        let g = &mut self.game;
        g.player.spawn_at(spawn_at, 1.18, 0.0);
        g.own_bed = false;
        g.god_mode = false;
        g.inventory_open = false;
        g.open_furnace = None;
        g.open_chest = None;
        g.open_corpse = None;
        g.open_table = None;
        g.craft = CraftPick::default();
        g.sort_mode = None;
        g.breaking = None;
        g.dropped.clear();
        g.particles.clear();
        g.falling.clear();
        g.health.reset();
        g.hunger.reset();
        g.energy = Energy::new();
        g.breath.reset();
        g.mobs.clear();
        g.inventory.clear();
        g.xp = 0;
        g.selected = 0;
        g.map_open = false;
        g.admin_open = false;
        g.thaw();
        g.drop_repeat = None;
        g.attack_cooldown = 0.0;
        self.menus.map.close();
        self.menus.mob_map.close();
        self.gfx.occlusion.clear();
        // Isimler / gorunumler kalir (Name olaylari dunyadan once gelebilir),
        // eski dunyadaki durumlar silinir
        for r in self.net.remotes.values_mut() {
            r.state = None;
        }
        self.net.pending_blocks.clear();
        self.net.pending_facings.clear();
        self.net.pending_fells.clear();
    }

    /// Canli haritasini (F8) ac / kapat; kesif haritasinin yerine acilir
    pub fn toggle_mob_map(&mut self) {
        let open = !self.menus.mob_map.open;
        self.set_map_open(open);
        if open {
            self.menus.map.close();
            self.menus.mob_map.show(self.game.player.pos, self.game.world.terrain());
        }
    }

    /// Haritayi ac / kapat (kapaninca dokulari birakilir)
    pub fn set_map_open(&mut self, open: bool) {
        if self.game.map_open == open {
            return;
        }
        self.game.map_open = open;
        if open {
            let pos = self.game.player.pos;
            self.menus.map.open(pos, &mut self.game.world.map);
            grab_cursor(false);
            show_mouse(true);
        } else {
            self.menus.map.close();
            self.menus.mob_map.close();
            self.grab_mouse();
        }
    }

    /// Yonetici panelini ac / kapat
    pub fn set_admin_open(&mut self, open: bool) {
        if self.game.admin_open == open {
            return;
        }
        self.game.admin_open = open;
        if open {
            self.game.breaking = None;
            grab_cursor(false);
            show_mouse(true);
        } else {
            self.menus.admin.close();
            self.grab_mouse();
        }
    }

    /// Oyuna (dunyaya) gec: fareyi yakala
    /// Ctrl+F: fareyi serbest birak / oyuna geri al. Serbestken imlec
    /// her kare serbest tutulur (envanter kapanmasi vb. yakalamasin).
    fn toggle_mouse_free(&mut self) {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if ctrl && is_key_pressed(KeyCode::F) && !self.chat.open && self.game.in_game {
            self.mouse_free = !self.mouse_free;
            if !self.mouse_free && self.state == State::Playing && !self.game.inventory_open && !self.game.map_open && !self.game.admin_open {
                self.grab_mouse();
            }
        }
        if !self.game.in_game {
            self.mouse_free = false;
        }
        if self.mouse_free {
            grab_cursor(false);
            show_mouse(true);
            self.last_mouse = mouse_position().into();
        }
    }

    pub fn grab_mouse(&mut self) {
        grab_cursor(true);
        show_mouse(false);
        self.skip_look = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furnace_replaced_returns_contents_instead_of_spilling() {
        let mut g = Game::new();
        let mut fur = Furnace::default();
        fur.input = Some(Stack::new(COAL_ORE, 5));
        g.world.furnaces.insert((0, 10, 0), fur);
        let spilled = g.set_block_with_furnace(0, 10, 0, AIR);
        assert_eq!(spilled.iter().map(|s| s.count).sum::<u32>(), 5);
        assert!(g.dropped.items.is_empty(), "sacmak cagiranin isi (spawn_drop)");
        assert!(!g.world.furnaces.contains_key(&(0, 10, 0)));
    }
}
