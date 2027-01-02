// ======================= OYUN DIZINI / BASLATMA ARGUMANLARI =======================
// Launcher oyunu su argumanlarla baslatir:
//   --gamedir <klasor>   ayarlar, kayitlar, resource pack, ekran goruntuleri burada
//   --username <isim>    oyuncu adi
//   --width <w> --height <h>   pencere cozunurlugu
//   --fullscreen         tam ekran
//   --ram <MB>           bellek butcesi (chunk yukleme mesafesini sinirlar)
// Argumansiz calistirilirsa eskisi gibi exe'nin klasoru kullanilir.
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Default, Clone)]
pub struct LaunchArgs {
    pub game_dir: Option<PathBuf>,
    pub username: Option<String>,
    pub resolution: Option<(u32, u32)>,
    pub fullscreen: bool,
    pub ram_mb: Option<u32>,
    /// Performans olcumu (bkz. src/bench.rs)
    pub bench: Option<BenchArgs>,
    /// `--direct`: menuleri atla, en son oynanan dunyaya gir (yoksa yeni
    /// test dunyasi). NewDawn Engine'in Oyun sekmesi kullanir.
    pub direct: bool,
    /// `--resume <klasor>`: dogrudan bu kayitli dunyaya gir (bkz. gpu.rs)
    pub resume: Option<String>,
    /// `--embedded`: oyun NewDawn Engine'in icine gomulu (fare oyun alaninda tutulur)
    pub embedded: bool,
    /// `--panel <port>`: goruntu ve girdi yerel bir web sayfasinda (bkz. panel.rs)
    pub panel: Option<u16>,
}

/// `--bench <sn> --bench-out <dosya> [--bench-view N] [--bench-lod N] [--bench-quality 0..2]
/// [--bench-shot world|inventory|back|front|settings|outline] [--bench-survival]
/// [--bench-shot-at <sn>] [--bench-max]`
/// Sabit bir dunyada sabit bir rotada ucar, FPS ve RAM'i dosyaya yazip cikar.
/// Hicbir sey kaydetmez (ayar, dunya, logo).
#[derive(Clone)]
pub struct BenchArgs {
    pub seconds: f32,
    pub out: PathBuf,
    pub view: i32,
    pub lod: i32,
    pub quality: usize,
    /// Gorus acisi (varsayilan 45: onceki olcumlerle karsilastirilabilir)
    pub fov: f32,
    /// Ekran goruntusunde haritayi ac (gorsel kontrol)
    pub map: bool,
    /// `--bench-shot <mod>`: olcum boyunca (ekran goruntusu dahil) acik gorunum
    pub shot: BenchShot,
    /// `--bench-survival`: yaratici mod kapali (can cubugu gorunur); hasar yine alinmaz
    pub survival: bool,
    /// `--bench-shot outline`: kamera bilinen bir test bloguna yakindan bakar;
    /// hedef cercevesi ve kirma katmani blokla birebir ortusmeli (gorsel kontrol).
    /// Ayri bayrak: BenchShot'a yeni deger eklemek app/gameplay.rs'deki
    /// eksiksiz `match`i bozardi; gorunum birinci sahis dunyadir.
    pub outline: bool,
    /// `--bench-origin X Z`: olcum dunyasi bu koordinatlarda (uzak koordinat
    /// hassasiyeti kontrolu, ornegin 1000000 1000000)
    pub origin: Option<(f32, f32)>,
    /// `--bench-mobs sayi:yaricap`: karaya dagitilan canlilar
    pub mobs: Option<(usize, f32)>,
    /// `--bench-still S`: kamera rotanin bu saniyesinde durur ve gorunen saat
    /// sabittir (iki surumun goruntusu karsilastirilabilir); son 5 sn olculur
    pub still: Option<f32>,
    /// `--bench-stages`: asama asama islemci ve ekran karti suresi
    pub stages: bool,
    /// `--bench-hidden`: pencere ekranin disinda acilir, one gelmez
    pub hidden: bool,
    /// `--bench-hour H`: oyun saati sabit (isik / gece kontrolu)
    pub hour: Option<f32>,
    /// `--bench-fx N`: isik efektleri, toplam: golge 1 (dusuk) / 2 (yuksek),
    /// AO 4, volumetrik 8, isik gecirgenligi 16, ACES 32, bloom 64, glow 128,
    /// auto exposure 256, eye / light / dark adaptation 512 / 1024 / 2048,
    /// voxel GI 4096, SSGI 8192, contact shadows 16384, sis 32768, atmosfer 65536,
    /// isin izleme 131072. Varsayilan 0 (eski olcumler).
    pub fx: u32,
    /// `--bench-shot-at <sn>`: ekran goruntusunun alinacagi saniye (uzak arazinin
    /// yuklenmesini beklemek icin; varsayilan isinma icinde)
    pub shot_at: Option<f32>,
    /// `--bench-max`: en agir ayarlar (gorus/LOD 256, kalite 2, FOV 75, goruntu
    /// 40. sn; yaprak/su kalitesi ve parcaciklar zaten en yuksekte). Tek basina
    /// `--bench 45` yerine de gecer. Eski bayraklar aynen calisir.
    pub max: bool,
}

