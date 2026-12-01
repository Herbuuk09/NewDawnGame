#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use macroquad::prelude::*;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod app;
mod bench;
mod diagnostics;
mod display;
// Engine destek kodu: engine ozelligi olmadan bir kismi kullanilmaz
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
mod editor;
mod embed_clip;
#[cfg(feature = "engine")]
mod engine;
// Engine destek kodu: engine ozelligi olmadan bir kismi kullanilmaz
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
mod engine_link;
mod map;
// Engine destek kodu: engine ozelligi olmadan bir kismi kullanilmaz
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
mod mobs;
mod mods;
mod multiplayer;
mod nat;
mod particles;
mod paths;
mod player;
mod protocol;
mod render;
mod resource_packs;
mod saves;
mod scene;
mod screens;
mod scripting;
mod settings;
mod structures;
mod blocks;
mod character;
mod chat;
mod daytime;
mod survival;
// Engine destek kodu: engine ozelligi olmadan bir kismi kullanilmaz
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
mod theme;
mod transport;
// Engine destek kodu: engine ozelligi olmadan bir kismi kullanilmaz
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
mod tuning;
mod ui;
mod voice;
mod world;

use app::App;
use blocks::*;
use character::{
    draw_character, draw_first_person_hand, draw_held_item, Animator, Look, Pose, RemoteAvatar,
};
use chat::{Chat, Command, Submitted, TpTarget};
use diagnostics::*;
use display::*;
use multiplayer::*;
use nat::*;
use particles::Particles;
use player::{MoveInput, Player, VOID_Y};
use render::*;
use resource_packs::*;
use saves::*;
use scene::*;
use screens::main_menu::{draw_loading, MainMenu, MainMenuAction};
use screens::map::MapScreen;
use screens::mods::{ModsAction, ModsScreen};
use scripting::{GameView, ModAction, ScriptHost};
use screens::multiplayer::{MultiplayerAction, MultiplayerMenu};
use screens::pause::{draw_pause, NetInfo, PauseAction};
use screens::settings::{SettingsAction, SettingsScreen, SettingsView, TAB_PACKS};
use screens::worlds::{
    WorldCreateAction, WorldCreateScreen, WorldList, WorldSelectAction, WorldSelectScreen,
};
use settings::*;
use survival::*;
use ui::*;
use world::*;

// ======================= SABITLER =======================
// 0 = sinirsiz
const MIN_FPS_LIMIT: u32 = 30;
const MAX_FPS_LIMIT: u32 = 240;
const MIN_VIEW_DISTANCE: i32 = 2;
const MAX_VIEW_DISTANCE: i32 = 256;
const MIN_LOD_DISTANCE: i32 = 1;
const MAX_LOD_DISTANCE: i32 = 256;
/// Varlik (hayvan) mesafesi, chunk
const MIN_ENTITY_DISTANCE: i32 = 1;
const MAX_ENTITY_DISTANCE: i32 = 256;
const FPS_SLIDER_MAX: f32 = 241.0;
const CHUNK_LOADING_NAMES: [&str; 3] = ["Düşük", "Orta", "Yüksek"];
/// Hibrit grafikli dizustulerde guclu ekran kartini iste (bkz. build.rs).
/// Suruculer bu isimleri exe'nin disa acilan sembollerinde arar; deger 1 = "harici kart".
/// Oyuncu isterse Windows > Ekran > Grafik ayarlarindan degistirebilir.
#[no_mangle]
#[used]
pub static NvOptimusEnablement: u32 = 1;
#[no_mangle]
#[used]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

const QUALITY_NAMES: [&str; 3] = ["Performans", "Dengeli", "Kalite"];
/// Grafik kalitesi -> ic cizim olcegi (Kalite: 2x supersampling = tirtiksiz kenarlar)
const QUALITY_SCALES: [f32; 3] = [0.75, 1.0, 2.0];
/// macroquad'in tek draw call'a sigdirdigi en fazla vertex / indeks. Varsayilan
/// (10000 / 5000) chunk mesh'lerinden kucuktu ve macroquad fazlasini sessizce
/// kirpiyordu: arazinin bazi parcalari hic cizilmiyordu. u16 indeks siniri
/// nedeniyle vertex sayisi 65535'i gecemez.
///
/// Artik chunk'lar kendi cizicimizle (render.rs) ciziliyor; macroquad'a sadece
/// arayuz, yazilar, esyalar ve karakterler gidiyor. macroquad bir karede yapilan
/// HER ayri cizim icin bu boyutta bir GPU tamponu acar ve hic geri vermez
/// (65 bin vertex'te cizim basina ~2.8 MB; dahili ekran kartinda sistem RAM'i).
/// Tek seferde bundan buyuk geometri gonderen karakter cizici kendini boler.
pub const MAX_DRAW_VERTICES: usize = 4096;
const MAX_DRAW_INDICES: usize = 6144;
/// Kamera yakin duzlemi. 0.01 derinlik hassasiyetini uzakta cokertiyordu.
const CAMERA_NEAR: f32 = 0.1;

type Cell = (i32, i32, i32);

#[derive(PartialEq, Clone, Copy)]
enum State {
    MainMenu,
    WorldSelect,
    WorldCreate,
    Loading,
    Playing,
    Pause,
    Settings,
    Multiplayer,
    Mods,
    /// Doku Paketi Editoru (src/editor)
    TexEditor,
}

// ======================= PENCERE =======================
fn window_conf() -> Conf {
    install_crash_logger();
    let s = Settings::load();
    Conf {
        window_title: if paths::engine_mode() { "NewDawn Engine" } else { "New Dawn" }.to_owned(),
        icon: Some(theme::window_icon()),
        window_width: if s.display_mode == 2 && s.resolution.0 > 0 {
            s.resolution.0 as i32
        } else {
            DEFAULT_WINDOW.0 as i32
        },
        window_height: if s.display_mode == 2 && s.resolution.1 > 0 {
            s.resolution.1 as i32
        } else {
            DEFAULT_WINDOW.1 as i32
        },
        window_resizable: true,
        fullscreen: s.display_mode == 0,
        platform: macroquad::miniquad::conf::Platform {
            swap_interval: Some(if s.vsync { 1 } else { 0 }),
            ..Default::default()
        },
        ..Default::default()
    }
}

// ======================= ANA DONGU =======================
// Butun oyun durumu ve kare asamalari src/app/ altinda (bkz. app/mod.rs).
#[macroquad::main(window_conf)]
async fn main() {
    gl_set_drawcall_buffer_capacity(MAX_DRAW_VERTICES, MAX_DRAW_INDICES);
    enable_precise_sleep();
    // Pencere kapatilinca hemen cikma: once dunya kaydedilsin (bkz. handle_quit_request)
    #[cfg(feature = "engine")]
    if paths::engine_mode() {
        engine::run().await;
        return;
    }
    prevent_quit();
    let mut app = App::new().await;
    while app.frame().await {
        if app.handle_quit_request() {
            break;
        }
        next_frame().await;
        // FPS siniri
        wait_for_frame_cap(app.last_frame, app.settings.fps_limit);
        app.last_frame = Instant::now();
    }
    app.settings.flush_save();
    // Yarim kalmis otomatik kayit varsa bitsin (dosyalar farkli anlardan kalmasin)
    wait_for_background_save();
}
