//! Degisiklik listesi: kaynak paketi, model klasorleri ve oyun degerleri
//! dosyasi saniyede bir taranir (boyut + degisme zamani). Fark eklendi /
//! degisti / silindi satiri olur. Engine'in kendi yazdiklari "Engine",
//! digerleri (oyun ici editor, Blockbench...) "Oyun/Dışarıdan" sayilir.
//! Liste `engine_degisiklikler.log` dosyasina eklenir; acilista son 500
//! satir okunur.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const LOG_FILE: &str = "engine_degisiklikler.log";
/// Bellekte (ve acilista dosyadan) tutulan en fazla satir
pub const MAX_ENTRIES: usize = 500;
/// Taramada en fazla dosya (cok buyuk klasor arayuzu yavaslatmasin)
const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 8;
/// Engine bir sey yazdiktan sonra bu kadar sure icindeki degisiklikler Engine'in
const ENGINE_WINDOW_SECS: f32 = 4.0;
const POLL_SECS: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Added,
    Modified,
    Removed,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Added => "Eklendi",
            Kind::Modified => "Değişti",
            Kind::Removed => "Silindi",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Kind::Added => "eklendi",
            Kind::Modified => "degisti",
            Kind::Removed => "silindi",
        }
    }

    fn from_code(s: &str) -> Option<Kind> {
        Some(match s {
            "eklendi" => Kind::Added,
            "degisti" => Kind::Modified,
            "silindi" => Kind::Removed,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Pack,
    Model,
    Tuning,
}

impl Category {
    #[cfg(test)]
    pub const ALL: [Category; 3] = [Category::Pack, Category::Model, Category::Tuning];

    pub fn label(self) -> &'static str {
        match self {
            Category::Pack => "Paket",
            Category::Model => "Model",
            Category::Tuning => "Ayar",
        }
    }

    fn index(self) -> usize {
        match self {
            Category::Pack => 0,
            Category::Model => 1,
            Category::Tuning => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Engine,
    External,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Engine => "Engine",
            Source::External => "Oyun/Dışarıdan",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Source::Engine => "engine",
            Source::External => "disari",
        }
    }
}

/// Listedeki bir satir
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Unix zamani (sn)
    pub secs: u64,
    pub kind: Kind,
    pub source: Source,
    /// Oyun klasorune gore yol, '/' ile
    pub path: String,
}

impl Entry {
    pub fn category(&self) -> Option<Category> {
        category_of(&self.path)
    }
}

/// Yolun turu (izlenen yer disindaysa None)
pub fn category_of(rel: &str) -> Option<Category> {
    if rel.starts_with("ResourcePack/") {
        Some(Category::Pack)
    } else if rel.starts_with("models/") || rel.starts_with("assets/models/") {
        Some(Category::Model)
    } else if rel == crate::tuning::FILE_NAME {
        Some(Category::Tuning)
    } else {
        None
    }
}

/// Dosya -> (boyut, degisme zamani ms)
pub type Snapshot = BTreeMap<String, (u64, u64)>;

