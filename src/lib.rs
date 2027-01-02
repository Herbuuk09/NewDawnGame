//! New Dawn oyun kutuphanesi: oyunun butun modulleri. `src/main.rs` oyunu
//! calistirir; NewDawn Engine (ayri klasorde, ayri proje) bu kutuphaneyi
//! kullanir (tema, arayuz, doku editoru, paketler, ayarlar...).
// Windows'a ozel parcalarin durumu telefonda bos kalir
#![cfg_attr(target_os = "android", allow(dead_code))]
use macroquad::prelude::*;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "android")]
pub mod android;
pub mod app;
pub mod bench;
pub mod diagnostics;
pub mod display;
pub mod editor;
pub mod embed_clip;
pub mod engine_link;
pub mod falling;
pub mod gpu;
pub mod intro;
mod ledge;
pub mod map;
pub mod mobs;
pub mod mods;
pub mod multiplayer;
pub mod nat;
pub mod panel;
pub mod particles;
pub mod paths;
pub mod player;
pub mod protocol;
pub mod render;
pub mod resource_packs;
pub mod saves;
pub mod scene;
pub mod screens;
pub mod scripting;
mod sight;
pub mod settings;
pub mod blocks;
pub mod character;
mod item_models;
mod item_shapes;
pub mod chat;
pub mod clock;
pub mod daytime;
pub mod sound;
pub mod survival;
pub mod theme;
pub mod transport;
pub mod touch;
pub mod tuning;
pub mod ui;
pub mod voice;
pub mod world;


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
use screens::mob_map::MobMapScreen;
use screens::mods::{ModsAction, ModsScreen};
use scripting::{GameView, ModAction, ScriptHost};
use screens::multiplayer::{MultiplayerAction, MultiplayerMenu};
use screens::pause::{draw_pause, NetInfo, PauseAction};
use screens::settings::{SettingsAction, SettingsScreen, SettingsView, TAB_LIGHT, TAB_PACKS};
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
const MIN_MOB_RADIUS: i32 = 30;
const MAX_MOB_RADIUS: i32 = 400;
const FPS_SLIDER_MAX: f32 = 241.0;
const CHUNK_LOADING_NAMES: [&str; 3] = ["Düşük", "Orta", "Yüksek"];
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
pub const MAX_DRAW_INDICES: usize = 6144;
/// Kamera yakin duzlemi. 0.01 derinlik hassasiyetini uzakta cokertiyordu.
const CAMERA_NEAR: f32 = 0.1;

type Cell = (i32, i32, i32);

#[derive(PartialEq, Clone, Copy)]
pub enum State {
    MainMenu,
    WorldSelect,
    WorldCreate,
    Loading,
    /// Yeni dunyanin acilisi: yazilar ve uyanma (bkz. intro.rs)
    Intro,
    Playing,
    Pause,
    Settings,
    Multiplayer,
    Mods,
    /// Doku Paketi Editoru (src/editor)
    TexEditor,
}
