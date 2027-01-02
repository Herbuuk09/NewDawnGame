use crate::blocks::{FARMLAND, LEAF_SPRIG, SHORT_GRASS, TALL_GRASS, WHEAT_RIPE, WHEAT_YOUNG, CHEST, COBBLESTONE, CRAFTING_TABLE, DOOR, DOOR_OPEN, DOOR_TOP, DOOR_TOP_OPEN, GLASS, IRON_ORE, TORCH};
use super::{
    BED, COAL_BLOCK, COAL_ORE, DIRT, FURNACE, GRASS, LEAVES, PLANKS, SAND, SNOW, STONE, WATER, WOOD,
};
use super::render::{atlas_slot, set_holed_blocks, set_varied_blocks, BlockAtlas, VARIANTS, VARIED};
use macroquad::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub mod block_net;
pub use block_net::{face_for_dir, NetFace, DIR_COUNT};

// ======================= RESOURCE PACK SISTEMI =======================
/// Oyunun anladigi en yeni paket bicimi. 1: sadece bloklar; 2: arayuz ("ui")
/// ve esya simgeleri ("items"). Daha yeni bicimli paketin bloklari yuklenir,
/// bilmedigimiz arayuz bolumu yok sayilir.
pub const PACK_FORMAT: u32 = 2;
/// Paketteki tek bir resim dosyasinin en buyuk boyu (bozuk / kotu niyetli
/// paket bellegi doldurmasin)
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Blok resmi: acinim 3N x 4N (N en fazla 256) ya da eski tek kare
const MAX_BLOCK_SIDE: u32 = 1024;
const MAX_UI_SIDE: u32 = 512;
const MAX_ITEM_SIDE: u32 = 256;
/// Logo / menu arka plani
const MAX_IMAGE_SIDE: u32 = 2048;
/// items/ klasorunden en fazla bu kadar dosya okunur
const MAX_ITEM_FILES: usize = 512;

#[derive(Clone, Deserialize)]
pub struct PackManifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    /// Paket bicimi (yoksa 1 sayilir; bkz. PACK_FORMAT)
    #[serde(default)]
    pub format: u32,
    #[serde(default)]
    pub blocks: HashMap<String, String>,
    /// Default paketin doku takimi (bkz. TEXTURE_SET)
    #[serde(default)]
    pub texture_set: u32,
    /// Arayuz parcalari: "anahtar": "dosya.png" ya da
    /// {"file": "...", "border": 4 | [sol, ust, sag, alt], "pad": [...], "scale": 2}.
    /// Bozuk bir girdi tum paketi bozmasin diye ham JSON olarak okunur.
    #[serde(default)]
    pub ui: serde_json::Value,
    /// Esya simgeleri: "ad": "items/ad.png"
    #[serde(default)]
    pub items: serde_json::Value,
}

/// pack.json'daki bir arayuz girdisi (eksik alanlar varsayilandan gelir)
#[derive(Clone, Debug, PartialEq)]
pub struct UiEntry {
    pub file: String,
    pub border: Option<[f32; 4]>,
    pub pad: Option<[f32; 4]>,
    pub scale: Option<f32>,
}

/// Sayi ya da 4 sayilik dizi -> [sol, ust, sag, alt]
fn parse_sides(v: &serde_json::Value) -> Option<[f32; 4]> {
    let ok = |f: f64| (f.is_finite() && (0.0..=4096.0).contains(&f)).then_some(f as f32);
    if let Some(n) = v.as_f64() {
        let n = ok(n)?;
        return Some([n; 4]);
    }
    let a = v.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let mut out = [0.0; 4];
    for (o, x) in out.iter_mut().zip(a) {
        *o = ok(x.as_f64()?)?;
    }
    Some(out)
}

/// Tek arayuz girdisi; dosya adi yoksa None. Hatali kenar / olcek yok sayilir.
pub fn parse_ui_entry(v: &serde_json::Value) -> Option<UiEntry> {
    if let Some(s) = v.as_str() {
        return Some(UiEntry { file: s.to_string(), border: None, pad: None, scale: None });
    }
    let o = v.as_object()?;
    Some(UiEntry {
        file: o.get("file")?.as_str()?.to_string(),
        border: o.get("border").and_then(parse_sides),
        pad: o.get("pad").and_then(parse_sides),
        scale: o
            .get("scale")
            .and_then(|s| s.as_f64())
            .filter(|s| s.is_finite() && *s > 0.0 && *s <= 16.0)
            .map(|s| s as f32),
    })
}

impl PackManifest {
    /// Bu bicimin arayuz bolumunu anliyor muyuz?
    pub fn ui_supported(&self) -> bool {
        self.format <= PACK_FORMAT
    }

    /// Gecerli arayuz girdileri (bilinmeyen bicimde bos)
    pub fn ui_entries(&self) -> HashMap<String, UiEntry> {
        if !self.ui_supported() {
            return HashMap::new();
        }
        self.ui
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), parse_ui_entry(v)?)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Esya simgesi girdileri: ad -> dosya
    pub fn item_entries(&self) -> HashMap<String, String> {
        if !self.ui_supported() {
            return HashMap::new();
        }
        self.items
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Paketteki goreli yolu paket klasorune baglar. Klasorun disina cikan
/// ("..", mutlak yol, surucu harfi) yollar reddedilir.
pub fn safe_join(dir: &Path, rel: &str) -> Option<PathBuf> {
    use std::path::Component;
    let rel_path = Path::new(rel);
    if rel.is_empty() || rel.contains(':') {
        return None;
    }
    let mut out = dir.to_path_buf();
    for c in rel_path.components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

/// PNG basligindan (IHDR) genislik ve yukseklik
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 24 || bytes[..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

/// Resim baytlarini cozmeden once kontrol eder: PNG mi, bos mu, boyu sinirda mi
pub fn check_image_bytes(bytes: &[u8], max_side: u32) -> Option<(u32, u32)> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let (w, h) = png_size(bytes)?;
    (w > 0 && h > 0 && w <= max_side && h <= max_side).then_some((w, h))
}

/// Paketten resim okur; eksik, bos, bozuk ya da fazla buyukse None
/// (cagiran bir sonraki kaynaga gecer).
pub fn load_image_capped(path: &Path, max_side: u32) -> Option<Image> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (w, h) = check_image_bytes(&bytes, max_side)?;
    let img = Image::from_file_with_format(&bytes, Some(ImageFormat::Png)).ok()?;
    (img.width as u32 == w && img.height as u32 == h).then_some(img)
}

#[derive(Clone)]
pub struct ResourcePack {
    pub folder: String,
    pub manifest: PackManifest,
}

pub fn resource_pack_dir() -> PathBuf {
    if crate::paths::launch_args().game_dir.is_some() || crate::paths::dev_dir().is_some() {
        return crate::paths::game_dir().join("ResourcePack");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside_exe = dir.join("ResourcePack");
            if beside_exe.is_dir() {
                return beside_exe;
            }
            if let Some(project_dir) = dir.parent() {
                let beside_project = project_dir.join("ResourcePack");
                if beside_project.is_dir() {
                    return beside_project;
                }
            }
            return beside_exe;
        }
    }
    PathBuf::from("ResourcePack")
}

