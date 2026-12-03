//! New Dawn Kurulum sihirbazi (NewDawnKurulum.exe)
//!
//! Tek exe: oyunun dosyalari (launcher, oyunun kendisi, Default paket,
//! modeller, surum notlari) exe'nin SONUNA eklenmis pakettedir (bkz. `payload`).
//! Kurulum yonetici izni istemez: varsayilan yer %LOCALAPPDATA%\Programs\New Dawn.
//!
//! Kurulum:
//!   * dosyalar kurulum klasorune (launcher'in klasoru = oyun dizini);
//!   * istege bagli masaustu / Baslat menusu kisayolu;
//!   * Windows "Uygulamalar" listesine kayit (HKCU, kaldirma: Kaldir.exe).
//!
//! Kullanim:
//!   NewDawnKurulum.exe                          sihirbaz
//!   NewDawnKurulum.exe --paketle <klasor> <exe> kurulum exe'si uretir (yayin)
//!   Kaldir.exe --kaldir                         kaldirma sihirbazi
//!   --sessiz --hedef <klasor> [--kisayolsuz] [--kayitsiz]  arayuzsuz (test)
//!   --ekran <png> [--sayfa konum|kuruluyor|bitti]  sayfanin goruntusu (test)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../theme.rs"]
mod theme;
#[path = "../ui/text_input.rs"]
mod text_input;

use macroquad::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use text_input::{TextInput, TextStyle};

/// Kurulan oyunun surumu (kurulum exe'si oyunla ayni kaynaktan derlenir)
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Windows "Uygulamalar" kaydi (HKCU)
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NewDawn";
/// Kurulum klasorundeki kaldirici (kurulum exe'sinin paketsiz kopyasi)
const UNINSTALLER: &str = "Kaldir.exe";
const LAUNCHER: &str = "NewDawnLauncher.exe";

// ======================= PAKET =======================
/// Exe'nin sonuna eklenen dosyalar. Bicim:
///   [dosyalar: u16 yol uzunlugu, yol (UTF-8, '/' ayrac), u64 boy, veri]...
///   [u64 paketin basladigi yer][u32 dosya sayisi][8 bayt MAGIC]
mod payload {
    use std::path::{Path, PathBuf};

    const MAGIC: &[u8; 8] = b"NDKURUL1";
    const TRAILER: usize = 8 + 4 + 8;

    pub struct File {
        /// Kurulum klasorune gore yol ('/' ile)
        pub path: String,
        pub data: Vec<u8>,
    }

    pub struct Payload {
        pub files: Vec<File>,
        /// Exe'nin paketten onceki kismi (kaldirici olarak kopyalanir)
        pub exe_len: usize,
    }

    impl Payload {
        pub fn total_bytes(&self) -> u64 {
            self.files.iter().map(|f| f.data.len() as u64).sum()
        }
    }

    /// Klasordeki butun dosyalar (goreli yol, '/' ile), sirali
    pub fn collect(dir: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d)? {
                let p = e?.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    let rel = p.strip_prefix(dir).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    out.push((rel, p));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// `exe` baytlarinin sonuna `files` eklenmis kurulum exe'si
    pub fn build(exe: &[u8], files: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut out = exe.to_vec();
        let start = out.len() as u64;
        for (path, data) in files {
            out.extend_from_slice(&(path.len() as u16).to_le_bytes());
            out.extend_from_slice(path.as_bytes());
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
            out.extend_from_slice(data);
        }
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&(files.len() as u32).to_le_bytes());
        out.extend_from_slice(MAGIC);
        out
    }

