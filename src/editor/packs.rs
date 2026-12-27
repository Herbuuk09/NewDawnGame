//! Editorun paket islemleri: paket listesi, yeni paket / kopya, blok
//! dokusunu okuma (oyunun yukleyicisiyle ayni sira) ve kaydetme.
//!
//! Duz resimler (esya simgeleri items/<ad>.png, arayuz parcalari
//! ui/<anahtar>.png) ve paket bilgisi (pack.json name / author / ...) de
//! burada okunur ve yazilir.
//!
//! Yazma kurallari: sadece ResourcePack/<paket>/ icine yazilir (pack.json,
//! blocks/, items/, ui/); Default paketi salt okunurdur; dosyalar once gecici
//! adla yazilip sonra yerine konur (yarim dosya kalmaz). pack.json'daki
//! bilinmeyen alanlar ve arayuz girdilerinin 9 dilim bilgisi (border / pad /
//! scale) korunur.
use super::canvas::{NetCanvas, MAX_CELL};
use super::png;
use crate::resource_packs::{
    block_key, block_net, generated_block_image, load_block_faces, load_image_capped, mod_block_face, parse_ui_entry,
    safe_join, BlockFiles, PackManifest, UiEntry, DIR_COUNT,
};
use crate::{
    BED, COAL, COAL_BLOCK, COAL_ORE, COOKED_BEEF, DIRT, FURNACE, GRASS, LEAVES, PLANKS, RAW_BEEF, SAND, SNOW, STONE,
    WATER, WOOD, WOODEN_AXE, WOODEN_PICKAXE, WOODEN_SHOVEL,
};
use std::path::{Path, PathBuf};

pub const DEFAULT_PACK: &str = "Default";
/// Paketteki bir dosyanin en buyuk boyu (yukleyicinin siniri)
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
/// Blok resminin en buyuk kenari (yukleyicinin siniri)
const MAX_BLOCK_SIDE: u32 = 1024;
/// Kopyalanan pakette en fazla bu kadar dosya / bayt
const COPY_MAX_FILES: usize = 4096;
const COPY_MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Klasor adinin en fazla uzunlugu
const FOLDER_MAX: usize = 32;
/// Duz resimlerin en buyuk kenari (yukleyicinin sinirlari)
const MAX_ITEM_SIDE: u32 = 256;
const MAX_UI_SIDE: u32 = 512;

/// Oyunun bloklari (dokusu olanlar), resource_packs ile ayni sira
pub const VANILLA_BLOCKS: [u8; 28] = [
    GRASS, STONE, DIRT, SAND, WOOD, LEAVES, SNOW, PLANKS, WATER, COAL_ORE, COAL_BLOCK, FURNACE, BED,
    crate::COBBLESTONE, crate::IRON_ORE, crate::CRAFTING_TABLE, crate::CHEST, crate::GLASS, crate::TORCH,
    crate::DOOR, crate::DOOR_TOP, crate::SHORT_GRASS, crate::TALL_GRASS, crate::FARMLAND, 28, 29, 30, crate::WHEAT_RIPE,
];

#[derive(Clone, Debug, PartialEq)]
pub struct PackEntry {
    pub folder: String,
    pub name: String,
}

impl PackEntry {
    /// Default oyunla gelir: editor onu degistirmez (kopyasi duzenlenir)
    pub fn read_only(&self) -> bool {
        is_locked(&self.folder)
    }
}

