//! Dunya kayitlari.
//!
//! Dunya seed'den her seferinde AYNI sekilde uretildigi icin sadece oyuncunun
//! DEGISTIRDIGI chunk'lar kaydedilir (RLE sikistirilmis, ikili format).
//!
//!   saves/<dunya>/meta.json   -> isim, seed, spawn, mod (birkac yuz bayt)
//!   saves/<dunya>/chunks.bin  -> degistirilmis chunk'lar
//!
//! Eski surumun `world.json` dosyasi (tum chunk'lar, JSON sayi dizisi; yuzlerce MB)
//! ilk acilista otomatik olarak yeni formata cevrilir ve silinir. Cevirme kayipsizdir:
//! uretilen haliyle birebir ayni olan chunk'lar zaten seed'den yeniden olusur.
use crate::daytime;
use crate::mobs::ANIMALS_FILE;
use crate::survival::{Furnace, INVENTORY_LAYOUT, MAX_ENERGY, MAX_FOOD, MAX_HEALTH};
use crate::world::{gen_chunk_data, rle_decode_chunk, rle_encode, Terrain, World, GEN_VOLUME};
use macroquad::prelude::Vec3;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const META_FILE: &str = "meta.json";
const CHUNKS_FILE: &str = "chunks.bin";
/// Kesif haritasi (bkz. map.rs)
const MAP_FILE: &str = "map.bin";
const LEGACY_FILE: &str = "world.json";
/// Dunya listesinde logo olarak gosterilen kucuk ekran goruntusu
pub const ICON_FILE: &str = "icon.png";
const ICON_SIZE: (usize, usize) = (192, 108);
const CHUNKS_MAGIC: &[u8; 4] = b"BMCW";
/// chunks.bin surumu. 3: dunya 512 blok; bir chunk'in RLE'si 64 katmandan uzun
/// olabilir (16'nin kati, bkz. world::rle_decode_chunk). Dosya duzeni ayni ve
/// 64'luk chunk'lar eskisiyle birebir: v2 dosyalari aynen okunur; eski surum v3
/// dosyasinda sadece 64'ten yuksek yapi iceren chunk'lari atlar.
const FORMAT_VERSION: u32 = 3;
pub const MAX_WORLD_NAME: usize = 28;

/// Arka planda yazilan kayitlarin birbirini ezmemesi icin
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Son arka plan kaydinin thread'i. Yeni bir kayit (ya da cikis) once onu bekler:
/// eski goruntu yenisinin uzerine yazilamaz, yazma yarida kalmaz.
static LAST_BACKGROUND_SAVE: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// Suren arka plan kaydi varsa bitmesini bekler (cikmadan once cagrilir)
pub fn wait_for_background_save() {
    let handle = LAST_BACKGROUND_SAVE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(handle) = handle {
        let _ = handle.join();
    }
}

/// Arka plan kaydi basarisiz oldu mu (bkz. take_save_failed)
static SAVE_FAILED: AtomicBool = AtomicBool::new(false);

/// Son kontrolden beri bir arka plan kaydi basarisiz olduysa true doner ve
/// bayragi sifirlar: cagiran degisiklikleri tekrar "kaydedilmedi" isaretler.
pub fn take_save_failed() -> bool {
    SAVE_FAILED.swap(false, Ordering::Relaxed)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveSummary {
    pub folder: String,
    pub name: String,
    pub seed: u32,
    pub spawn: [f32; 3],
    pub god_mode: bool,
    /// Unix zamani (sn), 0 = bilinmiyor (eski kayit)
    pub created: u64,
    pub last_played: u64,
    /// Toplam oynanma suresi (sn)
    pub play_time: u64,
}

/// Oynanan dunyanin kayit bilgisi
#[derive(Clone, Debug, Default)]
pub struct SaveInfo {
    pub folder: String,
    pub name: String,
    pub created: u64,
    pub play_time: u64,
    /// Cok oyunculu ISTEMCI: host'un seed'i. O zaman dunya, harita ve logo
    /// yazilmaz; sadece oyuncu verisi (bkz. save_client_player). Host ve tek
    /// oyunculu: None.
    pub client_of: Option<u32>,
}

/// meta.json surumu. 4: can 0..10 puan. 3: can kalp cinsindendi (0..5) ve
/// oyuncu verisi oyuncu ADINA gore `players` haritasina tasindi; ondan
/// eskilerde can yine 0..10. Eski kayit okunurken (read_meta ->
/// normalize_meta) BIR KEZ cevrilir ve META_VERSION ile yazilir.
const META_VERSION: u32 = 4;

fn default_true() -> bool {
    true
}

/// Oyuncu adini kayit anahtarina cevirir: bastaki / sondaki bosluklar atilir,
/// buyuk / kucuk harf farki yok ("Ali", " ali " ayni oyuncu). Bos ad "oyuncu".
pub fn player_key(name: &str) -> String {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        "oyuncu".to_string()
    } else {
        key
    }
}

/// Surumu 3 olan kayittaki can kalp cinsindendir (0..5): 1 kalp = 2 puan
fn hearts_to_points(p: &mut PlayerSave) {
    p.health = p.health.map(|h| h.saturating_mul(2));
}

/// Bir oyuncunun dunyadaki kaydi (meta.json `players` icinde, ada gore)
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct PlayerSave {
    /// Ayak konumu (yoksa dunyanin dogus noktasinda baslar)
    #[serde(default)]
    pos: Option<[f32; 3]>,
    #[serde(default)]
    yaw: f32,
    #[serde(default)]
    pitch: f32,
    /// Can puani; yoksa tam
    #[serde(default)]
    health: Option<i32>,
    /// Envanter (yuva, id, adet); eldeki yigin yuva INVENTORY_SLOTS
    #[serde(default)]
    inventory: Vec<(usize, u8, u32)>,
    #[serde(default)]
    inventory_layout: u32,
    #[serde(default)]
    xp: u32,
    /// God modunda ucuyor muydu
    #[serde(default)]
    flying: bool,
    /// Secili hizli erisim yuvasi
    #[serde(default)]
    selected: usize,
    /// Tokluk (0..MAX_FOOD); yoksa (eski kayit) tam
    #[serde(default)]
    hunger: Option<i32>,
    /// Enerji (0..MAX_ENERGY); yoksa (eski kayit) tam
    #[serde(default)]
    energy: Option<f32>,
    /// Istemci: kendi yatagi (yoksa dunyanin dogus noktasi)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spawn: Option<[f32; 3]>,
}

#[derive(Serialize, Deserialize, Clone)]
struct SaveMeta {
    format: u32,
    /// meta.json surumu (yoksa 0: eski kayit, bkz. META_VERSION)
    #[serde(default)]
    meta_version: u32,
    /// Oyuncularin verisi, anahtar `player_key(ad)`
    #[serde(default)]
    players: std::collections::BTreeMap<String, PlayerSave>,
    /// Eski tek oyunculu kayittan kalan, henuz kimseye verilmemis oyuncu
    /// verisi: dunyayi guncellemeden sonra ilk acan ad alir (claim_player).
    #[serde(default)]
    unclaimed: Option<PlayerSave>,
    /// Oyuncular birbirine vurabilir mi (host /pvp ile degistirir)
    #[serde(default = "default_true")]
    pvp: bool,
    name: String,
    seed: u32,
    /// Nehirli arazi (eski kayit: nehirsiz kalir)
    #[serde(default)]
    rivers: bool,
    /// Uzun agaclar (eski kayit: eski agaclariyla kalir)
    #[serde(default)]
    tall_trees: bool,
    /// Cimendeki otlar; yazmayan eski kayitta tarihten bulunur (bkz. has_wild_grass)
    #[serde(default)]
    wild_grass: Option<bool>,
    spawn: [f32; 3],
    #[serde(default)]
    god_mode: bool,
    #[serde(default)]
    created: u64,
    #[serde(default)]
    last_played: u64,
    #[serde(default)]
    play_time: u64,
    // ---- Eski (META_VERSION < 3) tek oyuncu alanlari. Sadece META_VERSION
    // < 3 kayitta OKUNUR (normalize_meta bunlari `unclaimed`'e kopyalar).
    // Yine de YAZILIR: ayni saves klasorunu kullanan eski surum (launcher
    // eski surumleri tutar) dunyayi acinca son kaydeden oyuncuyu gorsun ve
    // envanteri bos sanmasin. Can burada da 0..10.
    #[serde(default)]
    player: Option<[f32; 3]>,
    #[serde(default)]
    yaw: f32,
    #[serde(default)]
    pitch: f32,
    #[serde(default)]
    health: Option<i32>,
    #[serde(default)]
    inventory: Vec<(usize, u8, u32)>,
    #[serde(default)]
    inventory_layout: u32,
    #[serde(default)]
    xp: u32,
    #[serde(default)]
    flying: bool,
    /// Firinlarin icerigi (konum, firin)
    #[serde(default)]
    furnaces: Vec<([i32; 3], Furnace)>,
    /// Sandiklarin icerigi (konum, sandik)
    #[serde(default)]
    chests: Vec<([i32; 3], crate::survival::Chest)>,
    /// Cesetler ve iskeletler, eskiden yeniye
    #[serde(default)]
    corpses: Vec<crate::protocol::CorpseData>,
    /// Buyuyen ekinler (konum, yas)
    #[serde(default)]
    crops: Vec<([i32; 3], f32)>,
    /// Eski (24 saatlik) oyun saati; sadece okunur ve Safak Saati'ne cevrilir
    #[serde(default, skip_serializing)]
    time_of_day: Option<f32>,
    /// Safak Saati (0..20)
    #[serde(default)]
    clock: Option<f32>,
    /// Gun sayaci
    #[serde(default)]
    day: u32,
}

