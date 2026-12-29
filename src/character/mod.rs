//! Oyuncu karakteri: Blockbench modeli (`models/player.bbmodel`), yurume /
//! kol sallama animasyonu ve birinci sahis kamerada gorunen el (yururken
//! sallanir).
//!
//! Modelin gruplari (kemikler) ada gore pivotlari etrafinda oynatilir; her
//! ucgen CPU'da donusturulup yuz yonune gore golgelendirilir, butun karakter
//! tek bir mesh olarak cizilir.
use super::blocks::face_color;
use super::mobs::builtin;
use super::mobs::models::{self, ModelDef};
use super::survival::is_tool_or_item;
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod animator;
mod axe;
mod body;
mod cubes;
mod held;
mod ledge;
pub use ledge::draw_ledge_arms;
mod ragdoll;
#[cfg(test)]
mod tests;
pub use animator::*;
pub use body::*;
pub use cubes::*;
pub use held::*;
pub use ragdoll::{shrink, Ragdoll};

// ======================= GORUNUM =======================
/// Karakterin renkleri
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub skin: Color,
    pub hair: Color,
    pub shirt: Color,
    pub pants: Color,
    pub shoes: Color,
    pub eyes: Color,
}

impl Look {
    /// Yerel oyuncu: Kasif (zeytin yesili palto, kahverengi sac).
    /// Renklerin tek kaynagi `protocol::SkinData::default()`: ag uzerinden
    /// giden gorunum (0..255) ile yerel model / envanter onizlemesi birebir
    /// ayni olsun diye buradan uretilir.
    pub fn local() -> Look {
        crate::multiplayer::look_from_skin(&crate::protocol::SkinData::default())
    }
}

// ======================= POZ / ANIMASYON =======================
/// Bir karede karakterin durusu
#[derive(Clone, Copy, Default)]
pub struct Pose {
    /// Govdenin baktigi yon (oyuncunun yaw'i ile ayni olcu)
    pub body_yaw: f32,
    /// Kafanin govdeye gore fazladan donusu
    pub head_yaw: f32,
    pub head_pitch: f32,
    /// Yurume dongusu (radyan) ve siddeti (0 = duruyor, 1 = yuruyor)
    pub walk_phase: f32,
    pub walk_amount: f32,
    /// Kosu durusu 0..1: govde ve kafa one egilir
    pub run: f32,
    /// Yuruyus siddeti 0..1 (kosarken 0): agirlik her adimda basan ayaga gecer
    pub tread: f32,
    /// Hizlanirken gidilen yone, dururken tersine egilme (x: sola, y: ileri; -1..1)
    pub push: Vec2,
    /// Sag kol vurusu (0..1, 0 = vurmuyor)
    pub swing: f32,
    /// Baltayi iki elle tutma (0..1): vurus yandan savrulur
    pub axe: f32,
    pub crouch: bool,
    /// Hasar kizarmasi (0..1, 0 = yok): model kirmiziya boyanir
    pub hurt: f32,
    /// Havada olma miktari (0..1): bacaklar toplanir
    pub air: f32,
    /// Nefes alma saati (sn)
    pub time: f32,
    /// Sag eldeki esya: kolun durusu ona gore degisir
    pub held: Option<u8>,
    /// Surunme: 0 ayakta, 1 yuzustu one uzanmis; arasi dize inip uzanma
    pub crawl: f32,
    /// Merdivene tirmanma: (0..1 gecis, yukseklikle ilerleyen dongu, radyan)
    pub climb: Vec2,
    /// Kenara tutunma: (0..1 gecis, kenarin ayaktan ileri uzakligi, yuksekligi; blok)
    pub ledge: Vec3,
    /// Kenar boyunca kayma: ellerin adimi (dongu; saga gidince artar) ve siddeti (0..1)
    pub slide: Vec2,
    /// Olu: yere serilme (0 ayakta, 1 yatiyor)
    pub lying: f32,
    /// Ayaklarin durustaki yerine gore kaymasi (sol, sag; x: sola, y: yukari,
    /// z: ileri): basan ayak yere sabit kalir. None: bacaklar `walk_phase`ten sallanir.
    pub feet: Option<[Vec3; 2]>,
    /// Yururken kalcanin inip kalkmasi (blok; `feet` varken)
    pub hips: f32,
    /// Havadayken gidilen yon (x: sola, z: ileri; 1 = kosma hizi) ve y: dikey
    /// hiz (1 yeni ziplamis, -1 dusuyor)
    pub jump: Vec3,
    /// Ziplarken onde olan bacak: 1 sol, -1 sag
    pub lead: f32,
}

impl Pose {
    /// Iki el de kenari tutuyor: eldeki esya gorunmez
    pub fn hands_busy(&self) -> bool {
        ledge::hold(self.ledge) > 0.4
    }
}
