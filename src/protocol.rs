//! Oyun ile dedicated sunucunun ORTAK ag protokolu.
//! Hem `src/multiplayer/` hem `src/bin/new_dawn_server.rs` bu dosyayi kullanir,
//! boylece iki taraftaki mesaj tanimlari birbirinden kopamaz.
#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

// Hayvan (inek, koyun) mesajlarinin yardimcilari: ayri dosya (bu dosya buyuk)
#[path = "protocol_mobs.rs"]
mod mob_proto;
pub use mob_proto::*;

/// Protokol degisince artir: eski surumle yeni surum birbirine baglanmaz
/// (yanlis yorumlanan mesajlar yerine temiz bir "baglanamadi" olur).
/// (Herkes araziyi kendi uretir: dunya uretimi degisince de artirilmali.)
pub const PROTOCOL_ID: u64 = 0x4D43_4441_576D; // + otsuz eski dunyalar
pub const DEFAULT_PORT: u16 = 5000;
pub const MAX_CLIENTS: usize = 16;
pub const MAX_NAME_CHARS: usize = 16;
pub const MAX_CHAT_CHARS: usize = 200;
/// Bir oyuncunun blok degistirebilecegi en fazla uzaklik (hile / saldiri korumasi)
pub const MAX_REACH: f32 = 10.0;

/// Tek seferde yere atilabilecek en fazla esya (tum envanter: 35 yuva x 64)
pub const MAX_DROP_COUNT: u32 = 64 * 37;
/// Esya, atan oyuncunun gozunden en fazla bu kadar uzakta dogabilir
pub const MAX_DROP_DISTANCE: f32 = 10.0;
/// Atilan esyanin en fazla hizi (blok / sn); fazlasi kirpilir
pub const MAX_ITEM_SPEED: f32 = 12.0;
/// Esya toplama: oyuncu (ayak) ile esyanin BILINEN son konumu arasindaki en
/// fazla YATAY uzaklik. Esyalar her oyuncuda yerel fizikle hareket eder, host
/// sadece dogdugu yeri (ya da host'un bildirdigi konumu) bilir: bu yuzden
/// gercek toplama mesafesinden (~1.5) bilerek cok genis.
pub const MAX_PICKUP_DISTANCE: f32 = 6.0;
/// Toplamada izin verilen dikey fark (esya yamactan / ucurumdan dusebilir)
pub const MAX_PICKUP_HEIGHT: f32 = 16.0;
/// Yerdeki esya bu kadar saniye sonra kaybolur (herkese ItemRemove)
pub const ITEM_LIFETIME_SECS: u64 = 300;
/// Ayni anda yerde en fazla bu kadar esya; dolunca en eskisi silinir
pub const MAX_WORLD_ITEMS: usize = 1024;
/// Host / sunucu her saniye bir Heartbeat yollar
pub const HEARTBEAT_INTERVAL_MS: u64 = 1000;
/// Istemci bu kadar saniye host'tan HICBIR mesaj almazsa baglantiyi kopmus sayar
pub const HOST_SILENCE_TIMEOUT_SECS: u64 = 5;
/// Istemciye gosterilen kopma metni (host sustu)
pub const LOST_CONNECTION_TEXT: &str = "Sunucuyla baglanti koptu";
/// Host / sunucu kapanirken istemcilere giden sebep
pub const HOST_CLOSED_TEXT: &str = "Host oyunu kapatti";

/// Kodun kendi esya id'leri (blocks.rs ile ayni; multiplayer/mod.rs derleme aninda kontrol eder)
pub const ITEM_COAL: u8 = 100;
pub const ITEM_WOODEN_PICKAXE: u8 = 101;
pub const ITEM_RAW_BEEF: u8 = 102;
pub const ITEM_COOKED_BEEF: u8 = 103;
pub const ITEM_WOODEN_AXE: u8 = 104;
pub const ITEM_WOODEN_SHOVEL: u8 = 105;
/// Oyunun kendi esyalarinin son numarasi (100..=ITEM_LAST; blocks.rs ile ayni)
pub const ITEM_LAST: u8 = 120;

/// Bir oyuncunun her karede (20 Hz) yayinlanan durumu.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct PlayerStateData {
    /// Ayak konumu
    pub p: [f32; 3],
    /// Radyan (oyuncunun kamerasi ile ayni olcu)
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default)]
    pub crouch: bool,
    #[serde(default)]
    pub flying: bool,
    /// Surunuyor mu (1 blokluk bosluk)
    #[serde(default)]
    pub crawl: bool,
    /// Tutunup ciktigi kenar
    #[serde(default)]
    pub ledge: Option<[f32; 3]>,
    /// Elde tutulan esya id'si (0 = bos el)
    #[serde(default)]
    pub held: u8,
    /// Kol vurusu sayaci (sarmali). Alici, deger DEGISINCE bir vurus oynatir.
    #[serde(default)]
    pub swing_seq: u8,
    #[serde(default)]
    pub dead: bool,
    /// God modunda mi? (PvP: god modundaki oyuncu vuramaz ve vurulamaz)
    #[serde(default)]
    pub god: bool,
}

/// Karakter gorunumu (character.rs `Look` ile ayni alanlar, 0..255 renk).
/// Donusum oyun tarafinda: multiplayer/mod.rs `skin_from_look` / `look_from_skin`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinData {
    pub skin: [u8; 3],
    pub hair: [u8; 3],
    pub shirt: [u8; 3],
    pub pants: [u8; 3],
    pub shoes: [u8; 3],
    pub eyes: [u8; 3],
}

/// 0..1 renk -> 0..255 (multiplayer/mod.rs'teki Look donusumu de bunu kullanir)
pub fn color_to_u8(r: f32, g: f32, b: f32) -> [u8; 3] {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [c(r), c(g), c(b)]
}

impl Default for SkinData {
    /// Varsayilan karakter renkleri. TEK kaynak: character.rs `Look::local()`
    /// bundan uretilir (yerel model ile agdaki gorunum ayni kalir).
    fn default() -> Self {
        SkinData {
            skin: [227, 180, 140],
            hair: [122, 82, 48],
            shirt: [91, 100, 67],
            pants: [74, 63, 53],
            shoes: [90, 56, 32],
            eyes: [75, 122, 82],
        }
    }
}

/// Olum sebebinin ag kodu (Died mesajindaki u8). Oyundaki TEK olum sebebi
/// tipi `survival::DeathCause`; ona `DeathCause::wire()` ile cevrilir. Burada
/// ikinci bir enum yok (dedicated sunucu survival modulunu bilmez, iki tip ayrisamaz).
pub const DEATH_FALL: u8 = 0;
pub const DEATH_VOID: u8 = 1;
/// Diger / mod betigi (bilinmeyen kodlar da boyle sayilir)
pub const DEATH_OTHER: u8 = 2;
/// Baska bir oyuncu oldurdu (Died.killer). Olduren host'un kaydindan dogrulanir.
pub const DEATH_PVP: u8 = 3;
/// Aclik: tokluk 0'da kalinca can azalir
pub const DEATH_STARVE: u8 = 4;
/// Bogulma: su altinda nefes bitti
pub const DEATH_DROWN: u8 = 5;
pub const DEATH_ZOMBIE: u8 = 6;

// ---------------------------------------------------------------- PvP
/// Vurus: saldiranin ve hedefin (ayak) konumlari arasi en fazla uzaklik.
/// Istemcideki erim 3.5; ag gecikmesi icin pay birakildi.
pub const ATTACK_REACH: f32 = 4.5;
/// Ayni saldiranin iki vurusu arasi en az sure (host / sunucu). Istemci 0.5 sn'de bir gonderir.
pub const ATTACK_COOLDOWN_MS: u64 = 500;
/// Istemci tarafinda vurus araligi (sn): host'un sinirina takilmasin diye biraz uzun
pub const CLIENT_ATTACK_INTERVAL: f32 = 0.55;
/// Bir vurusun hasari (can puani)
pub const PVP_DAMAGE: u8 = 2;
/// Olumden en fazla bu kadar sn once vuran oyuncu olduren sayilir
pub const KILL_CREDIT_SECS: u64 = 10;

/// Sunucunun tablosundaki bir oyuncu (vurus dogrulamasi icin): son durumdan
/// ayak konumu, olu mu, god modunda mi
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Fighter {
    pub p: [f32; 3],
    pub dead: bool,
    pub god: bool,
}

impl Fighter {
    pub fn alive(p: [f32; 3]) -> Self {
        Fighter { p, dead: false, god: false }
    }
}