/// Bir oyuncunun kaydedilen / geri yuklenen durumu (ada gore saklanir)
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerState {
    /// Ayak konumu; None: dunyanin dogus noktasinda basla (yeni oyuncu ya da bozuk kayit)
    pub pos: Option<Vec3>,
    pub yaw: f32,
    pub pitch: f32,
    /// Can (1..MAX_HEALTH)
    pub health: i32,
    pub inventory: Vec<(usize, u8, u32)>,
    pub inventory_layout: u32,
    pub xp: u32,
    /// Ucuyor muydu (sadece god modunda geri yuklenir)
    pub flying: bool,
    /// Secili hizli erisim yuvasi
    pub selected: usize,
    /// Tokluk (0..MAX_FOOD)
    pub hunger: i32,
    /// Enerji (0..MAX_ENERGY)
    pub energy: f32,
    /// Istemcinin kendi yatagi; host'un ve tek oyunculunun yatagi dunyanin kaydindadir
    pub spawn: Option<Vec3>,
}

/// load_world sonucu
pub struct LoadedWorld {
    pub world: World,
    pub spawn: Vec3,
    pub god_mode: bool,
    pub pvp: bool,
    /// Bu oyuncunun kaydi; None: bu ad bu dunyada yeni (bos envanter, dogus noktasi)
    pub player: Option<PlayerState>,
    /// Kayitli hayvanlar (dosya yok / bozuk: bos)
    /// Hayvan dosyasi (Mobs::load_bytes)
    pub animals: Vec<u8>,
}

/// Eski kaydi bir kez yeni bicime cevirir (bkz. META_VERSION)
fn normalize_meta(meta: &mut SaveMeta) {
    if meta.meta_version < META_VERSION {
        if meta.meta_version == 3 {
            meta.players.values_mut().chain(meta.unclaimed.iter_mut()).for_each(hearts_to_points);
        }
        let has_legacy = meta.meta_version < 3 && (meta.player.is_some() || !meta.inventory.is_empty() || meta.xp > 0);
        if has_legacy && meta.unclaimed.is_none() && meta.players.is_empty() {
            meta.unclaimed = Some(PlayerSave {
                pos: meta.player,
                yaw: meta.yaw,
                pitch: meta.pitch,
                health: meta.health,
                inventory: meta.inventory.clone(),
                inventory_layout: meta.inventory_layout,
                xp: meta.xp,
                flying: meta.flying,
                selected: 0,
                hunger: None,
                energy: None,
                spawn: None,
            });
        }
        meta.meta_version = META_VERSION;
    }
    // Kok alanlar (eski surum icin) oldugu gibi kalir ama bir daha okunmaz
}

/// Bu adin kaydi. Adin kaydi yoksa ve dunyada sahipsiz eski veri varsa o
/// bu ada verilir (bir kez) ve hemen diske yazilir: baska bir ad onu alamaz.
fn claim_player(dir: &Path, meta: &mut SaveMeta, key: &str) -> Option<PlayerSave> {
    if let Some(p) = meta.players.get(key) {
        return Some(p.clone());
    }
    let legacy = meta.unclaimed.take()?;
    meta.players.insert(key.to_string(), legacy.clone());
    if let Ok(bytes) = serde_json::to_vec_pretty(&*meta) {
        wait_for_background_save();
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = write_meta(dir, &bytes) {
            eprintln!("Oyuncu kaydi yazilamadi ({}): {}", dir.display(), e);
        }
    }
    Some(legacy)
}

/// Kayittan oyuncu durumu (can kirpilmis). Bozuk / anlamsiz
/// konum: None (dogus noktasinda baslar) ama envanter korunur.
fn player_from_save(p: &PlayerSave, god_mode: bool) -> PlayerState {
    PlayerState {
        pos: p
            .pos
            .filter(|p| p.iter().all(|v| v.is_finite()) && p[1] > -10.0)
            .map(Vec3::from),
        yaw: if p.yaw.is_finite() { p.yaw } else { 1.18 },
        pitch: if p.pitch.is_finite() { p.pitch } else { 0.0 },
        health: p.health.unwrap_or(MAX_HEALTH).clamp(1, MAX_HEALTH),
        inventory: p.inventory.clone(),
        inventory_layout: p.inventory_layout,
        xp: p.xp,
        // Ucma sadece god modunda anlamli
        flying: god_mode && p.flying,
        // Duzen 2: sag grup 8. yuvadan basliyordu (bkz. Inventory::from_saved)
        selected: (p.selected + if p.inventory_layout == 2 && p.selected >= 8 { 2 } else { 0 }).min(crate::survival::HOTBAR_SLOTS - 1),
        hunger: p.hunger.unwrap_or(MAX_FOOD).clamp(0, MAX_FOOD),
        energy: p.energy.unwrap_or(MAX_ENERGY as f32).clamp(0.0, MAX_ENERGY as f32),
        spawn: p.spawn.map(Vec3::from).filter(|v| v.is_finite()),
    }
}

fn save_from_player(p: &PlayerState, god_mode: bool) -> PlayerSave {
    PlayerSave {
        pos: p.pos.map(|v| [v.x, v.y, v.z]),
        yaw: p.yaw,
        pitch: p.pitch,
        health: Some(p.health),
        inventory: p.inventory.clone(),
        inventory_layout: p.inventory_layout,
        xp: p.xp,
        flying: god_mode && p.flying,
        selected: p.selected,
        hunger: Some(p.hunger),
        energy: Some(p.energy),
        spawn: p.spawn.map(|v| v.to_array()),
    }
}

// ======================= COK OYUNCULU ISTEMCI =======================
// Istemci dunyayi (bloklari) KAYDETMEZ: dunya host'undur. Sadece kendi oyuncu
// verisini (envanter, konum, can, xp; istemci envanteri host'ta tutulmaz)
// saves/ DISINDA bir klasorde saklar, boylece dunya listesinde gorunmez ve
// host'un dunyasi cevrimdisi oynanamaz:
//   <oyun klasoru>/istemci_oyunculari/sunucu_<host seed>.json
// Eski surum istemcinin kopyasini saves/multiplayer_<seed> olarak tam dunya
// halinde yaziyordu: o klasorler listede gizlenir (silinmez) ve ilk katilista
// icindeki oyuncu verisi okunur (bkz. load_client_player).

/// Eski surum istemci kopyalarinin klasor oneki (saves/multiplayer_<seed>)
pub const LEGACY_CLIENT_PREFIX: &str = "multiplayer_";

pub fn client_players_dir() -> PathBuf {
    crate::paths::game_dir().join("istemci_oyunculari")
}

/// Bir sunucuya (host seed'ine) ait istemci oyuncu kaydi
#[derive(Serialize, Deserialize, Default)]
struct ClientRecord {
    seed: u32,
    /// Kayit surumu (META_VERSION); yoksa can kalp cinsindendir
    #[serde(default)]
    version: u32,
    #[serde(default)]
    players: std::collections::BTreeMap<String, PlayerSave>,
    /// Bu sunucuda toplam oynanma suresi (sn)
    #[serde(default)]
    play_time: u64,
    #[serde(default)]
    last_played: u64,
}

fn client_file(dir: &Path, seed: u32) -> PathBuf {
    dir.join(format!("sunucu_{}.json", seed))
}

fn read_client_record(dir: &Path, seed: u32) -> Option<ClientRecord> {
    let bytes = std::fs::read(client_file(dir, seed)).ok()?;
    let mut r = serde_json::from_slice::<ClientRecord>(&bytes).ok().filter(|r| r.seed == seed)?;
    if r.version < META_VERSION {
        r.players.values_mut().for_each(hearts_to_points);
        r.version = META_VERSION;
    }
    Some(r)
}

/// Istemci olarak bu sunucuda gecen sure (sn)
pub fn client_play_time(seed: u32) -> u64 {
    read_client_record(&client_players_dir(), seed).map_or(0, |r| r.play_time)
}

