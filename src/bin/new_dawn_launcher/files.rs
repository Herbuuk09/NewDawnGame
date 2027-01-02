//! Launcher'in dosyalari: yuklu surumler, `launcher.txt` ve hesaplar.
//!
//! Hesap, bu bilgisayarda oynayan bir addir: oyun oyunculari adlariyla ayirir
//! (`--username`), ortada bir hesap sunucusu yoktur. Bu yuzden parola sorulmaz.

use crate::update;
use std::path::{Path, PathBuf};

pub fn root_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

pub struct Version {
    pub id: String,
    pub exe: PathBuf,
}

/// versions/<surum>/ klasorlerini tarar; yeni surum en ustte.
pub fn scan_versions(root: &Path) -> Vec<Version> {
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
pub fn delete_version(v: &Version) -> Result<bool, String> {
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

pub struct Config {
    /// Secili hesap (bos: henuz hesap yok)
    pub username: String,
    pub accounts: Vec<String>,
    pub version: String,
    pub ram_mb: u32,
    pub resolution: (u32, u32),
    pub fullscreen: bool,
}

impl Config {
    fn path(root: &Path) -> PathBuf {
        root.join("launcher.txt")
    }

    pub fn load(root: &Path) -> Config {
        let mut c = Config {
            username: String::new(),
            accounts: Vec::new(),
            version: String::new(),
            ram_mb: 2048,
            resolution: (1280, 720),
            fullscreen: false,
        };
        let text = std::fs::read_to_string(Config::path(root)).unwrap_or_default();
        let mut knows_accounts = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "username" => c.username = v.chars().take(16).collect(),
                "accounts" => {
                    knows_accounts = true;
                    for name in v.split(',').filter(|n| validate_username(n).is_ok()) {
                        if c.find(name).is_none() {
                            c.accounts.push(name.to_string());
                        }
                    }
                }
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
        // Launcher ilk kez aciliyorsa oyundaki ismi al; silinen son hesap geri gelmesin
        if c.username.is_empty() && !knows_accounts {
            if let Ok(t) = std::fs::read_to_string(root.join("ayarlar.txt")) {
                if let Some(name) = t.lines().find_map(|l| l.strip_prefix("player_name=")) {
                    c.username = name.trim().chars().take(16).collect();
                }
            }
        }
        // Hesaplar gelmeden onceki tek isim de bir hesaptir
        if !c.username.is_empty() && c.find(&c.username).is_none() {
            c.accounts.insert(0, c.username.clone());
        }
        c
    }

    pub fn save(&self, root: &Path) {
        let text = format!(
            "username={}\naccounts={}\nversion={}\nram_mb={}\nresolution={}x{}\nfullscreen={}\n",
            self.username,
            self.accounts.join(","),
            self.version,
            self.ram_mb,
            self.resolution.0,
            self.resolution.1,
            self.fullscreen as u8
        );
        let _ = std::fs::write(Config::path(root), text);
    }

    /// Hesabin sirasi; oyun gibi (saves::player_key) buyuk kucuk harf ayirmaz
    fn find(&self, name: &str) -> Option<usize> {
        self.accounts.iter().position(|a| a.to_lowercase() == name.to_lowercase())
    }

    pub fn is_active(&self, i: usize) -> bool {
        self.find(&self.username) == Some(i)
    }

    /// Yeni hesap acar ve ona gecer
    pub fn sign_up(&mut self, name: &str) -> Result<(), String> {
        validate_username(name)?;
        if self.find(name).is_some() {
            return Err("Bu hesap zaten var".into());
        }
        self.accounts.push(name.to_string());
        self.username = name.to_string();
        Ok(())
    }

    pub fn sign_in(&mut self, i: usize) {
        if let Some(name) = self.accounts.get(i) {
            self.username = name.clone();
        }
    }

    /// Hesabi listeden cikarir (dunyalardaki kaydi durur); secili olan buysa
    /// ilk hesaba gecilir
    pub fn remove_account(&mut self, i: usize) {
        if i >= self.accounts.len() {
            return;
        }
        let active = self.is_active(i);
        self.accounts.remove(i);
        if active {
            self.username = self.accounts.first().cloned().unwrap_or_default();
        }
    }
}

pub fn validate_username(name: &str) -> Result<(), String> {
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
pub fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || "çğıöşüÇĞİÖŞÜ".contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_versions_sort_by_number_with_prototypes_last() {
        let mut ids = vec!["0.3.0", "0.4.6-pre-alpha", "0.1.0-pre-alpha", "0.4.0", "0.5.0-pre-alpha", "0.4.10-pre-alpha"];
        ids.sort_by(|a, b| version_order(a, b));
        assert_eq!(ids, ["0.5.0-pre-alpha", "0.4.10-pre-alpha", "0.4.6-pre-alpha", "0.1.0-pre-alpha", "0.4.0", "0.3.0"]);
    }

    fn temp(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nd_launcher_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(Config::path(&dir), text).unwrap();
        dir
    }

    /// Eski launcher.txt'deki tek isim ilk hesap olur; ayarlar yerinde kalir
    #[test]
    fn the_old_single_name_becomes_an_account() {
        let dir = temp("eski", "username=Ayşe\nversion=0.33.0-pre-alpha\nram_mb=4096\nresolution=1600x900\nfullscreen=1\n");
        let mut c = Config::load(&dir);
        assert_eq!((c.username.as_str(), c.accounts.as_slice()), ("Ayşe", ["Ayşe".to_string()].as_slice()));
        assert_eq!((c.ram_mb, c.resolution, c.fullscreen), (4096, (1600, 900), true));
        c.sign_up("Mehmet").unwrap();
        c.save(&dir);
        let c = Config::load(&dir);
        assert_eq!((c.username.as_str(), c.accounts.join(" ")), ("Mehmet", "Ayşe Mehmet".to_string()));
        assert_eq!(c.version, "0.33.0-pre-alpha");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn accounts_are_unique_and_removing_the_active_one_picks_another() {
        let dir = temp("hesap", "accounts=Ali,ali,x,Veli,a b c\nusername=veli\n");
        let mut c = Config::load(&dir);
        assert_eq!(c.accounts, ["Ali", "Veli"], "ayni ad ve gecersiz ad alinmaz");
        assert!(c.is_active(1));
        assert!(c.sign_up("ALI").is_err() && c.sign_up("ab").is_err() && c.sign_up("a,bc").is_err());
        c.remove_account(1);
        assert_eq!(c.username, "Ali");
        c.remove_account(5);
        c.remove_account(0);
        assert!(c.username.is_empty() && c.accounts.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Oyundaki isim yalnizca ilk acilista alinir: silinen son hesap geri gelmez
    #[test]
    fn the_games_name_is_imported_only_once() {
        let dir = temp("ilk", "ram_mb=4096\n");
        std::fs::write(dir.join("ayarlar.txt"), "player_name=Ali\n").unwrap();
        let mut c = Config::load(&dir);
        assert_eq!(c.username, "Ali");
        c.remove_account(0);
        c.save(&dir);
        let c = Config::load(&dir);
        assert!(c.username.is_empty() && c.accounts.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