/// Olcumde ekran goruntusunun neyi gosterecegi (gorsel kontrol)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BenchShot {
    /// Birinci sahis dunya (eski davranis)
    #[default]
    World,
    /// Envanter ekrani acik (karakter onizlemesi, fare sag ustte)
    Inventory,
    /// Ucuncu sahis, arkadan
    Back,
    /// Ucuncu sahis, onden
    Front,
    /// Dunyanin ustunde Ayarlar ekrani; sahte fare VSync dugmesinde (ipucu gorunur)
    Settings,
    /// Acik sandik (ornek esyalarla)
    Chest,
    /// Acik iskelet (ornek esyalarla)
    Corpse,
    /// Poz sayfasi: butun durus, tutus ve hayvan hareketleri gokyuzunde yan
    /// yana; birinci sahis elinde bu esya (`poses` ya da `poses:111`)
    Poses(u8),
    /// Yonetici paneli acik (F12)
    Admin,
    /// Acik calisma masasi (izgarada kazma tarifi)
    Table,
    /// Dogusa en yakin nehir, yukaridan (`river:30`: agzindan 30 parca iceride)
    River(u8),
    /// Dogusa en yakin agac, yandan (`tree:7`: yedinci en yakin)
    Tree(u8),
    /// `tree` sahnesi; agac 5. saniyede kesilir (`fell:7`)
    Fell(u8),
    /// Dondurulmus oyun: cizilen yerlere arkadan bakilir (app/freeze.rs)
    Frozen,
    /// Bulutlarin ustunden asagi ve uzaga bakis
    Clouds,
    /// Gizli canli haritasi (F8)
    Mobs,
    /// Akan suda kayalar, dar gecit ve yuzen esyalar
    Water,
}

/// Butun isik efektleri en yuksekte (bkz. BenchArgs::fx)
pub const FX_ALL: u32 = 2 + 4 + 8 + 16 + 32 + 64 + 128 + 256 + 512 + 1024 + 2048 + 4096 * 63;