/// Istemcinin bu sunucudaki kayitli durumu (ada gore). Yoksa eski surumun
/// saves/multiplayer_<seed> kopyasindan okunur (o klasore yazilmaz).
/// Hicbiri yoksa None (yeni oyuncu).
pub fn load_client_player(seed: u32, player_name: &str) -> Option<PlayerState> {
    load_client_player_in(&client_players_dir(), &saves_dir(), seed, player_name)
}

fn load_client_player_in(dir: &Path, saves: &Path, seed: u32, player_name: &str) -> Option<PlayerState> {
    let key = player_key(player_name);
    // Istemcide god modu her katilista kapali baslar (ucma geri yuklenmez)
    if let Some(p) = read_client_record(dir, seed).and_then(|r| r.players.get(&key).cloned()) {
        return Some(player_from_save(&p, false));
    }
    let legacy = read_meta(&saves.join(format!("{}{}", LEGACY_CLIENT_PREFIX, seed)))?;
    let p = legacy.players.get(&key)?;
    Some(player_from_save(p, false))
}

/// Istemcinin oyuncu verisini yazar (dunya yazilmaz). Kayit kucuk: her zaman
/// hemen yazilir.
pub fn save_client_player(seed: u32, player_name: &str, player: &PlayerState, play_time: u64) -> Result<PathBuf, String> {
    save_client_player_in(&client_players_dir(), seed, player_name, player, play_time)
}

fn save_client_player_in(dir: &Path, seed: u32, player_name: &str, player: &PlayerState, play_time: u64) -> Result<PathBuf, String> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut record = read_client_record(dir, seed).unwrap_or_default();
    record.seed = seed;
    record.version = META_VERSION;
    let mut me = save_from_player(player, false);
    me.inventory_layout = INVENTORY_LAYOUT;
    record.players.insert(player_key(player_name), me);
    record.play_time = play_time;
    record.last_played = now_secs();
    let bytes = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = client_file(dir, seed);
    write_atomic(&path, &bytes)?;
    Ok(path)
}