pub fn scan_resource_packs() -> Vec<ResourcePack> {
    let root = resource_pack_dir();
    let _ = std::fs::create_dir_all(&root);
    let mut packs = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join("pack.json");
            if let Ok(data) = std::fs::read_to_string(&manifest_path) {
                if let Ok(manifest) = serde_json::from_str::<PackManifest>(&data) {
                    packs.push(ResourcePack {
                        folder: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        manifest,
                    });
                }
            }
        }
    }
    packs.sort_by(|a, b| {
        a.manifest
            .name
            .to_lowercase()
            .cmp(&b.manifest.name.to_lowercase())
    });
    packs
}

/// Kullanilacak paketin sirasi: ayarlardaki secim (`wanted`, klasor adi)
/// listede varsa o; yoksa (silinmis / pack.json bozuk) HER ZAMAN Default;
/// Default da yoksa ilk paket. Ayardaki secim DEGISTIRILMEZ (paket
/// duzelince geri gelsin): bunu sadece oyuncunun kendi secimi yazar.
pub fn pack_index(packs: &[ResourcePack], wanted: &str) -> usize {
    packs
        .iter()
        .position(|p| p.folder == wanted)
        .or_else(|| packs.iter().position(|p| p.folder == "Default"))
        .unwrap_or(0)
}

pub fn pack_signature(packs: &[ResourcePack]) -> String {
    packs
        .iter()
        .map(|p| {
            format!(
                "{}:{}:{}:{}",
                p.folder, p.manifest.name, p.manifest.version, p.manifest.description
            )
        })
        .collect::<Vec<_>>()
        .join("|")
}

pub fn block_key(id: u8) -> &'static str {
    match id {
        GRASS => "grass",
        STONE => "stone",
        DIRT => "dirt",
        SAND => "sand",
        WOOD => "wood",
        LEAVES => "leaves",
        LEAF_SPRIG => "leaf_sprig",
        SNOW => "snow",
        PLANKS => "planks",
        WATER => "water",
        COAL_ORE => "coal_ore",
        COAL_BLOCK => "coal_block",
        FURNACE => "furnace",
        BED => "bed",
        COBBLESTONE => "cobblestone",
        IRON_ORE => "iron_ore",
        CRAFTING_TABLE => "crafting_table",
        CHEST => "chest",
        GLASS => "glass",
        TORCH => "torch",
        // Kapinin acik / kapali hali ayni dokuyu kullanir
        DOOR | DOOR_OPEN => "door",
        // "door_top" olamaz: eski "<blok>_top" yuz dosyasi kuraliyla karisir
        DOOR_TOP | DOOR_TOP_OPEN => "door_upper",
        SHORT_GRASS => "short_grass",
        TALL_GRASS => "tall_grass",
        FARMLAND => "farmland",
        WHEAT_YOUNG..=WHEAT_RIPE => ["wheat_stage0", "wheat_stage1", "wheat_stage2", "wheat_stage3"][(id - WHEAT_YOUNG) as usize],
        _ => "",
    }
}

/// Dokusu verilmemis mod blogu icin 16x16 desen: rengin acik / koyu tonlari
pub fn generated_block_image(color: [f32; 3], id: u8, face: u8) -> Image {
    let mut img = Image::gen_image_color(16, 16, WHITE);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let h = crate::world::hash2(
                x as i32 + id as i32 * 17,
                y as i32 + face as i32 * 31,
                0x5EED,
            );
            let k = 0.82 + h * 0.3;
            // Kenarlar biraz koyu: blok siniri belli olsun
            let edge = if x == 0 || y == 0 || x == 15 || y == 15 { 0.85 } else { 1.0 };
            let c = Color::new(
                (color[0] * k * edge).min(1.0),
                (color[1] * k * edge).min(1.0),
                (color[2] * k * edge).min(1.0),
                1.0,
            );
            img.set_pixel(x, y, c);
        }
    }
    img
}

// ======================= BLOK DOKULARI =======================
/// Eski (format 1/2) ayri yuz dosyalarinin adlari: <ad>_top / _bottom / _side
const LEGACY_FACES: [&str; 3] = ["top", "bottom", "side"];

/// Eski yuz dosyasinin (0 ust, 1 alt, 2 yan) kapladigi dunya yonleri
fn legacy_dirs(face: usize) -> std::ops::Range<usize> {
    match face {
        0 => 0..1,
        1 => 1..2,
        _ => 2..DIR_COUNT,
    }
}

/// Bir kaynagin (paket ya da mod) bir blok icin dosyalari
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockFiles {
    /// Blogun tek dosyasi: acinim (3x4 hucre) ya da eski tek kare
    pub main: Option<PathBuf>,
    /// Eski usul ayri yuz dosyalari (ust, alt, yan); varsa `main`in o
    /// yuzlerinin yerine gecer
    pub legacy: [Option<PathBuf>; 3],
}

/// Paketteki dosyalar. Eski sira korunur: pack.json "<ad>_<yuz>" > pack.json
/// "<ad>" (varsa diskteki yuz dosyasina bakilmaz) > blocks/<dosya>_<yuz>.png >
/// blocks/<dosya>.png. `key` pack.json anahtari, `file_key` dosya adi
/// (mod bloklarinda "modid:blok" / "modid__blok").
fn pack_block_files(dir: &Path, manifest: Option<&PackManifest>, key: &str, file_key: &str) -> BlockFiles {
    let blocks = manifest.map(|m| &m.blocks);
    let listed = |k: &str| blocks.and_then(|b| b.get(k)).and_then(|v| safe_join(dir, v));
    let has_main = blocks.is_some_and(|b| b.contains_key(key));
    let disk = |name: String| {
        let p = dir.join("blocks").join(format!("{name}.png"));
        p.is_file().then_some(p)
    };
    BlockFiles {
        main: listed(key).or_else(|| disk(file_key.to_string())),
        legacy: LEGACY_FACES.map(|f| {
            listed(&format!("{key}_{f}"))
                .or_else(|| if has_main { None } else { disk(format!("{file_key}_{f}")) })
        }),
    }
}