impl BenchShot {
    pub fn parse(s: &str) -> Option<BenchShot> {
        let s = s.trim().to_ascii_lowercase();
        if let Some(rest) = s.strip_prefix("poses") {
            return rest.strip_prefix(':').map_or(Some(0), |id| id.parse().ok()).map(BenchShot::Poses);
        }
        if let Some(rest) = s.strip_prefix("river") {
            return rest.strip_prefix(':').map_or(Some(40), |n| n.parse().ok()).map(BenchShot::River);
        }
        if let Some(rest) = s.strip_prefix("fell") {
            return rest.strip_prefix(':').map_or(Some(0), |n| n.parse().ok()).map(BenchShot::Fell);
        }
        if let Some(rest) = s.strip_prefix("tree") {
            return rest.strip_prefix(':').map_or(Some(0), |n| n.parse().ok()).map(BenchShot::Tree);
        }
        match s.as_str() {
            "world" => Some(BenchShot::World),
            "inventory" => Some(BenchShot::Inventory),
            "back" => Some(BenchShot::Back),
            "front" => Some(BenchShot::Front),
            "settings" => Some(BenchShot::Settings),
            "chest" => Some(BenchShot::Chest),
            "corpse" => Some(BenchShot::Corpse),
            "admin" => Some(BenchShot::Admin),
            "table" => Some(BenchShot::Table),
            "frozen" => Some(BenchShot::Frozen),
            "clouds" => Some(BenchShot::Clouds),
            "mobs" => Some(BenchShot::Mobs),
            "water" => Some(BenchShot::Water),
            _ => None,
        }
    }
}

pub fn launch_args() -> &'static LaunchArgs {
    static ARGS: OnceLock<LaunchArgs> = OnceLock::new();
    ARGS.get_or_init(|| {
        let mut a = LaunchArgs::default();
        let mut width = None;
        let mut height = None;
        let mut bench_secs: Option<f32> = None;
        let mut bench = BenchArgs {
            seconds: 60.0,
            out: std::env::temp_dir().join("new_dawn_bench.txt"),
            view: 12,
            lod: 16,
            quality: 1,
            fov: 45.0,
            map: false,
            shot: BenchShot::World,
            survival: false,
            outline: false,
            shot_at: None,
            max: false,
            origin: None,
            mobs: None,
            hour: None,
            still: None,
            stages: false,
            hidden: false,
            fx: 0,
        };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--gamedir" => a.game_dir = it.next().map(PathBuf::from),
                "--username" => {
                    a.username = it
                        .next()
                        .map(|s| s.trim().chars().take(16).collect::<String>())
                        .filter(|s| !s.is_empty())
                }
                "--width" => width = it.next().and_then(|v| v.parse::<u32>().ok()),
                "--height" => height = it.next().and_then(|v| v.parse::<u32>().ok()),
                "--fullscreen" => a.fullscreen = true,
                "--direct" => a.direct = true,
                "--resume" => a.resume = it.next(),
                "--embedded" => a.embedded = true,
                "--panel" => a.panel = it.next().and_then(|v| v.parse::<u16>().ok()),
                "--ram" => a.ram_mb = it.next().and_then(|v| v.parse::<u32>().ok()),
                "--bench" => bench_secs = it.next().and_then(|v| v.parse::<f32>().ok()),
                "--bench-out" => {
                    if let Some(p) = it.next() {
                        bench.out = PathBuf::from(p);
                    }
                }
                "--bench-view" => {
                    if let Some(v) = it.next().and_then(|v| v.parse().ok()) {
                        bench.view = v;
                    }
                }
                "--bench-lod" => {
                    if let Some(v) = it.next().and_then(|v| v.parse().ok()) {
                        bench.lod = v;
                    }
                }
                "--bench-fov" => {
                    if let Some(v) = it.next().and_then(|v| v.parse::<f32>().ok()) {
                        bench.fov = v;
                    }
                }
                "--bench-map" => bench.map = true,
                "--bench-mobs" => {
                    // sayi:yaricap
                    let v = it.next().unwrap_or_default();
                    let (n, r) = v.split_once(':').unwrap_or((v.as_str(), "512"));
                    bench.mobs = n.parse().ok().zip(r.parse::<f32>().ok());
                }
                "--bench-origin" => {
                    let x = it.next().and_then(|v| v.parse::<f32>().ok());
                    let z = it.next().and_then(|v| v.parse::<f32>().ok());
                    bench.origin = x.zip(z);
                }
                "--bench-hour" => bench.hour = it.next().and_then(|v| v.parse::<f32>().ok()).filter(|h| h.is_finite()),
                "--bench-still" => bench.still = it.next().and_then(|v| v.parse::<f32>().ok()),
                "--bench-stages" => bench.stages = true,
                "--bench-hidden" => bench.hidden = true,
                "--bench-fx" => bench.fx = it.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(FX_ALL),
                "--bench-survival" => bench.survival = true,
                "--bench-max" => bench.max = true,
                "--bench-shot-at" => bench.shot_at = it.next().and_then(|v| v.parse::<f32>().ok()),
                "--bench-shot" => {
                    match it.next() {
                        Some(v) if v.trim().eq_ignore_ascii_case("outline") => {
                            bench.shot = BenchShot::World;
                            bench.outline = true;
                        }
                        Some(v) => {
                            if let Some(v) = BenchShot::parse(&v) {
                                bench.shot = v;
                            }
                        }
                        None => {}
                    }
                }
                "--bench-quality" => {
                    if let Some(v) = it.next().and_then(|v| v.parse::<usize>().ok()) {
                        bench.quality = v.min(2);
                    }
                }
                _ => {}
            }
        }
        if bench.max {
            bench.view = crate::MAX_VIEW_DISTANCE;
            bench.lod = crate::MAX_LOD_DISTANCE;
            bench.quality = 2;
            bench.fx = FX_ALL;
            bench.fov = 75.0;
            bench.shot_at = bench.shot_at.or(Some(40.0));
            bench_secs = bench_secs.or(Some(45.0));
        }
        if let Some(secs) = bench_secs {
            bench.seconds = secs.clamp(5.0, 600.0);
            a.bench = Some(bench);
        }
        if let (Some(w), Some(h)) = (width, height) {
            if w >= 320 && h >= 240 {
                a.resolution = Some((w, h));
            }
        }
        a
    })
}

