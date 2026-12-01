//! NewDawn Engine <-> acik oyun baglantisi: basit bir sinyal dosyasi.
//!
//! Engine bir seyi kaydedince oyun klasorundeki `engine_sinyal.txt`'ye ne
//! degistigini yazar (`notify`). Acik oyun dosyayi saniyede bir kontrol eder
//! (`SignalWatcher::poll`) ve degisen seyi yeniden yukler: kaynak paketi
//! dokulari, canli modelleri. Oyun degerleri (tuning.rs) kendi dosyasindan
//! ayrica izlenir.
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

pub const SIGNAL_FILE: &str = "engine_sinyal.txt";

/// Degisen sey
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Kaynak paketi (blok / ikon / arayuz dokusu, pack.json)
    Pack,
    /// Canli modelleri (.bbmodel eklendi / silindi / degisti)
    Models,
    /// Oyun degerleri (oyun_ayarlari.json)
    Tuning,
}

impl Change {
    fn word(self) -> &'static str {
        match self {
            Change::Pack => "paket",
            Change::Models => "model",
            Change::Tuning => "ayar",
        }
    }
}

pub fn signal_path() -> PathBuf {
    crate::paths::game_dir().join(SIGNAL_FILE)
}

/// Engine: acik oyuna "bu degisti, yeniden yukle" de
pub fn notify(change: Change) {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let _ = std::fs::write(signal_path(), format!("{} {}\n", stamp, change.word()));
}

/// Sinyal dosyasinin metninden degisen sey
pub fn parse(text: &str) -> Option<Change> {
    match text.split_whitespace().nth(1)? {
        "paket" => Some(Change::Pack),
        "model" => Some(Change::Models),
        "ayar" => Some(Change::Tuning),
        _ => None,
    }
}

/// Oyun: sinyal dosyasini izler (saniyede bir bakar)
pub struct SignalWatcher {
    last_check: Instant,
    last_mtime: Option<SystemTime>,
}

impl SignalWatcher {
    pub fn new() -> Self {
        SignalWatcher {
            last_check: Instant::now(),
            // Oyun acilmadan onceki sinyal yok sayilir
            last_mtime: std::fs::metadata(signal_path()).and_then(|m| m.modified()).ok(),
        }
    }

    /// Yeni bir sinyal geldiyse ne degistigini doner
    pub fn poll(&mut self) -> Option<Change> {
        if self.last_check.elapsed() < Duration::from_secs(1) {
            return None;
        }
        self.last_check = Instant::now();
        let mtime = std::fs::metadata(signal_path()).and_then(|m| m.modified()).ok();
        if mtime.is_none() || mtime == self.last_mtime {
            return None;
        }
        self.last_mtime = mtime;
        parse(&std::fs::read_to_string(signal_path()).ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_text_parses() {
        assert_eq!(parse("123 paket\n"), Some(Change::Pack));
        assert_eq!(parse("5 model"), Some(Change::Models));
        assert_eq!(parse("5 ayar"), Some(Change::Tuning));
        assert_eq!(parse("bozuk"), None);
    }
}