/// Dosyalardan dunya yonlerindeki dokular (`DIR_COUNT` sirasi, bkz.
/// block_net). Okunamayan / anlasilamayan dosya ve bos acinim hucresi None
/// birakir: cagiran bir sonraki kaynaga gecer.
pub fn load_block_faces(files: &BlockFiles) -> [Option<Image>; DIR_COUNT] {
    let load = |p: &Option<PathBuf>| {
        p.as_ref()
            .and_then(|p| load_image_capped(p, MAX_BLOCK_SIDE))
            .and_then(|img| block_net::split_faces(&img))
    };
    let mut out = load(&files.main).unwrap_or_default();
    for (i, path) in files.legacy.iter().enumerate() {
        if let Some(mut faces) = load(path) {
            for dir in legacy_dirs(i) {
                if let Some(img) = faces[dir].take() {
                    out[dir] = Some(img);
                }
            }
        }
    }
    out
}

/// Exe'deki doku takiminin numarasi. Launcher guncellemede yalnizca exe'yi
/// indirir: diskteki Default daha eskiyse gomulu dokular onun yerine gecer.
const TEXTURE_SET: u32 = 2;

/// tools/doku/uret.py'nin urettigi dokular (ad, PNG)
const BUILTIN: &[(&str, &[u8])] = {
    macro_rules! pngs {
        ($($name:literal)*) => {
            &[$(($name, include_bytes!(concat!("../ResourcePack/Default/blocks/", $name, ".png")).as_slice())),*]
        };
    }
    pngs!(
        "grass" "grass_v1" "grass_v2" "grass_v3" "stone" "stone_v1" "stone_v2" "stone_v3"
        "dirt" "dirt_v1" "dirt_v2" "dirt_v3" "sand" "sand_v1" "sand_v2" "sand_v3"
        "snow" "snow_v1" "snow_v2" "snow_v3" "leaves" "leaves_v1" "leaves_v2" "leaves_v3"
        "wood" "wood_v1" "wood_v2" "wood_v3" "planks" "planks_v1" "planks_v2" "planks_v3"
        "cobblestone" "cobblestone_v1" "cobblestone_v2" "cobblestone_v3"
        "coal_ore" "coal_ore_v1" "coal_ore_v2" "coal_ore_v3" "iron_ore" "iron_ore_v1" "iron_ore_v2" "iron_ore_v3"
        "coal_block" "furnace" "bed" "crafting_table" "chest" "door" "door_upper" "farmland" "leaf_sprig"
        "short_grass" "tall_grass" "wheat_stage0" "wheat_stage1" "wheat_stage2" "wheat_stage3"
    )
};

fn builtin_faces(name: &str) -> [Option<Image>; DIR_COUNT] {
    BUILTIN
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, bytes)| Image::from_file_with_format(bytes, None).ok())
        .and_then(|img| block_net::split_faces(&img))
        .unwrap_or_default()
}

/// `VARIED` bir blogun ek dokulari: blocks/<ad>_v1.png .. _v3.png
fn load_variants(key: &str, load: impl Fn(&str) -> [Option<Image>; DIR_COUNT]) -> Vec<[Option<Image>; DIR_COUNT]> {
    (1..VARIANTS).map(|k| load(&format!("{key}_v{k}"))).collect()
}

/// Eksik yuzleri `from`dan doldurur
fn fill_missing(into: &mut [Option<Image>; DIR_COUNT], from: impl FnOnce() -> [Option<Image>; DIR_COUNT]) {
    if into.iter().all(|f| f.is_some()) {
        return;
    }
    for (slot, img) in into.iter_mut().zip(from()) {
        if slot.is_none() {
            *slot = img;
        }
    }
}

/// Mod blogunun kendi (mod.json) dosyalari
fn mod_block_files(def: &crate::mods::BlockDef) -> BlockFiles {
    BlockFiles { main: def.texture.clone(), legacy: def.face_textures.clone() }
}

/// Mod blogunun kendi dokusundan bir yuz (simge icin: ON yuz). Paketlerden
/// bagimsiz.
pub fn mod_block_face(def: &crate::mods::BlockDef, face: NetFace) -> Option<Image> {
    let dir = (0..DIR_COUNT).find(|&d| face_for_dir(d) == face)?;
    load_block_faces(&mod_block_files(def))[dir].take()
}

/// Yuklenen paket: blok yuzlerinin tek tek dokulari ((blok, dunya yonu) ->
/// doku; yerdeki esyalar, eldeki blok) ve chunk'larin cizildigi doku atlasi.
pub struct PackTextures {
    pub blocks: HashMap<(u8, u8), Texture2D>,
    pub atlas: BlockAtlas,
}

/// Yan yuzleri (on / arka / sol / sag) birbirinden farkli bloklar: koyulunca
/// ON yuzu koyana doner. Ayni yuzlu bloklar donmez (birlesik mesh bozulmasin).
static ORIENTED: std::sync::RwLock<Vec<u8>> = std::sync::RwLock::new(Vec::new());

/// Bu blok koyulunca oyuncuya donsun mu (etkin paketin dokularina gore)
/// Bu blogun yan yuzleri farkli mi (koyulunca donusu gorunur mu)
pub fn is_oriented(id: u8) -> bool {
    ORIENTED.read().is_ok_and(|v| v.contains(&id))
}

/// Yonlu bloklarin listesi (bir kez okunur, mesh hazirlarken)
pub fn oriented_blocks() -> Vec<u8> {
    ORIENTED.read().map(|v| v.clone()).unwrap_or_default()
}

/// Dort yan yuzun resmi ayni degilse blok yonludur
fn sides_differ(faces: &[Option<Image>; DIR_COUNT]) -> bool {
    let first = faces[2].as_ref().map(|i| &i.bytes);
    faces[3..6].iter().any(|f| f.as_ref().map(|i| &i.bytes) != first)
}