/// Vurus istegi gecerli mi? (host ve dedicated sunucu ayni kurali kullanir)
/// `attacker` / `target`: sunucunun KENDI tablosundaki oyuncular (Fighter);
/// istemcinin yolladigi koordinata guvenilmez. God modundaki oyuncu vuramaz
/// ve vurulamaz. `last_attack`: bu saldiranin kabul edilen son vurusu.
/// Gecerliyse hedefin itilecegi yatay birim yonu doner.
pub fn validate_attack(
    pvp: bool,
    attacker_id: u64,
    target_id: u64,
    attacker: Option<Fighter>,
    target: Option<Fighter>,
    last_attack: Option<Instant>,
    now: Instant,
) -> Option<[f32; 3]> {
    if !pvp || attacker_id == target_id {
        return None;
    }
    let (att, tgt) = (attacker?, target?);
    let (a, t) = (att.p, tgt.p);
    // God modundaki oyuncu vurabilir ama vurulamaz
    if att.dead || tgt.dead || tgt.god || !valid_position(a) || !valid_position(t) {
        return None;
    }
    let d = [t[0] - a[0], t[1] - a[1], t[2] - a[2]];
    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > ATTACK_REACH * ATTACK_REACH {
        return None;
    }
    if last_attack.is_some_and(|l| now.saturating_duration_since(l) < Duration::from_millis(ATTACK_COOLDOWN_MS)) {
        return None;
    }
    let h = (d[0] * d[0] + d[2] * d[2]).sqrt();
    Some(if h > 1e-4 { [d[0] / h, 0.0, d[2] / h] } else { [0.0; 3] })
}

/// Uzaktan gelen itme yonu: sonlu degilse sifir, yatay ve en fazla birim uzunluk
pub fn sanitize_knockback(dir: [f32; 3]) -> [f32; 3] {
    if !dir.iter().all(|v| v.is_finite()) {
        return [0.0; 3];
    }
    let h = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
    if h > 1.0 {
        [dir[0] / h, 0.0, dir[2] / h]
    } else {
        [dir[0], 0.0, dir[2]]
    }
}

/// Died mesajinda olduren olarak gosterilen oyuncu dogru mu? Sadece sunucu
/// bu olene son KILL_CREDIT_SECS icinde gercekten o oyuncunun vurusunu
/// ilettiyse kabul (oyuncu baskasini "katil" gosteremez).
pub fn credited_killer(claimed: Option<u64>, last_hurt_by: Option<(u64, Instant)>, now: Instant) -> Option<u64> {
    let (by, at) = last_hurt_by?;
    (claimed == Some(by) && now.saturating_duration_since(at) <= Duration::from_secs(KILL_CREDIT_SECS)).then_some(by)
}

/// "[Ölüm] Ali, Veli tarafından öldürüldü" (isimler sunucunun tablosundan)
pub fn kill_text(victim: &str, killer: &str) -> String {
    format!("[Ölüm] {}, {} tarafından öldürüldü", victim, killer)
}

/// PvP acildi / kapandi satiri
pub fn pvp_text(on: bool) -> String {
    format!("[Ağ] PvP {}", if on { "açık" } else { "kapalı" })
}

fn default_true() -> bool {
    true
}

// ---------------------------------------------------------------- sesli sohbet
/// Bir ses karesinin bayt sayisi: 20 ms, 16 kHz mono, IMA ADPCM 4 bit
/// (3 bayt baslik: ilk ornek i16 + adim numarasi, sonra 320 ornek x 4 bit).
/// Bicim oyunda src/voice/codec.rs'te; sunucu sadece boyutu denetler.
pub const VOICE_FRAME_BYTES: usize = 3 + 320 / 2;
/// IMA ADPCM adim tablosunun son numarasi (baslikta daha buyugu bozuk kare)
pub const VOICE_MAX_STEP_INDEX: u8 = 88;
/// Ses mesajinin ikili bicim isareti. JSON mesajlari hep '{' ya da '"' ile
/// baslar; bu bayt ile baslayan mesaj Voice'tur (bkz. encode / decode).
const VOICE_TAG: u8 = 0xF7;
/// Ikili Voice basligi: isaret (1) + id (8) + seq (4)
const VOICE_HEADER: usize = 1 + 8 + 4;

/// Ses karesi gecerli bicimde mi? (boyut ve baslik)
pub fn valid_voice_frame(data: &[u8]) -> bool {
    data.len() == VOICE_FRAME_BYTES && data[2] <= VOICE_MAX_STEP_INDEX
}

/// Istemciden gelen ses karesi (host ve dedicated sunucu ayni kural):
/// gecerliyse GERCEK gonderen numarasiyla digerlerine dagitilacak mesaj.
/// Istemcinin yazdigi id yok sayilir (kimse baskasinin sesiyle konusamaz).
pub fn forward_voice(sender: u64, seq: u32, data: Vec<u8>) -> Option<Msg> {
    valid_voice_frame(&data).then_some(Msg::Voice { id: sender, seq, data })
}

// ---------------------------------------------------------------- esya toplama gecikmesi
/// Ag esyasinin toplanamama suresi (sn): en az / en fazla
pub const MIN_PICKUP_DELAY: f32 = 0.5;
pub const MAX_PICKUP_DELAY: f32 = 3.0;

/// Istemciden gelen toplama gecikmesi: sonlu degilse en az, aralik disi kirpilir
pub fn clamp_pickup_delay(d: f32) -> f32 {
    if d.is_finite() {
        d.clamp(MIN_PICKUP_DELAY, MAX_PICKUP_DELAY)
    } else {
        MIN_PICKUP_DELAY
    }
}

/// Bir yigindaki en fazla esya (oyunun ve modlarin ust siniri)
pub const MAX_STACK_COUNT: u32 = 64;

/// Cesedin dusecegi yer `at` kabul edilir mi? Olenin son bilinen
/// (ayak) konumunun eriminde olmali; bosluga dusulduyse (DEATH_VOID) esyalar
/// dogus noktasina atilir, o zaman dogus noktasinin yakini da kabul.
pub fn death_drop_position_ok(cause: u8, at: [f32; 3], sender: Option<[f32; 3]>, spawn: [f32; 3]) -> bool {
    if !valid_position(at) {
        return false;
    }
    let near = |p: [f32; 3]| {
        let d = [at[0] - p[0], at[1] - p[1], at[2] - p[2]];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= MAX_DROP_DISTANCE * MAX_DROP_DISTANCE
    };
    sender.is_some_and(|p| near([p[0], p[1] + 1.6, p[2]])) || (cause == DEATH_VOID && near(spawn))
}

/// Olum mesajindaki cesedin icerigi (host ve dedicated sunucu ayni kurali
/// kullanir). Konum (`at`) gecersizse None: ceset olusmaz. Gecerliyse tek tek
/// suzulmus yuvalar (host'ta olmayan bir mod esyasi digerlerini goturmez).
pub fn validate_death_drop(
    cause: u8,
    at: [f32; 3],
    stacks: &[ChestSlot],
    sender: Option<[f32; 3]>,
    spawn: [f32; 3],
    valid_item: impl Fn(u8) -> bool,
) -> Option<Vec<ChestSlot>> {
    death_drop_position_ok(cause, at, sender, spawn).then(|| sanitize_slots(stacks.to_vec(), CORPSE_SLOT_COUNT, valid_item))
}

// ---------------------------------------------------------------- ceset
/// Cesedin yuva sayisi: butun envanter + eldeki yigin sigar (10 x 4)
pub const CORPSE_SLOT_COUNT: usize = 40;
/// Ceset bu kadar sn sonra iskelet olur (bir oyun gunu, dunya acikken)
pub const CORPSE_SKELETON_SECS: f32 = CLOCK_DAY_SECS;
/// Iskelet bu yasta tozlasip yok olur, icinde kalan esyalar da (iskelet
/// oldugundan bir oyun gunu sonra)
pub const CORPSE_GONE_SECS: f32 = CORPSE_SKELETON_SECS * 2.0;
/// Dunyada en fazla ceset; asilinca once bosaltilmis en eski kaldirilir
pub const MAX_CORPSES: usize = 256;

/// Olen oyuncudan kalan ceset / iskelet (ag ve kayit bicimi)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CorpseData {
    pub id: u64,
    /// Yerdeki govdenin ortasi
    pub pos: [f32; 3],
    pub yaw: f32,
    pub name: String,
    pub skin: SkinData,
    /// Gecen sure (sn, dunya acikken)
    pub age: f32,
    pub slots: Vec<ChestSlot>,
}

/// Yeni ceset numarasi: saatten uretilir, kayitli cesetlerinkiyle cakismaz
pub fn new_corpse_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_micros() as u64);
    now * 1000 + COUNT.fetch_add(1, Ordering::Relaxed) % 1000
}

/// Agdan / kayittan gelen ceset: bozuk konum None, digerleri duzeltilir
pub fn sanitize_corpse(c: CorpseData, valid_item: impl Fn(u8) -> bool) -> Option<CorpseData> {
    if !valid_position(c.pos) {
        return None;
    }
    Some(CorpseData {
        yaw: if c.yaw.is_finite() { c.yaw } else { 0.0 },
        name: sanitize_name(&c.name),
        age: if c.age.is_finite() { c.age.max(0.0) } else { 0.0 },
        slots: sanitize_slots(c.slots, CORPSE_SLOT_COUNT, valid_item),
        ..c
    })
}

/// Oyuncu cesede erisebilir mi? Yalniz yatay uzaklik: ceset oldugu yerden
/// duz asagi duser, yuksekligi herkeste kendi dunyasindan bulunur.
pub fn corpse_in_reach(player: [f32; 3], corpse: [f32; 3]) -> bool {
    let (dx, dz) = (player[0] - corpse[0], player[2] - corpse[2]);
    dx * dx + dz * dz <= (MAX_REACH + 1.0) * (MAX_REACH + 1.0)
}

