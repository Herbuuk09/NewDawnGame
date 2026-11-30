//! New Dawn Launcher
//!
//! Klasor duzeni (launcher'in bulundugu klasor = oyun dizini):
//!   NewDawnLauncher.exe
//!   launcher.txt                 launcher ayarlari
//!   versions/<surum>/NewDawn.exe oyunun surumleri
//!   ayarlar.txt, saves/, ResourcePack/, screenshots/  (tum surumler ortak kullanir)
//!
//! Oyun su argumanlarla baslatilir:
//!   --gamedir <klasor> --username <isim> --width <w> --height <h> [--fullscreen] --ram <MB>
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../theme.rs"]
mod theme;

use macroquad::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Launcher'in kendi surumu (oyun surumunden ayri). Launcher degisince
/// yukseltilir; Release'e NewDawnLauncher-v<surum>.exe olarak yuklenir.
const LAUNCHER_VERSION: &str = "0.1.0";

const MIN_RAM_MB: u32 = 512;
const RAM_STEP_MB: u32 = 256;
const RESOLUTIONS: [(u32, u32); 12] = [
    (854, 480),
    (1024, 576),
    (1024, 768),
    (1280, 720),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

// ======================= SISTEM BILGISI =======================
#[cfg(windows)]
mod sys {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }

    pub fn total_ram_mb() -> Option<u32> {
        let mut s = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        let ok = unsafe { GlobalMemoryStatusEx(&mut s) };
        (ok != 0 && s.total_phys > 0).then(|| (s.total_phys / (1024 * 1024)) as u32)
    }

    pub fn monitor_size() -> Option<(u32, u32)> {
        let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
        (w > 0 && h > 0).then(|| (w as u32, h as u32))
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn total_ram_mb() -> Option<u32> {
        None
    }
    pub fn monitor_size() -> Option<(u32, u32)> {
        None
    }
}

// ======================= GUNCELLEME =======================
/// GitHub Releases'tan yeni surum denetimi ve indirme.
///
/// Her surum bir GitHub Release'tir: etiket = surum klasoru adi (orn.
/// "0.4.6-pre-alpha"), eki = NewDawn.exe. En son Release yerelde
/// `versions/<etiket>/NewDawn.exe` olarak yoksa launcher "Indir" sunar.
///
/// Ag islemleri Windows'la gelen curl.exe ile yapilir (ek bagimlilik yok).
/// Repo ozel oldugu icin GITHUB_TOKEN ortam degiskeni ya da `gh auth token`
/// (GitHub CLI girisi) kullanilir; repo herkese aciksa token gerekmez.
mod update {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};

    pub const REPO: &str = "Herbuuk09/NewDawnGame";
    const ASSET: &str = "NewDawn.exe";
    /// Release'teki launcher: NewDawnLauncher-v<launcher surumu>.exe
    const LAUNCHER_PREFIX: &str = "NewDawnLauncher-v";

    #[derive(Clone, PartialEq, Debug)]
    pub struct Asset {
        pub url: String,
        pub size: u64,
    }

    #[derive(Clone, PartialEq, Debug)]
    pub enum State {
        Checking,
        UpToDate,
        /// game: oyun surumu yerelde yoksa; launcher: Release'teki launcher daha yeniyse
        Available { id: String, game: Option<Asset>, launcher: Option<Asset> },
        Downloading { label: String, part: PathBuf, size: u64 },
        /// restart: launcher degisti, yeni haliyle yeniden acilmali
        Installed { id: String, game: bool, restart: bool },
        Failed(String),
    }

    /// "0.4.7-pre-alpha" -> (0, 4, 7). Ek ("-pre-alpha") karsilastirmaya girmez.
    pub fn numeric(v: &str) -> (u32, u32, u32) {
        let core = v.trim_start_matches('v').split(['-', '+']).next().unwrap_or("");
        let mut it = core.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
    }

    /// Calisan launcher'in yanindaki yedek: guncellemede eski exe buraya tasinir
    fn old_launcher_path(exe: &Path) -> PathBuf {
        let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "NewDawnLauncher".into());
        exe.with_file_name(format!("{stem}.old.exe"))
    }

    /// Onceki guncellemeden kalan eski launcher'i siler (eski surec kapanana
    /// kadar silinemeyebilir, birkac kez dener)
    pub fn cleanup_old_launcher() {
        let Ok(exe) = std::env::current_exe() else { return };
        let old = old_launcher_path(&exe);
        if !old.exists() {
            return;
        }
        std::thread::spawn(move || {
            for _ in 0..20 {
                if std::fs::remove_file(&old).is_ok() || !old.exists() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
    }

    pub type Shared = Arc<Mutex<State>>;

    /// Konsol penceresi yanip sonmesin (launcher pencereli uygulama)
    fn hidden(cmd: &mut Command) -> &mut Command {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.stdin(Stdio::null())
    }

    fn token() -> Option<String> {
        if let Ok(t) = std::env::var("GITHUB_TOKEN") {
            let t = t.trim().to_string();
            if !t.is_empty() {
                return Some(t);
            }
        }
        for gh in ["gh", r"C:\Program Files\GitHub CLI\gh.exe"] {
            let out = hidden(Command::new(gh).args(["auth", "token"]))
                .stderr(Stdio::null())
                .output();
            if let Ok(o) = out {
                let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if o.status.success() && !t.is_empty() {
                    return Some(t);
                }
            }
        }
        None
    }

    fn curl(token: Option<&str>) -> Command {
        let mut c = Command::new("curl.exe");
        hidden(&mut c);
        c.args([
            "-sSfL",
            "--connect-timeout",
            "10",
            "-H",
            "User-Agent: NewDawnLauncher",
            "-H",
            "X-GitHub-Api-Version: 2022-11-28",
        ]);
        // curl, yonlendirmede (indirme sunucusu) bu basligi baska alan adina gondermez
        if let Some(t) = token {
            c.arg("-H").arg(format!("Authorization: Bearer {t}"));
        }
        c
    }

    /// Surum adi klasor adi olarak kullanilir: yol karakteri iceremez
    fn valid_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 64
            && !id.starts_with('.')
            && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    }

    /// GitHub "latest release" yanitini yorumlar. `own` = calisan launcher'in surumu.
    pub fn parse(json: &[u8], installed: &[String], own: &str) -> State {
        let v: serde_json::Value = match serde_json::from_slice(json) {
            Ok(v) => v,
            Err(_) => return State::Failed("Güncelleme bilgisi okunamadı".into()),
        };
        let id = v["tag_name"].as_str().unwrap_or("").trim().trim_start_matches('v').to_string();
        if !valid_id(&id) {
            return State::Failed("Güncelleme bilgisi geçersiz".into());
        }
        let find = |name: &str| -> Option<Asset> {
            v["assets"].as_array()?.iter().find_map(|a| {
                let n = a["name"].as_str()?;
                n.eq_ignore_ascii_case(name).then(|| Asset {
                    url: a["url"].as_str().unwrap_or("").to_string(),
                    size: a["size"].as_u64().unwrap_or(0),
                })
            })
            .filter(|a| !a.url.is_empty())
        };
        let game = if installed.iter().any(|i| *i == id) {
            None
        } else {
            match find(ASSET) {
                Some(a) => Some(a),
                None => return State::Failed(format!("{} sürümünde {} yok", id, ASSET)),
            }
        };
        // Launcher kendi surumunu tasir (NewDawnLauncher-v0.1.0.exe). Sadece
        // daha yenisi indirilir: gelistirirken yerel launcher yeni olabilir.
        let launcher = v["assets"].as_array().and_then(|list| {
            list.iter().find_map(|a| {
                let name = a["name"].as_str()?;
                let ver = name.strip_prefix(LAUNCHER_PREFIX)?.strip_suffix(".exe")?;
                (numeric(ver) > numeric(own)).then(|| Asset {
                    url: a["url"].as_str().unwrap_or("").to_string(),
                    size: a["size"].as_u64().unwrap_or(0),
                })
            })
            .filter(|a| !a.url.is_empty())
        });
        if game.is_none() && launcher.is_none() {
            State::UpToDate
        } else {
            State::Available { id, game, launcher }
        }
    }

    fn latest(installed: &[String]) -> State {
        let token = token();
        let out = curl(token.as_deref())
            .args(["-H", "Accept: application/vnd.github+json"])
            .arg(format!("https://api.github.com/repos/{REPO}/releases/latest"))
            .stderr(Stdio::null())
            .output();
        match out {
            Err(_) => State::Failed("curl.exe bulunamadı, güncelleme denetlenemedi".into()),
            Ok(o) if !o.status.success() => State::Failed(if token.is_none() {
                "Güncellemeye ulaşılamadı (özel repo: GitHub girişi gerekli)".into()
            } else {
                "Güncellemeye ulaşılamadı (internet bağlantısı?)".into()
            }),
            Ok(o) => parse(&o.stdout, installed, super::LAUNCHER_VERSION),
        }
    }

    /// Arka planda denetler; sonuc `state`e yazilir
    pub fn check(installed: Vec<String>, state: Shared) {
        *state.lock().unwrap() = State::Checking;
        std::thread::spawn(move || {
            let s = latest(&installed);
            *state.lock().unwrap() = s;
        });
    }

    /// Bir Release ekini `part` dosyasina indirir; boyut tutmazsa siler
    fn fetch(token: Option<&str>, asset: &Asset, part: &Path) -> Result<(), String> {
        let ok = curl(token)
            .args(["-H", "Accept: application/octet-stream", "-o"])
            .arg(part)
            .arg(&asset.url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let got = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        if !ok || got == 0 || (asset.size > 0 && got != asset.size) {
            let _ = std::fs::remove_file(part);
            return Err("İndirme başarısız oldu, tekrar deneyin".into());
        }
        Ok(())
    }

    /// Calisan launcher'i yenisiyle degistirir. Windows calisan exe'nin
    /// silinmesine izin vermez ama yeniden adlandirilmasina izin verir:
    /// eski exe .old.exe olur (sonraki acilista silinir), yenisi yerine gecer.
    fn replace_launcher(exe: &Path, part: &Path) -> Result<(), String> {
        let old = old_launcher_path(exe);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old).map_err(|e| format!("Launcher değiştirilemedi: {e}"))?;
        if let Err(e) = std::fs::rename(part, exe) {
            let _ = std::fs::rename(&old, exe);
            let _ = std::fs::remove_file(part);
            return Err(format!("Launcher değiştirilemedi: {e}"));
        }
        Ok(())
    }

    /// Once oyunu (versions/<id>/NewDawn.exe), sonra gerekiyorsa launcher'i
    /// indirir. Her dosya once .part'a iner, boyutu tutarsa yerine konur:
    /// yarim inen surum listede gorunmez.
    pub fn download(root: &Path, id: String, game: Option<Asset>, launcher: Option<Asset>, state: Shared) {
        if !valid_id(&id) {
            return;
        }
        let dir = root.join("versions").join(&id);
        let label = super::theme::version_label(&id);
        let set = |s: State| *state.lock().unwrap() = s;
        set(State::Downloading { label: String::new(), part: PathBuf::new(), size: 0 });
        let state = state.clone();
        std::thread::spawn(move || {
            let set = |s: State| *state.lock().unwrap() = s;
            let token = token();
            let result = (|| -> Result<(bool, bool), String> {
                let mut got_game = false;
                if let Some(a) = &game {
                    std::fs::create_dir_all(&dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
                    let part = dir.join("NewDawn.exe.part");
                    set(State::Downloading { label: format!("New Dawn {label} indiriliyor..."), part: part.clone(), size: a.size });
                    fetch(token.as_deref(), a, &part)?;
                    std::fs::rename(&part, dir.join(ASSET)).map_err(|e| format!("Dosya yerleştirilemedi: {e}"))?;
                    got_game = true;
                }
                let mut restart = false;
                if let Some(a) = &launcher {
                    let exe = std::env::current_exe().map_err(|e| format!("Launcher bulunamadı: {e}"))?;
                    let part = exe.with_file_name("NewDawnLauncher.exe.part");
                    set(State::Downloading { label: "Launcher güncelleniyor...".into(), part: part.clone(), size: a.size });
                    fetch(token.as_deref(), a, &part)?;
                    replace_launcher(&exe, &part)?;
                    restart = true;
                }
                Ok((got_game, restart))
            })();
            set(match result {
                Ok((game, restart)) => State::Installed { id, game, restart },
                Err(e) => State::Failed(e),
            });
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const JSON: &str = r#"{"tag_name":"0.4.7-pre-alpha","assets":[
            {"name":"notes.txt","url":"https://x/1","size":5},
            {"name":"NewDawnLauncher.exe","url":"https://x/old","size":1},
            {"name":"NewDawnLauncher-v0.2.0.exe","url":"https://x/3","size":77},
            {"name":"NewDawn.exe","url":"https://api.github.com/repos/a/b/releases/assets/2","size":123}]}"#;

        fn game() -> Option<Asset> {
            Some(Asset { url: "https://api.github.com/repos/a/b/releases/assets/2".into(), size: 123 })
        }
        fn launcher() -> Option<Asset> {
            Some(Asset { url: "https://x/3".into(), size: 77 })
        }

        #[test]
        fn new_release_updates_game_and_launcher() {
            let s = parse(JSON.as_bytes(), &["0.4.6-pre-alpha".into()], "0.1.0");
            assert_eq!(s, State::Available { id: "0.4.7-pre-alpha".into(), game: game(), launcher: launcher() });
        }

        #[test]
        fn same_launcher_version_only_updates_game() {
            let s = parse(JSON.as_bytes(), &[], "0.2.0");
            assert_eq!(s, State::Available { id: "0.4.7-pre-alpha".into(), game: game(), launcher: None });
        }

        #[test]
        fn old_launcher_with_installed_game_updates_launcher_only() {
            let s = parse(JSON.as_bytes(), &["0.4.7-pre-alpha".into()], "0.1.0");
            assert_eq!(s, State::Available { id: "0.4.7-pre-alpha".into(), game: None, launcher: launcher() });
        }

        #[test]
        fn newer_local_launcher_is_not_downgraded() {
            let s = parse(JSON.as_bytes(), &["0.4.7-pre-alpha".into()], "0.3.0");
            assert_eq!(s, State::UpToDate);
        }

        #[test]
        fn installed_release_is_up_to_date() {
            let s = parse(JSON.as_bytes(), &["0.4.7-pre-alpha".into()], "0.2.0");
            assert_eq!(s, State::UpToDate);
        }

        #[test]
        fn version_numbers_compare_numerically() {
            assert!(numeric("0.4.10-pre-alpha") > numeric("0.4.9-pre-alpha"));
            assert_eq!(numeric("v1.2.3"), (1, 2, 3));
            assert_eq!(numeric("0.4.6-pre-alpha"), numeric("0.4.6"));
        }

        #[test]
        fn launcher_swap_keeps_backup_and_restores_on_failure() {
            let dir = std::env::temp_dir().join(format!("nd_launcher_swap_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let exe = dir.join("NewDawnLauncher.exe");
            let part = dir.join("NewDawnLauncher.exe.part");
            std::fs::write(&exe, b"old").unwrap();
            std::fs::write(&part, b"new").unwrap();
            replace_launcher(&exe, &part).unwrap();
            assert_eq!(std::fs::read(&exe).unwrap(), b"new");
            assert_eq!(std::fs::read(dir.join("NewDawnLauncher.old.exe")).unwrap(), b"old");
            // .part yoksa eski exe yerine geri konur
            assert!(replace_launcher(&exe, &part).is_err());
            assert_eq!(std::fs::read(&exe).unwrap(), b"new");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn unsafe_tag_is_rejected() {
            let s = parse(br#"{"tag_name":"../../evil","assets":[]}"#, &[], "0.0.0");
            assert!(matches!(s, State::Failed(_)));
            assert!(valid_id("v0.4.6-pre-alpha".trim_start_matches('v')));
            assert!(!valid_id("a/b"));
            assert!(!valid_id(".."));
        }

        #[test]
        fn missing_asset_fails() {
            let s = parse(br#"{"tag_name":"1.0.0","assets":[]}"#, &[], "0.0.0");
            assert!(matches!(s, State::Failed(_)));
        }
    }
}

// ======================= DOSYALAR =======================
fn root_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

struct Version {
    id: String,
    exe: PathBuf,
}

/// versions/<surum>/ klasorlerini tarar; yeni surum en ustte.
fn scan_versions(root: &Path) -> Vec<Version> {
    let mut list = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root.join("versions")) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let preferred = dir.join("NewDawn.exe");
            let exe = if preferred.is_file() {
                Some(preferred)
            } else {
                std::fs::read_dir(&dir).ok().and_then(|files| {
                    files.flatten().map(|f| f.path()).find(|p| {
                        p.is_file()
                            && p.extension()
                                .map(|e| e.eq_ignore_ascii_case("exe"))
                                .unwrap_or(false)
                    })
                })
            };
            if let Some(exe) = exe {
                list.push(Version {
                    id: entry.file_name().to_string_lossy().to_string(),
                    exe,
                });
            }
        }
    }
    // En yeni derlenen surum en ustte. (Numaraya gore siralanamaz: surum adlari
    // "0.4.0" -> "0.1.0-pre-alpha" seklinde yeniden basladi.)
    let built = |v: &Version| {
        std::fs::metadata(&v.exe)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    };
    list.sort_by(|a, b| built(b).cmp(&built(a)).then(b.id.cmp(&a.id)));
    list
}

/// Surumu siler: exe kaldirilir, klasor bossa (ya da sadece indirme
/// artigi varsa) o da silinir. Klasorde kayit / ayar gibi baska bir sey
/// varsa klasor korunur (surum yine de listeden cikar). Ok(true) = korundu.
fn delete_version(v: &Version) -> Result<bool, String> {
    std::fs::remove_file(&v.exe).map_err(|e| format!("Silinemedi (oyun açık olabilir): {e}"))?;
    let Some(dir) = v.exe.parent() else { return Ok(false) };
    let _ = std::fs::remove_file(dir.join("NewDawn.exe.part"));
    let empty = std::fs::read_dir(dir).map(|mut d| d.next().is_none()).unwrap_or(false);
    if empty {
        let _ = std::fs::remove_dir(dir);
        Ok(false)
    } else {
        Ok(true)
    }
}

struct Config {
    username: String,
    version: String,
    ram_mb: u32,
    resolution: (u32, u32),
    fullscreen: bool,
}

impl Config {
    fn path(root: &Path) -> PathBuf {
        root.join("launcher.txt")
    }

    fn load(root: &Path) -> Config {
        let mut c = Config {
            username: String::new(),
            version: String::new(),
            ram_mb: 2048,
            resolution: (1280, 720),
            fullscreen: false,
        };
        let text = std::fs::read_to_string(Config::path(root)).unwrap_or_default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "username" => c.username = v.chars().take(16).collect(),
                "version" => c.version = v.to_string(),
                "ram_mb" => c.ram_mb = v.parse().unwrap_or(c.ram_mb),
                "resolution" => {
                    if let Some((w, h)) = v.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                            c.resolution = (w, h);
                        }
                    }
                }
                "fullscreen" => c.fullscreen = v == "1",
                _ => {}
            }
        }
        // Launcher ilk kez aciliyorsa oyundaki ismi al
        if c.username.is_empty() {
            if let Ok(t) = std::fs::read_to_string(root.join("ayarlar.txt")) {
                if let Some(name) = t.lines().find_map(|l| l.strip_prefix("player_name=")) {
                    c.username = name.trim().chars().take(16).collect();
                }
            }
        }
        c
    }

    fn save(&self, root: &Path) {
        let text = format!(
            "username={}\nversion={}\nram_mb={}\nresolution={}x{}\nfullscreen={}\n",
            self.username,
            self.version,
            self.ram_mb,
            self.resolution.0,
            self.resolution.1,
            self.fullscreen as u8
        );
        let _ = std::fs::write(Config::path(root), text);
    }
}