pub async fn load_pack_textures(pack: &ResourcePack) -> PackTextures {
    let root = resource_pack_dir();
    let default = root.join("Default");
    let default_manifest = read_manifest(&default);
    let selected = root.join(&pack.folder);
    let current = default_manifest.as_ref().is_some_and(|m| m.texture_set >= TEXTURE_SET);
    let from_default = |key: &str| {
        let disk = || load_block_faces(&pack_block_files(&default, default_manifest.as_ref(), key, key));
        let mut faces = if current { disk() } else { builtin_faces(key) };
        fill_missing(&mut faces, || if current { builtin_faces(key) } else { disk() });
        faces
    };
    let mut all_faces: Vec<(u8, [Option<Image>; DIR_COUNT])> = Vec::new();
    let mut variants: HashMap<u8, Vec<[Option<Image>; DIR_COUNT]>> = HashMap::new();
    for id in [
        GRASS, STONE, DIRT, SAND, WOOD, LEAVES, SNOW, PLANKS, WATER, COAL_ORE, COAL_BLOCK, FURNACE, BED,
        COBBLESTONE, IRON_ORE, CRAFTING_TABLE, CHEST, GLASS, TORCH, DOOR, DOOR_TOP, DOOR_OPEN, DOOR_TOP_OPEN,
        SHORT_GRASS, TALL_GRASS, FARMLAND, 28, 29, 30, WHEAT_RIPE, LEAF_SPRIG,
    ] {
        let key = block_key(id);
        // Paketin dosyasi eksik / bozuk / fazla buyukse o yuz Default'tan
        let from_pack = |key: &str| load_block_faces(&pack_block_files(&selected, Some(&pack.manifest), key, key));
        let own = pack.folder != "Default";
        let mut faces = if own { from_pack(key) } else { Default::default() };
        if VARIED.contains(&id) {
            // Paket blogu kendi cizdiyse varyantlar da yalniz ondan
            let drawn = faces.iter().any(|f| f.is_some());
            let more = if drawn { load_variants(key, from_pack) } else { load_variants(key, from_default) };
            if more.iter().flatten().any(|f| f.is_some()) {
                variants.insert(id, more);
            }
        }
        fill_missing(&mut faces, || from_default(key));
        all_faces.push((id, faces));
    }

    // ---- Mod bloklari: once secili paket (blocks/<modid>__<blok>.png ya da
    // pack.json'da "modid:blok"; eski usul _top/_bottom/_side da olur), sonra
    // modun kendi dokusu, o da yoksa renginden uretilen desenli doku.
    let reg = crate::mods::registry();
    for &id in reg.atlas_blocks() {
        let Some(def) = reg.block(id) else {
            continue;
        };
        let file_key = def.key.replace(':', "__");
        let mut faces = load_block_faces(&pack_block_files(&selected, Some(&pack.manifest), &def.key, &file_key));
        fill_missing(&mut faces, || load_block_faces(&mod_block_files(def)));
        for (dir, slot) in faces.iter_mut().enumerate() {
            if slot.is_none() {
                // Eski desenle ayni tohum: ust 0, alt 1, yanlar 2
                *slot = Some(generated_block_image(def.color, id, dir.min(2) as u8));
            }
        }
        all_faces.push((id, faces));
    }

    let oriented: Vec<u8> = all_faces.iter().filter(|(_, f)| sides_differ(f)).map(|(id, _)| *id).collect();
    if let Ok(mut o) = ORIENTED.write() {
        *o = oriented;
    }

    set_varied_blocks(&variants.keys().copied().collect::<Vec<u8>>());
    let open = |i: &Image| i.bytes.chunks_exact(4).any(|p| p[3] < 255);
    let holed = |(id, faces): &&(u8, [Option<Image>; DIR_COUNT])| {
        faces.iter().flatten().any(open) || variants.get(id).is_some_and(|v| v.iter().flatten().flatten().any(open))
    };
    set_holed_blocks(&all_faces.iter().filter(holed).map(|(id, _)| *id).collect::<Vec<u8>>());

    let mut textures = HashMap::new();
    let mut images = Vec::new();
    for (id, faces) in all_faces {
        // Ayni resimli yuzler ayni dokuyu paylasir (kup cizimi tek seferde gider)
        let mut made: Vec<(Vec<u8>, Texture2D)> = Vec::new();
        for (dir, image) in faces.into_iter().enumerate() {
            let Some(image) = image else {
                continue;
            };
            let tex = match made.iter().find(|(bytes, _)| *bytes == image.bytes) {
                Some((_, t)) => t.clone(),
                None => {
                    let tex = Texture2D::from_image(&image);
                    tex.set_filter(FilterMode::Nearest);
                    // Birlestirilmis (greedy) yuzeylerde doku gerilmesin, tekrar etsin
                    unsafe {
                        let gl = get_internal_gl();
                        gl.quad_context.texture_set_wrap(
                            tex.raw_miniquad_id(),
                            macroquad::miniquad::TextureWrap::Repeat,
                            macroquad::miniquad::TextureWrap::Repeat,
                        );
                    }
                    made.push((image.bytes.clone(), tex.clone()));
                    tex
                }
            };
            textures.insert((id, dir as u8), tex);
            let Some(slot) = atlas_slot((id, dir as u8)) else {
                continue;
            };
            // Eksik varyantin yerine blogun kendi dokusu
            let mut slots = vec![slot];
            if VARIED.contains(&id) {
                let mut more = variants.remove(&id).unwrap_or_else(|| vec![Default::default(); VARIANTS - 1]);
                for (k, faces) in more.iter_mut().enumerate() {
                    match faces[dir].take() {
                        Some(img) => images.push((vec![slot + 1 + k], img)),
                        None => slots.push(slot + 1 + k),
                    }
                }
                variants.insert(id, more);
            }
            images.push((slots, image));
        }
    }

    // Arayuz dokulari ve esya simgeleri (theme.rs'teki ortak kayda)
    crate::theme::set_skin(load_skin(pack, &root));

    PackTextures {
        blocks: textures,
        atlas: BlockAtlas::build(&images),
    }
}

// ======================= ARAYUZ DOKULARI =======================
/// Bir paketin arayuz kaynaklari: klasor ve pack.json girdileri
struct SkinSource {
    dir: PathBuf,
    ui: HashMap<String, UiEntry>,
    items: HashMap<String, String>,
    /// Bicimi bilinmiyorsa (yeni surum paketi) arayuzune hic bakilmaz
    enabled: bool,
}

impl SkinSource {
    fn new(dir: PathBuf, manifest: Option<&PackManifest>) -> Self {
        let (ui, items, enabled) = match manifest {
            Some(m) => (m.ui_entries(), m.item_entries(), m.ui_supported()),
            None => (HashMap::new(), HashMap::new(), true),
        };
        SkinSource { dir, ui, items, enabled }
    }