    /// Exe baytlarindan paket. Paket yoksa (gelistirme derlemesi, kaldirici)
    /// dosya listesi bos. Bozuk paket: None.
    pub fn parse(bytes: &[u8]) -> Option<Payload> {
        if bytes.len() < TRAILER || &bytes[bytes.len() - 8..] != MAGIC {
            return Some(Payload { files: Vec::new(), exe_len: bytes.len() });
        }
        let t = bytes.len() - TRAILER;
        let start = u64::from_le_bytes(bytes[t..t + 8].try_into().ok()?) as usize;
        let count = u32::from_le_bytes(bytes[t + 8..t + 12].try_into().ok()?) as usize;
        if start > t {
            return None;
        }
        let mut files = Vec::with_capacity(count.min(100_000));
        let mut i = start;
        for _ in 0..count {
            let n = u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?) as usize;
            i += 2;
            let path = std::str::from_utf8(bytes.get(i..i + n)?).ok()?.to_string();
            i += n;
            let len = u64::from_le_bytes(bytes.get(i..i + 8)?.try_into().ok()?) as usize;
            i += 8;
            let data = bytes.get(i..i.checked_add(len)?)?.to_vec();
            i += len;
            if !safe_rel(&path) {
                return None;
            }
            files.push(File { path, data });
        }
        (i == t).then_some(Payload { files, exe_len: start })
    }

    /// Goreli, klasorun disina cikmayan yol
    pub fn safe_rel(p: &str) -> bool {
        !p.is_empty()
            && !p.starts_with('/')
            && !p.contains(':')
            && !p.contains('\\')
            && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn payload_roundtrip_and_rejects_bad_paths() {
            let files = vec![
                ("NewDawnLauncher.exe".to_string(), vec![1, 2, 3]),
                ("ResourcePack/Default/pack.json".to_string(), b"{}".to_vec()),
                ("bos.txt".to_string(), Vec::new()),
            ];
            let exe = b"MZ...exe".to_vec();
            let built = build(&exe, &files);
            let p = parse(&built).unwrap();
            assert_eq!(p.exe_len, exe.len());
            assert_eq!(p.files.len(), 3);
            assert_eq!(p.files[1].path, "ResourcePack/Default/pack.json");
            assert_eq!(p.files[0].data, vec![1, 2, 3]);
            assert!(p.files[2].data.is_empty());
            // Paketsiz exe: bos liste
            let plain = parse(&exe).unwrap();
            assert!(plain.files.is_empty() && plain.exe_len == exe.len());
            // Bozuk: kesik paket
            assert!(parse(&[&built[..built.len() - 30], &built[built.len() - 20..]].concat()).is_none());
            for bad in ["../x", "a/../b", "/abs", "C:/x", "a\\b", "", "a//b"] {
                assert!(!safe_rel(bad), "{bad}");
                let b = build(&exe, &[(bad.to_string(), vec![0])]);
                assert!(parse(&b).is_none(), "{bad}");
            }
        }
    }
}

// ======================= WINDOWS =======================
mod win {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// Konsol penceresi acmadan calisan komut
    pub fn hidden(program: &str) -> Command {
        #[allow(unused_mut)]
        let mut cmd = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd
    }

    #[cfg(windows)]
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[cfg(windows)]
    mod ffi {
        pub const HKCU: isize = 0x8000_0001u32 as i32 as isize;
        pub const REG_SZ: u32 = 1;
        pub const REG_DWORD: u32 = 4;
        pub const RRF_RT_REG_SZ: u32 = 0x2;
        #[link(name = "advapi32")]
        extern "system" {
            pub fn RegSetKeyValueW(k: isize, sub: *const u16, name: *const u16, ty: u32, data: *const u8, len: u32) -> i32;
            pub fn RegGetValueW(
                k: isize,
                sub: *const u16,
                name: *const u16,
                flags: u32,
                ty: *mut u32,
                data: *mut u16,
                len: *mut u32,
            ) -> i32;
            pub fn RegDeleteTreeW(k: isize, sub: *const u16) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            pub fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        }
    }

    /// HKCU\<key> altina yazi degeri
    pub fn reg_set_str(key: &str, name: &str, value: &str) -> bool {
        #[cfg(windows)]
        unsafe {
            let v = wide(value);
            ffi::RegSetKeyValueW(
                ffi::HKCU,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                ffi::REG_SZ,
                v.as_ptr() as *const u8,
                (v.len() * 2) as u32,
            ) == 0
        }
        #[cfg(not(windows))]
        {
            let _ = (key, name, value);
            false
        }
    }

    pub fn reg_set_dword(key: &str, name: &str, value: u32) -> bool {
        #[cfg(windows)]
        unsafe {
            ffi::RegSetKeyValueW(
                ffi::HKCU,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                ffi::REG_DWORD,
                &value as *const u32 as *const u8,
                4,
            ) == 0
        }
        #[cfg(not(windows))]
        {
            let _ = (key, name, value);
            false
        }
    }

    pub fn reg_get_str(key: &str, name: &str) -> Option<String> {
        #[cfg(windows)]
        unsafe {
            let mut buf = vec![0u16; 1024];
            let mut len = (buf.len() * 2) as u32;
            let r = ffi::RegGetValueW(
                ffi::HKCU,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                ffi::RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                &mut len,
            );
            if r != 0 {
                return None;
            }
            let n = (len as usize / 2).saturating_sub(1).min(buf.len());
            Some(String::from_utf16_lossy(&buf[..n]))
        }
        #[cfg(not(windows))]
        {
            let _ = (key, name);
            None
        }
    }