/// Default paketi yazmaya izin var mi? Sadece NewDawn Engine acar (oyun ici
/// editorde Default salt okunurdur; kopyasi duzenlenir).
static ALLOW_DEFAULT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_allow_default(on: bool) {
    ALLOW_DEFAULT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Bu paket yazmaya kapali mi (Default ve engine disi)
pub fn is_locked(folder: &str) -> bool {
    is_default(folder) && !ALLOW_DEFAULT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Windows klasor adlarinda buyuk / kucuk harf ayrimi yok
pub fn is_default(folder: &str) -> bool {
    folder.eq_ignore_ascii_case(DEFAULT_PACK)
}

pub fn list_packs() -> Vec<PackEntry> {
    crate::resource_packs::scan_resource_packs()
        .into_iter()
        .map(|p| PackEntry { folder: p.folder, name: p.manifest.name })
        .collect()
}

/// Duzenlenebilen blok: pack.json anahtari, dosya adi ve gorunen ad
#[derive(Clone, Debug, PartialEq)]
pub struct BlockRef {
    pub id: u8,
    /// pack.json "blocks" anahtari ("grass", mod: "modid:blok")
    pub key: String,
    /// blocks/<file_key>.png ("grass", mod: "modid__blok")
    pub file_key: String,
    pub name: String,
}

impl BlockRef {
    pub fn is_vanilla(&self) -> bool {
        !block_key(self.id).is_empty()
    }
}

pub fn vanilla_block(id: u8) -> BlockRef {
    let key = block_key(id).to_string();
    let name = if id == WATER { "Su" } else { crate::blocks::block_name(id) };
    BlockRef { id, file_key: key.clone(), key, name: name.to_string() }
}

/// Oyunun ve yuklu modlarin bloklari
pub fn block_list() -> Vec<BlockRef> {
    let mut out: Vec<BlockRef> = VANILLA_BLOCKS.iter().map(|&id| vanilla_block(id)).collect();
    let reg = crate::mods::registry();
    for &id in reg.atlas_blocks() {
        if let Some(def) = reg.block(id) {
            out.push(BlockRef {
                id,
                key: def.key.clone(),
                file_key: def.key.replace(':', "__"),
                name: def.name.clone(),
            });
        }
    }
    out
}

fn read_manifest(dir: &Path) -> Option<PackManifest> {
    let data = std::fs::read_to_string(dir.join("pack.json")).ok()?;
    serde_json::from_str(&data).ok()
}

/// Paketteki dosyalar; oyunun sirasiyla (resource_packs::pack_block_files):
/// pack.json "<ad>_<yuz>" > pack.json "<ad>" (varsa diskteki yuz dosyasina
/// bakilmaz) > blocks/<dosya>_<yuz>.png > blocks/<dosya>.png
fn pack_files(dir: &Path, manifest: Option<&PackManifest>, key: &str, file_key: &str) -> BlockFiles {
    let blocks = manifest.map(|m| &m.blocks);
    let listed = |k: &str| blocks.and_then(|b| b.get(k)).and_then(|v| safe_join(dir, v));
    let has_main = blocks.is_some_and(|b| b.contains_key(key));
    let disk = |name: String| {
        let p = dir.join("blocks").join(format!("{name}.png"));
        p.is_file().then_some(p)
    };
    BlockFiles {
        main: listed(key).or_else(|| disk(file_key.to_string())),
        legacy: ["top", "bottom", "side"].map(|f| {
            listed(&format!("{key}_{f}")).or_else(|| if has_main { None } else { disk(format!("{file_key}_{f}")) })
        }),
    }
}

/// Okunan blok
pub struct LoadedBlock {
    pub canvas: NetCanvas,
    /// Paketin bu blok icin kendi dosyasi var mi (yoksa her sey Default'tan)
    pub own: bool,
}

/// Blogun paketteki dokusu, oyunda gorundugu gibi: eksik yuzler Default'tan
/// (mod blogunda modun kendi dokusundan, o da yoksa renginden uretilen
/// desenden). Hucre boyu paketin kendi acinimininki; yoksa `n`.
pub fn load_block(root: &Path, folder: &str, block: &BlockRef, n: u32) -> LoadedBlock {
    let dir = root.join(folder);
    let manifest = read_manifest(&dir);
    let files = pack_files(&dir, manifest.as_ref(), &block.key, &block.file_key);
    let own_cell = files
        .main
        .as_ref()
        .and_then(|p| load_image_capped(p, MAX_BLOCK_SIDE))
        .and_then(|img| match block_net::detect_layout(&img)? {
            block_net::Layout::Net { cell } => Some(cell),
            block_net::Layout::Square => Some(img.width as u32),
        })
        .filter(|c| (1..=MAX_CELL).contains(c));
    let mut faces = load_block_faces(&files);
    let own = faces.iter().any(|f| f.is_some());
    let fill = |faces: &mut [Option<macroquad::prelude::Image>; DIR_COUNT], from: [Option<macroquad::prelude::Image>; DIR_COUNT]| {
        for (slot, img) in faces.iter_mut().zip(from) {
            if slot.is_none() {
                *slot = img;
            }
        }
    };
    if faces.iter().any(|f| f.is_none()) {
        if block.is_vanilla() {
            if !is_default(folder) {
                let d = root.join(DEFAULT_PACK);
                let dm = read_manifest(&d);
                fill(&mut faces, load_block_faces(&pack_files(&d, dm.as_ref(), &block.key, &block.file_key)));
            }
        } else if let Some(def) = crate::mods::block_def(block.id) {
            fill(&mut faces, load_block_faces(&BlockFiles { main: def.texture.clone(), legacy: def.face_textures.clone() }));
            for (dir, slot) in faces.iter_mut().enumerate() {
                if slot.is_none() {
                    *slot = Some(generated_block_image(def.color, block.id, dir.min(2) as u8));
                }
            }
        }
    }
    let n = own_cell.unwrap_or(n);
    LoadedBlock { canvas: NetCanvas::from_dir_tiles(&faces, n), own }
}

/// Paketteki ilk acinimin hucre boyu (yeni bloklar ayni boyda acilsin)
pub fn pack_cell_size(root: &Path, folder: &str) -> Option<u32> {
    let rd = std::fs::read_dir(root.join(folder).join("blocks")).ok()?;
    let mut names: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .take(256)
        .collect();
    names.sort();
    names.iter().find_map(|p| {
        let img = load_image_capped(p, MAX_BLOCK_SIDE)?;
        match block_net::detect_layout(&img)? {
            block_net::Layout::Net { cell } if (1..=MAX_CELL).contains(&cell) => Some(cell),
            _ => None,
        }
    })
}

/// Gorunen paket adindan ASCII klasor adi ("Güneşli Paket" -> "Gunesli_Paket")
pub fn folder_name(display: &str) -> String {
    let s: String = display
        .trim()
        .chars()
        .map(|c| if c == ' ' { '_' } else { crate::saves::ascii_fold(c) })
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(FOLDER_MAX)
        .collect();
    if s.is_empty() {
        "paket".to_string()
    } else if is_reserved_name(&s) {
        // Windows aygit adlari (CON, NUL, COM1...) klasor olarak acilip
        // silinemez: ek alir
        format!("{s}_paket")
    } else {
        s
    }
}

/// Windows'un ayirdigi aygit adi mi (buyuk / kucuk harf fark etmez; "con.txt"
/// gibi uzantili hali de)
pub fn is_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
}

/// Var olan hicbir klasorun (ve Default'un) uzerine yazmayan klasor adi
pub fn unique_folder(root: &Path, display: &str) -> String {
    let base = folder_name(display);
    let free = |f: &str| !is_default(f) && !root.join(f).exists();
    if free(&base) {
        return base;
    }
    (2..10_000)
        .map(|n| format!("{base}_{n}"))
        .find(|f| free(f))
        .unwrap_or_else(|| format!("{base}_{}", std::process::id()))
}

/// Klasor adi paket kokunun tam bir alt klasoru mu (ayirici, "..", surucu yok)
pub fn is_safe_folder(folder: &str) -> bool {
    !folder.is_empty()
        && folder != "."
        && folder != ".."
        && !folder.contains(['/', '\\', ':'])
        && folder.chars().all(|c| !c.is_control())
}

/// Gecici dosyaya yazip yerine koyar
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    crate::paths::write_atomic(path, bytes).map_err(|e| e.to_string())
}

fn manifest_text(v: &serde_json::Value) -> Result<String, String> {
    serde_json::to_string_pretty(v).map_err(|e| e.to_string())
}

/// Bos yeni paket (format 2). Eksik her doku oyunda Default'tan gelir.
/// Doner: klasor adi
pub fn create_pack(root: &Path, display: &str) -> Result<String, String> {
    let name = display.trim();
    if name.is_empty() {
        return Err("Paket adı boş olamaz".into());
    }
    let folder = unique_folder(root, name);
    let dir = root.join(&folder);
    std::fs::create_dir_all(dir.join("blocks")).map_err(|e| e.to_string())?;
    let manifest = serde_json::json!({
        "name": name,
        "description": "",
        "version": "1.0",
        "author": "",
        "format": crate::resource_packs::PACK_FORMAT,
        "blocks": {},
    });
    write_atomic(&dir.join("pack.json"), manifest_text(&manifest)?.as_bytes())?;
    Ok(folder)
}

fn copy_dir(from: &Path, to: &Path, files: &mut usize, bytes: &mut u64) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let Ok(kind) = e.file_type() else {
            continue;
        };
        let src = e.path();
        let dst = to.join(e.file_name());
        if kind.is_dir() {
            copy_dir(&src, &dst, files, bytes)?;
        } else if kind.is_file() {
            *files += 1;
            *bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            if *files > COPY_MAX_FILES || *bytes > COPY_MAX_BYTES {
                return Err("Paket kopyalanamayacak kadar büyük".into());
            }
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
        // Kisayol / baglanti kopyalanmaz
    }
    Ok(())
}

