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
/// Tas kirilinca duser
pub const COBBLESTONE: u8 = 15;
/// Tas kazma ister; firinda demir kulcesi olur
pub const IRON_ORE: u8 = 16;
/// 3x3 uretim izgarasi
pub const CRAFTING_TABLE: u8 = 17;
/// 27 yuvalik depo
pub const CHEST: u8 = 18;
/// Seffaf blok
pub const GLASS: u8 = 19;
/// Isik verir; icinden gecilir
pub const TORCH: u8 = 20;
/// Kapi: alt / ust yari, kapali / acik (envanterde sadece DOOR)
pub const DOOR: u8 = 21;
pub const DOOR_TOP: u8 = 22;
pub const DOOR_OPEN: u8 = 23;
pub const DOOR_TOP_OPEN: u8 = 24;
/// Cayirda yetisen otlar: icinden gecilir, bazen tohum duser
pub const SHORT_GRASS: u8 = 25;
pub const TALL_GRASS: u8 = 26;
/// Capayla surulmus toprak: tohum ekilir
pub const FARMLAND: u8 = 27;
/// Ekili bugday, `WHEAT_YOUNG`dan `WHEAT_RIPE`a dort evre (bkz. protocol::Crops)
pub const WHEAT_YOUNG: u8 = 28;
pub const WHEAT_RIPE: u8 = 31;

/// Agac dali: govdeden bir yana uzanan ince odun, ortasindan yukari ya da asagi
/// capraz bir kucuk dal cikar. 8 hali var (bkz. `branch_dir`); cubuk duser.
/// Numarasi esyalarin ustunde: 32..99 modlarin
pub const BRANCH: u8 = 140;
/// Blok degil, yalniz doku: yaprak bloklarinin yuzundeki sapli yapraklar.
/// Alti yuzu alti ayri demet (bkz. world::trees::sprigs)
pub const LEAF_SPRIG: u8 = 148;
/// Duvara dayali el merdiveni: icinden gecilir, tirmanilir. Yonu mesalenin
/// duvar yonleridir (bkz. world::torch_wall)
pub const LADDER: u8 = 149;

// ---- Esyalar (100 ve ustu): envanterde durur ama yere konamaz
pub const COAL: u8 = 100;
pub const WOODEN_PICKAXE: u8 = 101;
/// Inek ve koyunun eti (koyun: 114, 115); yenir ya da firinda pisirilir
pub const RAW_BEEF: u8 = 102;
pub const COOKED_BEEF: u8 = 103;
/// Odun ve tahtayi hizli kirar
pub const WOODEN_AXE: u8 = 104;
/// Toprak, cimen, kum ve kari hizli kirar
pub const WOODEN_SHOVEL: u8 = 105;
/// Aletlerin sapi, mesale
pub const STICK: u8 = 106;
pub const IRON_INGOT: u8 = 107;
pub const STONE_PICKAXE: u8 = 108;
pub const STONE_AXE: u8 = 109;
pub const STONE_SHOVEL: u8 = 110;
pub const IRON_PICKAXE: u8 = 111;
pub const IRON_AXE: u8 = 112;
pub const IRON_SHOVEL: u8 = 113;
pub const RAW_MUTTON: u8 = 114;
pub const COOKED_MUTTON: u8 = 115;
/// Bugday tohumu: tarlaya ekilir
pub const SEEDS: u8 = 116;
pub const WHEAT: u8 = 117;
/// Cimen ve topragi tarla yapar
pub const WOODEN_HOE: u8 = 118;
pub const STONE_HOE: u8 = 119;
pub const IRON_HOE: u8 = 120;

/// Kendiliginden yetisen ot mu (yerine blok konabilir)
pub fn is_wild_grass(b: u8) -> bool {
    b == SHORT_GRASS || b == TALL_GRASS
}

/// Ekili bugday mi (hangi evrede olursa)
pub fn is_wheat_crop(b: u8) -> bool {
    (WHEAT_YOUNG..=WHEAT_RIPE).contains(&b)
}

/// Bitki mi: carpismaz, isigi gecirir, capraz iki yuzle cizilir, altindaki
/// blok gidince kirilir
pub fn is_plant(b: u8) -> bool {
    is_wild_grass(b) || is_wheat_crop(b)
}

/// Dalin uzandigi yon (x, z) ve kucuk dalin yonu (1 yukari, -1 asagi)
pub fn branch_dir(b: u8) -> Option<((i32, i32), i32)> {
    let i = b.checked_sub(BRANCH).filter(|&i| i < 8)?;
    Some(([(1, 0), (-1, 0), (0, 1), (0, -1)][i as usize % 4], if i >= 4 { 1 } else { -1 }))
}

/// Agac dali mi
pub fn is_branch(b: u8) -> bool {
    branch_dir(b).is_some()
}

/// Kapi blogu mu (dort hali)
pub fn is_door(b: u8) -> bool {
    (DOOR..=DOOR_TOP_OPEN).contains(&b)
}

/// Kapinin ust yarisi mi
pub fn is_door_top(b: u8) -> bool {
    b == DOOR_TOP || b == DOOR_TOP_OPEN
}

/// Acik kapi mi (icinden gecilir)
pub fn is_door_open(b: u8) -> bool {
    b == DOOR_OPEN || b == DOOR_TOP_OPEN
}