    /// Parcanin dosyasi: pack.json'daki girdi ya da ui/<anahtar>.png
    fn ui_path(&self, key: &str) -> Option<(PathBuf, Option<&UiEntry>)> {
        if !self.enabled {
            return None;
        }
        match self.ui.get(key) {
            Some(e) => Some((safe_join(&self.dir, &e.file)?, Some(e))),
            None => {
                let p = self.dir.join("ui").join(format!("{key}.png"));
                p.is_file().then_some((p, None))
            }
        }
    }

    /// Bu paket parcayi (gecerli olup olmadigina bakmadan) tanimliyor mu
    fn defines(&self, key: &str) -> bool {
        self.ui_path(key).is_some()
    }

    /// Parcayi okur ve dogrular. Gecersizse None.
    fn load_part(&self, spec: &crate::theme::PartSpec) -> Option<(Image, Option<[f32; 4]>, [f32; 4], f32)> {
        let (path, entry) = self.ui_path(spec.key)?;
        let max = if spec.image { MAX_IMAGE_SIDE } else { MAX_UI_SIDE };
        let img = load_image_capped(&path, max)?;
        let (w, h) = (img.width as f32, img.height as f32);
        let default_border = spec.border.map(|b| b.map(|v| v as f32));
        let border = entry.and_then(|e| e.border).or(default_border);
        // Gecersiz kenarlar: paketin verdigi olmuyorsa varsayilan denenir,
        // o da olmuyorsa parca reddedilir
        let border = match border {
            Some(b) if crate::theme::valid_border(w, h, b) => Some(b),
            Some(_) => match default_border {
                Some(d) if crate::theme::valid_border(w, h, d) => Some(d),
                _ => return None,
            },
            None => None,
        };
        let pad = entry
            .and_then(|e| e.pad)
            .unwrap_or(spec.pad.map(|v| v as f32));
        // Golge payi kenarin icinde kalmali; yoksa yok sayilir
        let pad = match border {
            Some(b) if (0..4).all(|i| pad[i] <= b[i]) => pad,
            _ => [0.0; 4],
        };
        let scale = entry.and_then(|e| e.scale).unwrap_or(1.0);
        Some((img, border, pad, scale))
    }

    /// Esya simgesi dosyalari: pack.json'dakiler + items/*.png (ad -> yol)
    fn item_paths(&self) -> Vec<(String, PathBuf)> {
        if !self.enabled {
            return Vec::new();
        }
        let mut out: Vec<(String, PathBuf)> = self
            .items
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), safe_join(&self.dir, v)?)))
            .collect();
        // Default'un simgeleri pack.json'da yazar: klasorunde eski surumlerden
        // kalan resimler voxel simgelerin yerine gecmesin
        let folder = (!self.dir.ends_with("Default")).then(|| std::fs::read_dir(self.dir.join("items")));
        if let Some(Ok(rd)) = folder {
            for e in rd.flatten().take(MAX_ITEM_FILES) {
                let p = e.path();
                let is_png = p
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("png"));
                if !is_png {
                    continue;
                }
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    let name = stem.to_ascii_lowercase();
                    if !out.iter().any(|(k, _)| *k == name) {
                        out.push((name, p));
                    }
                }
            }
        }
        out.truncate(MAX_ITEM_FILES);
        out
    }
}

fn read_manifest(dir: &Path) -> Option<PackManifest> {
    let data = std::fs::read_to_string(dir.join("pack.json")).ok()?;
    serde_json::from_str(&data).ok()
}

/// Bu anahtarin ust parcalarindan birini paket tanimliyor mu? O zaman eksik
/// alt parca Default'tan degil, paketin kendi ust parcasindan gelir (or.
/// sadece "button" boyayan paketin sekmeleri de onun dugmesini kullanir).
fn ancestor_defined(src: &SkinSource, spec: &crate::theme::PartSpec) -> bool {
    let mut parent = spec.parent;
    for _ in 0..6 {
        let Some(p) = parent else {
            return false;
        };
        if src.defines(p) {
            return true;
        }
        parent = crate::theme::part_spec(p).and_then(|s| s.parent);
    }
    false
}

/// Atlas yerlesimi: raflara dizer (1 px bosluklu). (konumlar, yukseklik)
pub fn pack_shelves(sizes: &[(u32, u32)], width: u32) -> (Vec<(u32, u32)>, u32) {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sizes[i].1));
    let mut pos = vec![(0, 0); sizes.len()];
    let (mut x, mut y, mut row_h) = (1u32, 1u32, 0u32);
    for i in order {
        let (w, h) = sizes[i];
        if x + w + 1 > width && x > 1 {
            x = 1;
            y += row_h + 1;
            row_h = 0;
        }
        pos[i] = (x, y);
        x += w + 1;
        row_h = row_h.max(h);
    }
    (pos, y + row_h + 1)
}

/// Resimleri tek atlas dokusunda toplar (arayuz tek dokudan cizilsin: daha az
/// draw call). Her resim icin (doku, kaynak dikdortgen).
fn build_atlas(images: &[Image]) -> Vec<(Texture2D, Rect)> {
    if images.is_empty() {
        return Vec::new();
    }
    let sizes: Vec<(u32, u32)> = images.iter().map(|i| (i.width as u32, i.height as u32)).collect();
    let widest = sizes.iter().map(|s| s.0).max().unwrap_or(1) + 2;
    let width = widest.max(512).next_power_of_two().min(4096);
    let (pos, height) = pack_shelves(&sizes, width);
    if height > 4096 {
        // Cok buyuk: her resim kendi dokusunda
        return images
            .iter()
            .map(|img| {
                let t = Texture2D::from_image(img);
                t.set_filter(FilterMode::Nearest);
                (t, Rect::new(0.0, 0.0, img.width as f32, img.height as f32))
            })
            .collect();
    }
    let mut atlas = Image::gen_image_color(width as u16, height as u16, Color::new(0.0, 0.0, 0.0, 0.0));
    let aw = width as usize;
    for (img, &(px, py)) in images.iter().zip(&pos) {
        let w = img.width as usize;
        for row in 0..img.height as usize {
            let src = &img.bytes[row * w * 4..(row + 1) * w * 4];
            let start = ((py as usize + row) * aw + px as usize) * 4;
            atlas.bytes[start..start + w * 4].copy_from_slice(src);
        }
    }
    let tex = Texture2D::from_image(&atlas);
    tex.set_filter(FilterMode::Nearest);
    images
        .iter()
        .zip(&pos)
        .map(|(img, &(px, py))| {
            (
                tex.clone(),
                Rect::new(px as f32, py as f32, img.width as f32, img.height as f32),
            )
        })
        .collect()
}

