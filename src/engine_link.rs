//! NewDawn Engine <-> acik oyun baglantisi: basit bir sinyal dosyasi.
//!
//! Engine bir seyi kaydedince oyun klasorundeki `engine_sinyal.txt`'ye ne
//! degistigini yazar (`notify`). Acik oyun dosyayi saniyede bir kontrol eder
//! (`SignalWatcher::poll`) ve degisen seyi yeniden yukler: kaynak paketi
//! dokulari, canli modelleri. Her degisiklik ayri satirdir (en fazla 32);
//! oyun degerleri (tuning.rs) ayrica kendi dosyasindan da izlenir.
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

/// Sinyal dosyasinda tutulan en fazla satir (eskiler atilir)
const MAX_LINES: usize = 32;

fn now_ms() -> u128 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Engine: acik oyuna "bu degisti, yeniden yukle" de. Her degisiklik bir
/// satir olarak eklenir: ayni saniyede gelen paket + model degisikligi
/// birbirini ezmez (oyun saniyede bir okur).
pub fn notify(change: Change) {
    let path = signal_path();
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    // Damga hep artar (ayni ms'de iki sinyal de ayri gorulsun)
    let last = parse_all(&old).last().map_or(0, |(s, _)| *s);
    let stamp = now_ms().max(last + 1);
    let mut lines: Vec<&str> = old.lines().filter(|l| !l.trim().is_empty()).collect();
    let extra = (lines.len() + 1).saturating_sub(MAX_LINES);
    lines.drain(..extra);
    let mut text = String::new();
    for l in lines {
        text.push_str(l);
        text.push('\n');
    }
    text.push_str(&format!("{} {}\n", stamp, change.word()));
    let _ = crate::paths::write_atomic(&path, text.as_bytes());
}

/// Sinyal dosyasinin bir satiri: (damga, degisen sey)
fn parse_line(line: &str) -> Option<(u128, Change)> {
    let mut w = line.split_whitespace();
    let stamp = w.next()?.parse().ok()?;
    let change = match w.next()? {
        "paket" => Change::Pack,
        "model" => Change::Models,
        "ayar" => Change::Tuning,
        _ => return None,
    };
    Some((stamp, change))
}

/// Butun satirlar (damga, degisiklik), dosyadaki sirayla
pub fn parse_all(text: &str) -> Vec<(u128, Change)> {
    text.lines().filter_map(parse_line).collect()
}

/// Oyun: sinyal dosyasini izler (saniyede bir bakar)
pub struct SignalWatcher {
    last_check: Instant,
    last_mtime: Option<SystemTime>,
    /// Islenen son damga: daha yeni satirlar yeni sinyaldir
    last_stamp: u128,
}

impl SignalWatcher {
    pub fn new() -> Self {
        let text = std::fs::read_to_string(signal_path()).unwrap_or_default();
        SignalWatcher {
            last_check: Instant::now(),
            last_mtime: std::fs::metadata(signal_path()).and_then(|m| m.modified()).ok(),
            // Oyun acilmadan onceki sinyaller yok sayilir
            last_stamp: parse_all(&text).iter().map(|(s, _)| *s).max().unwrap_or(0),
        }
    }

    /// Son bakistan beri gelen degisiklikler (tekrarsiz, gelis sirasiyla)
    pub fn poll(&mut self) -> Vec<Change> {
        if self.last_check.elapsed() < Duration::from_secs(1) {
            return Vec::new();
        }
        self.last_check = Instant::now();
        let mtime = std::fs::metadata(signal_path()).and_then(|m| m.modified()).ok();
        if mtime.is_none() || mtime == self.last_mtime {
            return Vec::new();
        }
        self.last_mtime = mtime;
        let text = std::fs::read_to_string(signal_path()).unwrap_or_default();
        self.take_new(&text)
    }

    fn take_new(&mut self, text: &str) -> Vec<Change> {
        let mut out = Vec::new();
        for (stamp, change) in parse_all(text) {
            if stamp > self.last_stamp {
                self.last_stamp = stamp;
                if !out.contains(&change) {
                    out.push(change);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_text_parses() {
        assert_eq!(parse_line("123 paket\n").map(|(_, c)| c), Some(Change::Pack));
        assert_eq!(parse_line("5 model").map(|(_, c)| c), Some(Change::Models));
        assert_eq!(parse_line("5 ayar").map(|(_, c)| c), Some(Change::Tuning));
        assert_eq!(parse_line("bozuk"), None);
    }

    #[test]
    fn watcher_sees_every_change_once() {
        let mut w = SignalWatcher { last_check: Instant::now(), last_mtime: None, last_stamp: 10 };
        // Eski satir (10) yok sayilir; ayni saniyede gelen ikisi de gorulur
        let text = "10 ayar\n11 paket\n12 model\n13 paket\n";
        assert_eq!(w.take_new(text), vec![Change::Pack, Change::Models]);
        assert!(w.take_new(text).is_empty());
        assert_eq!(w.take_new("13 paket\n14 ayar\n"), vec![Change::Tuning]);
        // Eski tek satirlik bicim de okunur
        assert_eq!(parse_all("123 paket\n"), vec![(123, Change::Pack)]);
    }
}
