//! Oyun Degerleri: `tuning::FIELDS`'in duzenlenen ve diskteki hali, gruplar
//! (ozellik panelinin bolumleri), geri al / yinele. Cizim properties.rs'te.
use super::changes::Category;
use super::kit::Out;
use crate::engine_link::Change;
use crate::tuning::{self, Field, Tuning, FIELDS};
use macroquad::prelude::*;

/// Ozellik panelindeki bolumler: (baslik, alan anahtarlari)
pub const GROUPS: [(&str, &[&str]); 4] = [
    ("Oyuncu Hareketi", &["walk_speed", "sprint_speed", "fly_speed", "jump_power", "gravity"]),
    ("Hayatta Kalma", &["safe_fall", "regen_secs", "hunger_rate"]),
    ("Dünya", &["day_minutes", "item_lifetime"]),
    ("Hayvanlar", &["mob_speed", "mob_health"]),
];

/// Anahtarin FIELDS'teki sirasi
pub fn field_index(key: &str) -> Option<usize> {
    FIELDS.iter().position(|f| f.key == key)
}

/// Adima gore gosterilen ondalik basamak
pub fn decimals(step: f32) -> usize {
    if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    }
}

/// Degeri adima oturtur ve sinira ceker
pub fn snap(v: f32, f: &Field) -> f32 {
    let k = ((v - f.min) / f.step).round();
    let s = f.min + k * f.step;
    // Kayan nokta artiklarini temizle (0.1 + 0.2 = 0.30000001)
    let p = 10f32.powi(decimals(f.step) as i32 + 1);
    ((s * p).round() / p).clamp(f.min, f.max)
}

pub fn format_value(v: f32, f: &Field) -> String {
    format!("{:.*}", decimals(f.step), v)
}