/// Paketin kopyasi yeni adla. Default'un kopyasi bos pakettir (her sey zaten
/// Default'tan gelir); baska paketin butun dosyalari kopyalanir.
pub fn copy_pack(root: &Path, from: &str, display: &str) -> Result<String, String> {
    if is_default(from) || !is_safe_folder(from) || !root.join(from).join("pack.json").is_file() {
        return create_pack(root, display);
    }
    let name = display.trim();
    if name.is_empty() {
        return Err("Paket adı boş olamaz".into());
    }
    let folder = unique_folder(root, name);
    let dir = root.join(&folder);
    let (mut files, mut bytes) = (0, 0);
    if let Err(e) = copy_dir(&root.join(from), &dir, &mut files, &mut bytes) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    let text = std::fs::read_to_string(dir.join("pack.json")).unwrap_or_default();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({}));
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v["name"] = serde_json::json!(name);
    write_atomic(&dir.join("pack.json"), manifest_text(&v)?.as_bytes())?;
    Ok(folder)
}

/// Dosya adinda kullanilabilen anahtar mi (ASCII harf / rakam / _ / -)
fn safe_file_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 96 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Blogu pakete yazar: blocks/<dosya>.png (tam 3N x 4N acinim, bos hucreler
/// saydam) ve pack.json "blocks" girdisi (eski usul ayri yuz girdileri
/// silinir: yeni dosya her yuzu tasir). Doner: yazilan dosya.
pub fn save_block(root: &Path, folder: &str, block: &BlockRef, canvas: &NetCanvas) -> Result<PathBuf, String> {
    if is_locked(folder) {
        return Err("Default paketi değiştirilemez".into());
    }
    if !is_safe_folder(folder) || !safe_file_key(&block.file_key) {
        return Err("Geçersiz paket ya da blok adı".into());
    }
    let dir = root.join(folder);
    let manifest_path = dir.join("pack.json");
    let text = std::fs::read_to_string(&manifest_path).map_err(|_| "pack.json okunamadı".to_string())?;
    let mut manifest: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "pack.json bozuk".to_string())?;
    if !manifest.is_object() {
        return Err("pack.json bozuk".into());
    }
    if canvas.width() > MAX_BLOCK_SIDE || canvas.height() > MAX_BLOCK_SIDE {
        return Err("Resim çok büyük".into());
    }
    let rel = format!("blocks/{}.png", block.file_key);
    let path = safe_join(&dir, &rel).ok_or_else(|| "Geçersiz dosya yolu".to_string())?;
    let bytes = png::encode_rgba(canvas.width(), canvas.height(), &canvas.px).ok_or_else(|| "Resim yazılamadı".to_string())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("Dosya çok büyük (en fazla 4 MB)".into());
    }
    std::fs::create_dir_all(dir.join("blocks")).map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes)?;

    let obj = manifest.as_object_mut().ok_or_else(|| "pack.json bozuk".to_string())?;
    if !obj.get("blocks").is_some_and(|b| b.is_object()) {
        obj.insert("blocks".into(), serde_json::json!({}));
    }
    if let Some(blocks) = obj.get_mut("blocks").and_then(|b| b.as_object_mut()) {
        for f in ["top", "bottom", "side"] {
            blocks.remove(&format!("{}_{f}", block.key));
        }
        blocks.insert(block.key.clone(), serde_json::json!(rel));
    }
    obj.entry("format").or_insert(serde_json::json!(crate::resource_packs::PACK_FORMAT));
    write_atomic(&manifest_path, manifest_text(&manifest)?.as_bytes())?;
    Ok(path)
}

// ======================= DUZ RESIMLER =======================

/// Duz resmin turu
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatKind {
    /// Envanter / hizli erisim simgesi: items/<ad>.png
    Item,
    /// Arayuz parcasi: ui/<anahtar>.png
    Ui,
}

/// Duzenlenebilen duz resim
#[derive(Clone, Debug, PartialEq)]
pub struct FlatRef {
    pub kind: FlatKind,
    /// items/ ya da ui/ altindaki dosya adi ve pack.json anahtari
    pub key: String,
    /// Gorunen (Turkce) ad
    pub name: String,
    /// Hicbir pakette yoksa bos resmin boyu
    pub size: (u32, u32),
    /// Mod blok / esyasi (kendi dokusu yedek olur)
    pub mod_id: Option<u8>,
}

impl FlatRef {
    fn dir(&self) -> &'static str {
        match self.kind {
            FlatKind::Item => "items",
            FlatKind::Ui => "ui",
        }
    }

    pub fn max_side(&self) -> u32 {
        match self.kind {
            FlatKind::Item => MAX_ITEM_SIDE,
            FlatKind::Ui => MAX_UI_SIDE,
        }
    }

    /// Paketteki goreli dosya yolu
    pub fn rel_path(&self) -> String {
        format!("{}/{}.png", self.dir(), self.key)
    }
}

/// Oyunun kendi esyalari (blok olmayan)
const VANILLA_ITEMS: [u8; 21] = [
    COAL,
    crate::STICK,
    crate::IRON_INGOT,
    WOODEN_PICKAXE,
    WOODEN_AXE,
    WOODEN_SHOVEL,
    crate::STONE_PICKAXE,
    crate::STONE_AXE,
    crate::STONE_SHOVEL,
    crate::IRON_PICKAXE,
    crate::IRON_AXE,
    crate::IRON_SHOVEL,
    RAW_BEEF,
    COOKED_BEEF,
    crate::RAW_MUTTON,
    crate::COOKED_MUTTON,
    crate::SEEDS,
    crate::WHEAT,
    crate::WOODEN_HOE,
    crate::STONE_HOE,
    crate::IRON_HOE,
];

/// Esya simgesinin dosya adi (ui::icons::item_icon_name ile ayni kural)
fn item_file_key(id: u8) -> Option<String> {
    match id {
        COAL => return Some("coal".into()),
        WOODEN_PICKAXE => return Some("wooden_pickaxe".into()),
        WOODEN_AXE => return Some("wooden_axe".into()),
        WOODEN_SHOVEL => return Some("wooden_shovel".into()),
        RAW_BEEF => return Some("raw_meat".into()),
        _ if crate::mods::VANILLA_NAMES.iter().any(|(_, v)| *v == id) && id >= 100 => {
            return crate::mods::VANILLA_NAMES.iter().find(|(_, v)| *v == id).map(|(n, _)| n.to_string());
        }
        COOKED_BEEF => return Some("cooked_meat".into()),
        _ => {}
    }
    let vanilla = block_key(id);
    if !vanilla.is_empty() {
        return Some(vanilla.into());
    }
    crate::mods::block_def(id)
        .map(|b| b.key.as_str())
        .or_else(|| crate::mods::item_def(id).map(|i| i.key.as_str()))
        .map(|k| k.replace(':', "__").to_ascii_lowercase())
}