/// Iki tarama arasindaki farklar (yol sirasiyla)
pub fn diff(old: &Snapshot, new: &Snapshot) -> Vec<(Kind, String)> {
    let mut out = Vec::new();
    for (path, meta) in new {
        match old.get(path) {
            None => out.push((Kind::Added, path.clone())),
            Some(m) if m != meta => out.push((Kind::Modified, path.clone())),
            _ => {}
        }
    }
    for path in old.keys() {
        if !new.contains_key(path) {
            out.push((Kind::Removed, path.clone()));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// Kayit satiri: `sn<TAB>tur<TAB>kaynak<TAB>yol`
pub fn format_line(e: &Entry) -> String {
    let path: String = e.path.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
    format!("{}\t{}\t{}\t{}", e.secs, e.kind.code(), e.source.code(), path)
}

pub fn parse_line(line: &str) -> Option<Entry> {
    let mut it = line.trim_end_matches(['\r', '\n']).splitn(4, '\t');
    let secs = it.next()?.parse().ok()?;
    let kind = Kind::from_code(it.next()?)?;
    let source = match it.next()? {
        "engine" => Source::Engine,
        "disari" => Source::External,
        _ => return None,
    };
    let path = it.next()?.to_string();
    if path.is_empty() {
        return None;
    }
    Some(Entry { secs, kind, source, path })
}

/// Dosyanin son `max` gecerli satiri (eskiden yeniye)
pub fn parse_log(text: &str, max: usize) -> Vec<Entry> {
    let all: Vec<Entry> = text.lines().filter_map(parse_line).collect();
    let skip = all.len().saturating_sub(max);
    all.into_iter().skip(skip).collect()
}

/// Izlenen yerler: (gosterilen on ek, gercek yol)
fn watched() -> Vec<(String, PathBuf)> {
    let base = crate::paths::game_dir();
    vec![
        ("ResourcePack".to_string(), crate::resource_packs::resource_pack_dir()),
        ("assets/models".to_string(), base.join("assets").join("models")),
        ("models".to_string(), crate::mobs::models::user_model_dir()),
        (crate::tuning::FILE_NAME.to_string(), crate::tuning::path()),
    ]
}

fn meta_of(m: &std::fs::Metadata) -> (u64, u64) {
    let mtime = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
    (m.len(), mtime)
}

fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Snapshot) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        if out.len() >= MAX_FILES {
            return;
        }
        let Ok(ft) = e.file_type() else {
            continue;
        };
        let name = e.file_name().to_string_lossy().to_string();
        let child = format!("{rel}/{name}");
        if ft.is_dir() {
            walk(&e.path(), &child, depth + 1, out);
        } else if let Ok(m) = e.metadata() {
            out.insert(child, meta_of(&m));
        }
    }
}