/// Yazilan sayi (virgul de olur)
pub fn parse_value(s: &str) -> Option<f32> {
    s.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Anlik goruntulerle geri al / yinele: deger "oturunca" (surukleme ya da
/// yazma bitince) onceki hali geri alinabilir olur.
pub struct Snapshots<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    anchor: T,
}

const MAX_UNDO: usize = 100;

impl<T: Clone + PartialEq> Snapshots<T> {
    pub fn new(v: T) -> Self {
        Snapshots { undo: Vec::new(), redo: Vec::new(), anchor: v }
    }

    /// Her kare cagrilir. `settled`: kullanici su an degistirmiyor
    pub fn observe(&mut self, cur: &T, settled: bool) {
        if settled && *cur != self.anchor {
            let old = std::mem::replace(&mut self.anchor, cur.clone());
            self.undo.push(old);
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn undo(&mut self, cur: &T) -> Option<T> {
        let prev = self.undo.pop()?;
        self.redo.push(cur.clone());
        self.anchor = prev.clone();
        Some(prev)
    }

    pub fn redo(&mut self, cur: &T) -> Option<T> {
        let next = self.redo.pop()?;
        self.undo.push(cur.clone());
        self.anchor = next.clone();
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Deger disaridan geldi (dosyadan): gecmise yazilmaz
    pub fn rebase(&mut self, v: T) {
        self.anchor = v;
    }
}

pub struct TuningState {
    /// Formdaki degerler
    pub current: Tuning,
    /// Dosyadaki degerler
    pub saved: Tuning,
    pub dragging: Option<usize>,
    /// Yazilan sayi: (FIELDS sirasi, yazi)
    pub editing: Option<(usize, String)>,
    backspace: f32,
    history: Snapshots<Tuning>,
}

impl TuningState {
    pub fn new() -> Self {
        let t = tuning::load_file();
        TuningState { current: t, saved: t, dragging: None, editing: None, backspace: 0.0, history: Snapshots::new(t) }
    }

    pub fn dirty(&self) -> bool {
        self.current != self.saved
    }

    pub fn value(&self, i: usize) -> f32 {
        self.current.value(FIELDS[i].key).unwrap_or(0.0)
    }

    pub fn saved_value(&self, i: usize) -> f32 {
        self.saved.value(FIELDS[i].key).unwrap_or(0.0)
    }

    pub fn set(&mut self, i: usize, v: f32) {
        if let Some(slot) = self.current.value_mut(FIELDS[i].key) {
            *slot = snap(v, &FIELDS[i]);
        }
    }

    /// Dosya disaridan degisti: kaydedilmemis degisiklik yoksa forma da gelir
    pub fn reload_from_file(&mut self) {
        let t = tuning::load_file();
        if !self.dirty() {
            self.current = t;
            self.history.rebase(t);
        }
        self.saved = t;
    }

    pub fn save(&mut self, out: &mut Out) -> bool {
        self.commit_edit();
        match tuning::save_file(&self.current) {
            Ok(()) => {
                self.current = self.current.clamped();
                self.saved = self.current;
                out.wrote(Category::Tuning, Change::Tuning);
                out.ok("Oyun değerleri kaydedildi");
                true
            }
            Err(e) => {
                out.err(format!("Kaydedilemedi: {e}"));
                false
            }
        }
    }

    /// Kaydedilmemis degisiklikleri birakir
    pub fn discard(&mut self) {
        self.current = self.saved;
        self.editing = None;
    }

    /// Grubun alanlarini varsayilana getirir
    pub fn reset_group(&mut self, g: usize) {
        let def = Tuning::default();
        self.editing = None;
        for key in GROUPS[g].1 {
            if let (Some(slot), Some(d)) = (self.current.value_mut(key), def.value(key)) {
                *slot = d;
            }
        }
    }

    pub fn group_is_default(&self, g: usize) -> bool {
        let def = Tuning::default();
        GROUPS[g].1.iter().all(|k| (self.current.value(k).unwrap_or(0.0) - def.value(k).unwrap_or(0.0)).abs() < 1e-6)
    }

    pub fn commit_edit(&mut self) {
        if let Some((i, text)) = self.editing.take() {
            if let Some(v) = parse_value(&text) {
                self.set(i, v);
            }
        }
    }

    /// Sayi kutusuna yazmaya basla
    pub fn start_edit(&mut self, i: usize) {
        if self.editing.as_ref().map(|e| e.0) != Some(i) {
            self.commit_edit();
            self.editing = Some((i, format_value(self.value(i), &FIELDS[i])));
        }
    }

    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        let Some((_, text)) = &mut self.editing else {
            return;
        };
        for &c in typed {
            if (c.is_ascii_digit() || c == '.' || c == ',' || c == '-') && text.len() < 12 {
                text.push(c);
            }
        }
        crate::screens::edit_text(text, &[], 12, &mut self.backspace, dt);
    }

    /// Kare basi: Enter sayiyi uygular, Esc vazgecer; gecmis guncellenir
    pub fn frame(&mut self) {
        if self.editing.is_some() {
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                self.commit_edit();
            } else if is_key_pressed(KeyCode::Escape) {
                self.editing = None;
            }
        }
        let settled = self.dragging.is_none() && self.editing.is_none();
        self.history.observe(&self.current, settled);
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        self.editing = None;
        if let Some(t) = self.history.undo(&self.current) {
            self.current = t;
        }
    }

    pub fn redo(&mut self) {
        self.editing = None;
        if let Some(t) = self.history.redo(&self.current) {
            self.current = t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_tuning_values_snap_and_format() {
        let f = &FIELDS[0]; // walk_speed 0.1..5, adim 0.05
        assert!((snap(1.03, f) - 1.05).abs() < 1e-5);
        assert_eq!(snap(99.0, f), f.max);
        assert_eq!(snap(-3.0, f), f.min);
        assert_eq!(format_value(1.0, f), "1.00");
        let day = FIELDS.iter().find(|f| f.key == "day_minutes").unwrap();
        assert_eq!(format_value(60.0, day), "60");
        assert_eq!(snap(60.4, day), 60.0);
        assert_eq!(decimals(0.1), 1);
        // Varsayilanlar adima oturmus olmali (Varsayilan dugmesi ile surgu uyusur)
        let def = Tuning::default();
        for f in &FIELDS {
            let v = def.value(f.key).unwrap();
            assert!((snap(v, f) - v).abs() < 1e-4, "{}", f.key);
        }
    }

    #[test]
    fn engine_tuning_typed_numbers_parse() {
        assert_eq!(parse_value("1,5"), Some(1.5));
        assert_eq!(parse_value(" 2.25 "), Some(2.25));
        assert_eq!(parse_value("abc"), None);
        assert_eq!(parse_value(""), None);
    }

    #[test]
    fn engine_tuning_groups_cover_every_field_once() {
        let mut seen = vec![0; FIELDS.len()];
        for (title, keys) in GROUPS {
            assert!(crate::theme::renderable(title), "{title}");
            for k in keys {
                let i = field_index(k).unwrap_or_else(|| panic!("bilinmeyen anahtar {k}"));
                seen[i] += 1;
            }
        }
        for (i, n) in seen.iter().enumerate() {
            assert_eq!(*n, 1, "{} {} kez", FIELDS[i].key, n);
        }
    }

    #[test]
    fn engine_snapshots_undo_redo() {
        let mut h = Snapshots::new(1);
        h.observe(&2, false); // suruklenirken yazilmaz
        assert!(!h.can_undo());
        h.observe(&3, true);
        h.observe(&3, true);
        assert!(h.can_undo());
        assert_eq!(h.undo(&3), Some(1));
        assert_eq!(h.redo(&1), Some(3));
        h.observe(&3, true);
        assert!(!h.can_redo());
        h.observe(&4, true);
        assert_eq!(h.undo(&4), Some(3));
        assert_eq!(h.undo(&3), Some(1));
        assert_eq!(h.undo(&1), None);
        // Yeni degisiklik yineleme listesini siler
        h.observe(&9, true);
        assert!(!h.can_redo());
        h.rebase(5);
        h.observe(&5, true);
        assert_eq!(h.undo(&5), Some(1));
    }
}