/// Simgesi olan esyalar: oyunun bloklari (su haric), esyalari, sonra modlarinkiler
pub fn item_list() -> Vec<FlatRef> {
    let mut ids: Vec<u8> = VANILLA_BLOCKS.to_vec();
    ids.extend(VANILLA_ITEMS);
    let reg = crate::mods::registry();
    ids.extend(reg.atlas_blocks().iter().copied());
    ids.extend((0..=255u8).filter(|&id| crate::mods::is_mod_item(id)));
    let mut out: Vec<FlatRef> = Vec::new();
    // Su, ot ve tarla envantere girmez: simgesi yok
    for id in ids.into_iter().filter(|&id| id != WATER && !(crate::SHORT_GRASS..=crate::WHEAT_RIPE).contains(&id)) {
        let Some(key) = item_file_key(id).filter(|k| safe_file_key(k)) else {
            continue;
        };
        if out.iter().any(|r| r.key == key) {
            continue;
        }
        let vanilla = !block_key(id).is_empty() || VANILLA_ITEMS.contains(&id);
        out.push(FlatRef {
            kind: FlatKind::Item,
            key,
            name: crate::blocks::block_name(id).to_string(),
            size: (16, 16),
            mod_id: (!vanilla).then_some(id),
        });
    }
    out
}

/// Arayuz parcasinin Turkce adi
pub fn ui_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "button" => "Düğme",
        "button_hover" => "Düğme (fare üstünde)",
        "button_pressed" => "Düğme (basılı)",
        "button_primary" => "Ana düğme",
        "button_primary_hover" => "Ana düğme (fare üstünde)",
        "button_danger" => "Tehlike düğmesi",
        "button_danger_hover" => "Tehlike düğmesi (fare üstünde)",
        "button_disabled" => "Pasif düğme",
        "panel" => "Panel",
        "field" => "Yazı kutusu",
        "field_hover" => "Yazı kutusu (fare üstünde)",
        "field_focused" => "Yazı kutusu (yazılırken)",
        "tab" => "Sekme",
        "tab_hover" => "Sekme (fare üstünde)",
        "tab_selected" => "Seçili sekme çerçevesi",
        "slider" => "Sürgü zemini",
        "slider_track" => "Sürgü yolu",
        "slider_fill" => "Sürgü dolgusu",
        "slider_knob" => "Sürgü topuzu",
        "progress" => "Yükleme çubuğu",
        "progress_fill" => "Yükleme dolgusu",
        "tooltip" => "İpucu kutusu",
        "crosshair" => "Nişangah",
        "health_bar" => "Can çubuğu",
        "health_fill" => "Can dolgusu",
        "heart_full" => "Dolu kalp",
        "heart_empty" => "Boş kalp",
        "heart_full_flash" => "Dolu kalp (hasar)",
        "heart_empty_flash" => "Boş kalp (hasar)",
        "heart_half" => "Yarım kalp",
        "hotbar_slot" => "Hızlı erişim yuvası",
        "hotbar_selected" => "Seçili yuva çerçevesi",
        "hotbar_group" => "Yuva grubu kutusu",
        "slot_hover" => "Yuva vurgusu",
        "inventory_window" => "Envanter penceresi",
        "inventory_strip" => "Envanter alt şeridi",
        "inventory_divider" => "Envanter ayırıcı",
        "inner_box" => "İç kutu",
        "slot" => "Çanta yuvası",
        "button_small" => "Küçük düğme",
        "button_small_hover" => "Küçük düğme (fare üstünde)",
        "xp_bar" => "Tecrübe çubuğu",
        "xp_fill" => "Tecrübe dolgusu",
        "armor_full" => "Zırh",
        "armor_empty" => "Boş zırh",
        "recipe" => "Tarif",
        "recipe_hover" => "Tarif (fare üstünde)",
        "recipe_disabled" => "Tarif (malzeme yetmiyor)",
        "tooltip_small" => "Eşya adı kutusu",
        "furnace_fire_empty" => "Fırın ateşi (boş)",
        "furnace_fire_full" => "Fırın ateşi (dolu)",
        "furnace_arrow_empty" => "Pişme oku (boş)",
        "furnace_arrow_full" => "Pişme oku (dolu)",
        "editor_canvas" => "Editör kutusu",
        "editor_ruler" => "Editör cetveli",
        _ => return None,
    })
}

/// theme.rs ipucunun basindaki "GxY" boyu
fn hint_size(hint: &str) -> Option<(u32, u32)> {
    let head = hint.split([',', ' ']).next()?;
    let (w, h) = head.split_once('x')?;
    let (w, h) = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
    (w > 0 && h > 0 && w <= MAX_UI_SIDE && h <= MAX_UI_SIDE).then_some((w, h))
}

/// Arayuz parcalari (nisangah once). Logo ve menu arka plani buyuk resimdir,
/// editorde boyanmaz.
pub fn ui_list() -> Vec<FlatRef> {
    let mut specs: Vec<&crate::theme::PartSpec> = crate::theme::UI_PARTS.iter().filter(|p| !p.image).collect();
    specs.sort_by_key(|p| p.key != "crosshair");
    specs
        .into_iter()
        .map(|p| FlatRef {
            kind: FlatKind::Ui,
            key: p.key.to_string(),
            name: ui_name(p.key).unwrap_or(p.key).to_string(),
            size: hint_size(p.hint).unwrap_or((16, 16)),
            mod_id: None,
        })
        .collect()
}

/// Bir paketin duz resim kaynaklari (oyunun SkinSource'u ile ayni kural)
struct FlatSource {
    dir: PathBuf,
    ui: std::collections::HashMap<String, UiEntry>,
    items: std::collections::HashMap<String, String>,
}

impl FlatSource {
    fn new(root: &Path, folder: &str) -> FlatSource {
        let dir = root.join(folder);
        let (ui, items) = read_manifest(&dir).map(|m| (m.ui_entries(), m.item_entries())).unwrap_or_default();
        FlatSource { dir, ui, items }
    }