/// Izlenen yerlerin anlik hali
pub fn scan_watched(places: &[(String, PathBuf)]) -> Snapshot {
    let mut out = Snapshot::new();
    for (rel, path) in places {
        match std::fs::metadata(path) {
            Ok(m) if m.is_dir() => walk(path, rel, 0, &mut out),
            Ok(m) => {
                out.insert(rel.clone(), meta_of(&m));
            }
            Err(_) => {}
        }
    }
    out
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Saniyede bir tarayan degisiklik izleyici
pub struct ChangeTracker {
    places: Vec<(String, PathBuf)>,
    snapshot: Snapshot,
    last_poll: Instant,
    /// Engine'in son yazma ani (tur basina)
    engine_marks: [Option<Instant>; 3],
    /// Eskiden yeniye
    pub entries: Vec<Entry>,
    log_path: PathBuf,
}

impl ChangeTracker {
    pub fn new() -> Self {
        let places = watched();
        let log_path = crate::paths::game_dir().join(LOG_FILE);
        let text = std::fs::read_to_string(&log_path).unwrap_or_default();
        let entries = parse_log(&text, MAX_ENTRIES);
        // Dosya cok buyudiyse son satirlarla yeniden yazilir
        if text.len() > 512 * 1024 {
            let body: String = entries.iter().map(|e| format_line(e) + "\n").collect();
            let _ = std::fs::write(&log_path, body);
        }
        ChangeTracker {
            snapshot: scan_watched(&places),
            places,
            last_poll: Instant::now(),
            engine_marks: [None; 3],
            entries,
            log_path,
        }
    }

    /// Engine bu turde bir sey yazdi (bir sonraki farklar Engine'in sayilir)
    pub fn mark_engine(&mut self, c: Category) {
        self.engine_marks[c.index()] = Some(Instant::now());
    }

    fn source_for(&self, path: &str) -> Source {
        let recent = category_of(path)
            .and_then(|c| self.engine_marks[c.index()])
            .is_some_and(|t| t.elapsed().as_secs_f32() < ENGINE_WINDOW_SECS);
        if recent {
            Source::Engine
        } else {
            Source::External
        }
    }

    /// Saniyede bir tarar; yeni satirlari doner (dosyaya da ekler)
    pub fn poll(&mut self) -> Vec<Entry> {
        if self.last_poll.elapsed().as_secs_f32() < POLL_SECS {
            return Vec::new();
        }
        self.poll_now()
    }

    /// Hemen tarar
    pub fn poll_now(&mut self) -> Vec<Entry> {
        self.last_poll = Instant::now();
        let fresh = scan_watched(&self.places);
        let changes = diff(&self.snapshot, &fresh);
        self.snapshot = fresh;
        if changes.is_empty() {
            return Vec::new();
        }
        let secs = now_secs();
        let new: Vec<Entry> = changes
            .into_iter()
            .map(|(kind, path)| Entry { secs, kind, source: self.source_for(&path), path })
            .collect();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log_path) {
            let body: String = new.iter().map(|e| format_line(e) + "\n").collect();
            let _ = f.write_all(body.as_bytes());
        }
        self.entries.extend(new.iter().cloned());
        let extra = self.entries.len().saturating_sub(MAX_ENTRIES);
        self.entries.drain(..extra);
        new
    }

    /// Listeyi ve kayit dosyasini temizler
    pub fn clear(&mut self) {
        self.entries.clear();
        let _ = std::fs::write(&self.log_path, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(items: &[(&str, u64, u64)]) -> Snapshot {
        items.iter().map(|(p, s, t)| (p.to_string(), (*s, *t))).collect()
    }

    #[test]
    fn diff_finds_added_modified_removed() {
        let old = snap(&[("ResourcePack/a.png", 10, 1), ("models/x.bbmodel", 5, 1), ("oyun_ayarlari.json", 3, 1)]);
        let new = snap(&[("ResourcePack/a.png", 10, 2), ("models/y.bbmodel", 5, 1), ("oyun_ayarlari.json", 3, 1)]);
        let d = diff(&old, &new);
        // Yol sirasiyla
        assert_eq!(
            d,
            vec![
                (Kind::Modified, "ResourcePack/a.png".to_string()),
                (Kind::Removed, "models/x.bbmodel".to_string()),
                (Kind::Added, "models/y.bbmodel".to_string()),
            ]
        );
        assert!(diff(&new, &new).is_empty());
        // Sadece boyut degisti de "degisti"dir
        let grown = snap(&[("ResourcePack/a.png", 11, 2), ("models/y.bbmodel", 5, 1), ("oyun_ayarlari.json", 3, 1)]);
        assert_eq!(diff(&new, &grown), vec![(Kind::Modified, "ResourcePack/a.png".to_string())]);
    }

    #[test]
    fn categories_by_path() {
        assert_eq!(category_of("ResourcePack/Default/blocks/grass.png"), Some(Category::Pack));
        assert_eq!(category_of("models/inek.bbmodel"), Some(Category::Model));
        assert_eq!(category_of("assets/models/chicken.bbmodel"), Some(Category::Model));
        assert_eq!(category_of("oyun_ayarlari.json"), Some(Category::Tuning));
        assert_eq!(category_of("saves/x"), None);
    }

    #[test]
    fn log_lines_round_trip_and_bad_lines_are_skipped() {
        let e = Entry { secs: 1_790_000_000, kind: Kind::Modified, source: Source::External, path: "ResourcePack/Ağaç\tpaket/x.png".into() };
        let line = format_line(&e);
        let back = parse_line(&line).unwrap();
        assert_eq!(back.path, "ResourcePack/Ağaç paket/x.png");
        assert_eq!((back.secs, back.kind, back.source), (e.secs, e.kind, e.source));
        assert!(parse_line("bozuk").is_none());
        assert!(parse_line("12\tnope\tengine\tx").is_none());
        assert!(parse_line("12\teklendi\tengine\t").is_none());
        let text = (0..700).map(|i| format!("{i}\teklendi\tengine\tmodels/m{i}.bbmodel\n")).collect::<String>() + "cop\n";
        let tail = parse_log(&text, MAX_ENTRIES);
        assert_eq!(tail.len(), MAX_ENTRIES);
        assert_eq!(tail.last().unwrap().secs, 699);
        assert_eq!(tail[0].secs, 200);
    }

    #[test]
    fn scan_sees_files_recursively() {
        let dir = std::env::temp_dir().join(format!("nd_engine_scan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pack").join("blocks")).unwrap();
        std::fs::write(dir.join("pack").join("blocks").join("a.png"), b"12").unwrap();
        std::fs::write(dir.join("ayar.json"), b"{}").unwrap();
        let places = vec![
            ("ResourcePack".to_string(), dir.join("pack")),
            ("oyun_ayarlari.json".to_string(), dir.join("ayar.json")),
            ("models".to_string(), dir.join("yok")),
        ];
        let s = scan_watched(&places);
        assert_eq!(s.get("ResourcePack/blocks/a.png").map(|m| m.0), Some(2));
        assert_eq!(s.get("oyun_ayarlari.json").map(|m| m.0), Some(2));
        assert_eq!(s.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
