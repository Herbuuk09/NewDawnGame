//! "VS Code'da aç": oyunun kaynak kodu klasorunu VS Code'da acar (orada
//! Claude Code eklentisiyle calisilir).
//!
//! Kaynak klasoru: gelistirme klasoru (`paths::dev_dir`), yoksa oyun / exe
//! klasorunden yukari dogru `Cargo.toml` + `src/main.rs` olan ilk klasor,
//! yoksa kullanicinin bir kez sectigi klasor (`engine.txt`).
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "engine.txt";
const KEY: &str = "kaynak=";
/// Yukari dogru en fazla bakilan klasor sayisi
const MAX_UP: usize = 6;

/// Klasor oyunun kaynak projesi mi
pub fn is_project(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file() && dir.join("src").join("main.rs").is_file()
}

/// `start`tan yukari dogru ilk proje klasoru
pub fn find_project_upwards(start: &Path) -> Option<PathBuf> {
    start.ancestors().take(MAX_UP + 1).find(|d| is_project(d)).map(Path::to_path_buf)
}

/// `engine.txt` metninden kayitli kaynak klasoru
pub fn parse_config(text: &str) -> Option<PathBuf> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix(KEY))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// `engine.txt`'ye klasoru yazar (diger satirlar korunur)
pub fn config_with(text: &str, dir: &Path) -> String {
    let mut out: Vec<String> = text.lines().filter(|l| !l.trim().starts_with(KEY)).map(str::to_string).collect();
    out.push(format!("{KEY}{}", dir.display()));
    out.join("\n") + "\n"
}

fn config_path() -> PathBuf {
    crate::paths::game_dir().join(CONFIG_FILE)
}

/// Kaynak klasoru (bulunamazsa None: kullanici secmeli)
pub fn source_dir() -> Option<PathBuf> {
    if let Some(d) = crate::paths::dev_dir().filter(|d| is_project(d)) {
        return Some(d);
    }
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    for start in [Some(crate::paths::game_dir()), exe_dir].into_iter().flatten() {
        if let Some(d) = find_project_upwards(&start) {
            return Some(d);
        }
    }
    let text = std::fs::read_to_string(config_path()).unwrap_or_default();
    parse_config(&text).filter(|d| is_project(d))
}

/// Kullanicinin sectigi klasoru kaydeder (proje degilse hata)
pub fn remember_source_dir(dir: &Path) -> Result<PathBuf, String> {
    let dir = find_project_upwards(dir).ok_or_else(|| "Seçilen klasör oyunun kaynak klasörü değil".to_string())?;
    let text = std::fs::read_to_string(config_path()).unwrap_or_default();
    std::fs::write(config_path(), config_with(&text, &dir)).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// VS Code'un exe'si: bilinen kurulum yerleri, sonra PATH'teki `code.cmd`
pub fn find_code_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var) {
            let sub = if var == "LOCALAPPDATA" { "Programs/Microsoft VS Code" } else { "Microsoft VS Code" };
            candidates.push(PathBuf::from(base).join(sub).join("Code.exe"));
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.join("code.cmd").is_file() {
                // .../Microsoft VS Code/bin/code.cmd -> .../Microsoft VS Code/Code.exe
                if let Some(parent) = dir.parent() {
                    candidates.push(parent.join("Code.exe"));
                }
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Klasoru VS Code'da acar
pub fn open_in_code(dir: &Path) -> Result<(), String> {
    if let Some(exe) = find_code_exe() {
        return std::process::Command::new(exe).arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string());
    }
    // Son care: PATH'teki "code" komutu (cmd ile; bulunamazsa hata kodu)
    let status = super::os::hidden_command("cmd").arg("/C").arg("code").arg(dir).status();
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err("VS Code bulunamadı".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_keeps_other_lines() {
        let text = "baska=1\nkaynak=C:\\eski\n";
        assert_eq!(parse_config(text), Some(PathBuf::from("C:\\eski")));
        let new = config_with(text, Path::new("D:\\Oyun Projesi"));
        assert!(new.contains("baska=1"));
        assert_eq!(parse_config(&new), Some(PathBuf::from("D:\\Oyun Projesi")));
        assert_eq!(new.matches("kaynak=").count(), 1);
        assert_eq!(parse_config("kaynak=  \n"), None);
        assert_eq!(parse_config(""), None);
    }

    #[test]
    fn project_is_found_walking_up() {
        let root = std::env::temp_dir().join(format!("nd_engine_src_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let deep = root.join("target").join("release").join("x");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(find_project_upwards(&deep), None);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]").unwrap();
        assert_eq!(find_project_upwards(&deep), None, "src/main.rs yok");
        std::fs::write(root.join("src").join("main.rs"), "fn main(){}").unwrap();
        assert_eq!(find_project_upwards(&deep), Some(root.clone()));
        assert_eq!(find_project_upwards(&root), Some(root.clone()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