fn validate_username(name: &str) -> Result<(), String> {
    let n = name.chars().count();
    if n < 3 {
        return Err("Kullanıcı adı en az 3 karakter olmalı".into());
    }
    if n > 16 {
        return Err("Kullanıcı adı en fazla 16 karakter olabilir".into());
    }
    if !name.chars().all(is_name_char) {
        return Err("Sadece harf (Türkçe harfler dahil), rakam, _ ve - kullanılabilir".into());
    }
    Ok(())
}

/// Kullanici adinda izin verilen karakter. Oyunun protocol::is_name_char ile
/// AYNI olmali (sunucu adi ona gore suzer): ASCII harf / rakam, Turkce harfler, _ ve -
fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || "çğıöşüÇĞİÖŞÜ".contains(c)
}

// ======================= ARAYUZ YARDIMCILARI =======================
// Gorunum oyunla ortak: bkz. src/theme.rs (piksel font, turuncu dugmeler)
struct Ui {
    mouse: Vec2,
    clicked: bool,
}

impl Ui {
    fn text(&self, s: &str, x: f32, y: f32, size: u16, color: Color) {
        theme::shadow_text(s, x, y, size as f32, color);
    }

    fn width(&self, s: &str, size: u16) -> f32 {
        theme::text_width(s, size as f32)
    }