/// Liste doluysa cikarilacak ceset: bosaltilmis en eski, yoksa en eski.
/// `empty`: eskiden yeniye, ceset bos mu
pub fn corpse_to_evict(empty: impl ExactSizeIterator<Item = bool>) -> Option<usize> {
    if empty.len() < MAX_CORPSES {
        return None;
    }
    let mut empty = empty;
    Some(empty.position(|e| e).unwrap_or(0))
}

/// Olum satirini host yazar (isim istemciden gelmez: taklit edilemez).
/// Bilinmeyen sebep kodu "oldu" olur.
pub fn death_text(name: &str, cause: u8) -> String {
    match cause {
        DEATH_FALL => format!("[Ölüm] {} düştü", name),
        DEATH_VOID => format!("[Ölüm] {} boşluğa düştü", name),
        DEATH_STARVE => format!("[Ölüm] {} açlıktan öldü", name),
        DEATH_DROWN => format!("[Ölüm] {} boğuldu", name),
        DEATH_ZOMBIE => format!("[Ölüm] {}, zombi tarafından öldürüldü", name),
        _ => format!("[Ölüm] {} öldü", name),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Msg {
    /// Sunucu -> yeni baglanan istemci: dunya kodu ve dogma noktasi
    Welcome {
        seed: u32,
        /// Nehirli arazi (nehirlerden once kurulan dunyada kapali)
        #[serde(default)]
        rivers: bool,
        /// Uzun agaclar (onlardan once kurulan dunyada kapali)
        #[serde(default)]
        tall_trees: bool,
        /// Cimende yetisen otlar (onlardan once kurulan dunyada kapali)
        #[serde(default)]
        wild_grass: bool,
        spawn: [f32; 3],
        /// Oyuncular birbirine vurabilir mi (eski host: acik)
        #[serde(default = "default_true")]
        pvp: bool,
    },
    /// Sunucu -> istemci: tek tek blok degisiklikleri (dedicated sunucu)
    Edits(Vec<(i32, i32, i32, u8)>),
    /// Sunucu -> istemci: kayitli dunyadaki degistirilmis bir chunk
    /// (RLE sikistirilmis bloklar, base64)
    Chunk { cx: i32, cz: i32, data: String },
    /// Tek bir blok degisti (iki yone de gider)
    Block { x: i32, y: i32, z: i32, id: u8 },
    /// Agac devrildi: `at` kesilen govde (bloku ayrica Block ile gider), `cells`
    /// ona gore devrilen bloklar, `dir` yatay yon. Iki yone de gider, erimi
    /// dogrulanir (bkz. valid_fell). Esyalarini kesen oyuncu sacar.
    Fell { at: (i32, i32, i32), dir: [f32; 2], cells: Vec<(i8, i8, i8)> },
    /// Oyuncu durumu (konum, bakis, comelme, ucma, eldeki esya, vurus, olu mu).
    /// Unreliable, ~20 Hz. Istemci -> sunucuda id yok sayilir, sunucu gercek
    /// id'yi yazip digerlerine dagitir. (Eski `Pos` mesajinin yerine.)
    PlayerState { id: u64, state: PlayerStateData },
    /// Sohbet. Istemci ham metni gonderir; sunucu basina gercek ismi ekler.
    Chat { text: String },
    /// Sunucu -> istemci: sistem satiri (olum, katildi/ayrildi). Istemciden
    /// gelirse yok sayilir: oyuncu sohbeti gibi taklit edilemez.
    System { text: String },
    /// Istemci -> sunucu: baglaninca oyuncu adi ve gorunumu
    Hello {
        name: String,
        #[serde(default)]
        skin: SkinData,
    },
    /// Sunucu -> istemci: bir oyuncunun adi ve gorunumu (host'un kendisi dahil)
    Name {
        id: u64,
        name: String,
        #[serde(default)]
        skin: SkinData,
    },
    /// Gorunum degisti (istemci -> sunucuda id yok sayilir; sunucu dagitir)
    Skin { id: u64, skin: SkinData },
    /// Bir oyuncu oyundan ayrildi
    Leave { id: u64 },
    /// Istemci -> sunucu: oldum (cause: DEATH_* kodu). Sunucu System satiri
    /// yayar ve `at`'a icinde envanteriyle ceset koyar (Corpse). Guvenilir
    /// kanaldan TEK mesaj: esyalar kaybolmaz.
    Died {
        cause: u8,
        #[serde(default)]
        at: [f32; 3],
        /// Govdenin yonu
        #[serde(default)]
        yaw: f32,
        #[serde(default)]
        stacks: Vec<ChestSlot>,
        /// DEATH_PVP: olduren oyuncunun numarasi. Sunucu kendi kaydiyla
        /// dogrular (credited_killer); tutmazsa satir "oldu" olur.
        #[serde(default)]
        killer: Option<u64>,
    },
    /// Istemci -> sunucu: esya atmak istiyorum. Sunucu dogrular, eid verir.
    DropRequest {
        id: u8,
        count: u32,
        pos: [f32; 3],
        vel: [f32; 3],
        /// Toplanamama suresi (sn); sunucu MIN..MAX_PICKUP_DELAY'e kirpar
        #[serde(default)]
        delay: f32,
    },
    /// Sunucu -> HERKES (atan dahil): yerde yeni esya
    ItemSpawn {
        eid: u64,
        id: u8,
        count: u32,
        pos: [f32; 3],
        vel: [f32; 3],
        /// Toplanamama suresi (sn); yoksa / kucukse MIN_PICKUP_DELAY
        #[serde(default)]
        delay: f32,
    },
    /// Istemci -> sunucu: bu esyayi toplamak istiyorum
    PickupRequest { eid: u64 },
    /// Sunucu -> toplayan: esya senin (envantere ekle, varligi sil)
    PickupGranted { eid: u64, id: u8, count: u32 },
    /// Sunucu -> digerleri: esya yerden kalkti (toplandi / suresi doldu)
    ItemRemove { eid: u64 },
    /// Sunucu -> istemci: baglanti kapaniyor (host kapandi / atildin)
    Disconnect { reason: String },
    /// Sunucu -> istemci: "buradayim" (istemci 5 sn duymazsa kopmus sayar)
    Heartbeat,
    /// Istemci -> sunucu: bu oyuncuya vurdum. Sunucu KENDI konum tablosuyla
    /// dogrular (validate_attack) ve hedefe Hurt gonderir.
    Attack { target: u64 },
    /// Sunucu -> vurulan: `amount` puan hasar al, `dir` yonunde itil. Hasari
    /// hedefin oyunu uygular (god modunda yok sayar; istemciye guvenilir).
    /// `from`: vuran oyuncu ya da ZOMBIE_ATTACKER.
    Hurt { amount: u8, from: u64, dir: [f32; 3] },
    /// Sunucu -> herkes: PvP acildi / kapandi
    Pvp { on: bool },
    /// Sesli sohbet: 20 ms'lik bir ses karesi (VOICE_FRAME_BYTES). Guvenilmez
    /// kanaldan gider; `seq` gonderenin kare sayaci (alici sirayi / kaybi
    /// buradan bilir). Istemci -> sunucuda id yok sayilir; sunucu gercek id'yi
    /// yazip digerlerine (gonderene degil) dagitir. Agda JSON degil ikili gider.
    Voice { id: u64, seq: u32, data: Vec<u8> },
    /// Host -> istemci: oyuncunun yakinindaki hayvanlar (~10 Hz, guvenilmez).
    /// Istemci hayvan simule etmez; bu listeyi yumusatarak gosterir, listede
    /// olmayani siler. Bkz. sanitize_mob_snaps.
    Mobs(Vec<MobSnap>),
    /// Istemci -> host: bu hayvana vurdum. Host bekleme suresi ve erimi
    /// KENDI tablosuyla dogrular; hasari host uygular.
    AttackMob { id: u64 },
    /// Sunucu (host / dedicated) -> istemci: oyun saati ve gun. Herkesin saati
    /// sunucununkine esitlenir (baglaninca + saniyede bir, guvenilmez kanal).
    /// Istemciden gelirse yok sayilir.
    Time { hour: f32, day: u32 },
    /// Blok yonleri (x, y, z, donme 1..3; 0 = donmemis). Iki yone de gider:
    /// koyan gonderir, sunucu erimi dogrulayip digerlerine dagitir. Host yeni
    /// gelene dunyadaki butun yonleri de bununla yollar.
    Facing(Vec<(i32, i32, i32, u8)>),
    /// Sandigin butun icerigi (yuva, esya, adet, asinma). Degistiren
    /// gonderir, sunucu erimi dogrulayip digerlerine dagitir; sunucu yeni
    /// gelene butun sandiklari yollar. Son yazan gecerlidir.
    Chest { pos: (i32, i32, i32), slots: Vec<ChestSlot> },
    /// Sunucu -> istemciler: yeni ceset (yeni baglanana hepsi)
    Corpse(CorpseData),
    /// Cesedin icerigi degisti (sandik gibi: erim dogrulanir, dagitilir)
    CorpseSlots { id: u64, slots: Vec<ChestSlot> },
}

/// Sandik yuvasi: (yuva 0..CHEST_SLOTS, esya, adet, asinma)
pub type ChestSlot = (u8, u8, u32, u16);
/// Sandik yuva sayisi (survival::CHEST_SLOTS ile ayni)
pub const CHEST_SLOT_COUNT: usize = 27;
/// Sandik blogunun numarasi (blocks.rs ile ayni)
pub const BLOCK_CHEST: u8 = 18;

/// Gecerli sandik yuvalari (bilinmeyen esya / fazla adet / tekrar yuva atilir)
pub fn sanitize_chest(slots: Vec<ChestSlot>, valid_item: impl Fn(u8) -> bool) -> Vec<ChestSlot> {
    sanitize_slots(slots, CHEST_SLOT_COUNT, valid_item)
}

/// `len` yuvali bir kutunun gecerli yuvalari
pub fn sanitize_slots(slots: Vec<ChestSlot>, len: usize, valid_item: impl Fn(u8) -> bool) -> Vec<ChestSlot> {
    let mut seen = vec![false; len];
    slots
        .into_iter()
        .filter(|&(i, id, n, _)| {
            let i = i as usize;
            let ok = i < len && !seen[i] && (1..=64).contains(&n) && valid_item(id);
            if ok {
                seen[i] = true;
            }
            ok
        })
        .collect()
}

/// En buyuk blok yonu: 0..=3 donme, duvar mesalesinde 1..=4 duvarin yonu
pub const MAX_FACING: u8 = 4;

/// Gecerli blok yonu girdileri (dunya yuksekligi icinde)
pub fn sanitize_facings(list: Vec<(i32, i32, i32, u8)>) -> Vec<(i32, i32, i32, u8)> {
    list.into_iter().filter(|&(_, y, _, r)| r <= MAX_FACING && valid_block_y(y)).take(4096).collect()
}

/// Bir oyun gunu kac saat (oyundaki daytime::HOURS_PER_DAY ile ayni)
pub const CLOCK_HOURS_PER_DAY: f32 = 20.0;
/// Bir oyun gunu kac gercek saniye: 15 dakika gunduz, 15 dakika gece
pub const CLOCK_DAY_SECS: f32 = 1800.0;
/// Gercek bir saniyede ilerleyen oyun saati
pub const CLOCK_HOURS_PER_SECOND: f32 = CLOCK_HOURS_PER_DAY / CLOCK_DAY_SECS;
/// Sunucu saatini bu aralikla (ms) herkese yollar
pub const TIME_SYNC_INTERVAL_MS: u64 = 1000;

/// Gelen saat gecerli mi (sonlu, 0..CLOCK_HOURS_PER_DAY)?
pub fn valid_clock(hour: f32) -> bool {
    hour.is_finite() && (0.0..CLOCK_HOURS_PER_DAY).contains(&hour)
}

/// Saati ilerletir; gun donerse gun sayaci artar (dedicated sunucu icin)
pub fn advance_clock(hour: &mut f32, day: &mut u32, dt: f32) {
    *hour += dt * CLOCK_HOURS_PER_SECOND;
    while *hour >= CLOCK_HOURS_PER_DAY {
        *hour -= CLOCK_HOURS_PER_DAY;
        *day = day.saturating_add(1);
    }
}

pub fn encode(msg: &Msg) -> Vec<u8> {
    // Ses kareleri saniyede 50 tane: JSON yerine kucuk ikili bicim
    if let Msg::Voice { id, seq, data } = msg {
        let mut out = Vec::with_capacity(VOICE_HEADER + data.len());
        out.push(VOICE_TAG);
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(data);
        return out;
    }
    serde_json::to_vec(msg).unwrap_or_default()
}

pub fn decode(bytes: &[u8]) -> Option<Msg> {
    if bytes.first() == Some(&VOICE_TAG) {
        if bytes.len() < VOICE_HEADER {
            return None;
        }
        let id = u64::from_le_bytes(bytes[1..9].try_into().ok()?);
        let seq = u32::from_le_bytes(bytes[9..13].try_into().ok()?);
        return Some(Msg::Voice { id, seq, data: bytes[VOICE_HEADER..].to_vec() });
    }
    serde_json::from_slice(bytes).ok()
}

/// Dunya yuksekligi (blok). Oyundaki `blocks::CH` ile ayni olmali (oyun
/// tarafinda derleme aninda kontrol edilir: multiplayer/mod.rs). 512'ye
/// cikti: Chunk mesajindaki RLE artik 64 katmandan uzun olabilir (16'nin kati).
pub const WORLD_HEIGHT: i32 = 512;

/// Blok yuksekligi dunyanin icinde mi (0..WORLD_HEIGHT)?
pub fn valid_block_y(y: i32) -> bool {
    (0..WORLD_HEIGHT).contains(&y)
}

/// Oyunun kendi (mod olmayan) blok id'leri: AIR=0 .. PLANKS=8, WATER=10,
/// COAL_ORE=11 .. WHEAT_RIPE=31, dallar 140..147, merdiven 149 (bkz. blocks.rs). Tek kaynak: survival::known_item
/// de bunu kullanir.
pub fn is_vanilla_block(id: u8) -> bool {
    matches!(id, 0..=8 | 10..=31 | 140..=147 | 149)
}

/// Yalnizca dunyada duran, envantere girmeyen bloklar: kapinin ust yarisi ve
/// acik hali (esyasi DOOR), otlar, tarla, ekili bugday ve dallar
pub fn is_world_only_block(id: u8) -> bool {
    matches!(id, 22..=31 | 140..=147)
}

/// Ekili bugdayin ilk ve son (olgun) evresi (blocks.rs ile ayni)
pub const CROP_YOUNG: u8 = 28;
pub const CROP_RIPE: u8 = 31;
/// Bir evrenin ortalama suresi (sn): ekimden hasada yaklasik 10 dakika
pub const CROP_STAGE_SECS: f32 = 200.0;

/// Buyumekte olan ekinler: hucre -> yas (sn). Tek oyuncuda ve host'ta oyun,
/// dedicated sunucuda sunucu buyutur; istemciler yeni evreyi Msg::Block ile alir.
#[derive(Clone, Debug, Default)]
pub struct Crops(HashMap<(i32, i32, i32), f32>);

impl Crops {
    fn stage(age: f32) -> u8 {
        (CROP_YOUNG + (age / CROP_STAGE_SECS) as u8).min(CROP_RIPE)
    }

    /// `cell`e `id` blogu geldi: buyuyen bir evreyse izlenir, degilse birakilir
    pub fn note(&mut self, cell: (i32, i32, i32), id: u8) {
        if (CROP_YOUNG..CROP_RIPE).contains(&id) {
            let age = self.0.entry(cell).or_insert(0.0);
            if Self::stage(*age) != id {
                *age = (id - CROP_YOUNG) as f32 * CROP_STAGE_SECS;
            }
        } else if !self.0.is_empty() {
            self.0.remove(&cell);
        }
    }

    /// Ekinleri yaslandirir; evre atlayanlarin yeni bloklari. Her hucre biraz
    /// farkli hizda buyur: tarla ayni anda sararmasin.
    pub fn tick(&mut self, dt: f32) -> Vec<((i32, i32, i32), u8)> {
        let mut grown = Vec::new();
        for (&cell, age) in &mut self.0 {
            let mix = (cell.0.wrapping_mul(73_856_093) ^ cell.2.wrapping_mul(19_349_663)) as u32;
            let speed = 0.8 + (mix.wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0 * 0.5;
            let before = Self::stage(*age);
            *age += dt * speed;
            if Self::stage(*age) != before {
                grown.push((cell, Self::stage(*age)));
            }
        }
        grown
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn to_list(&self) -> Vec<([i32; 3], f32)> {
        self.0.iter().map(|(c, a)| ([c.0, c.1, c.2], *a)).collect()
    }

    /// Kayittan; bozuk yaslar atilir
    pub fn from_list(list: &[([i32; 3], f32)]) -> Self {
        let full = (CROP_RIPE - CROP_YOUNG) as f32 * CROP_STAGE_SECS;
        Crops(list.iter().filter(|(_, a)| (0.0..full).contains(a)).map(|(c, a)| ((c[0], c[1], c[2]), *a)).collect())
    }
}

/// Oyunun blok id'leri ve TUM mod blogu araligi (32..99). Sunucu modlari
/// bilmez; mod bloklarini oldugu gibi iletir (oyuncularda ayni modlar olmali).
/// Oyun tarafi `valid_block_id_with(id, crate::mods::is_mod_block)` kullanir.
pub fn valid_block_id_any_mod(id: u8) -> bool {
    valid_block_id_with(id, |_| true)
}

/// `is_mod_block`: 32..99 arasi id'nin gercekten kayitli bir mod blogu olup
/// olmadigini soyler. (Bu dosya mods.rs'i bilmeyen dedicated sunucuda da
/// derlendigi icin mod kaydi disaridan verilir.) WATER bilerek gecerli:
/// mod betikleri su koyar ve ag uzerinden gonderir.
pub fn valid_block_id_with(id: u8, is_mod_block: impl Fn(u8) -> bool) -> bool {
    match id {
        _ if is_vanilla_block(id) => true,
        32..=99 => is_mod_block(id),
        _ => false,
    }
}

/// RLE (blok, 2 bayt uzunluk) chunk verisinde gecersiz id'li her kosunun
/// blogunu `replacement` yapar; degisen kosu sayisini dondurur. Bicim world/store.rs
/// `rle_encode` ile ayni: her kosu 3 bayt (eksik son kosuya dokunulmaz,
/// boyle veriyi rle_decode zaten reddeder).
pub fn sanitize_rle_blocks(data: &mut [u8], valid: impl Fn(u8) -> bool, replacement: u8) -> usize {
    let mut replaced = 0;
    for run in data.chunks_exact_mut(3) {
        if !valid(run[0]) {
            run[0] = replacement;
            replaced += 1;
        }
    }
    replaced
}

pub fn valid_position(p: [f32; 3]) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() < 30_000_000.0)
}

/// Oyuncunun kamerasindaki en fazla yukari / asagi bakis (player.rs ile ayni)
pub const MAX_PITCH: f32 = 1.5;

/// Uzaktan gelen bakis yonu: sonlu degilse None (mesaj atilir). Yaw -PI..PI
/// araligina sarilir, pitch +-MAX_PITCH'e kirpilir.
pub fn sanitize_look(yaw: f32, pitch: f32) -> Option<(f32, f32)> {
    if !yaw.is_finite() || !pitch.is_finite() {
        return None;
    }
    let pi = std::f32::consts::PI;
    let yaw = (yaw + pi).rem_euclid(pi * 2.0) - pi;
    Some((yaw, pitch.clamp(-MAX_PITCH, MAX_PITCH)))
}

/// Uzaktan gelen blok degisikligi, oyuncunun eriminde mi?
pub fn within_reach(player: [f32; 3], x: i32, y: i32, z: i32) -> bool {
    let dx = x as f32 - player[0];
    let dy = y as f32 - (player[1] + 1.6);
    let dz = z as f32 - player[2];
    dx * dx + dy * dy + dz * dz <= MAX_REACH * MAX_REACH
}

/// Bir agacin en fazla blok sayisi ve kesildigi yerden uzanabildigi yer
const MAX_FELL_CELLS: usize = 400;

/// Gecerli `Fell` mesaji mi (agac boyunda, dunyanin icinde, erimde)
pub fn valid_fell(player: [f32; 3], at: (i32, i32, i32), dir: [f32; 2], cells: &[(i8, i8, i8)]) -> bool {
    within_reach(player, at.0, at.1, at.2)
        && dir.iter().all(|d| d.is_finite())
        && cells.len() <= MAX_FELL_CELLS
        && cells.iter().all(|&(x, y, z)| x.abs() <= 4 && z.abs() <= 4 && y.abs() <= 20 && valid_block_y(at.1 + y as i32))
}

/// Envantere girebilen esya mi? (survival::known_item ile ayni kural; mod
/// kayitlari disaridan verilir, bkz. valid_block_id_with)
pub fn valid_item_id_with(
    id: u8,
    is_mod_block: impl Fn(u8) -> bool,
    is_mod_item: impl Fn(u8) -> bool,
) -> bool {
    match id {
        0 | 10 => false, // hava ve su envantere girmez
        _ if is_world_only_block(id) => false,
        _ if is_vanilla_block(id) => true,
        100..=ITEM_LAST => true,
        32..=99 => is_mod_block(id),
        150..=254 => is_mod_item(id),
        _ => false,
    }
}

/// Dedicated sunucu modlari bilmez: tum mod araliklari gecerli
pub fn valid_item_id_any_mod(id: u8) -> bool {
    valid_item_id_with(id, |_| true, |_| true)
}

/// Uzaktan gelen oyuncu durumu. Bozuk konum / bakis: None (mesaj atilir).
/// Gecersiz eldeki esya 0 (bos el) yapilir: konum akisi yine de surer.
pub fn validate_player_state(
    s: &PlayerStateData,
    valid_item: impl Fn(u8) -> bool,
) -> Option<PlayerStateData> {
    if !valid_position(s.p) {
        return None;
    }
    let (yaw, pitch) = sanitize_look(s.yaw, s.pitch)?;
    let held = if s.held == 0 || valid_item(s.held) { s.held } else { 0 };
    Some(PlayerStateData { yaw, pitch, held, ..*s })
}

/// Hiz vektoru: sonlu degilse sifir, buyukluk MAX_ITEM_SPEED'e kirpilir
pub fn clamp_velocity(v: [f32; 3]) -> [f32; 3] {
    if !v.iter().all(|c| c.is_finite()) {
        return [0.0; 3];
    }
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len <= MAX_ITEM_SPEED {
        v
    } else {
        let k = MAX_ITEM_SPEED / len;
        [v[0] * k, v[1] * k, v[2] * k]
    }
}

/// Esya atma istegi gecerli mi? Gecerliyse kirpilmis hizi dondurur.
/// `sender`: atan oyuncunun son bilinen (ayak) konumu; bilinmiyorsa red.
pub fn validate_drop(
    id: u8,
    count: u32,
    pos: [f32; 3],
    vel: [f32; 3],
    sender: Option<[f32; 3]>,
    valid_item: impl Fn(u8) -> bool,
) -> Option<[f32; 3]> {
    let player = sender?;
    if !valid_item(id) || !(1..=MAX_DROP_COUNT).contains(&count) || !valid_position(pos) {
        return None;
    }
    let dx = pos[0] - player[0];
    let dy = pos[1] - (player[1] + 1.6);
    let dz = pos[2] - player[2];
    if dx * dx + dy * dy + dz * dz > MAX_DROP_DISTANCE * MAX_DROP_DISTANCE {
        return None;
    }
    Some(clamp_velocity(vel))
}

/// Oyuncu (ayak konumu) esyanin bilinen son konumuna toplama icin yeterince yakin mi?
/// Esya asagi dusmus olabilir (sunucu dususu bilmez): bilinen yerin alti serbest.
pub fn validate_pickup(item: [f32; 3], player: [f32; 3]) -> bool {
    let dx = item[0] - player[0];
    let dz = item[2] - player[2];
    dx * dx + dz * dz <= MAX_PICKUP_DISTANCE * MAX_PICKUP_DISTANCE
        && player[1] - item[1] <= MAX_PICKUP_HEIGHT
}

/// Basit jeton kovasi: en fazla `burst` istek birden, saniyede `per_sec` yenilenir
#[derive(Clone, Debug)]
pub struct RateLimiter {
    tokens: f32,
    burst: f32,
    per_sec: f32,
    last: Instant,
}

impl RateLimiter {
    pub fn new(burst: f32, per_sec: f32, now: Instant) -> Self {
        Self { tokens: burst, burst, per_sec, last: now }
    }
    /// Esya atma: 20 birden, saniyede 10
    pub fn for_drops(now: Instant) -> Self {
        Self::new(20.0, 10.0, now)
    }
    /// Vurus mesajlari: 4 birden, saniyede 4 (asil sinir ATTACK_COOLDOWN_MS)
    pub fn for_attacks(now: Instant) -> Self {
        Self::new(4.0, 4.0, now)
    }
    /// Olum satiri: 3 birden, 2 saniyede 1 (sohbet seli olmasin). Sadece
    /// satiri susturur; olum esyalari for_death_drops ile ayrica sinirlanir.
    pub fn for_deaths(now: Instant) -> Self {
        Self::new(3.0, 0.5, now)
    }
    /// Cesetler (Died mesaji): 5 birden, saniyede 1.
    /// Olunce envanter bosalir; yeniden dogup esya toplayip tekrar olmek
    /// saniyeden uzun surer, bu yuzden normal oyunda esya kaybolmaz. Kotuye
    /// kullanim siniri: mesaj basina en fazla CORPSE_SLOT_COUNT yigin, saniyede
    /// bir mesaj (cesetler de MAX_CORPSES ile sinirli).
    pub fn for_death_drops(now: Instant) -> Self {
        Self::new(5.0, 1.0, now)
    }
    /// Ses kareleri: normalde saniyede 50 (20 ms); ag dalgalanmasi icin
    /// 25 birden, saniyede 60
    pub fn for_voice(now: Instant) -> Self {
        Self::new(25.0, 60.0, now)
    }
    pub fn allow(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last).as_secs_f32();
        self.last = now;
        self.tokens = (self.tokens + dt * self.per_sec).min(self.burst);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Yerde duran bir esya (sunucunun bildigi hali)
#[derive(Clone, Debug, PartialEq)]
pub struct WorldItem {
    pub id: u8,
    pub count: u32,
    /// Bilinen son konum (dogdugu yer ya da host'un bildirdigi)
    pub pos: [f32; 3],
    pub spawned: Instant,
}

/// Yerdeki esyalarin kaydi (host ve dedicated sunucu ayni kodu kullanir).
/// eid'ler 1'den baslar ve hep artar (asla tekrar kullanilmaz).
#[derive(Debug)]
pub struct ItemRegistry {
    next_eid: u64,
    items: HashMap<u64, WorldItem>,
}

impl Default for ItemRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemRegistry {
    pub fn new() -> Self {
        Self { next_eid: 1, items: HashMap::new() }
    }

    /// Yeni esya. Kayit doluysa en eski(ler) silinir: (yeni eid, silinen eid'ler)
    pub fn spawn(&mut self, id: u8, count: u32, pos: [f32; 3], now: Instant) -> (u64, Vec<u64>) {
        let mut evicted = Vec::new();
        while self.items.len() >= MAX_WORLD_ITEMS {
            let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(eid, it)| (it.spawned, **eid))
                .map(|(eid, _)| *eid)
            else {
                break;
            };
            self.items.remove(&oldest);
            evicted.push(oldest);
        }
        let eid = self.next_eid;
        self.next_eid += 1;
        self.items.insert(eid, WorldItem { id, count, pos, spawned: now });
        (eid, evicted)
    }

    /// Toplama: esya varsa ve oyuncu yakinsa kayittan silinir ve dondurulur.
    /// `player` None: uzaklik kontrolu yok (host'un kendisi).
    pub fn take(&mut self, eid: u64, player: Option<[f32; 3]>) -> Option<WorldItem> {
        let item = self.items.get(&eid)?;
        if let Some(p) = player {
            if !validate_pickup(item.pos, p) {
                return None;
            }
        }
        self.items.remove(&eid)
    }

    /// Bilinen konumu guncelle (host kendi fizik sonucunu bildirebilir)
    pub fn set_pos(&mut self, eid: u64, pos: [f32; 3]) -> bool {
        match self.items.get_mut(&eid) {
            Some(item) if valid_position(pos) => {
                item.pos = pos;
                true
            }
            _ => false,
        }
    }

    /// Suresi dolan esyalari siler, eid'lerini dondurur
    pub fn expire(&mut self, now: Instant) -> Vec<u64> {
        let life = Duration::from_secs(ITEM_LIFETIME_SECS);
        let old: Vec<u64> = self
            .items
            .iter()
            .filter(|(_, it)| now.saturating_duration_since(it.spawned) >= life)
            .map(|(eid, _)| *eid)
            .collect();
        for eid in &old {
            self.items.remove(eid);
        }
        old
    }

    pub fn get(&self, eid: u64) -> Option<&WorldItem> {
        self.items.get(&eid)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Yeni baglanan oyuncuya: yerdeki tum esyalar (hiz 0: zaten yere dusmusler)
    pub fn spawn_messages(&self) -> Vec<Msg> {
        let mut list: Vec<(&u64, &WorldItem)> = self.items.iter().collect();
        list.sort_by_key(|(eid, _)| **eid);
        list.into_iter()
            .map(|(eid, it)| Msg::ItemSpawn {
                eid: *eid,
                id: it.id,
                count: it.count,
                pos: it.pos,
                vel: [0.0; 3],
                delay: 0.0,
            })
            .collect()
    }
}

/// Oyuncu adinda ASCII disinda izin verilen harfler (Turkce alfabe)
pub const TURKISH_LETTERS: &str = "çğıöşüÇĞİÖŞÜ";

/// Oyuncu adinda kullanilabilen karakter: ASCII harf / rakam, Turkce harfler, _ ve -
pub fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || TURKISH_LETTERS.contains(c)
}

pub fn sanitize_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| is_name_char(*c))
        .take(MAX_NAME_CHARS)
        .collect();
    if clean.is_empty() {
        "Oyuncu".to_string()
    } else {
        clean
    }
}

