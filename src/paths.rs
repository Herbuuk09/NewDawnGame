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
}

/// `--bench <sn> --bench-out <dosya> [--bench-view N] [--bench-lod N] [--bench-quality 0..2]
/// [--bench-shot world|inventory|back|front|settings|outline] [--bench-survival]`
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
    /// Kamerayi en yakin terk edilmis yapinin karsisina koy (gorsel kontrol)
    pub structure: bool,
    /// `--bench-shot <mod>`: olcum boyunca (ekran goruntusu dahil) acik gorunum
    pub shot: BenchShot,
    /// `--bench-survival`: yaratici mod kapali (kalpler gorunur); hasar yine alinmaz
    pub survival: bool,
    /// `--bench-shot outline`: kamera bilinen bir test bloguna yakindan bakar;
    /// hedef cercevesi ve kirma katmani blokla birebir ortusmeli (gorsel kontrol).
    /// Ayri bayrak: BenchShot'a yeni deger eklemek app/gameplay.rs'deki
    /// eksiksiz `match`i bozardi; gorunum birinci sahis dunyadir.
    pub outline: bool,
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
}

impl BenchShot {
    pub fn parse(s: &str) -> Option<BenchShot> {
        match s.trim().to_ascii_lowercase().as_str() {
            "world" => Some(BenchShot::World),
            "inventory" => Some(BenchShot::Inventory),
            "back" => Some(BenchShot::Back),
            "front" => Some(BenchShot::Front),
            "settings" => Some(BenchShot::Settings),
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
            structure: false,
            shot: BenchShot::World,
            survival: false,
            outline: false,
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
                "--bench-structure" => bench.structure = true,
                "--bench-survival" => bench.survival = true,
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
/// dagitilan oyunda bu degisken yoktur.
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

/// RAM butcesine gore tam detay ve LOD yaricapini sinirlar.
/// Tahmin: tam detayli chunk ~0.5 MB (blok + mesh), LOD chunk ~0.08 MB.
pub fn ram_limited_distances(view: i32, lod: i32, lod_enabled: bool) -> (i32, i32) {
    let Some(ram) = launch_args().ram_mb else {
        return (view, lod);
    };
    // Motor, pencere, dokular vb. icin sabit pay
    let budget = (ram as f32 - 300.0).max(128.0);
    let cost = |v: i32, l: i32| -> f32 {
        let full = std::f32::consts::PI * ((v + 3) * (v + 3)) as f32;
        let outer = if lod_enabled { v + l } else { v } + 3;
        let ring = std::f32::consts::PI * (outer * outer) as f32 - full;
        full * 0.5 + ring.max(0.0) * 0.08
    };
    let mut v = view;
    let mut l = if lod_enabled { lod } else { 0 };
    while cost(v, l) > budget && (v > 2 || l > 1) {
        if l > 1 && (l >= v || v <= 2) {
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
        assert_eq!(BenchShot::default(), BenchShot::World);
    }
}