/// Gelistirirken (`cargo run`) proje klasoru. `.cargo/config.toml` ayarlar;
/// dagitilan oyunda bu degisken yoktur. Android'de etkinlik (MainActivity)
/// uygulamanin kendi klasorunu yazar.
pub fn dev_dir() -> Option<PathBuf> {
    std::env::var_os("NEWDAWN_DEV_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
}


/// Oyunun veri klasoru (ayarlar.txt, saves, ResourcePack, screenshots...)
pub fn game_dir() -> PathBuf {
    if let Some(dir) = &launch_args().game_dir {
        let _ = std::fs::create_dir_all(dir);
        return dir.clone();
    }
    if let Some(dir) = dev_dir() {
        return dir;
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

/// Gecici dosyaya yazip yerine koyar: yazma yarida kalirsa (ya da ayni anda
/// baska surec okursa) eski dosya bozulmaz, okuyan hep tam dosya gorur.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("yaziliyor");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// RAM butcesine gore tam detay ve LOD yaricapini sinirlar. `cap_full_detail`
/// SONRASI cagrilir: tam detay zaten ekranla sinirli, butce once ufku (LOD) kisar.
pub fn ram_limited_distances(view: i32, lod: i32, lod_enabled: bool, detail_r: i32) -> (i32, i32) {
    match launch_args().ram_mb {
        Some(ram) => fit_to_ram(view, lod, lod_enabled, detail_r, ram),
        None => (view, lod),
    }
}

/// Tahmini bellek (MB): tam detay chunk ~0.1 MB (mesh + yakinda blok verisi),
/// LOD chunk'i seviyesine gore (bolge mesh'i + surucunun kopyasi: surucu her
/// GPU tamponunu RAM'de ~2 kat tutar). Vertex 20 -> 8 bayt ve ortak indeks
/// tamponundan sonra geometri eskisinin ~%35'i (olculen, kalite 2: 256 + 256
/// toplam ~560 MB, dunya disi ~320 MB). Her LOD seviyesinde hucre 4 kat buyur,
/// chunk basina geometri kabaca 3-4 kat azalir.
pub fn ram_cost_mb(view: i32, lod: i32, lod_enabled: bool, detail_r: i32) -> f32 {
    const LOD_MB: [f32; 5] = [0.1, 0.007, 0.0021, 0.0007, 0.00014];
    let full = std::f32::consts::PI * ((view + 3) * (view + 3)) as f32 * LOD_MB[0];
    if !lod_enabled {
        return full;
    }
    // Halka 1 chunk kalinliginda seritlerle: alan 2 pi d
    let mut ring = 0.0;
    for d in view + 1..=view + lod {
        let level = crate::world::lod_level(d * d, view, true, lod, detail_r) as usize;
        ring += std::f32::consts::TAU * d as f32 * LOD_MB[level.min(LOD_MB.len() - 1)];
    }
    full + ring
}

/// `ram` MB butceye sigan (gorus, LOD). Once LOD kisalir (ikili arama), tam
/// detaya kadar inince ikisi sirayla.
pub fn fit_to_ram(view: i32, lod: i32, lod_enabled: bool, detail_r: i32, ram: u32) -> (i32, i32) {
    // Motor, pencere, dokular vb. icin sabit pay
    let budget = (ram as f32 - 300.0).max(128.0);
    let cost = |v: i32, l: i32| ram_cost_mb(v, l, lod_enabled, detail_r);
    let mut v = view;
    let mut l = if lod_enabled { lod.max(1) } else { 0 };
    if cost(v, l) <= budget {
        return (view, lod);
    }
    if lod_enabled && l > v {
        // En buyuk l (v..=l araliginda) butceye sigan; sigmazsa l = v
        let (mut lo, mut hi) = (v, l);
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if cost(v, mid) <= budget {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        l = lo;
    }
    while cost(v, l) > budget && (v > 2 || l > 1) {
        if lod_enabled && l > 1 && (l >= v || v <= 2) {
            l -= 1;
        } else if v > 2 {
            v -= 1;
        } else {
            l -= 1;
        }
    }
    (v, if lod_enabled { l.max(1) } else { lod })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_shot_parses_known_modes_only() {
        assert_eq!(BenchShot::parse("world"), Some(BenchShot::World));
        assert_eq!(BenchShot::parse("Inventory"), Some(BenchShot::Inventory));
        assert_eq!(BenchShot::parse("back"), Some(BenchShot::Back));
        assert_eq!(BenchShot::parse(" front "), Some(BenchShot::Front));
        assert_eq!(BenchShot::parse("Settings"), Some(BenchShot::Settings));
        assert_eq!(BenchShot::parse("side"), None);
        assert_eq!(BenchShot::parse("poses:111"), Some(BenchShot::Poses(111)));
        assert_eq!(BenchShot::parse("poses"), Some(BenchShot::Poses(0)));
        assert_eq!(BenchShot::default(), BenchShot::World);
    }

    #[test]
    fn ram_budget_shortens_horizon_first() {
        // 720p (tam detay 19): 256 + 256 (ekrana gore 19 + 493) olculen ~560 MB
        // (dunya ~240 MB + sabit pay), 2 GB'a rahat sigar
        let cost = ram_cost_mb(19, 493, true, 19);
        assert!(cost > 150.0 && cost < 500.0, "{cost}");
        assert_eq!(fit_to_ram(19, 493, true, 19, 2048), (19, 493));
        // Az RAM: once ufuk kisalir, tam detay korunur
        let (v, l) = fit_to_ram(19, 493, true, 19, 512);
        assert_eq!(v, 19);
        assert!((19..493).contains(&l), "{l}");
        assert!(ram_cost_mb(v, l, true, 19) <= 512.0 - 300.0);
        // Cok az RAM: ikisi de kisalir ama sifira inmez
        let (v, l) = fit_to_ram(19, 493, true, 19, 128);
        assert!(v >= 2 && l >= 1 && v < 19);
        // LOD kapali: sadece gorus kisalir, lod oldugu gibi
        let (v, l) = fit_to_ram(64, 77, false, 19, 512);
        assert!(v < 64);
        assert_eq!(l, 77);
    }
}