/// Eski surum istemcinin dunya kopyasi mi (listede gosterilmez)
fn is_legacy_client_folder(folder: &str) -> bool {
    folder
        .strip_prefix(LEGACY_CLIENT_PREFIX)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---- Eski (v1) format, sadece donusturme icin ----
#[derive(Deserialize)]
struct LegacyChunk {
    cx: i32,
    cz: i32,
    blocks: Vec<u8>,
}

#[derive(Deserialize)]
struct LegacyFile {
    name: String,
    seed: u32,
    spawn: [f32; 3],
    #[serde(default)]
    god_mode: bool,
    chunks: Vec<LegacyChunk>,
}

pub fn saves_dir() -> PathBuf {
    crate::paths::game_dir().join("saves")
}

/// Turkce harfin ASCII karsiligi (klasor adlari ASCII kalir: "Dünya" -> "Dunya")
pub fn ascii_fold(c: char) -> char {
    match c {
        'ç' => 'c',
        'Ç' => 'C',
        'ğ' => 'g',
        'Ğ' => 'G',
        'ı' => 'i',
        'İ' => 'I',
        'ö' => 'o',
        'Ö' => 'O',
        'ş' => 's',
        'Ş' => 'S',
        'ü' => 'u',
        'Ü' => 'U',
        'â' => 'a',
        'Â' => 'A',
        'î' => 'i',
        'Î' => 'I',
        'û' => 'u',
        'Û' => 'U',
        _ => c,
    }
}

pub fn safe_folder(name: &str, seed: u32) -> String {
    let mut result: String = name
        .chars()
        .map(|c| if c == ' ' { '_' } else { ascii_fold(c) })
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if result.is_empty() {
        result = format!("world_{}", seed);
    }
    result
}

/// Yeni dunya icin, var olan hicbir kaydin uzerine yazmayan klasor adi
pub fn unique_folder(name: &str, seed: u32) -> String {
    let mut base = safe_folder(name, seed);
    // "multiplayer_<sayi>" eski istemci kopyalarina ayrildi (listede gizli)
    if is_legacy_client_folder(&base) {
        base.push_str("_dunya");
    }
    let dir = saves_dir();
    if !dir.join(&base).exists() {
        return base;
    }
    (2..10_000)
        .map(|n| format!("{}_{}", base, n))
        .find(|f| !dir.join(f).exists())
        .unwrap_or_else(|| format!("{}_{}", base, now_secs()))
}

fn encode_chunks(chunks: &[((i32, i32), Vec<u8>)]) -> Vec<u8> {
    let total: usize = chunks.iter().map(|(_, d)| d.len() + 12).sum();
    let mut out = Vec::with_capacity(12 + total);
    out.extend_from_slice(CHUNKS_MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
    for ((cx, cz), data) in chunks {
        out.extend_from_slice(&cx.to_le_bytes());
        out.extend_from_slice(&cz.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

fn decode_chunks(bytes: &[u8]) -> Result<Vec<((i32, i32), Vec<u8>)>, String> {
    decode_chunks_partial(bytes).map(|(chunks, _)| chunks)
}

/// Dosya yarida kesilmisse (yazma kesildi vb.) o noktaya kadar okunan saglam
/// chunk'lar dondurulur; ikinci deger "kesik miydi". Bozuk RLE chunk'lar atlanir.
fn decode_chunks_partial(bytes: &[u8]) -> Result<(Vec<((i32, i32), Vec<u8>)>, bool), String> {
    let read_u32 = |at: usize| -> Option<u32> {
        bytes
            .get(at..at.checked_add(4)?)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if bytes.len() < 12 || &bytes[0..4] != CHUNKS_MAGIC {
        return Err("Kayıt dosyası tanınmadı".to_string());
    }
    let count = read_u32(8).unwrap_or(0) as usize;
    let mut at = 12usize;
    let mut out = Vec::with_capacity(count.min(1 << 20).min(bytes.len() / 12));
    for _ in 0..count {
        let (Some(cx), Some(cz), Some(len)) = (read_u32(at), read_u32(at + 4), read_u32(at + 8)) else {
            return Ok((out, true));
        };
        at += 12;
        let Some(data) = at.checked_add(len as usize).and_then(|end| bytes.get(at..end)) else {
            return Ok((out, true));
        };
        // Bozuk chunk'i atla ama digerlerini yukle
        if rle_decode_chunk(data).is_some() {
            out.push(((cx as i32, cz as i32), data.to_vec()));
        }
        at += data.len();
    }
    Ok((out, false))
}

/// Gecici dosyaya yazip yer degistirir: yazma yarida kalirsa eski kayit bozulmaz.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Diskteki meta.json eski surumse (META_VERSION'dan kucuk) ilk yeni bicimli
/// yazmadan once kopyasi alinir: meta.json.bak, varsa meta.json.bak.1, ...
/// (eski surume donen oyuncu eski kaydini geri alabilsin). Yeni bicimli
/// dosyada bir daha yedek alinmaz.
fn backup_old_meta(dir: &Path) {
    #[derive(Deserialize)]
    struct Version {
        #[serde(default)]
        meta_version: u32,
    }
    let path = dir.join(META_FILE);
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let old = serde_json::from_slice::<Version>(&bytes).map_or(true, |v| v.meta_version < META_VERSION);
    if !old {
        return;
    }
    let backup = (0..1000)
        .map(|n| match n {
            0 => path.with_extension("json.bak"),
            n => path.with_extension(format!("json.bak.{}", n)),
        })
        .find(|p| !p.exists());
    match backup {
        Some(b) => {
            if let Err(e) = std::fs::write(&b, &bytes) {
                eprintln!("UYARI: {} yedeklenemedi: {}", path.display(), e);
            }
        }
        None => eprintln!("UYARI: {} icin yedek adi bulunamadi", path.display()),
    }
}

/// meta.json yazar (eski bicimliyse once yedekler). WRITE_LOCK cagiranda.
fn write_meta(dir: &Path, bytes: &[u8]) -> Result<(), String> {
    backup_old_meta(dir);
    write_atomic(&dir.join(META_FILE), bytes)
}

/// `animals`: hayvan dosyasi; None: diskteki dokunulmaz
fn write_save(dir: &Path, meta: &[u8], chunks: &[u8], map: &[u8], animals: Option<&[u8]>) -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(CHUNKS_FILE), chunks)?;
    write_atomic(&dir.join(MAP_FILE), map)?;
    if let Some(animals) = animals {
        write_atomic(&dir.join(ANIMALS_FILE), animals)?;
    }
    write_meta(dir, meta)
}

/// Dunyayi kaydeder. `background` ise dosya yazma ayri thread'de yapilir
/// (otomatik kayit oyunu dondurmasin). Sadece degistirilmis chunk'lar yazilir.
/// Dunya ayarlari (oyuncudan bagimsiz)
#[derive(Clone, Copy, Debug)]
pub struct WorldFlags {
    pub god_mode: bool,
    pub pvp: bool,
}

/// `player_name`: bu oyuncunun verisi bu adla (player_key) yazilir; kayittaki
/// diger oyuncularin verisi korunur. `animals`: hayvan dosyasi (Mobs::save_bytes).
pub fn save_world(
    world: &World,
    spawn: Vec3,
    player: &PlayerState,
    player_name: &str,
    info: &SaveInfo,
    flags: WorldFlags,
    animals: Vec<u8>,
    background: bool,
) -> Result<PathBuf, String> {
    // Istemci host'un dunyasini yazmaz (bkz. save_client_player)
    if info.client_of.is_some() {
        return Err("İstemci dünyayı kaydetmez".to_string());
    }
    let folder = if info.folder.is_empty() {
        safe_folder(&info.name, world.seed)
    } else {
        info.folder.clone()
    };
    let path = saves_dir().join(&folder);
    // Onceki arka plan kaydi bitmeden yenisi yazilmaz (sira korunur); diger
    // oyuncularin verisi diskteki son halinden alinir
    wait_for_background_save();
    let existing = read_meta(&path);
    let meta = build_meta(world, spawn, player, &player_key(player_name), info, flags, existing);
    let meta_bytes = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
    let chunk_bytes = encode_chunks(&world.modified_chunks());
    let map_bytes = world.map.encode();
    if background {
        let dir = path.clone();
        let handle = std::thread::Builder::new()
            .name("save-writer".to_string())
            .spawn(move || {
                if let Err(e) = write_save(&dir, &meta_bytes, &chunk_bytes, &map_bytes, Some(&animals)) {
                    eprintln!("Otomatik kayit basarisiz ({}): {}", dir.display(), e);
                    SAVE_FAILED.store(true, Ordering::Relaxed);
                }
            })
            .map_err(|e| e.to_string())?;
        *LAST_BACKGROUND_SAVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
    } else {
        write_save(&path, &meta_bytes, &chunk_bytes, &map_bytes, Some(&animals))?;
    }
    Ok(path)
}

/// Kayit bilgisi (meta.json icerigi)
/// `existing`: diskteki onceki kayit (diger oyuncular ve sahipsiz eski veri korunur)
fn build_meta(
    world: &World,
    spawn: Vec3,
    player: &PlayerState,
    key: &str,
    info: &SaveInfo,
    flags: WorldFlags,
    existing: Option<SaveMeta>,
) -> SaveMeta {
    let (mut players, unclaimed) = existing.map(|m| (m.players, m.unclaimed)).unwrap_or_default();
    let mut me = save_from_player(player, flags.god_mode);
    me.inventory_layout = INVENTORY_LAYOUT;
    players.insert(key.to_string(), me);
    SaveMeta {
        format: FORMAT_VERSION,
        meta_version: META_VERSION,
        players,
        unclaimed,
        pvp: flags.pvp,
        name: info.name.clone(),
        seed: world.seed,
        rivers: world.rivers,
        tall_trees: world.tall_trees,
        wild_grass: Some(world.wild_grass),
        spawn: [spawn.x, spawn.y, spawn.z],
        god_mode: flags.god_mode,
        created: if info.created > 0 { info.created } else { now_secs() },
        last_played: now_secs(),
        play_time: info.play_time,
        // Eski surumler icin kok alanlar: son kaydeden oyuncu (yeni surum
        // bunlari bir daha okumaz)
        player: player.pos.map(|v| [v.x, v.y, v.z]),
        yaw: player.yaw,
        pitch: player.pitch,
        health: Some(player.health.clamp(0, MAX_HEALTH)),
        inventory: player.inventory.clone(),
        inventory_layout: INVENTORY_LAYOUT,
        xp: player.xp,
        flying: flags.god_mode && player.flying,
        furnaces: world
            .furnaces
            .iter()
            .map(|(c, f)| ([c.0, c.1, c.2], f.clone()))
            .collect(),
        chests: world.chests.iter().map(|(c, ch)| ([c.0, c.1, c.2], ch.clone())).collect(),
        corpses: world.corpses.iter().map(|c| c.to_data()).collect(),
        crops: world.crops.to_list(),
        time_of_day: None,
        clock: Some(world.time_of_day),
        day: world.day,
    }
}

/// Eski world.json'i yeni formata cevirir. Basariliysa eski dosya silinir.
fn migrate_legacy(dir: &Path) -> Result<SaveMeta, String> {
    let legacy_path = dir.join(LEGACY_FILE);
    let bytes = std::fs::read(&legacy_path).map_err(|e| e.to_string())?;
    let file: LegacyFile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    drop(bytes);
    let seed = file.seed;
    let terrain = Terrain { seed, rivers: false, tall_trees: false, wild_grass: false };

    // Her chunk'i uretilen haliyle karsilastir; sadece farkli olanlar kalir.
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);
    let per_thread = file.chunks.len().div_ceil(threads).max(1);
    let modified: Vec<((i32, i32), Vec<u8>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = file
            .chunks
            .chunks(per_thread)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        // v1 kayitlari 64 katmanlik dunyadan
                        .filter(|c| c.blocks.len() == GEN_VOLUME)
                        .filter(|c| gen_chunk_data(c.cx, c.cz, terrain).blocks != c.blocks)
                        .map(|c| ((c.cx, c.cz), rle_encode(&c.blocks)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let meta = SaveMeta {
        format: FORMAT_VERSION,
        meta_version: META_VERSION,
        players: Default::default(),
        unclaimed: None,
        pvp: true,
        name: file.name,
        seed,
        rivers: false,
        tall_trees: false,
        wild_grass: Some(false),
        spawn: file.spawn,
        god_mode: file.god_mode,
        created: 0,
        last_played: 0,
        play_time: 0,
        player: None,
        yaw: 0.0,
        pitch: 0.0,
        health: None,
        inventory: Vec::new(),
        furnaces: Vec::new(),
        chests: Vec::new(),
        corpses: Vec::new(),
        crops: Vec::new(),
        inventory_layout: 0,
        time_of_day: None,
        clock: None,
        day: 0,
        xp: 0,
        flying: false,
    };
    let meta_bytes = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
    // Eski kayitta kesif haritasi yok: bos harita
    let empty_map = crate::map::ExploredMap::default().encode();
    write_save(dir, &meta_bytes, &encode_chunks(&modified), &empty_map, None)?;

    // Yazilani geri okuyup dogrula, ancak ondan sonra eski dosyayi sil.
    let check = std::fs::read(dir.join(CHUNKS_FILE)).map_err(|e| e.to_string())?;
    if decode_chunks(&check)?.len() != modified.len() {
        return Err("Dönüştürme doğrulanamadı".to_string());
    }
    let _ = std::fs::remove_file(&legacy_path);
    Ok(meta)
}

fn read_meta(dir: &Path) -> Option<SaveMeta> {
    let meta_path = dir.join(META_FILE);
    if let Ok(bytes) = std::fs::read(&meta_path) {
        let mut meta = serde_json::from_slice::<SaveMeta>(&bytes).ok()?;
        normalize_meta(&mut meta);
        return Some(meta);
    }
    if dir.join(LEGACY_FILE).is_file() {
        return migrate_legacy(dir).ok();
    }
    None
}

pub fn list_saves() -> Vec<SaveSummary> {
    let mut saves = Vec::new();
    let Ok(entries) = std::fs::read_dir(saves_dir()) else {
        return saves;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() || is_legacy_client_folder(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let Some(meta) = read_meta(&dir) else {
            continue;
        };
        // Eski kayitlarda tarih yok: dosyanin degistirilme zamanini kullan
        let file_time = std::fs::metadata(dir.join(META_FILE))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        saves.push(SaveSummary {
            folder: entry.file_name().to_string_lossy().to_string(),
            name: meta.name,
            seed: meta.seed,
            spawn: meta.spawn,
            god_mode: meta.god_mode,
            created: if meta.created > 0 { meta.created } else { file_time },
            last_played: if meta.last_played > 0 { meta.last_played } else { file_time },
            play_time: meta.play_time,
        });
    }
    // En son oynanan en ustte
    saves.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    saves
}

/// Sadece gorunen ismi degistirir; klasor ayni kalir.
pub fn rename_save(summary: &SaveSummary, new_name: &str) -> Result<(), String> {
    let name = new_name.trim();
    if name.is_empty() {
        return Err("İsim boş olamaz".to_string());
    }
    let dir = saves_dir().join(&summary.folder);
    let mut meta = read_meta(&dir).ok_or_else(|| "Kayıt okunamadı".to_string())?;
    meta.name = name.chars().take(MAX_WORLD_NAME).collect();
    let bytes = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    write_meta(&dir, &bytes)
}

/// Dunyanin tam kopyasini "<isim> (Yedek <tarih>)" adiyla listeye ekler.
/// Geri yuklemek icin yedegi acip oynamak yeterli.
pub fn backup_save(summary: &SaveSummary) -> Result<String, String> {
    let src = saves_dir().join(&summary.folder);
    let mut meta = read_meta(&src).ok_or_else(|| "Kayıt okunamadı".to_string())?;
    let now = now_secs();
    let stamp = format_date_compact(now);
    let folder = {
        let base = format!("{}_yedek_{}", summary.folder, stamp);
        let dir = saves_dir();
        if dir.join(&base).exists() {
            (2..1000)
                .map(|n| format!("{}_{}", base, n))
                .find(|f| !dir.join(f).exists())
                .unwrap_or_else(|| format!("{}_{}", base, now))
        } else {
            base
        }
    };
    let dst = saves_dir().join(&folder);
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(&src).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().is_none_or(|e| e != "tmp") {
            std::fs::copy(&path, dst.join(entry.file_name())).map_err(|e| e.to_string())?;
        }
    }
    let label = format!(" (Yedek {})", format_date(now));
    let keep = MAX_WORLD_NAME.saturating_sub(label.len()).max(4);
    meta.name = format!("{}{}", meta.name.chars().take(keep).collect::<String>(), label);
    // Yedegin kendisi listede asil dunyanin hemen altinda dursun
    meta.last_played = summary.last_played.saturating_sub(1);
    if meta.created == 0 {
        meta.created = summary.created;
    }
    let bytes = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
    write_atomic(&dst.join(META_FILE), &bytes)?;
    Ok(meta.name)
}

/// 3B sahnenin dokusundan kucuk bir logo uretip dunyanin klasorune yazar.
/// (Okunan satirlar zaten ustten alta sirali: cevirmeye gerek yok.)
pub fn save_thumbnail(folder: &str, scene: &macroquad::prelude::Texture2D) -> Result<(), String> {
    // Klasorsuz (or. cok oyunculu istemci) logo yazilmaz: saves/'in kendisine dusmesin
    if folder.is_empty() {
        return Err("Kayıt klasörü yok".to_string());
    }
    let image = scene.get_texture_data();
    let (sw, sh) = (image.width as usize, image.height as usize);
    if sw == 0 || sh == 0 || image.bytes.len() < sw * sh * 4 {
        return Err("Sahne okunamadı".to_string());
    }
    let (tw, th) = ICON_SIZE;
    // Ortadan 16:9 kirp
    let (cw, ch) = if sw * th > sh * tw {
        (sh * tw / th, sh)
    } else {
        (sw, sw * th / tw)
    };
    let (ox, oy) = ((sw - cw) / 2, (sh - ch) / 2);
    let mut out = vec![0u8; tw * th * 4];
    for ty in 0..th {
        let y0 = oy + ty * ch / th;
        let y1 = (oy + (ty + 1) * ch / th).max(y0 + 1);
        for tx in 0..tw {
            let x0 = ox + tx * cw / tw;
            let x1 = (ox + (tx + 1) * cw / tw).max(x0 + 1);
            // Kutu ortalamasi (en fazla 4x4 ornek: buyuk ekranda da hizli)
            let (stepx, stepy) = (((x1 - x0) / 4).max(1), ((y1 - y0) / 4).max(1));
            let mut sum = [0u32; 3];
            let mut n = 0u32;
            for y in (y0..y1).step_by(stepy) {
                for x in (x0..x1).step_by(stepx) {
                    let i = (y * sw + x) * 4;
                    sum[0] += image.bytes[i] as u32;
                    sum[1] += image.bytes[i + 1] as u32;
                    sum[2] += image.bytes[i + 2] as u32;
                    n += 1;
                }
            }
            let o = (ty * tw + tx) * 4;
            out[o] = (sum[0] / n) as u8;
            out[o + 1] = (sum[1] / n) as u8;
            out[o + 2] = (sum[2] / n) as u8;
            out[o + 3] = 255;
        }
    }
    let dir = saves_dir().join(folder);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let icon = macroquad::prelude::Image {
        bytes: out,
        width: tw as u16,
        height: th as u16,
    };
    icon.export_png(dir.join(ICON_FILE).to_string_lossy().as_ref());
    Ok(())
}

pub fn has_thumbnail(folder: &str) -> bool {
    saves_dir().join(folder).join(ICON_FILE).is_file()
}

pub fn load_thumbnail(folder: &str) -> Option<macroquad::prelude::Texture2D> {
    let bytes = std::fs::read(saves_dir().join(folder).join(ICON_FILE)).ok()?;
    let image = macroquad::prelude::Image::from_file_with_format(
        &bytes,
        Some(macroquad::prelude::ImageFormat::Png),
    )
    .ok()?;
    Some(macroquad::prelude::Texture2D::from_image(&image))
}

// ======================= TARIH / SURE YAZIMI =======================

/// Yerel saat dilimi farki (sn). Windows'ta yaz saati dahil.
fn local_offset_secs() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime16([u16; 8]);
        #[repr(C)]
        struct TimeZoneInformation {
            bias: i32,
            standard_name: [u16; 32],
            standard_date: SystemTime16,
            standard_bias: i32,
            daylight_name: [u16; 32],
            daylight_date: SystemTime16,
            daylight_bias: i32,
        }
        extern "system" {
            fn GetTimeZoneInformation(info: *mut TimeZoneInformation) -> u32;
        }
        let mut info: TimeZoneInformation = unsafe { std::mem::zeroed() };
        let mode = unsafe { GetTimeZoneInformation(&mut info) };
        let bias = match mode {
            1 => info.bias + info.standard_bias,
            2 => info.bias + info.daylight_bias,
            0 => info.bias,
            _ => 0,
        };
        -(bias as i64) * 60
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Unix zamani -> (yil, ay, gun, saat, dakika), yerel saat
fn civil(secs: u64) -> (i64, u32, u32, u32, u32) {
    let t = secs as i64 + local_offset_secs();
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    // Howard Hinnant'in days_from_civil tersi
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, (rem / 3600) as u32, ((rem % 3600) / 60) as u32)
}

/// "27.11.2026 14:05"
pub fn format_date(secs: u64) -> String {
    if secs == 0 {
        return "bilinmiyor".to_string();
    }
    let (y, m, d, h, min) = civil(secs);
    format!("{:02}.{:02}.{} {:02}:{:02}", d, m, y, h, min)
}

/// Klasor adlari icin: "20261127_1405"
fn format_date_compact(secs: u64) -> String {
    let (y, m, d, h, min) = civil(secs);
    format!("{}{:02}{:02}_{:02}{:02}", y, m, d, h, min)
}

/// "3 sa 12 dk", "45 dk", "1 dk'dan az"
pub fn format_play_time(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if h > 0 {
        format!("{} sa {} dk", h, m)
    } else if m > 0 {
        format!("{} dk", m)
    } else {
        "1 dk'dan az".to_string()
    }
}

/// Dunya otlu surumde mi kuruldu. Otlar nehirlerden bir gun once geldi: nehirli
/// dunya otludur, nehirsiz olan yalnizca o arada kurulduysa. Daha sonra eski bir
/// surumle kurulan dunya da nehirsizdir, otsuz kalir.
fn has_wild_grass(meta: &SaveMeta) -> bool {
    const GRASS_CAME: u64 = 1_798_401_023;
    const RIVERS_CAME: u64 = 1_798_452_623;
    meta.wild_grass.unwrap_or(meta.rivers || (GRASS_CAME..RIVERS_CAME).contains(&meta.created))
}

/// Kayitli degisiklikleri iceren bos bir dunya dondurur; chunk'lar oyun
/// sirasinda uretilirken bu degisiklikler uzerlerine uygulanir.
/// `player_name`: bu adin oyuncu verisi yuklenir (bkz. player_key, claim_player).
pub fn load_world(summary: &SaveSummary, player_name: &str) -> Result<LoadedWorld, String> {
    let dir = saves_dir().join(&summary.folder);
    let mut meta = read_meta(&dir).ok_or_else(|| "Kayıt okunamadı".to_string())?;
    let mut world = World::new(meta.seed);
    world.rivers = meta.rivers;
    world.tall_trees = meta.tall_trees;
    world.wild_grass = has_wild_grass(&meta);
    let chunks_path = dir.join(CHUNKS_FILE);
    if let Ok(bytes) = std::fs::read(&chunks_path) {
        let (chunks, truncated) = decode_chunks_partial(&bytes)?;
        if truncated {
            // Sonraki kayit kesik dosyanin uzerine yazacak: once ham halini sakla
            // (chunks.bin.bak, chunks.bin.bak.1, ...: eski yedekler ezilmez)
            let backup = (0..1000)
                .map(|n| match n {
                    0 => chunks_path.with_extension("bin.bak"),
                    n => chunks_path.with_extension(format!("bin.bak.{}", n)),
                })
                .find(|p| !p.exists());
            let copied = backup
                .as_ref()
                .filter(|b| std::fs::copy(&chunks_path, b).is_ok());
            match copied {
                Some(b) => eprintln!(
                    "UYARI: {} kesik; {} chunk yuklendi, kopyasi: {}",
                    chunks_path.display(),
                    chunks.len(),
                    b.display()
                ),
                None => eprintln!(
                    "UYARI: {} kesik; {} chunk yuklendi, YEDEKLENEMEDI",
                    chunks_path.display(),
                    chunks.len()
                ),
            }
        }
        for (key, data) in chunks {
            world.stored.insert(key, data);
        }
    }
    for (p, f) in &meta.furnaces {
        world.furnaces.insert((p[0], p[1], p[2]), f.clone().sanitized());
    }
    for (p, c) in &meta.chests {
        world.chests.insert((p[0], p[1], p[2]), c.clone().sanitized());
    }
    world.crops = crate::protocol::Crops::from_list(&meta.crops);
    let corpses = meta.corpses.iter().cloned();
    world.corpses = corpses
        .filter_map(|c| crate::protocol::sanitize_corpse(c, crate::survival::known_item))
        .map(crate::survival::Corpse::from_data)
        .collect();
    // Kesif haritasi (eski kayitlarda yok: bos harita)
    if let Ok(bytes) = std::fs::read(dir.join(MAP_FILE)) {
        world.map = crate::map::ExploredMap::decode(&bytes);
    }
    if let Some(t) = meta.clock.filter(|t| t.is_finite()) {
        world.time_of_day = t.rem_euclid(daytime::HOURS_PER_DAY);
    } else if let Some(t) = meta.time_of_day.filter(|t| t.is_finite()) {
        world.time_of_day = daytime::from_24h(t);
    }
    world.day = meta.day.max(1);
    // Hayvanlar (eski kayitlarda yok: hayvansiz)
    let animals = std::fs::read(dir.join(ANIMALS_FILE)).unwrap_or_default();
    let player = claim_player(&dir, &mut meta, &player_key(player_name))
        .map(|p| player_from_save(&p, meta.god_mode));
    Ok(LoadedWorld {
        world,
        spawn: Vec3::from(meta.spawn),
        god_mode: meta.god_mode,
        pvp: meta.pvp,
        player,
        animals,
    })
}

pub fn delete_save(summary: &SaveSummary) -> Result<(), String> {
    let path = saves_dir().join(&summary.folder);
    if !path.starts_with(saves_dir()) {
        return Err("Invalid save path".to_string());
    }
    std::fs::remove_dir_all(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_names_fold_to_ascii_folders_and_stable_player_keys() {
        // Ekranda "Dünya" kalir, klasor ASCII
        assert_eq!(safe_folder("Yeni Dünya", 1), "Yeni_Dunya");
        assert_eq!(safe_folder("Çağ Şöleni İğne", 1), "Cag_Soleni_Igne");
        assert_eq!(safe_folder("ışık", 7), "isik");
        assert_eq!(safe_folder("ЖЖЖ", 7), "world_7");
        // Ayni ad her zaman ayni anahtar; bas / son bosluk ve buyuk harf farki yok
        assert_eq!(player_key(" Şükrü "), player_key("şükrü"));
        assert_eq!(player_key("ÇAĞ"), player_key("çağ"));
        assert_eq!(player_key("Ali"), "ali");
    }

    /// Elle calistirilir: MIGRATE_DIR=<eski kayit klasorunun KOPYASI>
    #[test]
    #[ignore]
    fn migrate_legacy_copy() {
        let dir = PathBuf::from(std::env::var("MIGRATE_DIR").unwrap());
        let started = std::time::Instant::now();
        let meta = migrate_legacy(&dir).unwrap();
        let bytes = std::fs::read(dir.join(CHUNKS_FILE)).unwrap();
        let chunks = decode_chunks(&bytes).unwrap();
        println!(
            "MIGRATED name={} seed={} modified_chunks={} chunks.bin={} bytes in {:.2}s",
            meta.name,
            meta.seed,
            chunks.len(),
            bytes.len(),
            started.elapsed().as_secs_f32()
        );
        assert!(!dir.join(LEGACY_FILE).exists());
    }

    #[test]
    fn civil_date_and_play_time() {
        // 27.11.2026 12:00 UTC
        let utc = 1_795_780_800i64;
        let local = (utc - local_offset_secs()) as u64;
        assert_eq!(civil(local), (2026, 11, 27, 12, 0));
        assert_eq!(format_play_time(30), "1 dk'dan az");
        assert_eq!(format_play_time(45 * 60), "45 dk");
        assert_eq!(format_play_time(3 * 3600 + 12 * 60), "3 sa 12 dk");
    }

    fn sample_player(flying: bool) -> PlayerState {
        PlayerState {
            pos: Some(Vec3::new(1.0, 80.0, 2.0)),
            yaw: 0.5,
            pitch: 0.1,
            health: MAX_HEALTH,
            inventory: Vec::new(),
            inventory_layout: INVENTORY_LAYOUT,
            xp: 3,
            flying,
            selected: 4,
            hunger: 7,
            energy: 0.0,
            spawn: Some(Vec3::new(5.0, 20.5, -3.0)),
        }
    }

    fn flags(god_mode: bool) -> WorldFlags {
        WorldFlags { god_mode, pvp: true }
    }

    /// JSON gidip gelsin (diske yazmadan); read_meta gibi normalize edilir
    fn reread(meta: &SaveMeta) -> SaveMeta {
        let bytes = serde_json::to_vec_pretty(meta).unwrap();
        let mut back: SaveMeta = serde_json::from_slice(&bytes).unwrap();
        normalize_meta(&mut back);
        back
    }

    /// Bos, testlere ozel gecici kayit klasoru
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("newdawn_test_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn meta_roundtrip_keeps_flying_in_god_mode() {
        let world = World::new(7);
        let info = SaveInfo { name: "ucus".to_string(), ..Default::default() };
        let roundtrip = |god_mode: bool, flying: bool| {
            let meta = reread(&build_meta(&world, Vec3::ZERO, &sample_player(flying), "ali", &info, flags(god_mode), None));
            player_from_save(&meta.players["ali"], meta.god_mode)
        };
        let back = roundtrip(true, true);
        assert!(back.flying, "god modunda ucarken cikinca ucarak donmeli");
        assert_eq!(back, sample_player(true), "tum alanlar gidip gelir");
        assert!(!roundtrip(true, false).flying);
        assert!(!roundtrip(false, true).flying, "survival'da ucma geri yuklenmez");
    }

    #[test]
    fn two_names_keep_separate_players() {
        let world = World::new(7);
        let info = SaveInfo { name: "ortak".to_string(), ..Default::default() };
        let mut ali = sample_player(false);
        ali.inventory = vec![(0, crate::WOODEN_PICKAXE, 1), (11, crate::STONE, 30)];
        ali.health = 2;
        let mut veli = sample_player(false);
        veli.inventory = vec![(3, crate::DIRT, 5)];
        veli.pos = Some(Vec3::new(-5.0, 40.0, 9.0));
        // Ali kaydeder, sonra Veli ayni dunyayi kaydeder: Ali'ninki korunur
        let first = reread(&build_meta(&world, Vec3::ZERO, &ali, &player_key("Ali"), &info, flags(false), None));
        let both = reread(&build_meta(&world, Vec3::ZERO, &veli, &player_key("Veli"), &info, flags(false), Some(first)));
        let dir = temp_dir("names");
        let mut meta = both.clone();
        let got = |meta: &mut SaveMeta, name: &str| claim_player(&dir, meta, &player_key(name)).map(|p| player_from_save(&p, false));
        assert_eq!(got(&mut meta, "Ali"), Some(ali.clone()));
        assert_eq!(got(&mut meta, " ALI "), Some(ali), "ad buyuk/kucuk harf ve bosluk farki gozetmez");
        assert_eq!(got(&mut meta, "Veli"), Some(veli));
        assert_eq!(got(&mut meta, "Ayse"), None, "yeni ad bos envanterle dogus noktasinda baslar");
        assert!(!dir.join(META_FILE).exists(), "sahipsiz veri yokken diske yazilmaz");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Otlardan once (ya da sonra ama eski bir surumle) kurulan dunya otsuz kalir
    #[test]
    fn worlds_from_before_the_grass_stay_bare() {
        let grass = |fields: &str| {
            let text = format!(r#"{{"format":2,"name":"A","seed":5,"spawn":[0.0,30.0,0.0]{fields}}}"#);
            has_wild_grass(&serde_json::from_str(&text).unwrap())
        };
        assert!(!grass("") && !grass(r#","created":1795774994"#));
        assert!(grass(r#","created":1798410000"#), "otlu, nehirsiz surum");
        assert!(!grass(r#","created":1798573548"#), "sonradan eski surumle");
        assert!(grass(r#","created":1798573548,"rivers":true"#));
        assert!(!grass(r#","rivers":true,"wild_grass":false"#));
    }

    /// Eski (v2) kayit: tek oyuncu verisi ilk acan ada BIR KEZ gecer, can
    /// (0..10) aynen kalir; kalpli (v3) kayitta bir kez ikiyle carpilir.
    #[test]
    fn legacy_save_migrates_once() {
        let dir = temp_dir("legacy");
        let legacy = br#"{"format":2,"name":"Eski","seed":5,"spawn":[0.0,30.0,0.0],
            "player":[3.0,40.0,4.0],"yaw":0.25,"pitch":0.0,"health":7,
            "inventory":[[11,1,20],[35,2,3]],"inventory_layout":2,"xp":12,"flying":false}"#;
        std::fs::write(dir.join(META_FILE), legacy).unwrap();
        // Iki kez okumak (kaydetmeden) ayni sonucu verir
        for _ in 0..2 {
            let meta = read_meta(&dir).unwrap();
            assert_eq!(meta.meta_version, META_VERSION);
            assert_eq!(meta.unclaimed.as_ref().unwrap().health, Some(7));
        }
        let mut meta = read_meta(&dir).unwrap();
        let ali = claim_player(&dir, &mut meta, "ali").map(|p| player_from_save(&p, false)).unwrap();
        assert_eq!(ali.health, 7);
        assert_eq!(ali.pos, Some(Vec3::new(3.0, 40.0, 4.0)));
        assert_eq!(ali.inventory, vec![(11, 1, 20), (35, 2, 3)]);
        assert_eq!(ali.xp, 12);
        // Diske yazildi: yeniden okununca Ali'nin, can yine 7
        for _ in 0..2 {
            let mut again = read_meta(&dir).unwrap();
            assert!(again.unclaimed.is_none());
            assert_eq!(claim_player(&dir, &mut again, "ali").unwrap().health, Some(7));
            assert_eq!(claim_player(&dir, &mut again, "veli"), None, "eski veri ikinci ada gecmez");
        }
        // v3 (kalp) kaydi: 3 kalp -> 6 puan, bir kez; secili sag yuva kayar
        let v3 = br#"{"format":3,"meta_version":3,"name":"Kalp","seed":5,"spawn":[0.0,30.0,0.0],
            "players":{"ali":{"health":3,"selected":9,"inventory_layout":2}}}"#;
        let mut kalp: SaveMeta = serde_json::from_slice(v3).unwrap();
        normalize_meta(&mut kalp);
        let kalp = reread(&kalp);
        assert_eq!(kalp.players["ali"].health, Some(6));
        assert_eq!(player_from_save(&kalp.players["ali"], false).selected, 11);
        // Kaydedilen yeni bicim yeniden okununca can degismez
        let world = World::new(5);
        let info = SaveInfo { name: "Eski".to_string(), ..Default::default() };
        let mut p = sample_player(false);
        p.health = 3;
        let saved = reread(&reread(&build_meta(&world, Vec3::ZERO, &p, "ali", &info, flags(false), Some(again_meta(&dir)))));
        assert_eq!(saved.players["ali"].health, Some(3));
        assert!(saved.pvp, "eski kayitta PvP acik");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Eski surume donus: yeni kayit kok alanlari da yazar (can dahil),
    /// yeni surum onlari okumaz; eski meta.json ilk yazmada bir kez yedeklenir.
    #[test]
    fn downgrade_keeps_root_fields_and_backs_up_old_meta_once() {
        let dir = temp_dir("downgrade");
        let legacy = br#"{"format":2,"name":"Eski","seed":5,"spawn":[0.0,30.0,0.0],
            "player":[3.0,40.0,4.0],"health":7,"inventory":[[11,1,20]],"inventory_layout":2}"#;
        std::fs::write(dir.join(META_FILE), legacy).unwrap();
        let world = World::new(5);
        let info = SaveInfo { name: "Eski".to_string(), ..Default::default() };
        let mut p = sample_player(false);
        p.health = 3;
        p.inventory = vec![(3, crate::DIRT, 7)];
        let save = |p: &PlayerState| {
            let meta = build_meta(&world, Vec3::ZERO, p, "ali", &info, flags(false), read_meta(&dir));
            let bytes = serde_json::to_vec_pretty(&meta).unwrap();
            write_save(&dir, &bytes, &encode_chunks(&[]), &[], None).unwrap();
        };
        save(&p);
        save(&p);
        let bak = dir.join("meta.json.bak");
        assert_eq!(std::fs::read(&bak).unwrap(), legacy.to_vec(), "eski meta.json yedeklendi");
        assert!(!dir.join("meta.json.bak.1").exists(), "yedek bir kez alinir");
        // Kok alanlar diskte: eski surum son kaydedeni gorur
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(META_FILE)).unwrap()).unwrap();
        assert_eq!(raw["health"], 3);
        assert_eq!(raw["inventory"], serde_json::json!([[3, crate::DIRT, 7]]));
        assert_eq!(raw["player"], serde_json::json!([1.0, 80.0, 2.0]));
        // Yeni surum kok alanlari okumaz: players'taki deger gecerli
        let mut json = raw.clone();
        json["health"] = serde_json::json!(1);
        json["inventory"] = serde_json::json!([]);
        let mut meta: SaveMeta = serde_json::from_value(json).unwrap();
        normalize_meta(&mut meta);
        let ali = player_from_save(&claim_player(&dir, &mut meta, "ali").unwrap(), false);
        assert_eq!((ali.health, ali.inventory.clone()), (3, vec![(3, crate::DIRT, 7)]));
        // Eski surum kaydedip players'i silerse: kok alanlar yeniden sahipsiz veri olur
        let mut old_exe = raw;
        let obj = old_exe.as_object_mut().unwrap();
        // (eski surum bilmedigi alanlari yazmaz)
        for k in ["players", "meta_version", "unclaimed", "pvp"] {
            obj.remove(k);
        }
        let mut meta: SaveMeta = serde_json::from_value(old_exe).unwrap();
        normalize_meta(&mut meta);
        let back = meta.unclaimed.expect("eski surumun verisi kaybolmaz");
        assert_eq!((back.health, back.inventory), (Some(3), vec![(3, crate::DIRT, 7)]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn again_meta(dir: &Path) -> SaveMeta {
        read_meta(dir).unwrap()
    }

    /// Tokluk gidip gelir; alani olmayan eski kayit tam toklukla, bozuk deger kirpilarak acilir
    #[test]
    fn hunger_roundtrip_and_old_saves_start_full() {
        let world = World::new(3);
        let info = SaveInfo { name: "aclik".to_string(), ..Default::default() };
        for food in [0, 3, MAX_FOOD] {
            let mut p = sample_player(false);
            p.hunger = food;
            let meta = reread(&build_meta(&world, Vec3::ZERO, &p, "ali", &info, flags(false), None));
            assert_eq!(player_from_save(&meta.players["ali"], false).hunger, food);
        }
        // Eski oyuncu kaydi (hunger alani yok) -> tam
        let old: PlayerSave = serde_json::from_str(r#"{"pos":[1.0,80.0,2.0],"health":4}"#).unwrap();
        assert_eq!(old.hunger, None);
        assert_eq!(player_from_save(&old, false).hunger, MAX_FOOD);
        // Bozuk deger kirpilir
        let bad: PlayerSave = serde_json::from_str(r#"{"hunger":99}"#).unwrap();
        assert_eq!(player_from_save(&bad, false).hunger, MAX_FOOD);
        let bad: PlayerSave = serde_json::from_str(r#"{"hunger":-5}"#).unwrap();
        assert_eq!(player_from_save(&bad, false).hunger, 0);
    }

    /// Cikip girmek enerjiyi doldurmaz; alani olmayan eski kayit tam acilir
    #[test]
    fn energy_survives_leaving_the_world() {
        let info = SaveInfo { name: "enerji".to_string(), ..Default::default() };
        let meta = reread(&build_meta(&World::new(3), Vec3::ZERO, &sample_player(false), "ali", &info, flags(false), None));
        assert_eq!(player_from_save(&meta.players["ali"], false).energy, 0.0);
        let read = |json: &str| player_from_save(&serde_json::from_str(json).unwrap(), false).energy;
        assert_eq!([read("{}"), read(r#"{"energy":99}"#), read(r#"{"energy":-5}"#)], [MAX_ENERGY as f32, MAX_ENERGY as f32, 0.0]);
    }

    #[test]
    fn chunk_file_roundtrip() {
        let a = rle_encode(&gen_chunk_data(1, 2, 3.into()).blocks);
        let b = rle_encode(&gen_chunk_data(-4, 5, 3.into()).blocks);
        let encoded = encode_chunks(&[((1, 2), a.clone()), ((-4, 5), b.clone())]);
        let decoded = decode_chunks(&encoded).unwrap();
        assert_eq!(decoded, vec![((1, 2), a), ((-4, 5), b)]);
    }

    #[test]
    fn animal_file_written_with_world_and_kept_when_absent() {
        use crate::mobs::{decode_saved, MobKind, Mobs};
        let dir = temp_dir("animals");
        let mut mobs = Mobs::new();
        mobs.spawn(MobKind::Cow, Vec3::new(1.0, 20.5, 2.0), 0.3);
        mobs.spawn(MobKind::Sheep, Vec3::new(-7.0, 20.5, 9.0), -2.0);
        let bytes = b"{}".to_vec();
        write_save(&dir, &bytes, &encode_chunks(&[]), &[], Some(&mobs.save_bytes())).unwrap();
        let back = decode_saved(&std::fs::read(dir.join(ANIMALS_FILE)).unwrap());
        assert_eq!(back, mobs.saved());
        // Hayvan verisi verilmeyen yazma (eski kayit cevirme) dosyaya dokunmaz
        write_save(&dir, &bytes, &encode_chunks(&[]), &[], None).unwrap();
        assert_eq!(decode_saved(&std::fs::read(dir.join(ANIMALS_FILE)).unwrap()).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Istemci host'un dunyasini yazmaz: oyuncu verisi saves/ disinda, sunucu
    /// (seed) ve ada gore; eski surumun multiplayer_<seed> kopyasi listede
    /// gizli ama oyuncu verisi bir kez okunur.
    #[test]
    fn client_keeps_only_player_data_outside_saves() {
        let root = temp_dir("client");
        let (store, saves) = (root.join("istemci"), root.join("saves"));
        let mut ali = sample_player(false);
        ali.inventory = vec![(0, crate::WOODEN_PICKAXE, 1), (12, crate::STONE, 40)];
        ali.xp = 9;
        assert_eq!(load_client_player_in(&store, &saves, 77, "Ali"), None, "yeni oyuncu");
        save_client_player_in(&store, 77, "Ali", &ali, 120).unwrap();
        save_client_player_in(&store, 77, "Veli", &sample_player(false), 130).unwrap();
        assert_eq!(load_client_player_in(&store, &saves, 77, " ali "), Some(ali.clone()));
        assert_eq!(load_client_player_in(&store, &saves, 78, "Ali"), None, "baska sunucu");
        assert_eq!(read_client_record(&store, 77).unwrap().play_time, 130);
        // Sadece oyuncu dosyasi: dunya (meta.json / chunks.bin) yok
        let files: Vec<_> = std::fs::read_dir(&store).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(files, vec![std::ffi::OsString::from("sunucu_77.json")]);
        assert!(!saves.exists());
        // Eski surumun saves/multiplayer_5 kopyasi: listede gizli, envanter okunur
        let legacy_dir = saves.join("multiplayer_5");
        std::fs::create_dir_all(&legacy_dir).unwrap();
        let world = World::new(5);
        let info = SaveInfo { name: "multiplayer_5".to_string(), ..Default::default() };
        let meta = build_meta(&world, Vec3::ZERO, &ali, "ali", &info, flags(false), None);
        std::fs::write(legacy_dir.join(META_FILE), serde_json::to_vec(&meta).unwrap()).unwrap();
        assert_eq!(load_client_player_in(&store, &saves, 5, "Ali").map(|p| p.inventory), Some(ali.inventory.clone()));
        assert!(is_legacy_client_folder("multiplayer_5") && is_legacy_client_folder("multiplayer_4294967295"));
        assert!(!is_legacy_client_folder("multiplayer_") && !is_legacy_client_folder("multiplayer_ev"));
        assert!(!is_legacy_client_folder("Paylasilan_Dunya_5") && !is_legacy_client_folder("Yeni_Dunya"));
        // Istemci SaveInfo ile dunya yazilamaz
        let client = SaveInfo { client_of: Some(5), ..Default::default() };
        assert!(save_world(&world, Vec3::ZERO, &ali, "ali", &client, flags(false), Vec::new(), false).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 64 blokluk dunyadan kalma chunks.bin (v2, 16384 baytlik chunk'lar):
    /// 512'lik dunyada aynen yuklenir (ustu hava), uzerine yuksek yapi konur ve
    /// yeniden kaydedilip okunur.
    #[test]
    fn old_64_high_chunk_file_loads_into_tall_world() {
        use crate::world::{idx, rle_decode, CHUNK_VOLUME};
        let seed = 3;
        let mut old = gen_chunk_data(0, 0, seed.into()).blocks;
        assert_eq!(old.len(), 16 * 64 * 16, "eski bicim: 64 katman");
        old[idx(2, 63, 2)] = crate::PLANKS; // eski dunyanin tavanindaki blok
        old[idx(5, 1, 5)] = crate::AIR;
        // Eski surumun yazdigi dosya: ayni duzen, surum 2
        let mut file = Vec::new();
        file.extend_from_slice(CHUNKS_MAGIC);
        file.extend_from_slice(&2u32.to_le_bytes());
        file.extend_from_slice(&1u32.to_le_bytes());
        let rle = rle_encode(&old);
        for v in [0i32, 0, rle.len() as i32] {
            file.extend_from_slice(&v.to_le_bytes());
        }
        file.extend_from_slice(&rle);
        let chunks = decode_chunks(&file).unwrap();
        assert_eq!(chunks.len(), 1, "eski chunk gecerli sayilmali");

        let mut world = World::new(seed);
        for (key, data) in chunks {
            world.stored.insert(key, data);
        }
        for cz in -1..=1 {
            for cx in -1..=1 {
                world.accept_generated(cx, cz, gen_chunk_data(cx, cz, seed.into()).blocks);
            }
        }
        assert!(world.chunks[&(0, 0)].modified);
        assert_eq!(world.get(2, 63, 2), crate::PLANKS);
        assert_eq!(world.get(5, 1, 5), crate::AIR);
        assert_eq!(world.get(2, 64, 2), crate::AIR, "eski dunyanin ustu hava");
        assert_eq!(world.get(2, 400, 2), crate::AIR);
        // Uzerine yuksek blok; kaydet -> oku
        world.set(2, 400, 2, crate::STONE);
        let encoded = encode_chunks(&world.modified_chunks());
        let back = decode_chunks(&encoded).unwrap();
        assert_eq!(back.len(), 1);
        let blocks = rle_decode_chunk(&back[0].1).unwrap();
        assert!(blocks.len() > 16 * 64 * 16 && blocks.len() <= CHUNK_VOLUME);
        assert_eq!(blocks[idx(2, 400, 2)], crate::STONE);
        assert_eq!(blocks[idx(2, 63, 2)], crate::PLANKS);
        // Yuksek blok kirilinca kayit yine 64 katman: eski surum de okuyabilir
        world.set(2, 400, 2, crate::AIR);
        let again = world.modified_chunks();
        assert!(rle_decode(&again[0].1, 16 * 64 * 16).is_some());
    }

    #[test]
    fn truncated_chunk_file_keeps_valid_prefix() {
        let a = rle_encode(&gen_chunk_data(1, 2, 3.into()).blocks);
        let b = rle_encode(&gen_chunk_data(-4, 5, 3.into()).blocks);
        let encoded = encode_chunks(&[((1, 2), a.clone()), ((-4, 5), b.clone())]);
        let first_end = 12 + 12 + a.len();

        // Her kesme noktasinda: panik yok, saglam onek doner
        for cut in 12..encoded.len() {
            let (chunks, truncated) = decode_chunks_partial(&encoded[..cut]).unwrap();
            assert!(truncated, "kesim {cut}");
            let expected = if cut >= first_end { 1 } else { 0 };
            assert_eq!(chunks.len(), expected, "kesim {cut}");
            if expected == 1 {
                assert_eq!(chunks[0], ((1, 2), a.clone()));
            }
        }
        // Basligi bile olmayan dosya taninmaz
        assert!(decode_chunks(&encoded[..8]).is_err());

        // Sayi verinin icerdiginden buyuk
        let mut more = encoded.clone();
        more[8..12].copy_from_slice(&1000u32.to_le_bytes());
        let (chunks, truncated) = decode_chunks_partial(&more).unwrap();
        assert!(truncated);
        assert_eq!(chunks, vec![((1, 2), a.clone()), ((-4, 5), b.clone())]);

        // Ikinci chunk'in uzunlugu dosya sonunu asiyor (u32::MAX dahil)
        for bad_len in [b.len() as u32 + 1, u32::MAX] {
            let mut past = encoded.clone();
            let len_at = first_end + 8;
            past[len_at..len_at + 4].copy_from_slice(&bad_len.to_le_bytes());
            let chunks = decode_chunks(&past).unwrap();
            assert_eq!(chunks, vec![((1, 2), a.clone())]);
        }
    }
}