    pub fn reg_delete(key: &str) {
        #[cfg(windows)]
        unsafe {
            ffi::RegDeleteTreeW(ffi::HKCU, wide(key).as_ptr());
        }
        #[cfg(not(windows))]
        let _ = key;
    }

    /// Klasorun bulundugu diskteki bos alan (klasor yoksa var olan ilk ust klasor)
    pub fn free_space(dir: &Path) -> Option<u64> {
        let mut d = dir.to_path_buf();
        while !d.exists() {
            d = d.parent()?.to_path_buf();
        }
        #[cfg(windows)]
        unsafe {
            let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
            let ok = ffi::GetDiskFreeSpaceExW(wide(&d.to_string_lossy()).as_ptr(), &mut avail, &mut total, &mut free);
            (ok != 0).then_some(avail)
        }
        #[cfg(not(windows))]
        None
    }

    /// PowerShell icin tek tirnakli yazi
    pub fn ps_quote(s: &str) -> String {
        format!("'{}'", s.replace('\'', "''"))
    }

    /// Kisayollar: masaustu ve / veya Baslat menusu (Programlar\New Dawn.lnk).
    /// `remove`: varsa silinir.
    pub fn shortcuts(target: &Path, desktop: bool, start_menu: bool, remove: bool) -> bool {
        let dir = target.parent().unwrap_or(target);
        let mut script = String::from("$ErrorActionPreference = 'Stop'; $w = New-Object -ComObject WScript.Shell; ");
        let mut places = Vec::new();
        if desktop {
            places.push("Desktop");
        }
        if start_menu {
            places.push("Programs");
        }
        if places.is_empty() {
            return true;
        }
        for place in places {
            script.push_str(&format!("$p = Join-Path ([Environment]::GetFolderPath('{place}')) 'New Dawn.lnk'; "));
            if remove {
                script.push_str("if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }; ");
            } else {
                script.push_str(&format!(
                    "$s = $w.CreateShortcut($p); $s.TargetPath = {t}; $s.WorkingDirectory = {d}; \
                     $s.IconLocation = {t} + ',0'; $s.Description = 'New Dawn'; $s.Save(); ",
                    t = ps_quote(&target.to_string_lossy()),
                    d = ps_quote(&dir.to_string_lossy()),
                ));
            }
        }
        hidden("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Varsayilan kurulum yeri (yonetici izni gerekmez)
    pub fn default_install_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        base.join("Programs").join("New Dawn")
    }

    /// Klasor secme penceresi (arka planda; sonuc kanaldan bir kez gelir)
    pub fn pick_folder() -> std::sync::mpsc::Receiver<Option<PathBuf>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let script = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                Add-Type -AssemblyName System.Windows.Forms; \
                $o = New-Object System.Windows.Forms.Form -Property @{TopMost = $true; ShowInTaskbar = $false}; \
                $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
                if ($d.ShowDialog($o) -eq 'OK') { Write-Output $d.SelectedPath }";
            let out = hidden("powershell").args(["-NoProfile", "-STA", "-Command", script]).output();
            let path = out.ok().and_then(|o| {
                let text = String::from_utf8_lossy(&o.stdout).into_owned();
                let line = text.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty())?.to_string();
                Some(PathBuf::from(line))
            });
            let _ = tx.send(path);
        });
        rx
    }

    /// Kaldirici kapandiktan sonra kendini (ve bossa klasoru) silsin
    pub fn delete_after_exit(file: &Path, dir: &Path) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let line = format!(
                "/c ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\" & rmdir \"{}\"",
                file.display(),
                dir.display()
            );
            let _ = hidden("cmd").raw_arg(line).spawn();
        }
        #[cfg(not(windows))]
        let _ = (file, dir);
    }
}

// ======================= KURULUM =======================
#[derive(Clone)]
struct Options {
    dir: PathBuf,
    desktop: bool,
    start_menu: bool,
    /// Windows "Uygulamalar" kaydi ve kaldirici (testte kapali)
    register: bool,
}

#[derive(Default)]
struct Progress {
    done_bytes: u64,
    total_bytes: u64,
    current: String,
    /// Bitti: Ok(()) ya da hata
    result: Option<Result<(), String>>,
}

/// Kullanicinin degistirebildigi dosyalar: kurulumda varsa ustune yazilmaz
/// (modeller ve dokulari; launcher eksikleri zaten indirir)
fn keep_if_exists(rel: &str) -> bool {
    rel.starts_with("assets/models/")
}