    fn centered(&self, s: &str, cx: f32, y: f32, size: u16, color: Color) {
        let w = self.width(s, size);
        self.text(s, cx - w / 2.0, y, size, color);
    }

    fn hover(&self, r: Rect) -> bool {
        r.contains(self.mouse)
    }

    /// Tiklandiysa true doner
    fn button(&self, label: &str, r: Rect, primary: bool, enabled: bool) -> bool {
        let style = if primary { theme::Style::Primary } else { theme::Style::Normal };
        theme::draw_button(label, r.x, r.y, r.w, r.h, self.mouse, self.clicked, style, enabled)
    }

    fn label(&self, s: &str, x: f32, y: f32) {
        self.text(s, x, y, 20, Color::new(1.0, 0.92, 0.80, 1.0));
    }

    fn field_box(&self, r: Rect, focused: bool) {
        theme::draw_field(r.x, r.y, r.w, r.h, focused, self.hover(r));
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "New Dawn Launcher".to_owned(),
        icon: Some(theme::window_icon()),
        window_width: 960,
        window_height: 660,
        window_resizable: true,
        high_dpi: false,
        ..Default::default()
    }
}

#[derive(PartialEq)]
enum Screen {
    Main,
    Settings,
}

#[macroquad::main(window_conf)]
async fn main() {
    let root = root_dir();
    let mut versions = scan_versions(&root);
    let mut config = Config::load(&root);

    let total_ram = sys::total_ram_mb().unwrap_or(8192);
    let max_ram = ((total_ram.saturating_sub(1024)).max(MIN_RAM_MB) / RAM_STEP_MB) * RAM_STEP_MB;
    config.ram_mb = config.ram_mb.clamp(MIN_RAM_MB, max_ram.max(MIN_RAM_MB));
    let monitor = sys::monitor_size();
    let resolutions: Vec<(u32, u32)> = {
        let mut list: Vec<(u32, u32)> = RESOLUTIONS
            .iter()
            .copied()
            .filter(|&(w, h)| monitor.map(|(mw, mh)| w <= mw && h <= mh).unwrap_or(true))
            .collect();
        if let Some(m) = monitor {
            if !list.contains(&m) {
                list.push(m);
            }
        }
        if !list.contains(&config.resolution) {
            list.push(config.resolution);
        }
        list.sort();
        list
    };

    let mut selected_version = versions
        .iter()
        .position(|v| v.id == config.version)
        .unwrap_or(0);
    let mut screen = Screen::Main;
    let mut name_focused = config.username.is_empty();
    let mut dropdown_open = false;
    let mut message: Option<(String, bool, f64)> = None; // (metin, hata mi, zaman)
    let mut backspace_timer = 0.0f32;
    let mut dragging_ram = false;
    let mut launched_at: Option<f64> = None;

    // Silme onayi bekleyen surum (versions listesindeki sira)
    let mut pending_delete: Option<usize> = None;
    update::cleanup_old_launcher();
    let update_state: update::Shared = std::sync::Arc::new(std::sync::Mutex::new(update::State::Checking));
    update::check(versions.iter().map(|v| v.id.clone()).collect(), update_state.clone());

    loop {
        let now = get_time();
        let mut upd = update_state.lock().unwrap().clone();
        // Indirme bitti: listeyi yenile, yeni surumu sec
        if let update::State::Installed { id, game, restart } = &upd {
            if *game {
                versions = scan_versions(&root);
                if let Some(i) = versions.iter().position(|v| &v.id == id) {
                    selected_version = i;
                    config.version = id.clone();
                }
            }
            config.save(&root);
            if *restart {
                // Yeni launcher ayni yolda: onu ac, bu surec kapansin
                if let Ok(exe) = std::env::current_exe() {
                    if Command::new(&exe).current_dir(&root).spawn().is_ok() {
                        break;
                    }
                }
                message = Some(("Launcher güncellendi, yeniden açın".into(), false, now));
            } else {
                message = Some((format!("New Dawn {} yüklendi!", theme::version_label(id)), false, now));
            }
            *update_state.lock().unwrap() = update::State::UpToDate;
            upd = update::State::UpToDate;
        }
        let update_row = matches!(upd, update::State::Available { .. } | update::State::Downloading { .. });
        let mouse: Vec2 = mouse_position().into();
        let mut ui = Ui {
            mouse,
            clicked: is_mouse_button_pressed(MouseButton::Left),
        };
        // Onay penceresi acikken alttaki dugmeler tiklanmaz
        let modal_click = ui.clicked;
        if pending_delete.is_some() {
            ui.clicked = false;
        }
        theme::draw_backdrop(now as f32);

        let (w, h) = (screen_width(), screen_height());
        let cx = w / 2.0;

        // Baslik: oyundaki ile ayni piksel logo
        // Ustte logo gorseli (gunes), altinda piksel yazi
        let emblem_top = 14.0;
        let emblem_h = (h - 560.0).clamp(64.0, 180.0);
        theme::draw_logo_image(cx, emblem_top, emblem_h);
        let logo_px = (w / 90.0).clamp(6.0, 10.0);
        let logo_top = emblem_top + emblem_h + 8.0;
        theme::draw_logo("NEW DAWN", cx, logo_top, logo_px);
        let sub_y = logo_top + logo_px * 8.0 + 30.0;
        ui.centered("L A U N C H E R", cx, sub_y, 22, theme::GOLD);

        let panel_w = 440.0f32.min(w - 80.0);
        let px = cx - panel_w / 2.0;
        let mut y = sub_y + 26.0;
        let main_h = if update_row { 386.0 } else { 330.0 };
        theme::draw_panel(px - 24.0, y - 6.0, panel_w + 48.0, if screen == Screen::Main { main_h } else { 372.0 });
        y += 8.0;

        match screen {
            Screen::Main => {
                // ---- 1) Kullanici adi ----
                ui.label("Kullanıcı Adı", px, y + 16.0);
                y += 24.0;
                let name_rect = Rect::new(px, y, panel_w, 44.0);
                if ui.clicked && !dropdown_open {
                    name_focused = ui.hover(name_rect);
                }
                ui.field_box(name_rect, name_focused);
                let shown = if config.username.is_empty() && !name_focused {
                    "Bir isim yaz..."
                } else {
                    config.username.as_str()
                };
                let text_color = if config.username.is_empty() {
                    GRAY
                } else {
                    WHITE
                };
                ui.text(shown, name_rect.x + 12.0, name_rect.y + 30.0, 24, text_color);
                if name_focused && (now * 2.0) as i64 % 2 == 0 {
                    let tw = ui.width(&config.username, 24);
                    draw_rectangle(name_rect.x + 14.0 + tw, name_rect.y + 10.0, 2.0, 24.0, WHITE);
                }
                if name_focused {
                    while let Some(c) = get_char_pressed() {
                        if is_name_char(c) && config.username.chars().count() < 16
                        {
                            config.username.push(c);
                        }
                    }
                    if is_key_down(KeyCode::Backspace) {
                        if is_key_pressed(KeyCode::Backspace) {
                            config.username.pop();
                            backspace_timer = 0.4;
                        } else {
                            backspace_timer -= get_frame_time();
                            if backspace_timer <= 0.0 {
                                config.username.pop();
                                backspace_timer = 0.05;
                            }
                        }
                    }
                } else {
                    while get_char_pressed().is_some() {}
                }
                y += 60.0;

                // ---- 2) Surum secimi ----
                ui.label("Sürüm", px, y + 16.0);
                y += 24.0;
                let ver_rect = Rect::new(px, y, panel_w, 44.0);
                ui.field_box(ver_rect, dropdown_open);
                let ver_label = versions
                    .get(selected_version)
                    .map(|v| format!("New Dawn {}", theme::version_label(&v.id)))
                    .unwrap_or_else(|| "Sürüm bulunamadı (versions klasörü boş)".to_string());
                ui.text(&ver_label, ver_rect.x + 12.0, ver_rect.y + 30.0, 22, WHITE);
                let (ax, ay) = (ver_rect.x + ver_rect.w - 24.0, ver_rect.y + 22.0);
                if dropdown_open {
                    draw_triangle(vec2(ax - 7.0, ay + 4.0), vec2(ax + 7.0, ay + 4.0), vec2(ax, ay - 4.0), LIGHTGRAY);
                } else {
                    draw_triangle(vec2(ax - 7.0, ay - 4.0), vec2(ax + 7.0, ay - 4.0), vec2(ax, ay + 4.0), LIGHTGRAY);
                }
                let dropdown_y = y + 46.0;
                y += 64.0;

                // ---- Guncelleme (GitHub'da yeni surum varsa) ----
                if update_row {
                    let r = Rect::new(px, y, panel_w, 44.0);
                    match &upd {
                        update::State::Available { id, game, launcher } => {
                            let label = if game.is_some() {
                                format!("Güncelleme var: New Dawn {}  -  İNDİR", theme::version_label(id))
                            } else {
                                "Launcher güncellemesi var  -  İNDİR".to_string()
                            };
                            if ui.button(&label, r, true, !dropdown_open && launched_at.is_none()) {
                                update::download(&root, id.clone(), game.clone(), launcher.clone(), update_state.clone());
                            }
                        }
                        update::State::Downloading { label, part, size } => {
                            let got = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
                            let f = if *size > 0 { (got as f32 / *size as f32).clamp(0.0, 1.0) } else { 0.0 };
                            ui.field_box(r, false);
                            draw_rectangle(r.x + 4.0, r.y + 4.0, (r.w - 8.0) * f, r.h - 8.0, Color::new(0.93, 0.50, 0.18, 0.85));
                            let text = if label.is_empty() { "İndirme başlıyor...".to_string() } else { format!("{}  %{}", label, (f * 100.0) as u32) };
                            ui.centered(&text, r.x + r.w / 2.0, r.y + 29.0, 20, WHITE);
                        }
                        _ => {}
                    }
                    y += 56.0;
                }

                // ---- 3) Oyna ----
                let play_rect = Rect::new(px, y, panel_w, 64.0);
                let downloading = matches!(upd, update::State::Downloading { .. });
                let can_play = !versions.is_empty() && launched_at.is_none() && !downloading;
                let mut play = false;
                if !dropdown_open {
                    play = ui.button("OYNA", play_rect, true, can_play);
                } else {
                    ui.button("OYNA", play_rect, true, false);
                }
                if can_play && !dropdown_open && pending_delete.is_none() && is_key_pressed(KeyCode::Enter) {
                    play = true;
                }
                y += 80.0;

                // ---- 4) Oyun dizini / 5) Ayarlar ----
                let half = (panel_w - 12.0) / 2.0;
                let dir_rect = Rect::new(px, y, half, 46.0);
                let set_rect = Rect::new(px + half + 12.0, y, half, 46.0);
                let open_dir = ui.button("Oyun Dizini Klasörü", dir_rect, false, !dropdown_open);
                let open_settings = ui.button("Ayarlar", set_rect, false, !dropdown_open);
                y += 62.0;

                // Acilir surum listesi (en ustte cizilir)
                if dropdown_open {
                    let item_h = 36.0;
                    let list_h = item_h * versions.len().max(1) as f32;
                    draw_rectangle(px, dropdown_y, panel_w, list_h, Color::new(0.17, 0.11, 0.12, 0.98));
                    draw_rectangle_lines(px, dropdown_y, panel_w, list_h, 2.0, theme::MAROON);
                    let mut picked = None;
                    let busy = matches!(upd, update::State::Downloading { .. });
                    for (i, v) in versions.iter().enumerate() {
                        let r = Rect::new(px, dropdown_y + i as f32 * item_h, panel_w, item_h);
                        // Sagdaki "Sil" dugmesi (satirin secilmesinden once bakilir)
                        let del = Rect::new(r.x + r.w - 58.0, r.y + 4.0, 52.0, item_h - 8.0);
                        let on_del = ui.hover(del);
                        if ui.hover(r) && !on_del {
                            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.93, 0.50, 0.18, 0.6));
                            if ui.clicked {
                                picked = Some(i);
                            }
                        } else if i == selected_version {
                            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1.0, 1.0, 1.0, 0.08));
                        }
                        let tag = if i == 0 { "  (en yeni)" } else { "" };
                        ui.text(&format!("New Dawn {}{}", theme::version_label(&v.id), tag), r.x + 12.0, r.y + 25.0, 20, WHITE);
                        if ui.hover(r) || on_del {
                            if ui.button("Sil", del, false, !busy) {
                                pending_delete = Some(i);
                            }
                        }
                    }
                    if versions.is_empty() {
                        ui.text("versions/<sürüm>/NewDawn.exe bulunamadı", px + 12.0, dropdown_y + 25.0, 18, GRAY);
                    }
                    if let Some(i) = picked {
                        selected_version = i;
                        config.version = versions[i].id.clone();
                        config.save(&root);
                    }
                    if ui.clicked {
                        dropdown_open = false;
                        ui.clicked = false;
                    }
                } else if ui.clicked && ui.hover(ver_rect) {
                    versions = scan_versions(&root);
                    selected_version = selected_version.min(versions.len().saturating_sub(1));
                    dropdown_open = true;
                }

                if play {
                    match validate_username(&config.username) {
                        Err(e) => {
                            message = Some((e, true, now));
                            name_focused = true;
                        }
                        Ok(()) => {
                            let v = &versions[selected_version];
                            config.version = v.id.clone();
                            config.save(&root);
                            let mut cmd = Command::new(&v.exe);
                            cmd.current_dir(&root)
                                .arg("--gamedir")
                                .arg(&root)
                                .arg("--username")
                                .arg(&config.username)
                                .arg("--width")
                                .arg(config.resolution.0.to_string())
                                .arg("--height")
                                .arg(config.resolution.1.to_string())
                                .arg("--ram")
                                .arg(config.ram_mb.to_string());
                            if config.fullscreen {
                                cmd.arg("--fullscreen");
                            }
                            match cmd.spawn() {
                                Ok(_) => {
                                    message = Some((format!("New Dawn {} başlatılıyor...", theme::version_label(&v.id)), false, now));
                                    launched_at = Some(now);
                                }
                                Err(e) => {
                                    message = Some((format!("Oyun başlatılamadı: {}", e), true, now));
                                }
                            }
                        }
                    }
                }
                if open_dir {
                    if let Err(e) = Command::new("explorer").arg(&root).spawn() {
                        message = Some((format!("Klasör açılamadı: {}", e), true, now));
                    }
                }
                if open_settings {
                    screen = Screen::Settings;
                    name_focused = false;
                }

                // ---- Surum silme onayi ----
                if let Some(i) = pending_delete {
                    match versions.get(i) {
                        None => pending_delete = None,
                        Some(v) => {
                            draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
                            let (mw, mh) = (panel_w + 48.0, 170.0);
                            let (mx, my) = (cx - mw / 2.0, h / 2.0 - mh / 2.0);
                            theme::draw_panel(mx, my, mw, mh);
                            let modal = Ui { mouse, clicked: modal_click };
                            modal.centered(&format!("New Dawn {} silinsin mi?", theme::version_label(&v.id)), cx, my + 44.0, 24, WHITE);
                            modal.centered("Dünyalar ve ayarlar silinmez.", cx, my + 74.0, 18, Color::new(1.0, 0.92, 0.80, 0.9));
                            let bw = (mw - 72.0) / 2.0;
                            let yes = modal.button("Sil", Rect::new(mx + 24.0, my + mh - 70.0, bw, 48.0), true, true);
                            let no = modal.button("Vazgeç", Rect::new(mx + 48.0 + bw, my + mh - 70.0, bw, 48.0), false, true)
                                || is_key_pressed(KeyCode::Escape);
                            if yes {
                                let id = v.id.clone();
                                match delete_version(v) {
                                    Ok(kept) => {
                                        let note = if kept { " (klasördeki dosyalar korundu)" } else { "" };
                                        message = Some((format!("New Dawn {} silindi{}", theme::version_label(&id), note), false, now));
                                        let current = versions.get(selected_version).map(|v| v.id.clone());
                                        versions = scan_versions(&root);
                                        selected_version = current
                                            .and_then(|c| versions.iter().position(|v| v.id == c))
                                            .unwrap_or(0);
                                        config.version = versions.get(selected_version).map(|v| v.id.clone()).unwrap_or_default();
                                        config.save(&root);
                                        // Silinen surum GitHub'daki son surumse tekrar "Indir" cikar
                                        if !matches!(upd, update::State::Downloading { .. }) {
                                            update::check(versions.iter().map(|v| v.id.clone()).collect(), update_state.clone());
                                        }
                                    }
                                    Err(e) => message = Some((e, true, now)),
                                }
                                pending_delete = None;
                            } else if no {
                                pending_delete = None;
                            }
                        }
                    }
                }
            }

            Screen::Settings => {
                while get_char_pressed().is_some() {}
                ui.centered("AYARLAR", cx, y + 22.0, 30, WHITE);
                y += 48.0;

                // ---- RAM ----
                ui.label("RAM Miktarı", px, y + 16.0);
                let ram_text = if config.ram_mb >= 1024 && config.ram_mb % 1024 == 0 {
                    format!("{} GB", config.ram_mb / 1024)
                } else {
                    format!("{} MB", config.ram_mb)
                };
                let rw = ui.width(&ram_text, 20);
                ui.text(&ram_text, px + panel_w - rw, y + 16.0, 20, Color::new(1.0, 0.8, 0.55, 1.0));
                y += 32.0;
                let track = Rect::new(px, y, panel_w, 10.0);
                let hit = Rect::new(px - 8.0, y - 12.0, panel_w + 16.0, 34.0);
                if ui.clicked && ui.hover(hit) {
                    dragging_ram = true;
                }
                if !is_mouse_button_down(MouseButton::Left) {
                    dragging_ram = false;
                }
                let span = (max_ram.saturating_sub(MIN_RAM_MB)).max(1) as f32;
                if dragging_ram {
                    let f = ((mouse.x - track.x) / track.w).clamp(0.0, 1.0);
                    let raw = MIN_RAM_MB as f32 + f * span;
                    config.ram_mb = (((raw / RAM_STEP_MB as f32).round() as u32) * RAM_STEP_MB)
                        .clamp(MIN_RAM_MB, max_ram.max(MIN_RAM_MB));
                }
                let f = (config.ram_mb - MIN_RAM_MB) as f32 / span;
                draw_rectangle(track.x, track.y, track.w, track.h, theme::MAROON);
                draw_rectangle(track.x, track.y, track.w * f, track.h, Color::new(0.93, 0.50, 0.18, 1.0));
                draw_circle(track.x + track.w * f, track.y + 5.0, 11.0, WHITE);
                y += 28.0;
                ui.text(
                    &format!("Sistem: {} MB  -  Az RAM = daha kısa yükleme mesafesi", total_ram),
                    px,
                    y + 12.0,
                    15,
                    Color::new(0.8, 0.8, 0.85, 0.9),
                );
                y += 40.0;

                // ---- Cozunurluk ----
                ui.label("Çözünürlük", px, y + 16.0);
                y += 26.0;
                let res_idx = resolutions
                    .iter()
                    .position(|&r| r == config.resolution)
                    .unwrap_or(0);
                let arrow = 46.0;
                let left = Rect::new(px, y, arrow, 44.0);
                let right = Rect::new(px + panel_w - arrow, y, arrow, 44.0);
                let mid = Rect::new(px + arrow + 8.0, y, panel_w - 2.0 * (arrow + 8.0), 44.0);
                ui.field_box(mid, false);
                let res_label = format!("{} x {}", config.resolution.0, config.resolution.1);
                ui.centered(&res_label, mid.x + mid.w / 2.0, mid.y + 30.0, 22, if config.fullscreen { GRAY } else { WHITE });
                if ui.button("<", left, false, res_idx > 0) {
                    config.resolution = resolutions[res_idx - 1];
                }
                if ui.button(">", right, false, res_idx + 1 < resolutions.len()) {
                    config.resolution = resolutions[res_idx + 1];
                }
                y += 56.0;

                // ---- Tam ekran ----
                let check = Rect::new(px, y, 26.0, 26.0);
                let check_hit = Rect::new(px, y, panel_w, 26.0);
                ui.field_box(check, false);
                if config.fullscreen {
                    draw_rectangle(check.x + 6.0, check.y + 6.0, 14.0, 14.0, Color::new(0.98, 0.62, 0.25, 1.0));
                }
                ui.text("Tam ekran başlat", px + 38.0, y + 20.0, 20, WHITE);
                if ui.clicked && ui.hover(check_hit) {
                    config.fullscreen = !config.fullscreen;
                }
                y += 48.0;

                let back = Rect::new(px, y, panel_w, 50.0);
                if ui.button("Kaydet ve Geri Dön", back, false, true) || is_key_pressed(KeyCode::Escape) {
                    config.save(&root);
                    screen = Screen::Main;
                    message = Some(("Ayarlar kaydedildi".into(), false, now));
                }
                y += 66.0;
            }
        }

        // Bilgi / hata mesaji
        if let Some((text, error, at)) = &message {
            if now - at < 4.0 {
                let color = if *error {
                    Color::new(1.0, 0.45, 0.4, 1.0)
                } else {
                    Color::new(0.6, 1.0, 0.6, 1.0)
                };
                ui.centered(text, cx, y + 10.0, 20, color);
            }
        }

        // Guncelleme durumu (sag altta, launcher surumunun ustunde)
        let (status, scolor) = match &upd {
            update::State::Checking => ("Güncellemeler denetleniyor...".to_string(), Color::new(1.0, 1.0, 1.0, 0.6)),
            update::State::UpToDate => ("Oyun güncel".to_string(), Color::new(0.6, 1.0, 0.6, 0.7)),
            update::State::Failed(e) => (e.clone(), Color::new(1.0, 0.55, 0.5, 0.85)),
            _ => (String::new(), WHITE),
        };
        if !status.is_empty() {
            let sw = ui.width(&status, 14);
            ui.text(&status, w - sw - 12.0, h - 32.0, 14, scolor);
        }
        let lv = format!("Launcher v{}", LAUNCHER_VERSION.strip_suffix(".0").unwrap_or(LAUNCHER_VERSION));
        let lw = ui.width(&lv, 14);
        ui.text(&lv, w - lw - 12.0, h - 12.0, 14, Color::new(1.0, 1.0, 1.0, 0.6));

        // Oyun basladiysa launcher kisa sure sonra kapanir
        if let Some(at) = launched_at {
            if now - at > 1.2 {
                break;
            }
        }

        next_frame().await;
    }
}
