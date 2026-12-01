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
// Oyunla ortak yazi kutusu (imlec, secim, pano, sag tik menusu)
#[path = "../ui/text_input.rs"]
mod text_input;

use text_input::{TextInput, TextStyle};

use macroquad::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Launcher'in kendi surumu (oyun surumunden ayri). Launcher degisince
/// yukseltilir; Release'e NewDawnLauncher-v<surum>.exe olarak yuklenir.
const LAUNCHER_VERSION: &str = "0.4.2";

#[cfg(test)]
mod order_tests {
    #[test]
    fn installed_versions_sort_by_number_with_prototypes_last() {
        let mut ids = vec!["0.3.0", "0.4.6-pre-alpha", "0.1.0-pre-alpha", "0.4.0", "0.5.0-pre-alpha", "0.4.10-pre-alpha"];
        ids.sort_by(|a, b| super::version_order(a, b));
        assert_eq!(ids, ["0.5.0-pre-alpha", "0.4.10-pre-alpha", "0.4.6-pre-alpha", "0.1.0-pre-alpha", "0.4.0", "0.3.0"]);
    }
}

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
    /// Release'teki canli modelleri (oyuncu, inek, koyun...): oyun klasorunun
    /// assets/models/ klasorune acilir, sadece eksik dosyalar yazilir
    const MODELS_ASSET: &str = "models.zip";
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
        Available { id: String, game: Option<Asset>, launcher: Option<Asset>, models: Option<Asset> },
        Downloading { id: String, label: String, part: PathBuf, size: u64 },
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

    /// Release'in `name` adli eki
    fn find_asset(release: &serde_json::Value, name: &str) -> Option<Asset> {
        release["assets"].as_array()?.iter().find_map(|a| {
            let n = a["name"].as_str()?;
            let url = a["url"].as_str().filter(|u| !u.is_empty())?;
            n.eq_ignore_ascii_case(name).then(|| Asset { url: url.to_string(), size: a["size"].as_u64().unwrap_or(0) })
        })
    }

    /// GitHub'daki indirilebilir bir oyun surumu
    #[derive(Clone, PartialEq, Debug)]
    pub struct Release {
        pub id: String,
        pub game: Asset,
        pub models: Option<Asset>,
    }

    /// "Surum Indir" ekraninin listesi
    #[derive(Clone, PartialEq, Debug)]
    pub enum Remote {
        Loading,
        Ready(Vec<Release>),
        Failed(String),
    }

    /// GitHub "list releases" yanitini yorumlar: NewDawn.exe'si olan
    /// surumler, numaraya gore yeniden eskiye
    pub fn parse_list(json: &[u8]) -> Result<Vec<Release>, String> {
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|_| "Sürüm listesi okunamadı".to_string())?;
        let mut out: Vec<Release> = v
            .as_array()
            .ok_or_else(|| "Sürüm listesi okunamadı".to_string())?
            .iter()
            .filter(|r| !r["draft"].as_bool().unwrap_or(false))
            .filter_map(|r| {
                let id = r["tag_name"].as_str()?.trim().trim_start_matches('v').to_string();
                if !valid_id(&id) {
                    return None;
                }
                Some(Release { id, game: find_asset(r, ASSET)?, models: find_asset(r, MODELS_ASSET) })
            })
            .collect();
        out.sort_by(|a, b| numeric(&b.id).cmp(&numeric(&a.id)).then(b.id.cmp(&a.id)));
        out.dedup_by(|a, b| a.id == b.id);
        Ok(out)
    }

    /// Surum listesini arka planda ceker
    pub fn load_list(state: Arc<Mutex<Remote>>) {
        *state.lock().unwrap() = Remote::Loading;
        std::thread::spawn(move || {
            let token = token();
            let out = curl(token.as_deref())
                .args(["-H", "Accept: application/vnd.github+json"])
                .arg(format!("https://api.github.com/repos/{REPO}/releases?per_page=100"))
                .stderr(Stdio::null())
                .output();
            let r = match out {
                Err(_) => Remote::Failed("curl.exe bulunamadı".into()),
                Ok(o) if !o.status.success() => Remote::Failed(if token.is_none() {
                    "Sürümlere ulaşılamadı (özel repo: GitHub girişi gerekli)".into()
                } else {
                    "Sürümlere ulaşılamadı (internet bağlantısı?)".into()
                }),
                Ok(o) => match parse_list(&o.stdout) {
                    Ok(list) => Remote::Ready(list),
                    Err(e) => Remote::Failed(e),
                },
            };
            *state.lock().unwrap() = r;
        });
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
        let game = if installed.iter().any(|i| *i == id) {
            None
        } else {
            match find_asset(&v, ASSET) {
                Some(a) => Some(a),
                None => return State::Failed(format!("{} sürümünde {} yok", id, ASSET)),
            }
        };
        // Launcher kendi surumunu tasir (NewDawnLauncher-v0.1.0.exe). En yenisi
        // secilir ve sadece calisandan yeniyse indirilir (gelistirirken yerel
        // launcher yeni olabilir: geri indirilmez).
        let launcher = v["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| {
                let ver = a["name"].as_str()?.strip_prefix(LAUNCHER_PREFIX)?.strip_suffix(".exe")?;
                let url = a["url"].as_str().filter(|u| !u.is_empty())?;
                Some((numeric(ver), Asset { url: url.to_string(), size: a["size"].as_u64().unwrap_or(0) }))
            })
            .filter(|(ver, _)| *ver > numeric(own))
            .max_by_key(|(ver, _)| *ver)
            .map(|(_, a)| a);
        let models = game.as_ref().and_then(|_| find_asset(&v, MODELS_ASSET));
        if game.is_none() && launcher.is_none() {
            State::UpToDate
        } else {
            State::Available { id, game, launcher, models }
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
    /// Indirilen models.zip'i assets/models/ klasorune acar: sadece eksik
    /// .bbmodel dosyalari yazilir (oyuncunun degistirdigi / sildigi modele
    /// dokunulmaz: silinen model yeni surumle geri gelir, degistirilen ezilmez).
    fn install_models(root: &Path, zip: &Path) -> Result<(), String> {
        let tmp = root.join("assets").join(".models_tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let ok = hidden(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command"]).arg(format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            zip.display().to_string().replace('\'', "''"),
            tmp.display().to_string().replace('\'', "''")
        )))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
        let dest = root.join("assets").join("models");
        let result = if ok {
            std::fs::create_dir_all(&dest).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
            // Modeller (kok) ve dokulari (textures/): sadece eksik dosyalar
            let copy_missing = |from: &Path, to: &Path, ext: &str| {
                for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
                    let path = e.path();
                    let ok = path.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case(ext));
                    if let (true, Some(name)) = (ok, path.file_name()) {
                        if !to.join(name).exists() && std::fs::create_dir_all(to).is_ok() {
                            let _ = std::fs::copy(&path, to.join(name));
                        }
                    }
                }
            };
            copy_missing(&tmp, &dest, "bbmodel");
            copy_missing(&tmp.join("textures"), &dest.join("textures"), "png");
            Ok(())
        } else {
            Err("Modeller açılamadı".to_string())
        };
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_file(zip);
        result
    }

    pub fn download(root: &Path, id: String, game: Option<Asset>, launcher: Option<Asset>, models: Option<Asset>, state: Shared) {
        if !valid_id(&id) {
            return;
        }
        let dir = root.join("versions").join(&id);
        let root = root.to_path_buf();
        let label = super::theme::version_label(&id);
        let set = |s: State| *state.lock().unwrap() = s;
        set(State::Downloading { id: id.clone(), label: String::new(), part: PathBuf::new(), size: 0 });
        let state = state.clone();
        std::thread::spawn(move || {
            let set = |s: State| *state.lock().unwrap() = s;
            let token = token();
            let result = (|| -> Result<(bool, bool), String> {
                let mut got_game = false;
                if let Some(a) = &game {
                    std::fs::create_dir_all(&dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
                    let part = dir.join("NewDawn.exe.part");
                    set(State::Downloading { id: id.clone(), label: format!("New Dawn {label} indiriliyor..."), part: part.clone(), size: a.size });
                    fetch(token.as_deref(), a, &part)?;
                    std::fs::rename(&part, dir.join(ASSET)).map_err(|e| format!("Dosya yerleştirilemedi: {e}"))?;
                    got_game = true;
                }
                // Canli modelleri (oyuncu, inek, koyun...): eksik olanlar
                if let Some(a) = &models {
                    let assets = root.join("assets");
                    std::fs::create_dir_all(&assets).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
                    let part = assets.join("models.zip.part");
                    set(State::Downloading { id: id.clone(), label: "Modeller indiriliyor...".into(), part: part.clone(), size: a.size });
                    fetch(token.as_deref(), a, &part)?;
                    install_models(&root, &part)?;
                }
                let mut restart = false;
                if let Some(a) = &launcher {
                    let exe = std::env::current_exe().map_err(|e| format!("Launcher bulunamadı: {e}"))?;
                    let part = exe.with_file_name("NewDawnLauncher.exe.part");
                    set(State::Downloading { id: id.clone(), label: "Launcher güncelleniyor...".into(), part: part.clone(), size: a.size });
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

        #[test]
        fn models_zip_fills_only_missing_files() {
            let root = std::env::temp_dir().join(format!("nd_launcher_models_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let src = root.join("src");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::write(src.join("cow.bbmodel"), "yeni inek").unwrap();
            std::fs::write(src.join("player.bbmodel"), "oyuncu").unwrap();
            std::fs::create_dir_all(src.join("textures")).unwrap();
            std::fs::write(src.join("textures").join("cow.png"), "doku").unwrap();
            let zip = root.join("m.zip");
            let made = Command::new("powershell")
                .args(["-NoProfile", "-Command"])
                .arg(format!("Compress-Archive -Path '{}' -DestinationPath '{}'", src.join("*").display(), zip.display()))
                .status()
                .unwrap();
            assert!(made.success());
            let dest = root.join("assets").join("models");
            std::fs::create_dir_all(&dest).unwrap();
            std::fs::write(dest.join("cow.bbmodel"), "duzenlenmis inek").unwrap();
            install_models(&root, &zip).unwrap();
            assert_eq!(std::fs::read_to_string(dest.join("cow.bbmodel")).unwrap(), "duzenlenmis inek", "var olana dokunulmaz");
            assert_eq!(std::fs::read_to_string(dest.join("player.bbmodel")).unwrap(), "oyuncu", "eksik yazilir");
            assert_eq!(std::fs::read_to_string(dest.join("textures").join("cow.png")).unwrap(), "doku", "doku da yazilir");
            assert!(!zip.exists() && !root.join("assets").join(".models_tmp").exists());
            let _ = std::fs::remove_dir_all(&root);
        }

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
            assert_eq!(s, State::Available { id: "0.4.7-pre-alpha".into(), game: game(), launcher: launcher(), models: None });
        }

        #[test]
        fn same_launcher_version_only_updates_game() {
            let s = parse(JSON.as_bytes(), &[], "0.2.0");
            assert_eq!(s, State::Available { id: "0.4.7-pre-alpha".into(), game: game(), launcher: None, models: None });
        }

        #[test]
        fn old_launcher_with_installed_game_updates_launcher_only() {
            let s = parse(JSON.as_bytes(), &["0.4.7-pre-alpha".into()], "0.1.0");
            assert_eq!(s, State::Available { id: "0.4.7-pre-alpha".into(), game: None, launcher: launcher(), models: None });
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
        fn release_list_sorted_newest_first_and_filtered() {
            let json = br#"[
                {"tag_name":"0.4.9-pre-alpha","draft":false,"assets":[{"name":"NewDawn.exe","url":"u9","size":9}]},
                {"tag_name":"0.4.10-pre-alpha","draft":false,"assets":[{"name":"NewDawn.exe","url":"u10","size":10}]},
                {"tag_name":"0.5.0-pre-alpha","draft":true,"assets":[{"name":"NewDawn.exe","url":"d","size":1}]},
                {"tag_name":"0.4.8-pre-alpha","draft":false,"assets":[{"name":"notes.txt","url":"n","size":1}]},
                {"tag_name":"../x","draft":false,"assets":[{"name":"NewDawn.exe","url":"e","size":1}]},
                {"tag_name":"0.1.0-pre-alpha","assets":[{"name":"NewDawn.exe","url":"u1","size":1}]}
            ]"#;
            let ids: Vec<String> = parse_list(json).unwrap().into_iter().map(|r| r.id).collect();
            assert_eq!(ids, ["0.4.10-pre-alpha", "0.4.9-pre-alpha", "0.1.0-pre-alpha"]);
            assert!(parse_list(b"{}").is_err());
        }

        #[test]
        fn newest_launcher_asset_is_picked() {
            let json = br#"{"tag_name":"0.4.8","assets":[
                {"name":"NewDawn.exe","url":"g","size":1},
                {"name":"NewDawnLauncher-v0.2.0.exe","url":"l2","size":2},
                {"name":"NewDawnLauncher-v0.3.0.exe","url":"l3","size":3}]}"#;
            let s = parse(json, &["0.4.8".into()], "0.1.0");
            assert_eq!(s, State::Available { id: "0.4.8".into(), game: None, launcher: Some(Asset { url: "l3".into(), size: 3 }), models: None });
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
    list.sort_by(|a, b| version_order(&a.id, &b.id));
    list
}

/// Surum numarasina gore yeniden eskiye. Ekli olmayan 0.x surumleri
/// ("0.3.0", "0.4.0") numaralar "0.1.0-pre-alpha" ile yeniden baslamadan
/// onceki prototiplerdir: en alta konur.
fn version_order(a: &str, b: &str) -> std::cmp::Ordering {
    let legacy = |v: &str| !v.contains('-') && update::numeric(v).0 == 0;
    legacy(a)
        .cmp(&legacy(b))
        .then(update::numeric(b).cmp(&update::numeric(a)))
        .then(b.cmp(a))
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
    /// GitHub'daki surumler: istenen surum secilip indirilir
    Download,
}

/// Surum Indir ekraninda ayni anda gorunen satir sayisi (fazlasi kaydirilir)
const DOWNLOAD_ROWS: usize = 6;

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
    let mut name_input = TextInput::new(16).with_filter(|c| is_name_char(c).then_some(c)).with_text(&config.username);
    let mut dragging_ram = false;
    let mut launched_at: Option<f64> = None;

    // Silme onayi bekleyen surum (versions listesindeki sira)
    let mut pending_delete: Option<usize> = None;
    let remote: std::sync::Arc<std::sync::Mutex<update::Remote>> =
        std::sync::Arc::new(std::sync::Mutex::new(update::Remote::Loading));
    let mut list_scroll = 0usize;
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
                message = Some((format!("New Dawn {} yüklendi ve seçildi!", theme::version_label(id)), false, now));
            }
            // Eski bir surum indirildiyse en son surum hala eksik olabilir: tekrar bak
            update::check(versions.iter().map(|v| v.id.clone()).collect(), update_state.clone());
            upd = update::State::Checking;
        }
        let update_row = matches!(upd, update::State::Available { .. } | update::State::Downloading { .. });
        let mouse: Vec2 = mouse_position().into();
        let mut ui = Ui {
            mouse,
            clicked: is_mouse_button_pressed(MouseButton::Left) && !text_input::blocks_mouse(mouse),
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
                ui.field_box(name_rect, name_focused && !dropdown_open);
                let mut style = TextStyle::game(24.0);
                style.baseline = Some(30.0);
                style.shadow = true;
                style.placeholder = GRAY;
                style.placeholder_size = 24.0;
                style.placeholder_focused = false;
                let name_click = ui.clicked && !dropdown_open;
                let name_mouse = if dropdown_open { vec2(-1.0e5, -1.0e5) } else { mouse };
                if name_input.ui(name_rect, &style, name_focused, "Bir isim yaz...", name_mouse, name_click) {
                    name_focused = true;
                }
                if name_focused {
                    let mut typed = Vec::new();
                    while let Some(c) = get_char_pressed() {
                        typed.push(c);
                    }
                    if name_input.handle_keys(&typed).changed {
                        config.username = name_input.text().to_string();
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
                        update::State::Available { id, game, launcher, models } => {
                            let label = if game.is_some() {
                                format!("New Dawn {} (en yeni)  -  İNDİR", theme::version_label(id))
                            } else {
                                "Launcher güncellemesi var  -  İNDİR".to_string()
                            };
                            if ui.button(&label, r, true, !dropdown_open && launched_at.is_none()) {
                                update::download(&root, id.clone(), game.clone(), launcher.clone(), models.clone(), update_state.clone());
                            }
                        }
                        update::State::Downloading { label, part, size, .. } => {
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
                    // Son satir: "Baska surum indir..."
                    let list_h = item_h * (versions.len().max(1) + 1) as f32;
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
                        ui.text(&format!("New Dawn {}", theme::version_label(&v.id)), r.x + 12.0, r.y + 25.0, 20, WHITE);
                        if ui.hover(r) || on_del {
                            if ui.button("Sil", del, false, !busy) {
                                pending_delete = Some(i);
                            }
                        }
                    }
                    if versions.is_empty() {
                        ui.text("Yüklü sürüm yok", px + 12.0, dropdown_y + 25.0, 18, GRAY);
                    }
                    let more = Rect::new(px, dropdown_y + versions.len().max(1) as f32 * item_h, panel_w, item_h);
                    draw_line(more.x + 6.0, more.y, more.x + more.w - 6.0, more.y, 1.0, Color::new(1.0, 1.0, 1.0, 0.15));
                    if ui.hover(more) {
                        draw_rectangle(more.x, more.y, more.w, more.h, Color::new(0.93, 0.50, 0.18, 0.6));
                        if ui.clicked {
                            screen = Screen::Download;
                            name_focused = false;
                            list_scroll = 0;
                            update::load_list(remote.clone());
                        }
                    }
                    ui.text("+ Başka sürüm indir...", more.x + 12.0, more.y + 25.0, 20, theme::GOLD);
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

            Screen::Download => {
                while get_char_pressed().is_some() {}
                ui.centered("SÜRÜM İNDİR", cx, y + 22.0, 30, WHITE);
                y += 48.0;
                let row_h = 40.0;
                let list_rect = Rect::new(px, y, panel_w, row_h * DOWNLOAD_ROWS as f32);
                let list = remote.lock().unwrap().clone();
                match &list {
                    update::Remote::Loading => {
                        ui.centered("Sürümler yükleniyor...", cx, y + 60.0, 20, GRAY);
                    }
                    update::Remote::Failed(e) => {
                        ui.centered(e, cx, y + 60.0, 18, Color::new(1.0, 0.55, 0.5, 1.0));
                        if ui.button("Tekrar Dene", Rect::new(cx - 90.0, y + 90.0, 180.0, 44.0), false, true) {
                            update::load_list(remote.clone());
                        }
                    }
                    update::Remote::Ready(releases) if releases.is_empty() => {
                        ui.centered("GitHub'da sürüm yok", cx, y + 60.0, 20, GRAY);
                    }
                    update::Remote::Ready(releases) => {
                        // Fare tekerlegiyle kaydirma
                        let max_scroll = releases.len().saturating_sub(DOWNLOAD_ROWS);
                        let wheel = mouse_wheel().1;
                        if ui.hover(list_rect) && wheel != 0.0 {
                            list_scroll = if wheel > 0.0 { list_scroll.saturating_sub(1) } else { (list_scroll + 1).min(max_scroll) };
                        }
                        list_scroll = list_scroll.min(max_scroll);
                        let busy = match &upd {
                            update::State::Downloading { id, part, size, .. } => Some((id.clone(), part.clone(), *size)),
                            _ => None,
                        };
                        draw_rectangle(list_rect.x, list_rect.y, list_rect.w, list_rect.h, Color::new(0.0, 0.0, 0.0, 0.25));
                        for (row, rel) in releases.iter().skip(list_scroll).take(DOWNLOAD_ROWS).enumerate() {
                            let r = Rect::new(px, y + row as f32 * row_h, panel_w, row_h);
                            if (list_scroll + row) % 2 == 1 {
                                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1.0, 1.0, 1.0, 0.04));
                            }
                            let latest = list_scroll + row == 0;
                            ui.text(&format!("New Dawn {}", theme::version_label(&rel.id)), r.x + 12.0, r.y + 27.0, 20, WHITE);
                            let btn = Rect::new(r.x + r.w - 96.0, r.y + 5.0, 90.0, row_h - 10.0);
                            let installed = versions.iter().any(|v| v.id == rel.id);
                            match &busy {
                                Some((id, part, size)) if *id == rel.id => {
                                    let got = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
                                    let pct = if *size > 0 { (got * 100 / *size).min(100) } else { 0 };
                                    let t = format!("%{}", pct);
                                    ui.text(&t, btn.x + btn.w - ui.width(&t, 20) - 8.0, r.y + 27.0, 20, theme::GOLD);
                                }
                                _ if installed => {
                                    let t = "Yüklü";
                                    ui.text(t, btn.x + btn.w - ui.width(t, 18) - 8.0, r.y + 26.0, 18, Color::new(0.6, 1.0, 0.6, 0.85));
                                }
                                _ => {
                                    if ui.button("İndir", btn, latest, busy.is_none()) {
                                        update::download(&root, rel.id.clone(), Some(rel.game.clone()), None, rel.models.clone(), update_state.clone());
                                    }
                                }
                            }
                        }
                        // Kaydirma gostergesi
                        if max_scroll > 0 {
                            let track_h = list_rect.h;
                            let thumb_h = track_h * DOWNLOAD_ROWS as f32 / releases.len() as f32;
                            let thumb_y = list_rect.y + (track_h - thumb_h) * list_scroll as f32 / max_scroll as f32;
                            draw_rectangle(list_rect.x + list_rect.w + 6.0, thumb_y, 4.0, thumb_h, Color::new(1.0, 1.0, 1.0, 0.4));
                        }
                    }
                }
                y += list_rect.h + 16.0;
                let back = Rect::new(px, y, panel_w, 50.0);
                if ui.button("Geri Dön", back, false, true) || is_key_pressed(KeyCode::Escape) {
                    screen = Screen::Main;
                }
                y += 66.0;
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

        // Yazi kutusunun sag tik menusu her seyin ustunde
        text_input::draw_overlay();
        next_frame().await;
    }
}
