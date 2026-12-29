//! MOD SISTEMI: `mods/<klasor>/mod.json` dosyalarindan yeni bloklar, esyalar,
//! uretim / firin tarifleri ve yer alti madenleri yuklenir. Davranis eklemek
//! icin mod bir Rhai betigi de verebilir (bkz. `scripting.rs`).
//!
//! Kimlik numaralari: oyunun kendi bloklari 1..31, esyalari 100..139, agac dallari 140..147 arasindadir, merdiven 149.
//! Mod bloklarina 32..99, mod esyalarina 150..254 verilir. Bir mod icerigine
//! ilk kez gorulunce verilen numara `mods/mod_ids.json`'a yazilir; boylece
//! modlar eklenip cikarilsa da kayitli dunyalardaki bloklar karismaz.
//!
//! Kayit (registry) oyun basinda BIR KEZ kurulur ve sonra degismez; chunk
//! ureten arka plan thread'leri de ayni kaydi kilitsiz okur.
use crate::blocks::*;
use crate::survival::Recipe;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicPtr, Ordering};

pub const MOD_BLOCK_IDS: std::ops::RangeInclusive<u8> = 32..=99;
pub const MOD_ITEM_IDS: std::ops::RangeInclusive<u8> = 150..=254;
/// Oyunun anladigi mod.json bicimi
pub const MOD_FORMAT: u32 = 1;

// ======================= mod.json BICIMI =======================
#[derive(Deserialize, Default)]
#[serde(default)]
struct ModJson {
    id: String,
    name: String,
    version: String,
    author: String,
    description: String,
    format: u32,
    blocks: Vec<BlockJson>,
    items: Vec<ItemJson>,
    recipes: Vec<RecipeJson>,
    smelting: Vec<SmeltJson>,
    script: Option<String>,
}

#[derive(Deserialize)]
#[serde(default)]
struct BlockJson {
    id: String,
    name: String,
    /// 0-255 RGB; dokusu olmayan yuzler ve simge bu renkte olur
    color: [u8; 3],
    /// Tum yuzler icin doku (mod klasorune gore yol)
    texture: Option<String>,
    texture_top: Option<String>,
    texture_bottom: Option<String>,
    texture_side: Option<String>,
    /// Elle kirma suresi (sn). Kazmayla 3 kat hizli.
    hardness: f32,
    /// true: kazma olmadan kirilirsa bir sey dusmez
    needs_pickaxe: bool,
    /// Kirilinca dusen esya ("self" ya da yok = kendisi, "none" = hicbir sey)
    drops: Option<String>,
    /// Firinda yakit olarak kac saniye yanar
    fuel: Option<f32>,
    /// Yaratici paletinde gorunsun mu
    creative: bool,
    /// Yer altinda tas icinde maden olarak uret
    ore: Option<OreJson>,
}

impl Default for BlockJson {
    fn default() -> Self {
        BlockJson {
            id: String::new(),
            name: String::new(),
            color: [200, 0, 200],
            texture: None,
            texture_top: None,
            texture_bottom: None,
            texture_side: None,
            hardness: 1.0,
            needs_pickaxe: false,
            drops: None,
            fuel: None,
            creative: true,
            ore: None,
        }
    }
}

#[derive(Deserialize, Clone, Copy)]
#[serde(default)]
struct OreJson {
    min_y: i32,
    max_y: i32,
    /// 3x3x3'luk bolgelerin ne kadari damar olur (komur: 0.06)
    frequency: f32,
    /// Damarin icindeki bloklarin ne kadari bu maden (komur: 0.5)
    density: f32,
}