/// Kapinin acilip kapanmis hali (ayni yari)
pub fn door_toggled(b: u8) -> u8 {
    match b {
        DOOR => DOOR_OPEN,
        DOOR_OPEN => DOOR,
        DOOR_TOP => DOOR_TOP_OPEN,
        DOOR_TOP_OPEN => DOOR_TOP,
        other => other,
    }
}

/// Yaratici modu paletindeki bloklar / esyalar
pub const HOTBAR: [u8; 41] = [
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
    COBBLESTONE,
    IRON_ORE,
    CRAFTING_TABLE,
    CHEST,
    GLASS,
    TORCH,
    DOOR,
    LADDER,
    COAL,
    STICK,
    IRON_INGOT,
    WOODEN_PICKAXE,
    WOODEN_AXE,
    WOODEN_SHOVEL,
    STONE_PICKAXE,
    STONE_AXE,
    STONE_SHOVEL,
    IRON_PICKAXE,
    IRON_AXE,
    IRON_SHOVEL,
    WOODEN_HOE,
    STONE_HOE,
    IRON_HOE,
    SEEDS,
    WHEAT,
    RAW_BEEF,
    COOKED_BEEF,
    RAW_MUTTON,
    COOKED_MUTTON,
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
        _ if is_branch(b) => (0.45, 0.32, 0.18),
        LEAVES => (0.20, 0.48, 0.16),
        SNOW => (0.95, 0.96, 0.98),
        PLANKS | LADDER => (0.80, 0.60, 0.30),
        COAL_ORE => (0.42, 0.42, 0.44),
        COAL_BLOCK => (0.13, 0.13, 0.14),
        FURNACE => (0.46, 0.46, 0.48),
        BED => (0.72, 0.16, 0.16),
        COBBLESTONE => (0.44, 0.44, 0.46),
        IRON_ORE => (0.58, 0.52, 0.48),
        CRAFTING_TABLE => (0.62, 0.44, 0.24),
        CHEST => (0.66, 0.46, 0.20),
        GLASS => (0.78, 0.90, 0.95),
        TORCH => (0.98, 0.78, 0.30),
        DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN => (0.62, 0.44, 0.22),
        SHORT_GRASS | TALL_GRASS => (0.36, 0.50, 0.20),
        FARMLAND => (0.36, 0.24, 0.14),
        WHEAT_RIPE | WHEAT => (0.86, 0.70, 0.28),
        WHEAT_YOUNG..WHEAT_RIPE => (0.44, 0.58, 0.22),
        SEEDS => (0.50, 0.56, 0.22),
        STICK => (0.52, 0.36, 0.18),
        IRON_INGOT => (0.82, 0.82, 0.84),
        COAL => (0.10, 0.10, 0.11),
        WOODEN_PICKAXE | WOODEN_AXE | WOODEN_SHOVEL | WOODEN_HOE => (0.55, 0.38, 0.18),
        STONE_PICKAXE | STONE_AXE | STONE_SHOVEL | STONE_HOE => (0.55, 0.38, 0.18),
        IRON_PICKAXE | IRON_AXE | IRON_SHOVEL | IRON_HOE => (0.55, 0.38, 0.18),
        RAW_BEEF => (0.80, 0.27, 0.30),
        COOKED_BEEF => (0.55, 0.32, 0.18),
        RAW_MUTTON => (0.91, 0.50, 0.50),
        COOKED_MUTTON => (0.70, 0.46, 0.26),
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
        _ if is_branch(b) => "Dal",
        PLANKS => "Tahta",
        SNOW => "Kar",
        COAL_ORE => "Kömür Cevheri",
        COAL_BLOCK => "Kömür Bloğu",
        FURNACE => "Fırın",
        BED => "Yatak",
        COBBLESTONE => "Kırıktaş",
        IRON_ORE => "Demir Cevheri",
        CRAFTING_TABLE => "Çalışma Masası",
        CHEST => "Sandık",
        GLASS => "Cam",
        TORCH => "Meşale",
        LADDER => "Merdiven",
        DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN => "Kapı",
        SHORT_GRASS => "Kısa Ot",
        TALL_GRASS => "Uzun Ot",
        FARMLAND => "Tarla",
        WHEAT | WHEAT_YOUNG..=WHEAT_RIPE => "Buğday",
        SEEDS => "Buğday Tohumu",
        WOODEN_HOE => "Tahta Çapa",
        STONE_HOE => "Taş Çapa",
        IRON_HOE => "Demir Çapa",
        STICK => "Çubuk",
        IRON_INGOT => "Demir Külçesi",
        STONE_PICKAXE => "Taş Kazma",
        STONE_AXE => "Taş Balta",
        STONE_SHOVEL => "Taş Kürek",
        IRON_PICKAXE => "Demir Kazma",
        IRON_AXE => "Demir Balta",
        IRON_SHOVEL => "Demir Kürek",
        WATER => "Su",
        COAL => "Kömür",
        WOODEN_PICKAXE => "Tahta Kazma",
        WOODEN_AXE => "Tahta Balta",
        WOODEN_SHOVEL => "Tahta Kürek",
        RAW_BEEF => "Çiğ İnek Eti",
        COOKED_BEEF => "Pişmiş İnek Eti",
        RAW_MUTTON => "Çiğ Koyun Eti",
        COOKED_MUTTON => "Pişmiş Koyun Eti",
        _ => crate::mods::mod_name(b).unwrap_or("?"),
    }
}