/// Secilen klasor "New Dawn" ile bitmiyorsa altina "New Dawn" eklenir:
/// Masaustu gibi bir klasor secilse de dosyalar oraya dagilmaz (ve kaldirma
/// baska dosyalara dokunmaz).
fn normalize_dir(p: &Path) -> PathBuf {
    let ends = p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("New Dawn"));
    if ends {
        p.to_path_buf()
    } else {
        p.join("New Dawn")
    }
}

/// Onceki kurulumun klasoru (Windows kaydindan; klasor hala varsa)
fn previous_install() -> Option<PathBuf> {
    win::reg_get_str(UNINSTALL_KEY, "InstallLocation").map(PathBuf::from).filter(|p| p.join(LAUNCHER).is_file())
}

fn install(payload: &payload::Payload, exe: &[u8], opts: &Options, progress: &Mutex<Progress>) -> Result<(), String> {
    let dir = &opts.dir;
    if !dir.is_absolute() {
        return Err("Kurulum klasörü tam bir yol olmalı (örnek C:\\Oyunlar\\New Dawn)".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    // Yazma izni (Program Files gibi yonetici isteyen yerler)
    let probe = dir.join(".kurulum_deneme");
    std::fs::write(&probe, b"").map_err(|_| {
        "Bu klasöre yazılamıyor (yönetici izni gerekebilir). Başka bir klasör seç.".to_string()
    })?;
    let _ = std::fs::remove_file(&probe);
    if let Ok(mut p) = progress.lock() {
        p.total_bytes = payload.total_bytes();
    }
    for f in &payload.files {
        let target = dir.join(f.path.replace('/', "\\"));
        if let Ok(mut p) = progress.lock() {
            p.current = f.path.clone();
        }
        if !(keep_if_exists(&f.path) && target.exists()) {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
            }
            // Gecici dosyaya yazilip yerine konur (yarida kalan dosya kalmaz)
            let tmp = target.with_extension("kuruluyor");
            std::fs::write(&tmp, &f.data).map_err(|e| format!("{} yazılamadı: {e}", f.path))?;
            if let Err(e) = std::fs::rename(&tmp, &target) {
                let _ = std::fs::remove_file(&tmp);
                return Err(if f.path.ends_with(".exe") {
                    format!("{} değiştirilemedi: New Dawn açık olabilir, kapatıp tekrar dene. ({e})", f.path)
                } else {
                    format!("{} yazılamadı: {e}", f.path)
                });
            }
        }
        if let Ok(mut p) = progress.lock() {
            p.done_bytes += f.data.len() as u64;
        }
    }
    // Kaldirici: kurulum exe'sinin paketsiz kopyasi. Klasorun bir New Dawn
    // kurulumu oldugunun isareti de odur (kaldirma baska klasore dokunmaz).
    let uninstaller = dir.join(UNINSTALLER);
    std::fs::write(&uninstaller, &exe[..payload.exe_len]).map_err(|e| format!("Kaldırıcı yazılamadı: {e}"))?;
    if opts.register {
        let size_kb = (payload.total_bytes() / 1024) as u32;
        let d = dir.to_string_lossy();
        let launcher = dir.join(LAUNCHER);
        let ok = win::reg_set_str(UNINSTALL_KEY, "DisplayName", "New Dawn")
            && win::reg_set_str(UNINSTALL_KEY, "DisplayVersion", &theme::version_label(VERSION))
            && win::reg_set_str(UNINSTALL_KEY, "Publisher", "New Dawn")
            && win::reg_set_str(UNINSTALL_KEY, "InstallLocation", &d)
            && win::reg_set_str(UNINSTALL_KEY, "DisplayIcon", &launcher.to_string_lossy())
            && win::reg_set_str(UNINSTALL_KEY, "UninstallString", &format!("\"{}\" --kaldir", uninstaller.display()))
            && win::reg_set_dword(UNINSTALL_KEY, "EstimatedSize", size_kb)
            && win::reg_set_dword(UNINSTALL_KEY, "NoModify", 1)
            && win::reg_set_dword(UNINSTALL_KEY, "NoRepair", 1);
        if !ok {
            return Err("Windows uygulama listesine eklenemedi".into());
        }
        if (opts.desktop || opts.start_menu) && !win::shortcuts(&launcher, opts.desktop, opts.start_menu, false) {
            return Err("Kısayol oluşturulamadı (oyun kuruldu, klasörden açabilirsin)".into());
        }
    }
    Ok(())
}

// ======================= KALDIRMA =======================
/// Kurulumun kendi dosya / klasorleri (oyuncunun verisi degil)
const INSTALLED_ITEMS: &[&str] = &[LAUNCHER, "NewDawnLauncher.old.exe", "versions", "ResourcePack\\Default", "SURUM_NOTLARI.txt"];
/// Oyuncunun verisi: "her seyi sil" secilirse silinir
const USER_ITEMS: &[&str] = &[
    "saves",
    "screenshots",
    "istemci_oyunculari",
    "ResourcePack",
    "assets",
    "fonts",
    "ayarlar.txt",
    "launcher.txt",
    "oyun_ayarlari.json",
    "crash.log",
];

fn remove_item(dir: &Path, rel: &str) -> Result<(), String> {
    let p = dir.join(rel);
    let r = if p.is_dir() {
        std::fs::remove_dir_all(&p)
    } else if p.exists() {
        std::fs::remove_file(&p)
    } else {
        Ok(())
    };
    r.map_err(|e| format!("{rel} silinemedi (New Dawn açık olabilir): {e}"))
}

/// Kurulum sihirbazinin kurdugu klasor mu (Kaldir.exe orada)
fn is_install_dir(dir: &Path) -> bool {
    dir.join(UNINSTALLER).is_file() && dir.join(LAUNCHER).is_file()
}

fn uninstall(dir: &Path, everything: bool, register: bool) -> Result<(), String> {
    if !is_install_dir(dir) {
        return Err("Bu klasör bir New Dawn kurulumu değil".into());
    }
    for rel in INSTALLED_ITEMS {
        remove_item(dir, rel)?;
    }
    if everything {
        for rel in USER_ITEMS {
            remove_item(dir, rel)?;
        }
    }
    // Bos kalan ResourcePack klasoru
    let _ = std::fs::remove_dir(dir.join("ResourcePack"));
    if register {
        win::shortcuts(&dir.join(LAUNCHER), true, true, true);
        win::reg_delete(UNINSTALL_KEY);
    }
    // Kaldirici kendisi calisiyorsa kapaninca silinir (delete_after_exit)
    let running = std::env::current_exe().ok().is_some_and(|e| e == dir.join(UNINSTALLER));
    if !running {
        let _ = std::fs::remove_file(dir.join(UNINSTALLER));
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

// ======================= ARAYUZ =======================
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Welcome,
    Location,
    Installing,
    Done,
    /// Kaldirma: onay
    Uninstall,
    UninstallDone,
}

struct Ui {
    mouse: Vec2,
    clicked: bool,
}

impl Ui {
    fn text(&self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        theme::shadow_text(s, x, y, size, color);
    }

    fn centered(&self, s: &str, cx: f32, y: f32, size: f32, color: Color) {
        theme::centered_shadow_text(s, cx, y, size, color);
    }

    fn button(&self, label: &str, r: Rect, primary: bool, enabled: bool) -> bool {
        let style = if primary { theme::Style::Primary } else { theme::Style::Normal };
        theme::draw_button(label, r.x, r.y, r.w, r.h, self.mouse, self.clicked, style, enabled)
    }

    /// Onay kutusu; tiklaninca degeri degistirir
    fn checkbox(&self, label: &str, x: f32, y: f32, w: f32, value: &mut bool) {
        let b = Rect::new(x, y, 26.0, 26.0);
        theme::draw_field(b.x, b.y, b.w, b.h, false, Rect::new(x, y, w, 26.0).contains(self.mouse));
        if *value {
            draw_rectangle(b.x + 6.0, b.y + 6.0, 14.0, 14.0, Color::new(0.98, 0.62, 0.25, 1.0));
        }
        self.text(label, x + 38.0, y + 20.0, 20.0, WHITE);
        if self.clicked && Rect::new(x, y, w, 26.0).contains(self.mouse) {
            *value = !*value;
        }
    }
}

fn mb(bytes: u64) -> String {
    let m = bytes as f64 / (1024.0 * 1024.0);
    if m >= 1024.0 {
        format!("{:.1} GB", m / 1024.0)
    } else {
        format!("{m:.1} MB")
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "New Dawn Kurulum".to_owned(),
        icon: Some(theme::window_icon()),
        window_width: 820,
        window_height: 580,
        window_resizable: false,
        high_dpi: false,
        ..Default::default()
    }
}

/// Arayuzsuz kurulum / kaldirma (test ve otomasyon)
fn run_silent(args: &[String], payload: &payload::Payload, exe: &[u8]) -> i32 {
    let value = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let Some(dir) = value("--hedef") else {
        return 2;
    };
    let register = !args.iter().any(|a| a == "--kayitsiz");
    let shortcuts = !args.iter().any(|a| a == "--kisayolsuz");
    let result = if args.iter().any(|a| a == "--kaldir") {
        let r = uninstall(&dir, args.iter().any(|a| a == "--hepsi"), register);
        // Kaldirici kendi klasorunden calistiysa kapaninca kendini siler
        if let Ok(me) = std::env::current_exe() {
            if r.is_ok() && me == dir.join(UNINSTALLER) {
                win::delete_after_exit(&me, &dir);
            }
        }
        r
    } else {
        let opts = Options { dir, desktop: shortcuts, start_menu: shortcuts, register };
        install(payload, exe, &opts, &Mutex::new(Progress::default()))
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `--paketle <klasor> <cikti.exe>`: bu exe + klasorun dosyalari
fn run_pack(args: &[String], exe: &[u8], exe_len: usize) -> i32 {
    let (Some(src), Some(out)) = (args.get(2), args.get(3)) else {
        return 2;
    };
    let files = match payload::collect(Path::new(src)) {
        Ok(list) => list
            .into_iter()
            .filter_map(|(rel, p)| std::fs::read(p).ok().map(|d| (rel, d)))
            .collect::<Vec<_>>(),
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if files.is_empty() {
        return 1;
    }
    match std::fs::write(out, payload::build(&exe[..exe_len], &files)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let exe_path = std::env::current_exe().unwrap_or_default();
    let exe = std::fs::read(&exe_path).unwrap_or_default();
    let payload = payload::parse(&exe);
    let uninstall_mode = args.iter().any(|a| a == "--kaldir");
    if args.get(1).is_some_and(|a| a == "--paketle") {
        std::process::exit(run_pack(&args, &exe, payload.as_ref().map_or(exe.len(), |p| p.exe_len)));
    }
    if args.iter().any(|a| a == "--sessiz") {
        let code = match &payload {
            Some(p) => run_silent(&args, p, &exe),
            None => 3,
        };
        std::process::exit(code);
    }

    let payload = Arc::new(payload);
    let exe = Arc::new(exe);
    let previous = previous_install();
    let start_dir = previous.clone().unwrap_or_else(win::default_install_dir);
    // Kaldirici kurulum klasorunden calisir
    let uninstall_dir = exe_path.parent().map(Path::to_path_buf).unwrap_or_default();

    let mut page = if uninstall_mode { Page::Uninstall } else { Page::Welcome };
    let mut dir_input = TextInput::new(260).with_text(&start_dir.to_string_lossy());
    let mut dir_focused = false;
    let mut desktop = true;
    let mut start_menu = true;
    let mut launch_after = true;
    let mut delete_everything = false;
    let mut error: Option<String> = None;
    let mut picker: Option<std::sync::mpsc::Receiver<Option<PathBuf>>> = None;
    let progress = Arc::new(Mutex::new(Progress::default()));
    let mut installed_dir = PathBuf::new();
    let mut free_cache: Option<(String, Option<u64>)> = None;
    // Test: sayfanin ekran goruntusu alinip cikilir
    let shot = args.iter().position(|a| a == "--ekran").and_then(|i| args.get(i + 1)).cloned();
    let mut frames = 0u32;
    match args.iter().position(|a| a == "--sayfa").and_then(|i| args.get(i + 1)).map(String::as_str) {
        Some("konum") => page = Page::Location,
        Some("kuruluyor") => {
            page = Page::Installing;
            let mut p = progress.lock().unwrap();
            p.total_bytes = 100;
            p.done_bytes = 45;
            p.current = "versions/0.18.0-pre-alpha/NewDawn.exe".into();
        }
        Some("bitti") => {
            page = Page::Done;
            installed_dir = start_dir.clone();
        }
        _ => {}
    }

    loop {
        let mouse: Vec2 = mouse_position().into();
        let ui = Ui { mouse, clicked: is_mouse_button_pressed(MouseButton::Left) && picker.is_none() };
        theme::draw_backdrop(get_time() as f32);
        let (w, h) = (screen_width(), screen_height());
        let cx = w / 2.0;
        theme::draw_logo_image(cx, 16.0, 96.0);
        let logo_px = 7.0;
        theme::draw_logo("NEW DAWN", cx, 120.0, logo_px);
        let sub = if uninstall_mode { "K A L D I R M A" } else { "K U R U L U M" };
        ui.centered(sub, cx, 120.0 + logo_px * 8.0 + 28.0, 22.0, theme::GOLD);

        let panel_w = 560.0f32.min(w - 60.0);
        let px = cx - panel_w / 2.0;
        let top = 120.0 + logo_px * 8.0 + 46.0;
        let panel_h = h - top - 24.0;
        theme::draw_panel(px - 20.0, top, panel_w + 40.0, panel_h);
        let mut y = top + 34.0;
        let bottom = top + panel_h - 66.0;
        let half = (panel_w - 16.0) / 2.0;
        let left_btn = Rect::new(px, bottom, half, 48.0);
        let right_btn = Rect::new(px + half + 16.0, bottom, half, 48.0);

        // Secilen klasor gelince
        if let Some(rx) = &picker {
            if let Ok(res) = rx.try_recv() {
                if let Some(p) = res {
                    dir_input.set_text(&normalize_dir(&p).to_string_lossy());
                }
                picker = None;
            }
        }

        match page {
            Page::Welcome => {
                let ver = theme::version_label(VERSION);
                ui.centered(&format!("New Dawn {ver}"), cx, y, 28.0, WHITE);
                y += 44.0;
                let size = payload.as_ref().as_ref().map_or(0, |p| p.total_bytes());
                ui.centered(&format!("Boyut: {}", mb(size)), cx, y, 20.0, theme::CREAM);
                if let Some(prev) = &previous {
                    y += 34.0;
                    let t = theme::fit_text(&format!("Kurulu: {}", prev.display()), panel_w, 18.0);
                    ui.centered(&t, cx, y, 18.0, GRAY);
                }
                if payload.as_ref().as_ref().is_none_or(|p| p.files.is_empty()) {
                    error = Some("Bu kurulum dosyası eksik ya da bozuk. Yeniden indir.".into());
                }
                if ui.button("İptal", left_btn, false, true) || is_key_pressed(KeyCode::Escape) {
                    break;
                }
                if ui.button("İleri", right_btn, true, error.is_none()) || (is_key_pressed(KeyCode::Enter) && error.is_none()) {
                    page = Page::Location;
                }
            }
            Page::Location => {
                ui.text("Kurulum klasörü", px, y, 20.0, theme::CREAM);
                y += 12.0;
                let browse_w = 110.0;
                let field = Rect::new(px, y, panel_w - browse_w - 12.0, 42.0);
                if ui.clicked {
                    dir_focused = field.contains(mouse);
                }
                theme::draw_field(field.x, field.y, field.w, field.h, dir_focused, field.contains(mouse));
                let mut style = TextStyle::game(18.0);
                style.baseline = Some(28.0);
                if dir_input.ui(field, &style, dir_focused, "", mouse, ui.clicked) {
                    dir_focused = true;
                }
                if dir_focused {
                    let mut typed = Vec::new();
                    while let Some(c) = get_char_pressed() {
                        typed.push(c);
                    }
                    if dir_input.handle_keys(&typed).changed {
                        error = None;
                    }
                } else {
                    while get_char_pressed().is_some() {}
                }
                let browse = Rect::new(field.x + field.w + 12.0, y, browse_w, 42.0);
                if ui.button("Gözat...", browse, false, picker.is_none()) {
                    picker = Some(win::pick_folder());
                }
                y += 66.0;
                let dir = PathBuf::from(dir_input.text().trim());
                // Bos alan (yazi degisince bir kez olculur)
                let key = dir_input.text().to_string();
                if free_cache.as_ref().is_none_or(|(k, _)| *k != key) {
                    free_cache = Some((key.clone(), win::free_space(&dir)));
                }
                let need = payload.as_ref().as_ref().map_or(0, |p| p.total_bytes());
                let free = free_cache.as_ref().and_then(|(_, f)| *f);
                let enough = free.is_none_or(|f| f > need + 16 * 1024 * 1024);
                let space = match free {
                    Some(f) => format!("Gereken alan: {}    Boş alan: {}", mb(need), mb(f)),
                    None => format!("Gereken alan: {}", mb(need)),
                };
                ui.text(&space, px, y, 18.0, if enough { GRAY } else { theme::RED });
                y += 36.0;
                ui.checkbox("Masaüstüne kısayol", px, y, panel_w, &mut desktop);
                y += 40.0;
                ui.checkbox("Başlat menüsüne kısayol", px, y, panel_w, &mut start_menu);
                y += 44.0;
                if let Some(e) = &error {
                    let t = theme::fit_text(e, panel_w, 18.0);
                    ui.text(&t, px, y, 18.0, theme::RED);
                }
                if ui.button("Geri", left_btn, false, true) || is_key_pressed(KeyCode::Escape) {
                    page = Page::Welcome;
                    error = None;
                }
                let label = if previous.is_some() { "Güncelle" } else { "Kur" };
                let valid = dir.is_absolute() && enough;
                if ui.button(label, right_btn, true, valid) || (is_key_pressed(KeyCode::Enter) && valid) {
                    let opts = Options { dir: dir.clone(), desktop, start_menu, register: true };
                    installed_dir = dir;
                    *progress.lock().unwrap() = Progress::default();
                    let (payload, exe, progress) = (payload.clone(), exe.clone(), progress.clone());
                    std::thread::spawn(move || {
                        let r = match payload.as_ref() {
                            Some(p) => install(p, &exe, &opts, &progress),
                            None => Err("Kurulum dosyası bozuk".into()),
                        };
                        if let Ok(mut pr) = progress.lock() {
                            pr.result = Some(r);
                        }
                    });
                    page = Page::Installing;
                }
            }
            Page::Installing => {
                let (done, total, current, result) = {
                    let p = progress.lock().unwrap();
                    (p.done_bytes, p.total_bytes, p.current.clone(), p.result.clone())
                };
                ui.centered("Kuruluyor...", cx, y, 26.0, WHITE);
                y += 34.0;
                let bar = Rect::new(px, y, panel_w, 28.0);
                theme::draw_field(bar.x, bar.y, bar.w, bar.h, false, false);
                let f = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                draw_rectangle(bar.x + 4.0, bar.y + 4.0, (bar.w - 8.0) * f.clamp(0.0, 1.0), bar.h - 8.0, theme::ORANGE);
                y += 56.0;
                let t = theme::fit_text(&current, panel_w, 16.0);
                ui.text(&t, px, y, 16.0, GRAY);
                match result {
                    Some(Ok(())) => page = Page::Done,
                    Some(Err(e)) => {
                        error = Some(e);
                        page = Page::Location;
                    }
                    None => {}
                }
            }
            Page::Done => {
                ui.centered("Kurulum tamamlandı", cx, y, 28.0, WHITE);
                y += 40.0;
                let t = theme::fit_text(&installed_dir.to_string_lossy(), panel_w, 18.0);
                ui.centered(&t, cx, y, 18.0, GRAY);
                y += 44.0;
                ui.checkbox("New Dawn Launcher'ı aç", px, y, panel_w, &mut launch_after);
                if ui.button("Bitir", right_btn, true, true) || is_key_pressed(KeyCode::Enter) {
                    if launch_after {
                        let _ = std::process::Command::new(installed_dir.join(LAUNCHER)).current_dir(&installed_dir).spawn();
                    }
                    break;
                }
            }
            Page::Uninstall => {
                ui.centered("New Dawn kaldırılsın mı?", cx, y, 28.0, WHITE);
                y += 40.0;
                let t = theme::fit_text(&uninstall_dir.to_string_lossy(), panel_w, 18.0);
                ui.centered(&t, cx, y, 18.0, GRAY);
                y += 44.0;
                ui.checkbox("Dünyaları, ayarları ve paketleri de sil", px, y, panel_w, &mut delete_everything);
                y += 44.0;
                if let Some(e) = &error {
                    let t = theme::fit_text(e, panel_w, 18.0);
                    ui.text(&t, px, y, 18.0, theme::RED);
                }
                if ui.button("Vazgeç", left_btn, false, true) || is_key_pressed(KeyCode::Escape) {
                    break;
                }
                let ok_dir = is_install_dir(&uninstall_dir);
                if !ok_dir && error.is_none() {
                    error = Some("Bu klasör bir New Dawn kurulumu değil".into());
                }
                if ui.button("Kaldır", right_btn, true, ok_dir) {
                    match uninstall(&uninstall_dir, delete_everything, true) {
                        Ok(()) => page = Page::UninstallDone,
                        Err(e) => error = Some(e),
                    }
                }
            }
            Page::UninstallDone => {
                ui.centered("New Dawn kaldırıldı", cx, y, 28.0, WHITE);
                if !delete_everything {
                    y += 40.0;
                    ui.centered("Dünyaların ve ayarların klasörde duruyor", cx, y, 18.0, GRAY);
                }
                if ui.button("Kapat", right_btn, true, true) || is_key_pressed(KeyCode::Enter) {
                    win::delete_after_exit(&exe_path, &uninstall_dir);
                    break;
                }
            }
        }
        frames += 1;
        if let Some(path) = &shot {
            if frames == 20 {
                get_screen_data().export_png(path);
                break;
            }
        }
        next_frame().await;
    }
}
