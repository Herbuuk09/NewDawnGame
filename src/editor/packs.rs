//! Editorun paket islemleri: paket listesi, yeni paket / kopya, blok
//! dokusunu okuma (oyunun yukleyicisiyle ayni sira) ve kaydetme.
//!
//! Yazma kurallari: sadece ResourcePack/<paket>/ icine yazilir (pack.json ve
//! blocks/<blok>.png); Default paketi salt okunurdur; dosyalar once gecici
//! adla yazilip sonra yerine konur (yarim dosya kalmaz).
use super::canvas::{NetCanvas, MAX_CELL};
use super::png;
use crate::resource_packs::{
    block_key, block_net, generated_block_image, load_block_faces, load_image_capped, safe_join, BlockFiles,
    PackManifest, DIR_COUNT,
};
use crate::{COAL_BLOCK, COAL_ORE, DIRT, FURNACE, GRASS, LEAVES, PLANKS, SAND, SNOW, STONE, WATER, WOOD};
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

/// Oyunun bloklari (dokusu olanlar), resource_packs ile ayni sira
pub const VANILLA_BLOCKS: [u8; 12] =
    [GRASS, STONE, DIRT, SAND, WOOD, LEAVES, SNOW, PLANKS, WATER, COAL_ORE, COAL_BLOCK, FURNACE];

#[derive(Clone, Debug, PartialEq)]
pub struct PackEntry {
    pub folder: String,
    pub name: String,
}

impl PackEntry {
    /// Default oyunla gelir: editor onu degistirmez (kopyasi duzenlenir)
    pub fn read_only(&self) -> bool {
        is_default(&self.folder)
    }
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
    let tmp = path.with_extension("yaziliyor");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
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
    if is_default(folder) {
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
}