    /// Dosya: pack.json girdisi, yoksa <klasor>/<anahtar>.png
    fn path(&self, kind: FlatKind, key: &str) -> Option<PathBuf> {
        let listed = match kind {
            FlatKind::Ui => self.ui.get(key).map(|e| e.file.clone()),
            FlatKind::Item => self.items.get(key).cloned(),
        };
        match listed {
            Some(rel) => safe_join(&self.dir, &rel),
            None => {
                let dir = if kind == FlatKind::Ui { "ui" } else { "items" };
                let p = self.dir.join(dir).join(format!("{key}.png"));
                p.is_file().then_some(p)
            }
        }
    }

    fn load(&self, r: &FlatRef, key: &str) -> Option<NetCanvas> {
        let img = load_image_capped(&self.path(r.kind, key)?, r.max_side())?;
        Some(NetCanvas::flat_from(img.width as u32, img.height as u32, &img.bytes))
    }
}

/// Okunan duz resim
pub struct LoadedFlat {
    pub canvas: NetCanvas,
    /// Paketin kendi dosyasi var mi
    pub own: bool,
    /// Arayuz parcasinin 9 dilim kenarlari (oyunun kullanacagi)
    pub border: Option<[f32; 4]>,
}

/// Ust parcalar (theme::PartSpec::parent zinciri)
fn ui_ancestors(key: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut parent = crate::theme::part_spec(key).and_then(|s| s.parent);
    while let Some(p) = parent {
        if out.contains(&p) || out.len() > 8 {
            break;
        }
        out.push(p);
        parent = crate::theme::part_spec(p).and_then(|s| s.parent);
    }
    out
}

/// Duz resim oyunda gorundugu gibi: paketin kendi dosyasi; yoksa (arayuzde)
/// paketin tanimladigi ust parca; yoksa Default'unki (ya da ust parcasi);
/// mod esyasinda modun dokusu; hicbiri yoksa saydam resim.
pub fn load_flat(root: &Path, folder: &str, r: &FlatRef) -> LoadedFlat {
    let pack = FlatSource::new(root, folder);
    let default = (!is_default(folder)).then(|| FlatSource::new(root, DEFAULT_PACK));
    let spec_border = crate::theme::part_spec(&r.key).and_then(|s| s.border).map(|b| b.map(|v| v as f32));
    let entry_border = |src: &FlatSource| src.ui.get(&r.key).and_then(|e| e.border);
    let border = entry_border(&pack)
        .or_else(|| default.as_ref().and_then(entry_border))
        .or(if r.kind == FlatKind::Ui { spec_border } else { None });
    if let Some(canvas) = pack.load(r, &r.key) {
        return LoadedFlat { canvas, own: true, border };
    }
    let mut found = None;
    if r.kind == FlatKind::Ui {
        let ups = ui_ancestors(&r.key);
        if let Some(up) = ups.iter().find(|k| pack.path(FlatKind::Ui, k).is_some()) {
            found = pack.load(r, up);
        } else if let Some(d) = &default {
            found = std::iter::once(r.key.as_str()).chain(ups.iter().copied()).find_map(|k| d.load(r, k));
        }
    } else {
        found = default.as_ref().and_then(|d| d.load(r, &r.key));
        if found.is_none() {
            if let Some(id) = r.mod_id {
                let img = match crate::mods::block_def(id) {
                    Some(b) => mod_block_face(b, block_net::NetFace::Front),
                    None => crate::mods::item_def(id)
                        .and_then(|i| i.texture.as_ref())
                        .and_then(|p| load_image_capped(p, MAX_ITEM_SIDE)),
                };
                found = img.map(|img| NetCanvas::flat_from(img.width as u32, img.height as u32, &img.bytes));
            }
        }
    }
    let canvas = found.unwrap_or_else(|| NetCanvas::new_flat(r.size.0, r.size.1));
    LoadedFlat { canvas, own: false, border }
}

