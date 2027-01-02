//! GitHub Releases'tan yeni surum denetimi ve indirme.
//!
//! Her surum bir GitHub Release'tir: etiket = surum klasoru adi (orn.
//! "0.4.6-pre-alpha"), eki = NewDawn.exe. En son Release yerelde
//! `versions/<etiket>/NewDawn.exe` olarak yoksa launcher "Indir" sunar.
//!
//! Ag islemleri Windows'la gelen curl.exe ile yapilir (ek bagimlilik yok).
//! Repo herkese acik; GITHUB_TOKEN ortam degiskeni ya da `gh auth token`
//! (GitHub CLI girisi) varsa o da kullanilir (daha yuksek istek siniri).
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

pub const REPO: &str = "Herbuuk09/NewDawnGame";
const ASSET: &str = "NewDawn.exe";
/// Release'teki canli modelleri (oyuncu, inek, koyun...): oyun klasorunun
/// assets/models/ klasorune acilir, sadece eksik dosyalar yazilir. Adi eskiden
/// models.zip idi; 0.5.0'a kadarki launcher'lar onu acamayip guncellemeyi
/// yarida birakir. Bu adi tanimazlar ve dogrudan yeni launcher'a gecerler.
const MODELS_ASSET: &str = "modeller.zip";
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
            Some(Release { id, game: find_asset(r, ASSET)? })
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
    let game = if installed.contains(&id) {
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
    if game.is_none() && launcher.is_none() {
        State::UpToDate
    } else {
        State::Available { id, game, launcher }
    }
}

fn latest(root: &Path, installed: &[String]) -> State {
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
        Ok(o) => {
            // Inmezse oyun yine acilir, sonraki denetimde yeniden denenir
            let _ = fill_models(root, &o.stdout, token.as_deref());
            parse(&o.stdout, installed, super::LAUNCHER_VERSION)
        }
    }
}

/// Arka planda denetler; sonuc `state`e yazilir
pub fn check(root: &Path, installed: Vec<String>, state: Shared) {
    *state.lock().unwrap() = State::Checking;
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let s = latest(&root, &installed);
        // Bu sirada listeden bir indirme baslatildiysa onun durumu kalir
        let mut now = state.lock().unwrap();
        if *now == State::Checking {
            *now = s;
        }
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

/// Son surumun modellerini yazar; her surum icin bir kez (`versions/.models`)
fn fill_models(root: &Path, release: &[u8], token: Option<&str>) -> Result<(), String> {
    let v: serde_json::Value = serde_json::from_slice(release).map_err(|e| e.to_string())?;
    let (Some(id), Some(asset)) = (v["tag_name"].as_str(), find_asset(&v, MODELS_ASSET)) else {
        return Ok(());
    };
    let dir = root.join("versions");
    let done = dir.join(".models");
    if std::fs::read_to_string(&done).is_ok_and(|last| last == id) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join(MODELS_ASSET);
    fetch(token, &asset, &zip)?;
    install_models(root, &zip)?;
    std::fs::write(&done, id).map_err(|e| e.to_string())
}

/// Indirilen zip'i assets/models/ klasorune acar: sadece eksik .bbmodel
/// dosyalari yazilir (silinen model yeni surumle geri gelir, degistirilen
/// ezilmez). Expand-Archive .zip'ten baska uzantiyi acmaz.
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
            let Some(a) = &launcher else {
                return Ok((got_game, false));
            };
            let replaced = (|| {
                let exe = std::env::current_exe().map_err(|e| format!("Launcher bulunamadı: {e}"))?;
                let part = exe.with_file_name("NewDawnLauncher.exe.part");
                set(State::Downloading { id: id.clone(), label: "Launcher güncelleniyor...".into(), part: part.clone(), size: a.size });
                fetch(token.as_deref(), a, &part)?;
                replace_launcher(&exe, &part)
            })();
            match replaced {
                // Oyun indiyse kullanilir; launcher sonraki denetimde yine sunulur
                Err(e) if !got_game => Err(e),
                r => Ok((got_game, r.is_ok())),
            }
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
        let zip = root.join(MODELS_ASSET);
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
        assert_eq!(s, State::Available { id: "0.4.8".into(), game: None, launcher: Some(Asset { url: "l3".into(), size: 3 }) });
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