impl Default for OreJson {
    fn default() -> Self {
        OreJson {
            min_y: 1,
            max_y: 40,
            frequency: 0.03,
            density: 0.5,
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct ItemJson {
    id: String,
    name: String,
    color: [u8; 3],
    texture: Option<String>,
    fuel: Option<f32>,
    stack: u32,
}

impl Default for ItemJson {
    fn default() -> Self {
        ItemJson {
            id: String::new(),
            name: String::new(),
            color: [200, 0, 200],
            texture: None,
            fuel: None,
            stack: 64,
        }
    }
}

/// ["stone", 8] -> ["mod:blok", 1]
#[derive(Deserialize)]
struct RecipeJson {
    input: (String, u32),
    output: (String, u32),
}

#[derive(Deserialize)]
struct SmeltJson {
    input: String,
    output: String,
}

// ======================= KAYIT =======================
#[derive(Clone, Copy, Debug)]
pub struct OreDef {
    pub block: u8,
    pub min_y: i32,
    pub max_y: i32,
    pub frequency: f32,
    pub density: f32,
    salt: u32,
}

pub struct BlockDef {
    /// "modid:blok"
    pub key: String,
    pub name: String,
    pub color: [f32; 3],
    /// "texture": blogun tek dosyasi; 3x4 acinim ya da eski tek kare (bkz.
    /// resource_packs::block_net)
    pub texture: Option<PathBuf>,
    /// Eski usul ayri yuz dosyalari: ust / alt / yan ("texture_top" ...);
    /// varsa `texture`in o yuzlerinin yerine gecer
    pub face_textures: [Option<PathBuf>; 3],
    pub hardness: f32,
    pub needs_pickaxe: bool,
    /// Dusen esya (None = hicbir sey)
    pub drop: Option<u8>,
    pub fuel: Option<f32>,
}

pub struct ItemDef {
    pub key: String,
    pub name: String,
    pub color: [f32; 3],
    pub texture: Option<PathBuf>,
    pub fuel: Option<f32>,
    pub stack: u32,
}

/// Mod listesi ekraninda gorunen bilgi
pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub folder: PathBuf,
    pub script: Option<PathBuf>,
    pub blocks: usize,
    pub items: usize,
    pub recipes: usize,
    /// Mod hic yuklenemediyse neden
    pub error: Option<String>,
    /// Yuklendi ama bazi parcalari atlandi
    pub warnings: Vec<String>,
}

impl ModInfo {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }
}

pub struct Registry {
    pub dir: PathBuf,
    pub mods: Vec<ModInfo>,
    blocks: Vec<Option<BlockDef>>,
    items: Vec<Option<ItemDef>>,
    /// "stone", "gunes:gunes_cevheri" -> numara
    names: HashMap<String, u8>,
    recipes: Vec<Recipe>,
    smelting: HashMap<u8, u8>,
    palette: Vec<u8>,
    /// Atlasta yeri olan bloklar (sira = yer numarasi)
    atlas_blocks: Vec<u8>,
    atlas_index: [u16; 256],
    ores: Vec<OreDef>,
}

/// Oyunun kendi bloklari / esyalari (tariflerde bu adlarla anilir)
pub const VANILLA_NAMES: [(&str, u8); 52] = [
    ("grass", GRASS),
    ("stone", STONE),
    ("dirt", DIRT),
    ("sand", SAND),
    ("wood", WOOD),
    ("leaves", LEAVES),
    ("snow", SNOW),
    ("planks", PLANKS),
    ("water", WATER),
    ("coal_ore", COAL_ORE),
    ("coal_block", COAL_BLOCK),
    ("furnace", FURNACE),
    ("bed", BED),
    ("cobblestone", COBBLESTONE),
    ("iron_ore", IRON_ORE),
    ("crafting_table", CRAFTING_TABLE),
    ("chest", CHEST),
    ("glass", GLASS),
    ("torch", TORCH),
    ("door", DOOR),
    ("door_upper", DOOR_TOP),
    ("door_open", DOOR_OPEN),
    ("door_upper_open", DOOR_TOP_OPEN),
    ("coal", COAL),
    ("wooden_pickaxe", WOODEN_PICKAXE),
    ("raw_meat", RAW_BEEF),
    ("cooked_meat", COOKED_BEEF),
    ("raw_mutton", RAW_MUTTON),
    ("cooked_mutton", COOKED_MUTTON),
    ("wooden_axe", WOODEN_AXE),
    ("wooden_shovel", WOODEN_SHOVEL),
    ("stick", STICK),
    ("iron_ingot", IRON_INGOT),
    ("stone_pickaxe", STONE_PICKAXE),
    ("stone_axe", STONE_AXE),
    ("stone_shovel", STONE_SHOVEL),
    ("iron_pickaxe", IRON_PICKAXE),
    ("iron_axe", IRON_AXE),
    ("iron_shovel", IRON_SHOVEL),
    ("short_grass", SHORT_GRASS),
    ("tall_grass", TALL_GRASS),
    ("farmland", FARMLAND),
    ("wheat_stage0", WHEAT_YOUNG),
    ("wheat_stage1", WHEAT_YOUNG + 1),
    ("wheat_stage2", WHEAT_YOUNG + 2),
    ("wheat_stage3", WHEAT_RIPE),
    ("seeds", SEEDS),
    ("wheat", WHEAT),
    ("wooden_hoe", WOODEN_HOE),
    ("stone_hoe", STONE_HOE),
    ("iron_hoe", IRON_HOE),
    ("ladder", LADDER),
];

/// Atlasta yeri olan oyun bloklari (eski sirasi korunur)
const VANILLA_ATLAS: [u8; 31] =
    [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, LEAF_SPRIG];

/// Gecerli mod kaydi. Yeniden yuklemede (`reload`) yenisiyle degistirilir.
/// Eski kayit bilerek serbest birakilmaz: o an baska bir thread'de (chunk
/// mesh iscileri) ya da bu karede elde tutulan referanslar gecerli kalsin.
/// Her yeniden yukleme birkac KB birakir; gelistirme icin onemsiz.
static REGISTRY: AtomicPtr<Registry> = AtomicPtr::new(std::ptr::null_mut());

fn install(reg: Registry) -> &'static Registry {
    let leaked: &'static mut Registry = Box::leak(Box::new(reg));
    REGISTRY.store(leaked, Ordering::Release);
    leaked
}