/// Secili paketin arayuz dokulari; her parca once secili paketten, yoksa
/// Default'tan. Ikisinde de yoksa kayitta olmaz ve oyun kodla cizer.
pub fn load_skin(pack: &ResourcePack, root: &Path) -> crate::theme::Skin {
    use crate::theme::{SkinPart, UI_PARTS};
    let default_dir = root.join("Default");
    let selected = SkinSource::new(root.join(&pack.folder), Some(&pack.manifest));
    let default = if pack.folder == "Default" {
        None
    } else {
        Some(SkinSource::new(default_dir.clone(), read_manifest(&default_dir).as_ref()))
    };

    // (anahtar, esya mi, olcu bilgisi) + resimler: atlas icin ayni sirada
    let mut metas: Vec<(String, bool, Option<[f32; 4]>, [f32; 4], f32)> = Vec::new();
    let mut images: Vec<Image> = Vec::new();
    let mut skin = crate::theme::Skin::default();

    for spec in UI_PARTS {
        let mut found = selected.load_part(spec);
        if found.is_none() && !ancestor_defined(&selected, spec) {
            found = default.as_ref().and_then(|d| d.load_part(spec));
        }
        let Some((img, border, pad, scale)) = found else {
            continue;
        };
        if spec.image {
            // Logo / arka plan: ayri doku, yumusak filtre
            let t = Texture2D::from_image(&img);
            t.set_filter(FilterMode::Linear);
            let src = Rect::new(0.0, 0.0, img.width as f32, img.height as f32);
            skin.parts.insert(
                spec.key.to_string(),
                SkinPart { tex: t, src, border: None, pad: [0.0; 4], scale },
            );
            continue;
        }
        metas.push((spec.key.to_string(), false, border, pad, scale));
        images.push(img);
    }

    let mut item_names: Vec<String> = Vec::new();
    for src in std::iter::once(&selected).chain(default.as_ref()) {
        for (name, path) in src.item_paths() {
            if item_names.contains(&name) {
                continue;
            }
            if let Some(img) = load_image_capped(&path, MAX_ITEM_SIDE) {
                item_names.push(name.clone());
                metas.push((name, true, None, [0.0; 4], 1.0));
                images.push(img);
            }
        }
    }

    for ((key, is_item, border, pad, scale), (tex, src)) in metas.into_iter().zip(build_atlas(&images)) {
        let part = SkinPart { tex, src, border, pad, scale };
        if is_item {
            skin.items.insert(key, part);
        } else {
            skin.parts.insert(key, part);
        }
    }
    skin
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Secili paket yoksa / bozuksa (listede yok) alfabetik ilk paket degil
    /// her zaman Default secilir
    #[test]
    fn missing_or_broken_pack_falls_back_to_default() {
        let pack = |folder: &str, name: &str| ResourcePack {
            folder: folder.to_string(),
            manifest: serde_json::from_str(&format!(r#"{{"name":"{}"}}"#, name)).unwrap(),
        };
        // scan_resource_packs ada gore siralar: "Aaa" Default'tan once
        let packs = vec![pack("Aaa", "Aaa"), pack("Default", "Default"), pack("Zeta", "Zeta")];
        assert_eq!(pack_index(&packs, "Zeta"), 2, "secim varsa o");
        assert_eq!(pack_index(&packs, "Silinmis"), 1, "yoksa Default");
        assert_eq!(pack_index(&packs, ""), 1);
        assert_eq!(pack_index(&packs[..1], "Silinmis"), 0, "Default da yoksa ilk paket");
        assert_eq!(pack_index(&[], "Default"), 0);
    }

    fn manifest(text: &str) -> Option<PackManifest> {
        serde_json::from_str(text).ok()
    }

    #[test]
    fn format_1_pack_still_loads() {
        let m = manifest(r#"{"name":"Eski","format":1,"blocks":{"grass":"blocks/grass.png"}}"#).unwrap();
        assert_eq!(m.format, 1);
        assert!(m.ui_supported());
        assert!(m.ui_entries().is_empty());
        assert_eq!(m.blocks["grass"], "blocks/grass.png");
        // format yazilmamis paket de olur
        let m = manifest(r#"{"name":"Formatsiz"}"#).unwrap();
        assert!(m.ui_supported() && m.ui_entries().is_empty() && m.item_entries().is_empty());
    }

    #[test]
    fn format_2_ui_entries_parse() {
        let m = manifest(
            r#"{"name":"Yeni","format":2,
                "ui":{"button":{"file":"ui/b.png","border":4},
                      "panel":{"file":"ui/p.png","border":[1,2,3,4],"pad":[0,0,1,1],"scale":2},
                      "heart_full":"ui/h.png"},
                "items":{"coal":"items/komur.png"}}"#,
        )
        .unwrap();
        let ui = m.ui_entries();
        assert_eq!(ui["button"].border, Some([4.0; 4]));
        assert_eq!(ui["panel"].border, Some([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(ui["panel"].pad, Some([0.0, 0.0, 1.0, 1.0]));
        assert_eq!(ui["panel"].scale, Some(2.0));
        assert_eq!(ui["heart_full"], UiEntry { file: "ui/h.png".into(), border: None, pad: None, scale: None });
        assert_eq!(m.item_entries()["coal"], "items/komur.png");
    }

    #[test]
    fn broken_ui_entries_fall_back_without_breaking_pack() {
        // Bozuk girdiler atlanir; paket ve bloklari yine okunur
        let m = manifest(
            r#"{"name":"Bozuk","format":2,"blocks":{"stone":"blocks/s.png"},
                "ui":{"button":{"border":4},"panel":42,"field":{"file":"ui/f.png","border":[1,2]},
                      "slot":{"file":"ui/s.png","border":-3,"scale":"buyuk"}},
                "items":["yanlis"]}"#,
        )
        .unwrap();
        let ui = m.ui_entries();
        assert!(!ui.contains_key("button") && !ui.contains_key("panel"));
        // Hatali kenar / olcek: dosya kalir, deger varsayilana birakilir
        assert_eq!(ui["field"].border, None);
        assert_eq!(ui["slot"].border, None);
        assert_eq!(ui["slot"].scale, None);
        assert!(m.item_entries().is_empty());
        assert_eq!(m.blocks.len(), 1);
        // "ui" hic nesne degil
        let m = manifest(r#"{"name":"X","format":2,"ui":"kirmizi"}"#).unwrap();
        assert!(m.ui_entries().is_empty());
        // Tamamen gecersiz JSON: paket listelenmez (cokmez)
        assert!(manifest(r#"{"name": "X", "ui": {"#).is_none());
    }

    #[test]
    fn unknown_future_format_ignores_ui_but_keeps_blocks() {
        let m = manifest(
            r#"{"name":"Gelecek","format":3,"blocks":{"dirt":"blocks/d.png"},
                "ui":{"button":"ui/b.png"},"items":{"coal":"items/c.png"}}"#,
        )
        .unwrap();
        assert!(!m.ui_supported());
        assert!(m.ui_entries().is_empty() && m.item_entries().is_empty());
        assert_eq!(m.blocks["dirt"], "blocks/d.png");
        let src = SkinSource::new(PathBuf::from("ResourcePack/Gelecek"), Some(&m));
        assert!(!src.defines("button") && src.item_paths().is_empty());
    }

    #[test]
    fn paths_cannot_leave_the_pack() {
        let dir = Path::new("ResourcePack").join("Paket");
        assert_eq!(safe_join(&dir, "ui/button.png"), Some(dir.join("ui").join("button.png")));
        assert_eq!(safe_join(&dir, "./ui/a.png"), Some(dir.join("ui").join("a.png")));
        for bad in ["../Default/ui/button.png", "ui/../../x.png", "/etc/passwd", "C:\\Windows\\x.png", "C:x.png", "\\\\server\\x.png", ""] {
            assert_eq!(safe_join(&dir, bad), None, "{bad}");
        }
    }

    fn png_header(w: u32, h: u32) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        b
    }

    #[test]
    fn image_caps_reject_bad_files() {
        assert_eq!(check_image_bytes(&png_header(16, 20), MAX_UI_SIDE), Some((16, 20)));
        // Bos dosya, PNG olmayan dosya, kirpik baslik
        assert_eq!(check_image_bytes(&[], MAX_UI_SIDE), None);
        assert_eq!(check_image_bytes(b"GIF89a.................", MAX_UI_SIDE), None);
        assert_eq!(check_image_bytes(&png_header(16, 16)[..20], MAX_UI_SIDE), None);
        // Dev boyut (bellek bombasi) ve sifir boy
        assert_eq!(check_image_bytes(&png_header(100_000, 100_000), MAX_BLOCK_SIDE), None);
        assert_eq!(check_image_bytes(&png_header(513, 16), MAX_UI_SIDE), None);
        assert_eq!(check_image_bytes(&png_header(300, 300), MAX_ITEM_SIDE), None);
        assert_eq!(check_image_bytes(&png_header(0, 16), MAX_UI_SIDE), None);
        // Cok buyuk dosya
        let mut big = png_header(16, 16);
        big.resize(MAX_FILE_BYTES as usize + 1, 0);
        assert_eq!(check_image_bytes(&big, MAX_UI_SIDE), None);
    }

    #[test]
    fn broken_files_on_disk_fall_back() {
        let dir = std::env::temp_dir().join(format!("newdawn_pack_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("bos.png");
        std::fs::write(&empty, b"").unwrap();
        let junk = dir.join("cop.png");
        std::fs::write(&junk, png_header(8, 8)).unwrap(); // baslik var, veri yok
        assert!(load_image_capped(&empty, MAX_UI_SIDE).is_none());
        assert!(load_image_capped(&junk, MAX_UI_SIDE).is_none());
        assert!(load_image_capped(&dir.join("yok.png"), MAX_UI_SIDE).is_none());
        // Gercek, kucuk bir PNG okunur
        let ok = dir.join("ok.png");
        let mut img = Image::gen_image_color(4, 3, RED);
        img.set_pixel(0, 0, BLUE);
        img.export_png(&ok.to_string_lossy());
        let back = load_image_capped(&ok, MAX_UI_SIDE).expect("png");
        assert_eq!((back.width, back.height), (4, 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shelf_packing_never_overlaps() {
        let sizes = [(16, 20), (56, 56), (6, 6), (48, 48), (110, 30), (22, 22), (512, 8)];
        let (pos, h) = pack_shelves(&sizes, 512 + 2);
        for i in 0..sizes.len() {
            let (x, y) = pos[i];
            assert!(x + sizes[i].0 <= 514 && y + sizes[i].1 <= h);
            for j in i + 1..sizes.len() {
                let (x2, y2) = pos[j];
                let apart = x + sizes[i].0 <= x2 || x2 + sizes[j].0 <= x || y + sizes[i].1 <= y2 || y2 + sizes[j].1 <= y;
                assert!(apart, "{i} {j}");
            }
        }
    }

    // ---------------- Blok dokulari: acinim + eski bicimler ----------------

    fn solid(n: u16, c: Color) -> Image {
        Image::gen_image_color(n, n, c)
    }

    /// (1, 1) pikseli (RGBA bayt)
    fn color_of(img: &Option<Image>) -> Option<[u8; 4]> {
        let i = img.as_ref()?;
        let o = (i.width as usize + 1) * 4;
        i.bytes[o..o + 4].try_into().ok()
    }

    /// Rengin resimde saklandigi hali
    fn rgba(c: Color) -> Option<[u8; 4]> {
        color_of(&Some(solid(2, c)))
    }

    #[test]
    fn block_files_resolve_nets_and_legacy_formats() {
        use block_net::tests::colored_net;
        let dir = std::env::temp_dir().join(format!("newdawn_blocknet_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let blocks = dir.join("blocks");
        std::fs::create_dir_all(&blocks).unwrap();
        let save = |name: &str, img: &Image| block_net::tests::save_png(img, &blocks.join(name));
        save("tek.png", &solid(16, RED));
        // Eski firin: ana dosya + yan dosyasi
        save("eski.png", &solid(16, GRAY));
        save("eski_side.png", &solid(16, ORANGE));
        // Yeni acinim (32 piksel hucre, 64x128'lik saydam tuvalde)
        save("acinim.png", &colored_net(32, 128, 128));
        // pack.json'da ana dosya yaziliysa diskteki _side dosyasina bakilmaz (eski sira)
        save("liste_ana.png", &solid(16, BLUE));
        save("liste_side.png", &solid(16, GREEN));
        // Bozuk: kare degil, acinim degil
        save("bozuk.png", &solid(16, RED).sub_image(Rect::new(0.0, 0.0, 16.0, 10.0)));
        let m = manifest(
            r#"{"name":"T","blocks":{"liste":"blocks/liste_ana.png","kacak":"../disari.png"}}"#,
        )
        .unwrap();
        let faces = |key: &str| load_block_faces(&pack_block_files(&dir, Some(&m), key, key));

        let tek = faces("tek");
        assert!(tek.iter().all(|f| color_of(f) == rgba(RED)));

        let eski = faces("eski");
        assert_eq!(color_of(&eski[0]), rgba(GRAY));
        assert_eq!(color_of(&eski[1]), rgba(GRAY));
        assert!((2..6).all(|d| color_of(&eski[d]) == rgba(ORANGE)));

        let net = faces("acinim");
        for (d, f) in net.iter().enumerate() {
            let tile = f.as_ref().unwrap();
            assert_eq!((tile.width, tile.height), (32, 32));
            let want = block_net::tests::face_color(face_for_dir(d));
            let c = tile.get_pixel(30, if d == 1 { 1 } else { 30 });
            assert_eq!([c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8), [want[0], want[1], want[2]], "yon {d}");
        }

        let liste = faces("liste");
        assert!(liste.iter().all(|f| color_of(f) == rgba(BLUE)));
        // Paketin disina cikan yol yok sayilir; dosya yoksa hicbir yuz yok
        assert!(faces("kacak").iter().all(|f| f.is_none()));
        assert!(faces("bozuk").iter().all(|f| f.is_none()));
        assert!(faces("yok").iter().all(|f| f.is_none()));

        // Bos hucreler bir sonraki kaynaktan (Default) dolar
        let mut partial = colored_net(8, 24, 32);
        for y in 8..16 {
            for x in 16..24 {
                partial.set_pixel(x, y, Color::new(0.0, 0.0, 0.0, 0.0));
            }
        }
        save("yarim.png", &partial);
        let mut got = faces("yarim");
        assert!(got[2].is_none() && got[4].is_some());
        fill_missing(&mut got, || faces("tek"));
        assert_eq!(color_of(&got[2]), rgba(RED));
        assert_ne!(color_of(&got[4]), rgba(RED));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Default paketinin her blogu tek dosyalik acinim; firinin dort yani
    /// atesli on yuz (bloklarin yonu yok: hangi yandan bakilsa ates gorunur,
    /// eskisiyle ayni), ustu ve alti ayni.
    #[test]
    fn default_pack_blocks_are_single_file_nets() {
        // Paketin listeledigi her oyun blogu tek dosyalik acinim; firin ve
        // yatagin on yuzu farkli (koyulunca koyana doner)
        let default = Path::new("ResourcePack").join("Default");
        let m = read_manifest(&default).expect("Default/pack.json");
        let all = [
            GRASS, STONE, DIRT, SAND, WOOD, LEAVES, SNOW, PLANKS, WATER, COAL_ORE, COAL_BLOCK, FURNACE, BED,
            COBBLESTONE, IRON_ORE, CRAFTING_TABLE, CHEST, GLASS, DOOR, DOOR_TOP,
            SHORT_GRASS, TALL_GRASS, FARMLAND, 28, 29, 30, WHEAT_RIPE,
        ];
        let listed: Vec<u8> = all.into_iter().filter(|&id| m.blocks.contains_key(block_key(id))).collect();
        assert!([FURNACE, BED, COBBLESTONE, IRON_ORE, CRAFTING_TABLE, CHEST, GLASS, DOOR, DOOR_TOP].iter().all(|b| listed.contains(b)));
        let oriented = [FURNACE, BED, CRAFTING_TABLE, CHEST, DOOR, DOOR_TOP];
        for id in listed {
            let key = block_key(id);
            let files = pack_block_files(&default, Some(&m), key, key);
            assert!(files.legacy.iter().all(|f| f.is_none()), "{key}: eski yuz dosyasi kalmamali");
            let img = load_image_capped(files.main.as_ref().expect(key), MAX_BLOCK_SIDE).unwrap();
            // Acinim ya da tek kare (alti yuz ayni) olabilir
            assert!(block_net::detect_layout(&img).is_some(), "{key}");
            let faces = load_block_faces(&files);
            assert!(faces.iter().all(|f| f.is_some()), "{key}");
            assert_eq!(sides_differ(&faces), oriented.contains(&id), "{key}: yonlu mu");
        }
    }

    #[test]
    fn textures_are_built_in() {
        for id in (SHORT_GRASS..=WHEAT_RIPE).chain([LEAF_SPRIG]).chain(VARIED) {
            assert!(builtin_faces(block_key(id)).iter().all(|f| f.is_some()), "{id}");
        }
        for id in VARIED {
            assert!(load_variants(block_key(id), builtin_faces).iter().flatten().all(|f| f.is_some()), "{id}");
        }
        assert!(builtin_faces("glass").iter().all(|f| f.is_none()));
        let m = read_manifest(&Path::new("ResourcePack").join("Default")).unwrap();
        assert_eq!(m.texture_set, TEXTURE_SET);
    }

    /// Default/blocks'taki eski dosyalari (tek kare + <ad>_side ...) blok
    /// basina tek acinima cevirir; gorunum birebir ayni kalir (dunya
    /// yonlerindeki dokular degismez). Ayni dosyalarla tekrar calistirmak
    /// zararsizdir. Sonra eski _top/_bottom/_side dosyalari silinir.
    /// cargo test --bin new_dawn make_default_block_nets -- --ignored
    #[test]
    #[ignore]
    fn make_default_block_nets() {
        let default = Path::new("ResourcePack").join("Default");
        let m = read_manifest(&default);
        for id in [GRASS, STONE, DIRT, SAND, WOOD, LEAVES, SNOW, PLANKS, WATER, COAL_ORE, COAL_BLOCK, FURNACE] {
            let key = block_key(id);
            let files = pack_block_files(&default, m.as_ref(), key, key);
            let before = load_block_faces(&files);
            let net = block_net::compose_net(&before).expect(key);
            let out = default.join("blocks").join(format!("{key}.png"));
            block_net::tests::save_png(&net, &out);
            let after = load_block_faces(&BlockFiles { main: Some(out), legacy: Default::default() });
            for d in 0..DIR_COUNT {
                assert_eq!(after[d].as_ref().map(|i| &i.bytes), before[d].as_ref().map(|i| &i.bytes), "{key} {d}");
            }
            for f in LEGACY_FACES {
                let _ = std::fs::remove_file(default.join("blocks").join(format!("{key}_{f}.png")));
            }
        }
    }
}
