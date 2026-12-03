//! Bloklar ve esyalar: kimlik numaralari, adlari, renkleri ve yaratici paleti.
//! Yeni bir blok eklerken once buraya bakilir.
use macroquad::prelude::*;

/// Dunya yuksekligi (blok): y = 0..CH-1'e blok konabilir. Arazi bunun cok
/// altinda (world::GEN_HEIGHT = 64); chunk dizisi sadece dolu yukseklik kadar
/// tutulur (bkz. world/mod.rs SABITLER).
pub const CH: i32 = 512;
/// Deniz seviyesi
pub const SEA: i32 = 22;

// ---- Bloklar (dunyaya konabilir). Kayit dosyalarinda bu numaralar saklanir:
// ---- var olanlarin numarasi DEGISTIRILMEMELI.
pub const AIR: u8 = 0;
pub const GRASS: u8 = 1;
pub const STONE: u8 = 2;
pub const DIRT: u8 = 3;
pub const SAND: u8 = 4;
pub const WOOD: u8 = 5;
pub const LEAVES: u8 = 6;
pub const SNOW: u8 = 7;
pub const PLANKS: u8 = 8;
pub const WATER: u8 = 10;
pub const COAL_ORE: u8 = 11;
pub const COAL_BLOCK: u8 = 12;
pub const FURNACE: u8 = 13;
/// Sag tik: dogus noktasi olur, geceyse sabah olur
pub const BED: u8 = 14;

// ---- Esyalar (100 ve ustu): envanterde durur ama yere konamaz
pub const COAL: u8 = 100;
pub const WOODEN_PICKAXE: u8 = 101;
/// Inek / koyun oldurulunce duser; yenir ya da firinda pisirilir
pub const RAW_MEAT: u8 = 102;
pub const COOKED_MEAT: u8 = 103;
/// Odun ve tahtayi hizli kirar
pub const WOODEN_AXE: u8 = 104;
/// Toprak, cimen, kum ve kari hizli kirar
pub const WOODEN_SHOVEL: u8 = 105;

/// Yaratici modu paletindeki bloklar / esyalar
pub const HOTBAR: [u8; 18] = [
    GRASS,
    DIRT,
    STONE,
    SAND,
    WOOD,
    LEAVES,
    PLANKS,
    SNOW,
    COAL_ORE,
    COAL_BLOCK,
    FURNACE,
    BED,
    COAL,
    WOODEN_PICKAXE,
    WOODEN_AXE,
    WOODEN_SHOVEL,
    RAW_MEAT,
    COOKED_MEAT,
];
pub fn face_color(b: u8, ny: i32, var: f32, shade: f32) -> Color {
    let (r, g, bl) = match b {
        GRASS => {
            if ny == 1 {
                (0.36, 0.68, 0.25)
            } else if ny == -1 {
                (0.50, 0.35, 0.22)
            } else {
                (0.45, 0.50, 0.24)
            }
        }
        STONE => (0.50, 0.50, 0.52),
        DIRT => (0.50, 0.35, 0.22),
        SAND => (0.86, 0.80, 0.55),
        WOOD => (0.45, 0.32, 0.18),
        LEAVES => (0.20, 0.48, 0.16),
        SNOW => (0.95, 0.96, 0.98),
        PLANKS => (0.80, 0.60, 0.30),
        COAL_ORE => (0.42, 0.42, 0.44),
        COAL_BLOCK => (0.13, 0.13, 0.14),
        FURNACE => (0.46, 0.46, 0.48),
        BED => (0.72, 0.16, 0.16),
        COAL => (0.10, 0.10, 0.11),
        WOODEN_PICKAXE | WOODEN_AXE | WOODEN_SHOVEL => (0.55, 0.38, 0.18),
        RAW_MEAT => (0.86, 0.36, 0.38),
        COOKED_MEAT => (0.55, 0.32, 0.18),
        _ => match crate::mods::mod_color(b) {
            Some([r, g, bl]) => (r, g, bl),
            None => (1.0, 0.0, 1.0),
        },
    };
    let k = shade * var;
    Color::new((r * k).min(1.0), (g * k).min(1.0), (bl * k).min(1.0), 1.0)
}

pub fn block_name(b: u8) -> &'static str {
    match b {
        GRASS => "Çimen",
        DIRT => "Toprak",
        STONE => "Taş",
        SAND => "Kum",
        WOOD => "Odun",
        LEAVES => "Yaprak",
        PLANKS => "Tahta",
        SNOW => "Kar",
        COAL_ORE => "Kömür Cevheri",
        COAL_BLOCK => "Kömür Bloğu",
        FURNACE => "Fırın",
        BED => "Yatak",
        WATER => "Su",
        COAL => "Kömür",
        WOODEN_PICKAXE => "Tahta Kazma",
        WOODEN_AXE => "Tahta Balta",
        WOODEN_SHOVEL => "Tahta Kürek",
        RAW_MEAT => "Çiğ Et",
        COOKED_MEAT => "Pişmiş Et",
        _ => crate::mods::mod_name(b).unwrap_or("?"),
    }
}