/// Mod kaydi. `init` cagrilmadiysa (testler) sadece oyunun kendi icerigi.
pub fn registry() -> &'static Registry {
    let current = REGISTRY.load(Ordering::Acquire);
    if !current.is_null() {
        // SAFETY: isaretci her zaman Box::leak ile olusturulmus, hic
        // serbest birakilmayan bir Registry'yi gosterir.
        return unsafe { &*current };
    }
    let vanilla: &'static mut Registry =
        Box::leak(Box::new(Registry::vanilla(PathBuf::from("mods"))));
    match REGISTRY.compare_exchange(
        std::ptr::null_mut(),
        vanilla,
        Ordering::AcqRel,
        Ordering::Acquire,
    ) {
        Ok(_) => vanilla,
        // Baska bir thread once davrandi
        Err(other) => unsafe { &*other },
    }
}

/// Oyun basinda bir kez: mods klasorunu tarar ve kaydi kurar
pub fn init() -> &'static Registry {
    install(Registry::load(&mods_dir()))
}

/// mods klasorunu yeniden tarar (oyunu kapatmadan mod gelistirmek icin).
/// Ayni blok/esya adlari `mod_ids.json` sayesinde ayni numarayi korur, yani
/// kayitli dunyalar bozulmaz.
pub fn reload() -> &'static Registry {
    install(Registry::load(&mods_dir()))
}