/// pack.json'u okur, `f` ile degistirir ve yazar (bilinmeyen alanlar korunur)
fn edit_manifest(dir: &Path, f: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> Result<(), String> {
    let path = dir.join("pack.json");
    let text = std::fs::read_to_string(&path).map_err(|_| "pack.json okunamadı".to_string())?;
    let mut manifest: serde_json::Value = serde_json::from_str(&text).map_err(|_| "pack.json bozuk".to_string())?;
    let obj = manifest.as_object_mut().ok_or_else(|| "pack.json bozuk".to_string())?;
    f(obj);
    write_atomic(&path, manifest_text(&manifest)?.as_bytes())
}

/// Default'un arayuz girdisi (9 dilim bilgisiyle nesne ise)
fn default_ui_entry(root: &Path, key: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(root.join(DEFAULT_PACK).join("pack.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let e = v.get("ui")?.get(key)?.clone();
    (e.is_object() && parse_ui_entry(&e).is_some()).then_some(e)
}

/// Duz resmi pakete yazar: items/<ad>.png ya da ui/<anahtar>.png ve
/// pack.json girdisi. Arayuz girdisi nesneyse (border / pad / scale) sadece
/// "file" degisir; paket girdisi yoksa Default'un girdisi (yoksa oyunun
/// varsayilan kenarlari) ornek alinir. Doner: yazilan dosya.
pub fn save_flat(root: &Path, folder: &str, r: &FlatRef, canvas: &NetCanvas) -> Result<PathBuf, String> {
    if is_locked(folder) {
        return Err("Default paketi değiştirilemez".into());
    }
    if !is_safe_folder(folder) || !safe_file_key(&r.key) {
        return Err("Geçersiz paket ya da dosya adı".into());
    }
    let (w, h) = (canvas.width(), canvas.height());
    if !canvas.is_flat() || w > r.max_side() || h > r.max_side() {
        return Err("Resim çok büyük".into());
    }
    let dir = root.join(folder);
    if !dir.join("pack.json").is_file() {
        return Err("pack.json okunamadı".into());
    }
    let rel = r.rel_path();
    let path = safe_join(&dir, &rel).ok_or_else(|| "Geçersiz dosya yolu".to_string())?;
    let bytes = png::encode_rgba(w, h, &canvas.px).ok_or_else(|| "Resim yazılamadı".to_string())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("Dosya çok büyük (en fazla 4 MB)".into());
    }
    let template = if r.kind == FlatKind::Ui { default_ui_entry(root, &r.key) } else { None };
    std::fs::create_dir_all(dir.join(r.dir())).map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes)?;
    let section = r.dir();
    edit_manifest(&dir, |obj| {
        if !obj.get(section).is_some_and(|b| b.is_object()) {
            obj.insert(section.into(), serde_json::json!({}));
        }
        // Arayuz / simge bicim 2 ister
        let format = obj.get("format").and_then(|f| f.as_u64()).unwrap_or(0);
        if format < crate::resource_packs::PACK_FORMAT as u64 {
            obj.insert("format".into(), serde_json::json!(crate::resource_packs::PACK_FORMAT));
        }
        let Some(map) = obj.get_mut(section).and_then(|b| b.as_object_mut()) else {
            return;
        };
        let entry = match map.get(&r.key) {
            Some(serde_json::Value::Object(o)) => {
                let mut o = o.clone();
                o.insert("file".into(), serde_json::json!(rel));
                serde_json::Value::Object(o)
            }
            Some(serde_json::Value::String(_)) => serde_json::json!(rel),
            _ if r.kind == FlatKind::Ui => match template {
                Some(mut e) => {
                    e["file"] = serde_json::json!(rel);
                    e
                }
                None => match crate::theme::part_spec(&r.key) {
                    Some(spec) if spec.border.is_some() && spec.pad != [0; 4] => {
                        serde_json::json!({ "file": rel, "border": spec.border, "pad": spec.pad })
                    }
                    Some(spec) if spec.border.is_some() => serde_json::json!({ "file": rel, "border": spec.border }),
                    _ => serde_json::json!(rel),
                },
            },
            _ => serde_json::json!(rel),
        };
        map.insert(r.key.clone(), entry);
    })?;
    Ok(path)
}

// ======================= PAKET BILGISI =======================

/// pack.json'daki gorunen bilgiler
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackInfo {
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
}

pub fn read_info(root: &Path, folder: &str) -> PackInfo {
    match read_manifest(&root.join(folder)) {
        Some(m) => PackInfo { name: m.name, author: m.author, description: m.description, version: m.version },
        None => PackInfo { name: folder.to_string(), ..Default::default() },
    }
}

/// Bilgileri pack.json'a yazar; diger her alan (bloklar, arayuz, simgeler,
/// bilinmeyenler) oldugu gibi kalir
pub fn save_info(root: &Path, folder: &str, info: &PackInfo) -> Result<(), String> {
    if is_locked(folder) {
        return Err("Default paketi değiştirilemez".into());
    }
    if !is_safe_folder(folder) {
        return Err("Geçersiz paket adı".into());
    }
    let name = info.name.trim();
    if name.is_empty() {
        return Err("Paket adı boş olamaz".into());
    }
    edit_manifest(&root.join(folder), |obj| {
        obj.insert("name".into(), serde_json::json!(name));
        obj.insert("author".into(), serde_json::json!(info.author.trim()));
        obj.insert("description".into(), serde_json::json!(info.description.trim()));
        obj.insert("version".into(), serde_json::json!(info.version.trim()));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::canvas::{face_key_color, FACES};
    use crate::resource_packs::block_net::{Layout, NetFace};

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("newdawn_editor_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn painted(n: u32) -> NetCanvas {
        let mut c = NetCanvas::new(n);
        for face in FACES {
            let (x0, y0) = c.face_origin(face);
            for y in 0..n {
                for x in 0..n {
                    let col = if x < n / 2 && y < n / 2 { [255, 255, 255, 255] } else { face_key_color(face) };
                    c.set((x0 + x) as i32, (y0 + y) as i32, col);
                }
            }
        }
        // Yarim saydam piksel de korunmali
        c.set(n as i32 + 1, 1, [10, 20, 30, 128]);
        c
    }

    #[test]
    fn folder_names_are_ascii_and_unique() {
        assert_eq!(folder_name("Güneşli Paket"), "Gunesli_Paket");
        assert_eq!(folder_name("  Çılgın/../Öğe!  "), "CilginOge");
        assert_eq!(folder_name("???"), "paket");
        assert_eq!(folder_name(&"a".repeat(80)).len(), FOLDER_MAX);
        // Windows aygit adlari klasor olamaz
        for (name, want) in [
            ("CON", "CON_paket"),
            ("con", "con_paket"),
            ("Aux", "Aux_paket"),
            ("nul", "nul_paket"),
            ("PRN", "PRN_paket"),
            ("COM1", "COM1_paket"),
            ("lpt9", "lpt9_paket"),
            ("con.txt", "contxt"),
            ("COM0", "COM0"),
            ("COM10", "COM10"),
            ("Console", "Console"),
        ] {
            assert_eq!(folder_name(name), want, "{name}");
        }
        for bad in ["CON", "con.txt", "Com3.png", "AUX ", "lpt1", "conin$"] {
            assert!(is_reserved_name(bad), "{bad}");
        }
        for ok in ["CONSOLE", "COM", "COM0", "LPT10", "aux_paket", "Default"] {
            assert!(!is_reserved_name(ok), "{ok}");
        }
        let root = temp_root("reserved");
        for name in ["CON", "com1", "aux"] {
            let folder = create_pack(&root, name).unwrap();
            assert!(!is_reserved_name(&folder), "{folder}");
            assert!(root.join(&folder).join("pack.json").is_file());
        }
        let _ = std::fs::remove_dir_all(&root);
        let root = temp_root("names");
        std::fs::create_dir_all(root.join("Paket")).unwrap();
        assert_eq!(unique_folder(&root, "Paket"), "Paket_2");
        assert_eq!(unique_folder(&root, "default"), "default_2", "Default'un uzerine yazilmaz");
        for bad in ["", "..", ".", "a/b", "a\\b", "C:x"] {
            assert!(!is_safe_folder(bad), "{bad}");
        }
        assert!(is_safe_folder("Gunesli_Paket"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Kaydedilen dosya yukleyicinin acinim olarak buldugu, yuzleri birebir
    /// ayni resimdir; pack.json'a yazilir ve editor ayni tuvali geri okur
    #[test]
    fn save_round_trips_through_the_game_loader() {
        let root = temp_root("save");
        let folder = create_pack(&root, "Deneme Paketi").unwrap();
        assert_eq!(folder, "Deneme_Paketi");
        let m = read_manifest(&root.join(&folder)).expect("pack.json");
        assert_eq!(m.name, "Deneme Paketi");
        assert_eq!(m.format, crate::resource_packs::PACK_FORMAT);
        // Eski usul ayri yuz girdisi yeni kayitla silinir
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join(&folder).join("pack.json")).unwrap()).unwrap();
        v["blocks"]["stone_side"] = serde_json::json!("blocks/eski.png");
        v["ozel"] = serde_json::json!("korunur");
        std::fs::write(root.join(&folder).join("pack.json"), v.to_string()).unwrap();

        let block = vanilla_block(STONE);
        for n in [16u32, 32, 64] {
            let canvas = painted(n);
            let path = save_block(&root, &folder, &block, &canvas).unwrap();
            assert_eq!(path, root.join(&folder).join("blocks").join("stone.png"));
            // Oyunun okuyucusu: tam 3N x 4N acinim
            let img = load_image_capped(&path, MAX_BLOCK_SIDE).expect("okunur");
            assert_eq!((img.width as u32, img.height as u32), (3 * n, 4 * n));
            assert_eq!(img.bytes, canvas.px, "dikey cevrilmemis, birebir ayni");
            assert_eq!(block_net::detect_layout(&img), Some(Layout::Net { cell: n }));
            let faces = block_net::split_faces(&img).unwrap();
            let tiles = canvas.dir_tiles();
            for d in 0..DIR_COUNT {
                assert_eq!(faces[d].as_ref().map(|t| &t.bytes), Some(&tiles[d].bytes), "yon {d}");
            }
            // Oyunun paket okuyucusu (pack.json uzerinden) de ayni yuzleri bulur
            let m = read_manifest(&root.join(&folder)).unwrap();
            assert_eq!(m.blocks.get("stone").map(String::as_str), Some("blocks/stone.png"));
            assert!(!m.blocks.contains_key("stone_side"));
            let files = pack_files(&root.join(&folder), Some(&m), "stone", "stone");
            assert!(files.legacy.iter().all(|f| f.is_none()));
            let loaded = load_block_faces(&files);
            for d in 0..DIR_COUNT {
                assert_eq!(loaded[d].as_ref().map(|t| &t.bytes), Some(&tiles[d].bytes), "yon {d}");
            }
            // Editor geri okuyunca ayni tuval (kendi hucre boyunda)
            let back = load_block(&root, &folder, &block, 16);
            assert!(back.own);
            assert_eq!(back.canvas, canvas);
            assert_eq!(pack_cell_size(&root, &folder), Some(n));
        }
        // Bilinmeyen alanlar korunur
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join(&folder).join("pack.json")).unwrap()).unwrap();
        assert_eq!(v["ozel"], "korunur");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Default paketi editorle degistirilemez; kopyasi bos paket olur ve
    /// eksik dokular yine Default'tan gelir
    #[test]
    fn default_is_read_only() {
        let root = temp_root("default");
        let def = root.join(DEFAULT_PACK);
        std::fs::create_dir_all(def.join("blocks")).unwrap();
        std::fs::write(def.join("pack.json"), r#"{"name":"Default","format":2,"blocks":{}}"#).unwrap();
        let original = painted(16);
        std::fs::write(def.join("blocks").join("dirt.png"), png::encode_rgba(48, 64, &original.px).unwrap()).unwrap();
        let before = std::fs::read(def.join("blocks").join("dirt.png")).unwrap();
        let block = vanilla_block(DIRT);
        assert!(PackEntry { folder: "Default".into(), name: "Default".into() }.read_only());
        for name in ["Default", "default", "DEFAULT"] {
            assert!(save_block(&root, name, &block, &NetCanvas::new(16)).is_err(), "{name}");
        }
        assert_eq!(std::fs::read(def.join("blocks").join("dirt.png")).unwrap(), before);
        // Default'tan okunur
        let d = load_block(&root, DEFAULT_PACK, &block, 32);
        assert_eq!(d.canvas, original, "kendi hucre boyunda (16)");
        // Kopya: bos paket, doku Default'tan, istenen hucre boyunda
        let copy = copy_pack(&root, DEFAULT_PACK, "Benim Paketim").unwrap();
        assert_eq!(copy, "Benim_Paketim");
        let c = load_block(&root, &copy, &block, 32);
        assert!(!c.own);
        assert_eq!(c.canvas, original.resampled(32));
        // Kopyaya kaydetmek Default'u bozmaz
        save_block(&root, &copy, &block, &c.canvas).unwrap();
        assert_eq!(std::fs::read(def.join("blocks").join("dirt.png")).unwrap(), before);
        // Paket disina yazilamaz
        for bad in ["../disari", "a/b", ""] {
            assert!(save_block(&root, bad, &block, &c.canvas).is_err(), "{bad}");
        }
        let evil = BlockRef { id: 200, key: "x".into(), file_key: "../../x".into(), name: "x".into() };
        assert!(save_block(&root, &copy, &evil, &c.canvas).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copying_a_pack_keeps_its_files() {
        let root = temp_root("copy");
        let src = create_pack(&root, "Kaynak").unwrap();
        let block = vanilla_block(SAND);
        save_block(&root, &src, &block, &painted(8)).unwrap();
        let dst = copy_pack(&root, &src, "Kaynak Kopya").unwrap();
        assert_eq!(dst, "Kaynak_Kopya");
        let m = read_manifest(&root.join(&dst)).unwrap();
        assert_eq!(m.name, "Kaynak Kopya");
        assert!(m.blocks.contains_key("sand"));
        assert_eq!(load_block(&root, &dst, &block, 16).canvas, painted(8));
        // Kaynak paket ayni kaldi
        assert_eq!(read_manifest(&root.join(&src)).unwrap().name, "Kaynak");
        assert!(create_pack(&root, "   ").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn block_list_has_vanilla_blocks_with_turkish_names() {
        let list = block_list();
        assert!(list.len() >= VANILLA_BLOCKS.len());
        let furnace = list.iter().find(|b| b.id == FURNACE).unwrap();
        assert_eq!((furnace.key.as_str(), furnace.name.as_str()), ("furnace", "Fırın"));
        assert_eq!(vanilla_block(WATER).name, "Su");
        assert!(list.iter().all(|b| !b.key.is_empty() && safe_file_key(&b.file_key)));
        // Hucre etiketleri Turkce, yuzler block_net ile ayni
        assert_eq!(crate::editor::canvas::face_label(NetFace::Right), "Sağ");
    }

    fn json_of(root: &Path, folder: &str) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(root.join(folder).join("pack.json")).unwrap()).unwrap()
    }

    /// Paket bilgisi yazilir, diger her alan (arayuzun 9 dilim bilgisi dahil)
    /// korunur; Default yazilamaz
    #[test]
    fn pack_info_round_trip_keeps_other_keys() {
        let root = temp_root("info");
        let folder = create_pack(&root, "Bilgi").unwrap();
        let mut v = json_of(&root, &folder);
        v["ui"] = serde_json::json!({"panel": {"file": "ui/panel.png", "border": [7, 7, 12, 14], "pad": [0, 0, 5, 7]}});
        v["ozel"] = serde_json::json!(42);
        std::fs::write(root.join(&folder).join("pack.json"), v.to_string()).unwrap();
        let info = PackInfo {
            name: "Güzel Paket".into(),
            author: "Çağrı".into(),
            description: "Yeşil, sıcak dokular".into(),
            version: "1.2".into(),
        };
        save_info(&root, &folder, &info).unwrap();
        assert_eq!(read_info(&root, &folder), info);
        let v = json_of(&root, &folder);
        assert_eq!(v["ozel"], 42);
        assert_eq!(v["ui"]["panel"]["border"], serde_json::json!([7, 7, 12, 14]));
        assert_eq!(v["ui"]["panel"]["pad"], serde_json::json!([0, 0, 5, 7]));
        assert!(save_info(&root, &folder, &PackInfo { name: "  ".into(), ..info.clone() }).is_err());
        assert!(save_info(&root, "Default", &info).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Duz resim: pakette yoksa Default'tan okunur; kaydedince pakete yazilir,
    /// 9 dilim bilgisi korunur (girdi yoksa Default'unki ornek alinir) ve
    /// editor ayni resmi geri okur
    #[test]
    fn flat_images_save_and_load() {
        let root = temp_root("flat");
        let def = root.join(DEFAULT_PACK);
        std::fs::create_dir_all(def.join("ui")).unwrap();
        std::fs::create_dir_all(def.join("items")).unwrap();
        std::fs::write(
            def.join("pack.json"),
            r#"{"name":"Default","format":2,"blocks":{},
               "ui":{"button":{"file":"ui/button.png","border":[7,7,7,11]},"crosshair":"ui/crosshair.png"},
               "items":{"coal":"items/coal.png"}}"#,
        )
        .unwrap();
        let mut button = NetCanvas::new_flat(16, 20);
        button.set(3, 4, [200, 100, 50, 255]);
        std::fs::write(def.join("ui").join("button.png"), png::encode_rgba(16, 20, &button.px).unwrap()).unwrap();
        let mut coal = NetCanvas::new_flat(16, 16);
        coal.set(8, 8, [20, 20, 20, 255]);
        std::fs::write(def.join("items").join("coal.png"), png::encode_rgba(16, 16, &coal.px).unwrap()).unwrap();

        let folder = create_pack(&root, "Duz").unwrap();
        let ui = ui_list();
        assert_eq!(ui[0].key, "crosshair");
        assert!(ui.iter().all(|r| ui_name(&r.key).is_some()), "her parcanin Turkce adi var");
        let b = ui.iter().find(|r| r.key == "button").unwrap().clone();
        assert_eq!(b.size, (16, 20));
        // Pakette yok: Default'tan, kenarlariyla
        let l = load_flat(&root, &folder, &b);
        assert!(!l.own);
        assert_eq!(l.canvas, button);
        assert_eq!(l.border, Some([7.0, 7.0, 7.0, 11.0]));
        // button_hover hicbir yerde yok: Default'un ust parcasi (button)
        let hover = ui.iter().find(|r| r.key == "button_hover").unwrap();
        assert_eq!(load_flat(&root, &folder, hover).canvas, button);
        // Kaydet: dosya + girdi Default'unki gibi nesne
        let mut painted = l.canvas.clone();
        painted.set(0, 0, [1, 2, 3, 255]);
        let path = save_flat(&root, &folder, &b, &painted).unwrap();
        assert_eq!(path, root.join(&folder).join("ui").join("button.png"));
        let mut v = json_of(&root, &folder);
        assert_eq!(v["ui"]["button"], serde_json::json!({"file": "ui/button.png", "border": [7, 7, 7, 11]}));
        let back = load_flat(&root, &folder, &b);
        assert!(back.own);
        assert_eq!(back.canvas, painted);
        // Paket kendi "button"unu tanimladi: button_hover artik ondan gelir
        assert_eq!(load_flat(&root, &folder, hover).canvas, painted);
        // Var olan nesne girdi: sadece "file" degisir, border / pad / scale kalir
        v["ui"]["button"] = serde_json::json!({"file": "ui/eski.png", "border": [2, 2, 2, 2], "pad": [1, 1, 1, 1], "scale": 2});
        std::fs::write(root.join(&folder).join("pack.json"), v.to_string()).unwrap();
        save_flat(&root, &folder, &b, &painted).unwrap();
        assert_eq!(
            json_of(&root, &folder)["ui"]["button"],
            serde_json::json!({"file": "ui/button.png", "border": [2, 2, 2, 2], "pad": [1, 1, 1, 1], "scale": 2})
        );
        // Oyunun okuyucusu da ayni girdiyi anlar
        let m = read_manifest(&root.join(&folder)).unwrap();
        assert_eq!(m.ui_entries()["button"].border, Some([2.0; 4]));
        assert_eq!(m.format, crate::resource_packs::PACK_FORMAT);
        // Nisangah: duz yol girdisi
        let ch = ui.iter().find(|r| r.key == "crosshair").unwrap();
        let mut c = NetCanvas::new_flat(22, 22);
        c.set(11, 11, [255, 255, 255, 255]);
        save_flat(&root, &folder, ch, &c).unwrap();
        assert_eq!(json_of(&root, &folder)["ui"]["crosshair"], "ui/crosshair.png");
        assert_eq!(load_flat(&root, &folder, ch).canvas, c);
        // Simge: Default'tan okunur, pakete yazilir
        let items = item_list();
        let coal_ref = items.iter().find(|r| r.key == "coal").unwrap();
        assert_eq!(coal_ref.name, "Kömür");
        let keys: Vec<&str> = items.iter().map(|r| r.key.as_str()).collect();
        assert!(keys.contains(&"grass") && !keys.contains(&"water"), "{keys:?}");
        let lc = load_flat(&root, &folder, coal_ref);
        assert!(!lc.own);
        assert_eq!(lc.canvas, coal);
        let big = lc.canvas.resampled(32);
        save_flat(&root, &folder, coal_ref, &big).unwrap();
        let m = read_manifest(&root.join(&folder)).unwrap();
        assert_eq!(m.item_entries()["coal"], "items/coal.png");
        assert_eq!(load_flat(&root, &folder, coal_ref).canvas, big);
        // Pakette de Default'ta da yok: varsayilan boyda saydam
        let meat = items.iter().find(|r| r.key == "raw_meat").unwrap();
        assert_eq!(load_flat(&root, &folder, meat).canvas, NetCanvas::new_flat(16, 16));
        // Sinirlar
        assert!(save_flat(&root, DEFAULT_PACK, coal_ref, &big).is_err());
        assert!(save_flat(&root, &folder, coal_ref, &NetCanvas::new_flat(300, 300)).is_err());
        assert!(save_flat(&root, &folder, coal_ref, &NetCanvas::new(16)).is_err(), "acinim duz resim degil");
        let _ = std::fs::remove_dir_all(&root);
    }
}