pub fn sanitize_chat(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_CHAT_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for quad in bytes.chunks(4) {
        let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut n = 0u32;
        for &c in &quad[..4 - pad] {
            n = (n << 6) | value(c)?;
        }
        n <<= 6 * pad as u32;
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for len in 0..40 {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(base64_decode(&base64_encode(&data)).unwrap(), data);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
    }

    #[test]
    fn crops_grow_stage_by_stage_and_survive_saving() {
        let mut crops = Crops::default();
        let (a, b) = ((3, 30, -7), (4, 30, -7));
        crops.note(a, CROP_YOUNG);
        crops.note(b, CROP_YOUNG);
        crops.note(b, 0); // kirildi
        let mut seen = Vec::new();
        let mut secs = 0.0;
        while !crops.is_empty() && secs < 10_000.0 {
            for (cell, id) in crops.tick(1.0) {
                assert_eq!(cell, a);
                crops.note(cell, id);
                seen.push(id);
            }
            crops = Crops::from_list(&crops.to_list());
            secs += 1.0;
        }
        assert_eq!(seen, vec![29, 30, 31], "her evre bir kez, sirayla");
        assert!((400.0..800.0).contains(&secs), "{secs}");
        assert!(Crops::from_list(&[([0; 3], f32::NAN), ([1; 3], -5.0)]).is_empty());
    }

    #[test]
    fn reach_and_ids() {
        assert!(within_reach([0.0, 20.0, 0.0], 3, 22, 2));
        assert!(!within_reach([0.0, 20.0, 0.0], 500, 22, 2));
        assert!(valid_block_id_any_mod(10) && !valid_block_id_any_mod(9) && !valid_block_id_any_mod(200));
        assert!(valid_block_id_any_mod(31) && !valid_block_id_with(32, |_| false) && !valid_block_id_any_mod(100));
        assert!(valid_block_id_any_mod(40));
        // Kayitli olmayan mod blogu reddedilir
        assert!(!valid_block_id_with(40, |_| false) && valid_block_id_with(40, |id| id == 40));
        assert!(valid_block_id_with(10, |_| false) && !valid_block_id_with(9, |_| true));
        assert!(valid_block_y(0) && valid_block_y(WORLD_HEIGHT - 1));
        assert!(!valid_block_y(-1) && !valid_block_y(WORLD_HEIGHT));
        assert_eq!(sanitize_name("A li<script>"), "Aliscript");
        assert_eq!(sanitize_name(""), "Oyuncu");
        // Turkce harfler korunur, baska alfabe / isaretler atilir
        assert_eq!(sanitize_name("Şükrü_Çağ-İö"), "Şükrü_Çağ-İö");
        assert_eq!(sanitize_name("Ayşe😀Ж"), "Ayşe");
        assert_eq!(sanitize_name(&"Ğ".repeat(20)).chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn player_state_roundtrip_and_defaults() {
        let state = PlayerStateData {
            crawl: true,
            ledge: Some([1.5, 3.5, 3.0]),
            p: [1.0, 2.0, 3.0],
            yaw: -2.5,
            pitch: 0.75,
            crouch: true,
            flying: true,
            held: 101,
            swing_seq: 255,
            dead: true,
            god: true,
        };
        match decode(&encode(&Msg::PlayerState { id: 7, state })) {
            Some(Msg::PlayerState { id: 7, state: s }) => assert_eq!(s, state),
            other => panic!("PlayerState geri cozulemedi: {:?}", other),
        }
        // Bayraklar eksikse varsayilan (false / 0)
        match decode(br#"{"PlayerState":{"id":1,"state":{"p":[0.0,1.0,0.0],"yaw":0.5,"pitch":0.0}}}"#) {
            Some(Msg::PlayerState { state, .. }) => {
                assert_eq!(state.yaw, 0.5);
                assert!(!state.crouch && !state.flying && !state.dead && !state.god);
                assert_eq!((state.held, state.swing_seq), (0, 0));
            }
            other => panic!("eksik alanli PlayerState cozulemedi: {:?}", other),
        }
        // Gorunumsuz Hello / Name da cozulur (varsayilan gorunum)
        match decode(br#"{"Hello":{"name":"Ali"}}"#) {
            Some(Msg::Hello { skin, .. }) => assert_eq!(skin, SkinData::default()),
            other => panic!("{:?}", other),
        }
        assert!(matches!(decode(&encode(&Msg::Heartbeat)), Some(Msg::Heartbeat)));
        assert!(matches!(decode(&encode(&Msg::Time { hour: 3.5, day: 7 })), Some(Msg::Time { day: 7, .. })));
        assert!(valid_clock(0.0) && !valid_clock(20.0) && !valid_clock(f32::NAN));
        let (mut h, mut d) = (19.99, 1);
        advance_clock(&mut h, &mut d, 10.0);
        assert!(d == 2 && valid_clock(h));
    }

    #[test]
    fn player_state_validation() {
        let ok = PlayerStateData { p: [1.0, 2.0, 3.0], yaw: 7.0, pitch: 9.0, held: 3, ..Default::default() };
        let v = validate_player_state(&ok, valid_item_id_any_mod).unwrap();
        assert_eq!(v.pitch, MAX_PITCH);
        assert!((v.yaw - (7.0 - std::f32::consts::TAU)).abs() < 1e-5);
        assert_eq!(v.held, 3);
        // Bilinmeyen esya bos el olur, konum yine kabul
        let bad_held = PlayerStateData { held: 9, ..ok };
        assert_eq!(validate_player_state(&bad_held, valid_item_id_any_mod).unwrap().held, 0);
        let mod_held = PlayerStateData { held: 40, ..ok };
        assert_eq!(validate_player_state(&mod_held, |id| valid_item_id_with(id, |_| false, |_| false)).unwrap().held, 0);
        // Bozuk konum / bakis: atilir
        assert!(validate_player_state(&PlayerStateData { p: [f32::NAN, 0.0, 0.0], ..ok }, valid_item_id_any_mod).is_none());
        assert!(validate_player_state(&PlayerStateData { p: [1e9, 0.0, 0.0], ..ok }, valid_item_id_any_mod).is_none());
        assert!(validate_player_state(&PlayerStateData { yaw: f32::INFINITY, ..ok }, valid_item_id_any_mod).is_none());
    }

    #[test]
    fn item_ids_and_drop_validation() {
        assert!(!valid_item_id_any_mod(0) && !valid_item_id_any_mod(10) && !valid_item_id_any_mod(9));
        assert!(valid_item_id_any_mod(1) && valid_item_id_any_mod(21) && !valid_item_id_any_mod(25) && valid_item_id_any_mod(ITEM_WOODEN_AXE));
        // Kapinin ust yarisi / acik hali envantere girmez; sandik yuvasi dogrulamasi
        assert!((22..=31).all(|id| !valid_item_id_any_mod(id) && valid_block_id_any_mod(id)));
        assert!(valid_item_id_any_mod(ITEM_LAST) && !valid_item_id_any_mod(ITEM_LAST + 1));
        let slots = sanitize_chest(vec![(0, 1, 5, 0), (0, 2, 5, 0), (30, 1, 1, 0), (3, 1, 0, 0), (4, 1, 99, 0), (5, 9, 1, 0), (6, 2, 64, 3)], valid_item_id_any_mod);
        assert_eq!(slots, vec![(0, 1, 5, 0), (6, 2, 64, 3)], "tekrar / sinir disi yuva, 0 / fazla adet, gecersiz esya atilir");
        assert!(valid_item_id_any_mod(ITEM_COAL) && valid_item_id_any_mod(ITEM_WOODEN_PICKAXE));
        assert!(valid_item_id_any_mod(ITEM_RAW_BEEF) && valid_item_id_any_mod(ITEM_COOKED_BEEF));
        assert!(!valid_item_id_any_mod(ITEM_LAST + 1) && !valid_item_id_any_mod(148) && !valid_item_id_any_mod(255));
        assert!(valid_item_id_any_mod(149) && valid_item_id_any_mod(150) && valid_item_id_any_mod(40));
        assert!(!valid_item_id_with(150, |_| true, |_| false));

        let me = Some([0.0, 20.0, 0.0]);
        let ok = |id, count, pos, vel, who| validate_drop(id, count, pos, vel, who, valid_item_id_any_mod);
        assert_eq!(ok(3, 5, [1.0, 21.0, 1.0], [1.0, 2.0, 0.0], me), Some([1.0, 2.0, 0.0]));
        assert!(ok(3, MAX_DROP_COUNT, [1.0, 21.0, 1.0], [0.0; 3], me).is_some());
        assert!(ok(3, 0, [1.0, 21.0, 1.0], [0.0; 3], me).is_none(), "0 adet");
        assert!(ok(3, MAX_DROP_COUNT + 1, [1.0, 21.0, 1.0], [0.0; 3], me).is_none(), "cok fazla");
        assert!(ok(9, 1, [1.0, 21.0, 1.0], [0.0; 3], me).is_none(), "bilinmeyen esya");
        assert!(ok(0, 1, [1.0, 21.0, 1.0], [0.0; 3], me).is_none(), "hava");
        assert!(ok(3, 1, [50.0, 21.0, 1.0], [0.0; 3], me).is_none(), "uzak");
        assert!(ok(3, 1, [f32::NAN, 21.0, 1.0], [0.0; 3], me).is_none(), "NaN konum");
        assert!(ok(3, 1, [1.0, 21.0, 1.0], [0.0; 3], None).is_none(), "konumu bilinmeyen oyuncu");
        // Hiz: NaN sifirlanir, cok hizli kirpilir
        assert_eq!(ok(3, 1, [1.0, 21.0, 1.0], [f32::NAN, 0.0, 0.0], me), Some([0.0; 3]));
        let fast = ok(3, 1, [1.0, 21.0, 1.0], [1000.0, 0.0, 0.0], me).unwrap();
        assert!((fast[0] - MAX_ITEM_SPEED).abs() < 1e-3);
    }

    #[test]
    fn item_registry_spawn_take_expire() {
        let t0 = Instant::now();
        let mut reg = ItemRegistry::new();
        let (a, ev) = reg.spawn(3, 5, [0.0, 20.0, 0.0], t0);
        assert!(ev.is_empty());
        let (b, _) = reg.spawn(1, 1, [100.0, 20.0, 0.0], t0 + Duration::from_secs(10));
        assert!(b > a);
        // Uzaktan toplanamaz, yakindan toplanir; ikinci kez toplanamaz
        assert!(reg.take(a, Some([50.0, 20.0, 0.0])).is_none());
        assert_eq!(reg.take(a, Some([2.0, 19.0, 1.0])).map(|i| (i.id, i.count)), Some((3, 5)));
        assert!(reg.take(a, Some([0.0, 20.0, 0.0])).is_none());
        assert!(reg.take(999, None).is_none());
        // Bildirilen konum toplamayi etkiler
        assert!(reg.set_pos(b, [0.0, 10.0, 0.0]));
        assert!(validate_pickup(reg.get(b).unwrap().pos, [1.0, 12.0, 0.0]));
        assert!(!validate_pickup([0.0, 0.0, 0.0], [0.0, 40.0, 0.0]));
        // Ucurumdan dusen esya dipte toplanir
        assert!(validate_pickup([0.0, 60.0, 0.0], [0.0, 20.0, 0.0]));
        assert_eq!(reg.spawn_messages().len(), 1);
        // Sure dolunca silinir; yeni eid eskileri tekrar kullanmaz
        assert!(reg.expire(t0 + Duration::from_secs(ITEM_LIFETIME_SECS)).is_empty());
        assert_eq!(reg.expire(t0 + Duration::from_secs(ITEM_LIFETIME_SECS + 10)), vec![b]);
        assert!(reg.is_empty());
        let (c, _) = reg.spawn(1, 1, [0.0; 3], t0);
        assert!(c > b);
    }

    #[test]
    fn item_registry_evicts_oldest_when_full() {
        let t0 = Instant::now();
        let mut reg = ItemRegistry::new();
        let (first, _) = reg.spawn(1, 1, [0.0; 3], t0);
        for i in 1..MAX_WORLD_ITEMS {
            reg.spawn(1, 1, [0.0; 3], t0 + Duration::from_millis(i as u64));
        }
        assert_eq!(reg.len(), MAX_WORLD_ITEMS);
        let (_, evicted) = reg.spawn(1, 1, [0.0; 3], t0 + Duration::from_secs(60));
        assert_eq!(evicted, vec![first]);
        assert_eq!(reg.len(), MAX_WORLD_ITEMS);
    }

    #[test]
    fn rate_limiter_and_death_text() {
        let t0 = Instant::now();
        let mut rl = RateLimiter::new(2.0, 1.0, t0);
        assert!(rl.allow(t0) && rl.allow(t0) && !rl.allow(t0));
        assert!(rl.allow(t0 + Duration::from_millis(1100)));
        assert_eq!(death_text("Ali", DEATH_FALL), "[Ölüm] Ali düştü");
        assert_eq!(death_text("Ali", DEATH_VOID), "[Ölüm] Ali boşluğa düştü");
        assert_eq!(death_text("Ali", DEATH_OTHER), "[Ölüm] Ali öldü");
        assert_eq!(death_text("Ali", 200), "[Ölüm] Ali öldü", "bilinmeyen kod");
    }

    #[test]
    fn corpse_ids_reach_and_eviction() {
        let (a, b) = (new_corpse_id(), new_corpse_id());
        assert!(b > a && a > 1_000_000);
        assert!(corpse_in_reach([0.0, 90.0, 0.0], [3.0, 20.0, 0.0]), "yukseklik onemsiz");
        assert!(!corpse_in_reach([0.0, 20.0, 0.0], [20.0, 20.0, 0.0]));
        assert_eq!(corpse_to_evict(vec![true; 5].into_iter()), None);
        let mut full = vec![false; MAX_CORPSES];
        assert_eq!(corpse_to_evict(full.clone().into_iter()), Some(0));
        full[7] = true;
        assert_eq!(corpse_to_evict(full.into_iter()), Some(7), "once bosaltilmis olan gider");
    }

    #[test]
    fn death_drop_validation() {
        let me = Some([0.0, 20.0, 0.0]);
        let spawn = [100.0, 30.0, 100.0];
        let full: Vec<ChestSlot> = (0..CORPSE_SLOT_COUNT as u8).map(|i| (i, 3, MAX_STACK_COUNT, 7)).collect();
        let kept = |cause, at, stacks: &[ChestSlot], who| {
            validate_death_drop(cause, at, stacks, who, spawn, valid_item_id_any_mod)
        };
        let near = [0.0, 21.0, 0.0];
        assert_eq!(kept(DEATH_FALL, near, &full, me), Some(full.clone()), "tum envanter, asinmasiyla");
        // Fazla yuva atilir
        let mut too_many = full.clone();
        too_many.push((CORPSE_SLOT_COUNT as u8, 5, 1, 0));
        assert_eq!(kept(DEATH_FALL, near, &too_many, me), Some(full), "fazla yuva");
        // Gecersiz yiginlar tek tek atlanir, gecerliler kalir
        let mixed = [(0, 9, 1, 0), (1, 3, 0, 0), (2, 3, MAX_STACK_COUNT + 1, 0), (3, 8, 2, 0), (4, 0, 1, 0)];
        assert_eq!(kept(DEATH_FALL, near, &mixed, me), Some(vec![(3, 8, 2, 0)]));
        assert_eq!(kept(DEATH_FALL, near, &[], me), Some(vec![]), "bos envanterden de ceset kalir");
        let ok = |cause, at, who| kept(cause, at, &[(0, 3, 1, 0)], who).is_some();
        assert!(!ok(DEATH_FALL, [50.0, 21.0, 0.0], me), "uzak");
        assert!(!ok(DEATH_FALL, near, None), "konumu bilinmeyen");
        // Bosluk: dogus noktasinin yakini kabul (oyuncu uzakta olsa da); dusmede degil
        let at_spawn = [100.0, 31.0, 100.0];
        assert!(ok(DEATH_VOID, at_spawn, me));
        assert!(ok(DEATH_VOID, at_spawn, None));
        assert!(!ok(DEATH_FALL, at_spawn, me));
        assert!(!ok(DEATH_VOID, [300.0, 31.0, 100.0], me));
        assert!(!ok(DEATH_VOID, [f32::NAN, 31.0, 100.0], None));
        // Eski bicim (sadece cause) de cozulur: esyasiz
        match decode(br#"{"Died":{"cause":1}}"#) {
            Some(Msg::Died { cause: 1, stacks, killer: None, .. }) => assert!(stacks.is_empty()),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn attack_validation_and_kill_credit() {
        let now = Instant::now();
        let a = Some(Fighter::alive([0.0, 20.0, 0.0]));
        let near = Some(Fighter::alive([3.0, 20.0, 0.0]));
        let v = |pvp, t, last| validate_attack(pvp, 1, 2, a, t, last, now);
        assert_eq!(v(true, near, None), Some([1.0, 0.0, 0.0]), "yakin: kabul, itme hedefe dogru");
        assert!(v(false, near, None).is_none(), "PvP kapali");
        assert!(validate_attack(true, 1, 1, a, a, None, now).is_none(), "kendine vurulmaz");
        assert!(v(true, Some(Fighter::alive([5.0, 20.0, 0.0])), None).is_none(), "uzak");
        let dead = |p| Some(Fighter { p, dead: true, god: false });
        let god = |p| Some(Fighter { p, dead: false, god: true });
        assert!(v(true, dead([3.0, 20.0, 0.0]), None).is_none(), "olu hedef");
        assert!(validate_attack(true, 1, 2, dead([0.0, 20.0, 0.0]), near, None, now).is_none(), "olu saldiran");
        // God modu: vurur ama vurulmaz
        assert!(v(true, god([3.0, 20.0, 0.0]), None).is_none(), "god modundaki hedef");
        assert!(validate_attack(true, 1, 2, god([0.0, 20.0, 0.0]), near, None, now).is_some(), "god modundaki saldiran");
        assert!(v(true, None, None).is_none(), "bilinmeyen hedef");
        assert!(validate_attack(true, 1, 2, None, near, None, now).is_none(), "konumu bilinmeyen saldiran");
        let just = now - Duration::from_millis(100);
        assert!(v(true, near, Some(just)).is_none(), "bekleme suresi");
        let old = now - Duration::from_millis(ATTACK_COOLDOWN_MS + 1);
        assert!(v(true, near, Some(old)).is_some());
        // Itme yonu temizlenir
        assert_eq!(sanitize_knockback([f32::NAN, 0.0, 0.0]), [0.0; 3]);
        assert_eq!(sanitize_knockback([30.0, 9.0, 40.0]), [0.6, 0.0, 0.8]);
        // Olduren: sadece sunucunun kaydindaki son vuran ve yakin zamanda
        assert_eq!(credited_killer(Some(5), Some((5, now)), now), Some(5));
        assert_eq!(credited_killer(Some(6), Some((5, now)), now), None, "baskasi katil gosterilemez");
        assert_eq!(credited_killer(Some(5), None, now), None);
        let long_ago = now - Duration::from_secs(KILL_CREDIT_SECS + 1);
        assert_eq!(credited_killer(Some(5), Some((5, long_ago)), now), None);
        assert_eq!(kill_text("Ali", "Veli"), "[Ölüm] Ali, Veli tarafından öldürüldü");
        assert_eq!(death_text("Ali", DEATH_PVP), "[Ölüm] Ali öldü", "dogrulanamayan PvP olumu");
        // Toplama gecikmesi kirpilir; eski Welcome PvP acik sayar
        assert_eq!(clamp_pickup_delay(0.0), MIN_PICKUP_DELAY);
        assert_eq!(clamp_pickup_delay(1.5), 1.5);
        assert_eq!(clamp_pickup_delay(f32::NAN), MIN_PICKUP_DELAY);
        assert_eq!(clamp_pickup_delay(99.0), MAX_PICKUP_DELAY);
        match decode(br#"{"Welcome":{"seed":1,"spawn":[0.0,0.0,0.0]}}"#) {
            Some(Msg::Welcome { pvp, .. }) => assert!(pvp),
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn voice_binary_encoding_and_forward_validation() {
        let mut frame = vec![0u8; VOICE_FRAME_BYTES];
        frame[2] = 40;
        frame[10] = 0xAB;
        let msg = Msg::Voice { id: 0xDEAD_BEEF_0102, seq: 77, data: frame.clone() };
        let bytes = encode(&msg);
        assert_eq!(bytes.len(), VOICE_HEADER + VOICE_FRAME_BYTES, "ikili, JSON degil");
        match decode(&bytes) {
            Some(Msg::Voice { id: 0xDEAD_BEEF_0102, seq: 77, data }) => assert_eq!(data, frame),
            other => panic!("{:?}", other),
        }
        // Kisa / bozuk ikili mesaj cozulmez; JSON mesajlari etkilenmez
        assert!(decode(&bytes[..5]).is_none());
        assert!(matches!(decode(&encode(&Msg::Heartbeat)), Some(Msg::Heartbeat)));
        // Dagitim: gercek gonderen yazilir; boyutu / basligi bozuk kare atilir
        match forward_voice(9, 3, frame.clone()) {
            Some(Msg::Voice { id: 9, seq: 3, data }) => assert_eq!(data, frame),
            other => panic!("{:?}", other),
        }
        assert!(forward_voice(9, 3, vec![0; VOICE_FRAME_BYTES - 1]).is_none(), "kisa");
        assert!(forward_voice(9, 3, vec![0; VOICE_FRAME_BYTES + 1]).is_none(), "uzun");
        let mut bad_index = frame.clone();
        bad_index[2] = VOICE_MAX_STEP_INDEX + 1;
        assert!(forward_voice(9, 3, bad_index).is_none(), "gecersiz adim");
        assert!(forward_voice(9, 3, Vec::new()).is_none());
    }

    #[test]
    fn look_validation() {
        assert_eq!(sanitize_look(0.5, -0.3), Some((0.5, -0.3)));
        assert!(sanitize_look(f32::NAN, 0.0).is_none());
        assert!(sanitize_look(0.0, f32::NAN).is_none());
        assert!(sanitize_look(f32::INFINITY, 0.0).is_none());
        // Pitch kirpilir, yaw -PI..PI'ye sarilir
        let (yaw, pitch) = sanitize_look(7.0, 9.0).unwrap();
        assert_eq!(pitch, MAX_PITCH);
        assert!((yaw - (7.0 - std::f32::consts::TAU)).abs() < 1e-5);
        assert_eq!(sanitize_look(0.0, -9.0).unwrap().1, -MAX_PITCH);
        // NaN ag uzerinden null olarak gider: mesaj hic cozulmez
        let state = PlayerStateData { yaw: f32::NAN, ..Default::default() };
        let nan = Msg::PlayerState { id: 1, state };
        assert!(decode(&encode(&nan)).is_none());
    }

    #[test]
    fn rle_sanitizer_replaces_only_unknown_runs() {
        let valid = |id: u8| valid_block_id_with(id, |_| false);
        // (7 x64) (100 x515) (40 x1) (1 x770) + eksik son kosu
        let mut data = vec![7, 64, 0, 100, 3, 2, 40, 1, 0, 1, 2, 3, 200, 9];
        assert_eq!(sanitize_rle_blocks(&mut data, valid, 2), 2);
        // Sadece blok baytlari degisir, uzunluklar ve eksik kuyruk aynen kalir
        assert_eq!(data, vec![7, 64, 0, 2, 3, 2, 2, 1, 0, 1, 2, 3, 200, 9]);
        let mut clean = vec![7, 0, 64, 1, 2, 3];
        assert_eq!(sanitize_rle_blocks(&mut clean, valid, 2), 0);
        assert_eq!(clean, vec![7, 0, 64, 1, 2, 3]);
    }
}