/// mods klasoru: launcher'in oyun dizininde; launcher'siz calisinca exe'nin
/// yaninda ya da ust klasorlerinde (gelistirirken target/release'den).
pub fn mods_dir() -> PathBuf {
    if crate::paths::launch_args().game_dir.is_some() || crate::paths::dev_dir().is_some() {
        return crate::paths::game_dir().join("mods");
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        for _ in 0..4 {
            let Some(d) = dir else { break };
            if d.join("mods").is_dir() {
                return d.join("mods");
            }
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    crate::paths::game_dir().join("mods")
}

fn valid_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn rgb(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

fn salt_of(key: &str) -> u32 {
    key.bytes()
        .fold(2_166_136_261u32, |h, b| (h ^ b as u32).wrapping_mul(16_777_619))
}

impl Registry {
    fn empty(dir: PathBuf) -> Registry {
        let mut r = Registry {
            dir,
            mods: Vec::new(),
            blocks: (0..256).map(|_| None).collect(),
            items: (0..256).map(|_| None).collect(),
            names: VANILLA_NAMES.iter().map(|(n, id)| (n.to_string(), *id)).collect(),
            recipes: Vec::new(),
            smelting: HashMap::new(),
            palette: HOTBAR.to_vec(),
            atlas_blocks: VANILLA_ATLAS.to_vec(),
            atlas_index: [u16::MAX; 256],
            ores: Vec::new(),
        };
        r.recipes.extend(crate::survival::crafting::vanilla_recipes());
        r
    }

    fn finish(mut self) -> Registry {
        for (i, b) in self.atlas_blocks.iter().enumerate() {
            self.atlas_index[*b as usize] = i as u16;
        }
        self
    }

    pub fn vanilla(dir: PathBuf) -> Registry {
        Registry::empty(dir).finish()
    }

    /// mods klasorunu okuyup kaydi kurar. Bozuk modlar atlanir (hata listede gorunur).
    pub fn load(dir: &Path) -> Registry {
        let _ = std::fs::create_dir_all(dir);
        let mut reg = Registry::empty(dir.to_path_buf());
        let ids_path = dir.join("mod_ids.json");
        let mut ids: HashMap<String, u8> = std::fs::read_to_string(&ids_path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let ids_before = ids.clone();

        // 1) Butun mod.json'lari oku
        let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default();
        folders.sort();
        let mut parsed: Vec<(usize, ModJson)> = Vec::new();
        for folder in folders {
            let manifest = folder.join("mod.json");
            if !manifest.is_file() {
                continue;
            }
            let mut info = ModInfo {
                id: folder.file_name().unwrap_or_default().to_string_lossy().to_string(),
                name: String::new(),
                version: String::new(),
                author: String::new(),
                description: String::new(),
                folder: folder.clone(),
                script: None,
                blocks: 0,
                items: 0,
                recipes: 0,
                error: None,
                warnings: Vec::new(),
            };
            let text = std::fs::read_to_string(&manifest)
                .map(|t| t.trim_start_matches('\u{feff}').to_string());
            match text.map_err(|e| e.to_string()).and_then(|t| {
                serde_json::from_str::<ModJson>(&t).map_err(|e| format!("mod.json okunamadı: {e}"))
            }) {
                Err(e) => info.error = Some(e),
                Ok(m) => {
                    info.name = if m.name.is_empty() { m.id.clone() } else { m.name.clone() };
                    info.version = m.version.clone();
                    info.author = m.author.clone();
                    info.description = m.description.clone();
                    if !valid_key(&m.id) {
                        info.error = Some(format!(
                            "geçersiz mod id '{}' (küçük harf, rakam ve _ olmalı)",
                            m.id
                        ));
                    } else if reg.mods.iter().any(|o| o.ok() && o.id == m.id) {
                        info.error = Some(format!("'{}' id'li başka bir mod zaten yüklü", m.id));
                    } else if m.format > MOD_FORMAT {
                        info.error = Some(format!(
                            "mod biçimi {} bu oyun sürümünden yeni (desteklenen: {})",
                            m.format, MOD_FORMAT
                        ));
                    } else {
                        info.id = m.id.clone();
                        parsed.push((reg.mods.len(), m));
                    }
                }
            }
            reg.mods.push(info);
        }

        // 2) Bloklara ve esyalara numara ver (tum modlar once; capraz referans icin)
        let mut used: Vec<bool> = vec![false; 256];
        for id in ids.values() {
            used[*id as usize] = true;
        }
        let next_free = |range: std::ops::RangeInclusive<u8>, used: &mut Vec<bool>| {
            let id = range.clone().find(|i| !used[*i as usize])?;
            used[id as usize] = true;
            Some(id)
        };
        for (mi, m) in &parsed {
            let info = &mut reg.mods[*mi];
            for (is_block, key) in m
                .blocks
                .iter()
                .map(|b| (true, &b.id))
                .chain(m.items.iter().map(|i| (false, &i.id)))
            {
                if !valid_key(key) {
                    info.warnings.push(format!("geçersiz id '{key}' atlandı"));
                    continue;
                }
                let full = format!("{}:{}", m.id, key);
                if reg.names.contains_key(&full) {
                    info.warnings.push(format!("'{key}' iki kez tanımlanmış"));
                    continue;
                }
                let range = if is_block { MOD_BLOCK_IDS } else { MOD_ITEM_IDS };
                let id = match ids.get(&full) {
                    Some(id) if range.contains(id) => *id,
                    _ => match next_free(range, &mut used) {
                        Some(id) => id,
                        None => {
                            info.warnings.push(format!("'{key}' için boş numara kalmadı"));
                            continue;
                        }
                    },
                };
                ids.insert(full.clone(), id);
                reg.names.insert(full, id);
            }
        }

        // 3) Tanimlari kur, tarifleri ve dusen esyalari coz
        for (mi, m) in parsed {
            let folder = reg.mods[mi].folder.clone();
            let mut warnings = Vec::new();
            let path = |rel: &Option<String>, warnings: &mut Vec<String>| -> Option<PathBuf> {
                let rel = rel.as_ref()?;
                let p = folder.join(rel);
                if p.is_file() {
                    Some(p)
                } else {
                    warnings.push(format!("doku bulunamadı: {rel}"));
                    None
                }
            };
            let mut n_blocks = 0;
            for b in &m.blocks {
                let Some(&id) = reg.names.get(&format!("{}:{}", m.id, b.id)) else {
                    continue;
                };
                let all = path(&b.texture, &mut warnings);
                let top = path(&b.texture_top, &mut warnings);
                let bottom = path(&b.texture_bottom, &mut warnings);
                let side = path(&b.texture_side, &mut warnings);
                let drop = match b.drops.as_deref() {
                    None | Some("self") | Some("") => Some(id),
                    Some("none") => None,
                    Some(name) => match reg.resolve(name, &m.id) {
                        Some(d) => Some(d),
                        None => {
                            warnings.push(format!("'{}' bilinmeyen eşya düşürüyor: {name}", b.id));
                            Some(id)
                        }
                    },
                };
                reg.blocks[id as usize] = Some(BlockDef {
                    key: format!("{}:{}", m.id, b.id),
                    name: if b.name.is_empty() { b.id.clone() } else { b.name.clone() },
                    color: rgb(b.color),
                    texture: all,
                    face_textures: [top, bottom, side],
                    hardness: if b.hardness.is_finite() { b.hardness.clamp(0.05, 60.0) } else { 1.0 },
                    needs_pickaxe: b.needs_pickaxe,
                    drop,
                    fuel: b.fuel.filter(|f| f.is_finite() && *f > 0.0).map(|f| f.min(3600.0)),
                });
                reg.atlas_blocks.push(id);
                if b.creative {
                    reg.palette.push(id);
                }
                if let Some(o) = b.ore {
                    reg.ores.push(OreDef {
                        block: id,
                        min_y: o.min_y.clamp(1, CH - 1),
                        max_y: o.max_y.clamp(1, CH - 1),
                        frequency: o.frequency.clamp(0.0, 1.0),
                        density: o.density.clamp(0.0, 1.0),
                        salt: salt_of(&format!("{}:{}", m.id, b.id)),
                    });
                }
                n_blocks += 1;
            }
            let mut n_items = 0;
            for it in &m.items {
                let Some(&id) = reg.names.get(&format!("{}:{}", m.id, it.id)) else {
                    continue;
                };
                reg.items[id as usize] = Some(ItemDef {
                    key: format!("{}:{}", m.id, it.id),
                    name: if it.name.is_empty() { it.id.clone() } else { it.name.clone() },
                    color: rgb(it.color),
                    texture: path(&it.texture, &mut warnings),
                    fuel: it.fuel.filter(|f| f.is_finite() && *f > 0.0).map(|f| f.min(3600.0)),
                    stack: it.stack.clamp(1, 64),
                });
                reg.palette.push(id);
                n_items += 1;
            }
            let mut n_recipes = 0;
            for r in &m.recipes {
                match (reg.resolve(&r.input.0, &m.id), reg.resolve(&r.output.0, &m.id)) {
                    (Some(a), Some(b)) if r.input.1 >= 1 && r.output.1 >= 1 => {
                        // Sekilsiz: izgarada `adet` hucre (en fazla 9)
                        reg.recipes.push(Recipe::simple(a, r.input.1.min(9), (b, r.output.1.min(64))));
                        n_recipes += 1;
                    }
                    _ => warnings.push(format!(
                        "tarif atlandı: {} x{} -> {} x{}",
                        r.input.0, r.input.1, r.output.0, r.output.1
                    )),
                }
            }
            for s in &m.smelting {
                match (reg.resolve(&s.input, &m.id), reg.resolve(&s.output, &m.id)) {
                    (Some(a), Some(b)) => {
                        reg.smelting.insert(a, b);
                    }
                    _ => warnings.push(format!("fırın tarifi atlandı: {} -> {}", s.input, s.output)),
                }
            }
            let script = m.script.as_ref().map(|s| folder.join(s));
            let info = &mut reg.mods[mi];
            if let Some(s) = &script {
                if !s.is_file() {
                    info.warnings.push(format!("betik bulunamadı: {}", s.display()));
                }
            }
            info.script = script.filter(|s| s.is_file());
            info.blocks = n_blocks;
            info.items = n_items;
            info.recipes = n_recipes + m.smelting.len();
            info.warnings.extend(warnings);
        }

        if ids != ids_before {
            if let Ok(text) = serde_json::to_string_pretty(&ids) {
                let _ = std::fs::write(&ids_path, text);
            }
        }
        reg.finish()
    }

    /// "stone", "coal", "modid:blok" ya da (ayni moddan) "blok" -> numara
    pub fn resolve(&self, name: &str, current_mod: &str) -> Option<u8> {
        let name = name.trim();
        if let Some(id) = self.names.get(name) {
            return Some(*id);
        }
        if !name.contains(':') && !current_mod.is_empty() {
            return self.names.get(&format!("{current_mod}:{name}")).copied();
        }
        None
    }

    pub fn block(&self, id: u8) -> Option<&BlockDef> {
        self.blocks[id as usize].as_ref()
    }

    pub fn item(&self, id: u8) -> Option<&ItemDef> {
        self.items[id as usize].as_ref()
    }

    /// Numaranin adi ("stone", "gunes:gunes_cevheri")
    pub fn key_of(&self, id: u8) -> Option<String> {
        if let Some((n, _)) = VANILLA_NAMES.iter().find(|(_, v)| *v == id) {
            return Some(n.to_string());
        }
        self.block(id)
            .map(|b| b.key.clone())
            .or_else(|| self.item(id).map(|i| i.key.clone()))
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn palette(&self) -> &[u8] {
        &self.palette
    }

    pub fn atlas_blocks(&self) -> &[u8] {
        &self.atlas_blocks
    }

    pub fn atlas_index(&self, block: u8) -> Option<usize> {
        let i = self.atlas_index[block as usize];
        (i != u16::MAX).then_some(i as usize)
    }

    pub fn smelt(&self, id: u8) -> Option<u8> {
        self.smelting.get(&id).copied()
    }

    pub fn loaded_count(&self) -> usize {
        self.mods.iter().filter(|m| m.ok()).count()
    }
}

// ======================= OYUN KODUNUN KULLANDIGI KISAYOLLAR =======================
pub fn block_def(id: u8) -> Option<&'static BlockDef> {
    registry().block(id)
}

pub fn item_def(id: u8) -> Option<&'static ItemDef> {
    registry().item(id)
}

pub fn is_mod_block(id: u8) -> bool {
    MOD_BLOCK_IDS.contains(&id) && block_def(id).is_some()
}

pub fn is_mod_item(id: u8) -> bool {
    MOD_ITEM_IDS.contains(&id) && item_def(id).is_some()
}

/// Mod rengi (0..1)
pub fn mod_color(id: u8) -> Option<[f32; 3]> {
    block_def(id).map(|b| b.color).or_else(|| item_def(id).map(|i| i.color))
}

pub fn mod_name(id: u8) -> Option<&'static str> {
    block_def(id)
        .map(|b| b.name.as_str())
        .or_else(|| item_def(id).map(|i| i.name.as_str()))
}

/// Dunya uretimi: (x, y, z) tasinin yerine bir mod madeni gelsin mi?
pub fn ore_at(x: i32, y: i32, z: i32, seed: u32) -> Option<u8> {
    registry().ore_at(x, y, z, seed)
}

impl Registry {
    /// Komur damarlariyla ayni yontem: 3x3x3 bolgelerin bir kismi damar olur
    pub fn ore_at(&self, x: i32, y: i32, z: i32, seed: u32) -> Option<u8> {
        if self.ores.is_empty() {
            return None;
        }
        ore_in(&self.ores, x, y, z, seed)
    }
}

fn ore_in(ores: &[OreDef], x: i32, y: i32, z: i32, seed: u32) -> Option<u8> {
    let (rx, ry, rz) = (x.div_euclid(3), y.div_euclid(3), z.div_euclid(3));
    for o in ores {
        if y < o.min_y || y > o.max_y {
            continue;
        }
        let s = seed.wrapping_add(o.salt);
        let region = crate::world::hash2(
            rx.wrapping_mul(31).wrapping_add(ry.wrapping_mul(7919)),
            rz.wrapping_sub(ry.wrapping_mul(104_729)),
            s,
        );
        if region >= o.frequency {
            continue;
        }
        let inside = crate::world::hash2(
            x.wrapping_mul(13).wrapping_add(y.wrapping_mul(977)),
            z.wrapping_mul(7).wrapping_sub(y.wrapping_mul(331)),
            s.wrapping_add(1),
        );
        if inside < o.density {
            return Some(o.block);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("new_dawn_mod_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn loads_mod_and_keeps_ids_stable() {
        let dir = temp_dir("load");
        let m = dir.join("ornek");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::write(
            m.join("mod.json"),
            r#"{
                "id": "ornek", "name": "Ornek",
                "blocks": [
                    {"id": "mavi_tas", "name": "Mavi Tas", "color": [40, 80, 220], "hardness": 2.0,
                     "needs_pickaxe": true, "drops": "parca",
                     "ore": {"min_y": 2, "max_y": 30, "frequency": 0.5, "density": 1.0}}
                ],
                "items": [ {"id": "parca", "name": "Parca", "color": [90, 120, 255], "fuel": 20} ],
                "recipes": [ {"input": ["parca", 4], "output": ["mavi_tas", 1]},
                             {"input": ["bilinmeyen", 1], "output": ["stone", 1]} ],
                "smelting": [ {"input": "mavi_tas", "output": "coal"} ]
            }"#,
        )
        .unwrap();
        // Bozuk mod: diger modlari durdurmamali
        std::fs::create_dir_all(dir.join("bozuk")).unwrap();
        std::fs::write(dir.join("bozuk").join("mod.json"), "{ bu json degil").unwrap();

        let reg = Registry::load(&dir);
        assert_eq!(reg.mods.len(), 2);
        assert_eq!(reg.loaded_count(), 1);
        let block = reg.resolve("ornek:mavi_tas", "").unwrap();
        let item = reg.resolve("parca", "ornek").unwrap();
        assert!(MOD_BLOCK_IDS.contains(&block));
        assert!(MOD_ITEM_IDS.contains(&item));
        assert_eq!(reg.block(block).unwrap().drop, Some(item));
        assert_eq!(reg.smelt(block), Some(COAL));
        assert!(reg.recipes().iter().any(|r| r.input == (item, 4) && r.output == (block, 1)));
        assert!(reg.palette().contains(&block) && reg.palette().contains(&item));
        assert!(reg.atlas_index(block).is_some());
        let ok = reg.mods.iter().find(|m| m.id == "ornek").unwrap();
        assert_eq!(ok.warnings.len(), 1, "{:?}", ok.warnings); // bilinmeyen tarif
        assert!(reg.mods.iter().any(|m| m.error.is_some()));

        // Ikinci yukleme ayni numaralari vermeli
        let again = Registry::load(&dir);
        assert_eq!(again.resolve("ornek:mavi_tas", ""), Some(block));
        assert_eq!(again.resolve("ornek:parca", ""), Some(item));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn vanilla_names_resolve() {
        let reg = Registry::vanilla(PathBuf::from("x"));
        assert_eq!(reg.resolve("stone", ""), Some(STONE));
        assert_eq!(reg.resolve("wooden_pickaxe", "biri"), Some(WOODEN_PICKAXE));
        assert_eq!(reg.resolve("yok", ""), None);
        assert_eq!(reg.recipes().len(), crate::survival::crafting::vanilla_recipes().len());
        assert_eq!(reg.atlas_index(STONE), Some(1));
    }
}
