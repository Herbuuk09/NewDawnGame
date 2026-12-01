//! Oyun degerleri (hiz, ziplama, yercekimi, aclik...): kod okumadan
//! NewDawn Engine'den ya da `oyun_ayarlari.json` dosyasindan degistirilir.
//!
//! Dosya oyun klasorunde durur. Oyun dosyayi saniyede bir kontrol eder;
//! degistiyse yeniden okur (oyunu yeniden baslatmak gerekmez). Eksik / bozuk
//! alan varsayilan degeri alir, sinir disindaki deger sinira cekilir.
//!
//! Yeni bir deger eklemek: `Tuning`'e alan, `Default`'a varsayilan, `FIELDS`'e
//! bir satir (anahtar, ad, ipucu, en az, en cok, adim) ve `value_mut`'a eslesme.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;
use std::time::SystemTime;

pub const FILE_NAME: &str = "oyun_ayarlari.json";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    /// Yurume hizi carpani
    pub walk_speed: f32,
    /// Kosma hizi carpani
    pub sprint_speed: f32,
    /// Ucma hizi carpani (god modu)
    pub fly_speed: f32,
    /// Ziplama gucu carpani
    pub jump_power: f32,
    /// Yercekimi carpani (oyuncu)
    pub gravity: f32,
    /// Hasar almadan dusulebilen yukseklik (blok)
    pub safe_fall: f32,
    /// Bir kalp yenilenme suresi (sn)
    pub regen_secs: f32,
    /// Acikma hizi carpani
    pub hunger_rate: f32,
    /// Bir oyun gununun gercek suresi (dakika)
    pub day_minutes: f32,
    /// Hayvan hizi carpani
    pub mob_speed: f32,
    /// Hayvan cani carpani
    pub mob_health: f32,
    /// Yerdeki esyanin kaybolma suresi (sn)
    pub item_lifetime: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            walk_speed: 1.0,
            sprint_speed: 1.0,
            fly_speed: 1.0,
            jump_power: 1.0,
            gravity: 1.0,
            safe_fall: 3.0,
            regen_secs: 8.0,
            hunger_rate: 1.0,
            day_minutes: 60.0,
            mob_speed: 1.0,
            mob_health: 1.0,
            item_lifetime: 300.0,
        }
    }
}

/// Bir ayar satiri: (anahtar, ekranda adi, ipucu, en az, en cok, adim)
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

const fn f(key: &'static str, label: &'static str, tip: &'static str, min: f32, max: f32, step: f32) -> Field {
    Field { key, label, tip, min, max, step }
}

/// Engine'in ayar formu bu listeden kurulur (sira = ekrandaki sira)
pub const FIELDS: [Field; 12] = [
    f("walk_speed", "Yürüme hızı", "Oyuncunun yürüme hızı (1 = normal, 2 = iki kat).", 0.1, 5.0, 0.05),
    f("sprint_speed", "Koşma hızı", "Koşarken hız (1 = normal).", 0.1, 5.0, 0.05),
    f("fly_speed", "Uçma hızı", "God modunda uçarken hız (1 = normal).", 0.1, 10.0, 0.1),
    f("jump_power", "Zıplama gücü", "Zıplama yüksekliği çarpanı (1 = normal, yaklaşık 1.25 blok).", 0.5, 3.0, 0.05),
    f("gravity", "Yerçekimi", "Oyuncunun düşme hızı çarpanı (1 = normal).", 0.1, 3.0, 0.05),
    f("safe_fall", "Hasarsız düşme", "Bu kadar bloktan düşünce hasar alınmaz.", 0.0, 50.0, 1.0),
    f("regen_secs", "Can yenilenmesi", "Tok iken bir kalbin yenilenme süresi (saniye).", 1.0, 120.0, 1.0),
    f("hunger_rate", "Acıkma hızı", "Açlık çubuğunun azalma hızı (0 = hiç acıkmaz).", 0.0, 10.0, 0.1),
    f("day_minutes", "Gün süresi", "Bir oyun gününün (gece dahil) gerçek süresi (dakika).", 1.0, 600.0, 1.0),
    f("mob_speed", "Hayvan hızı", "Hayvanların yürüme ve kaçma hızı çarpanı.", 0.1, 5.0, 0.05),
    f("mob_health", "Hayvan canı", "Hayvanların can çarpanı (yeni doğanlara uygulanır).", 0.1, 10.0, 0.1),
    f("item_lifetime", "Eşya kalma süresi", "Yere atılan eşyanın kaybolma süresi (saniye).", 10.0, 3600.0, 10.0),
];

impl Tuning {
    /// Anahtara gore deger (engine formu icin)
    pub fn value_mut(&mut self, key: &str) -> Option<&mut f32> {
        Some(match key {
            "walk_speed" => &mut self.walk_speed,
            "sprint_speed" => &mut self.sprint_speed,
            "fly_speed" => &mut self.fly_speed,
            "jump_power" => &mut self.jump_power,
            "gravity" => &mut self.gravity,
            "safe_fall" => &mut self.safe_fall,
            "regen_secs" => &mut self.regen_secs,
            "hunger_rate" => &mut self.hunger_rate,
            "day_minutes" => &mut self.day_minutes,
            "mob_speed" => &mut self.mob_speed,
            "mob_health" => &mut self.mob_health,
            "item_lifetime" => &mut self.item_lifetime,
            _ => return None,
        })
    }

    pub fn value(&self, key: &str) -> Option<f32> {
        let mut c = *self;
        c.value_mut(key).map(|v| *v)
    }

    /// Sonlu olmayan degerler varsayilana, sinir disindakiler sinira
    pub fn clamped(mut self) -> Tuning {
        let def = Tuning::default();
        for field in &FIELDS {
            let d = def.value(field.key).unwrap_or(0.0);
            if let Some(v) = self.value_mut(field.key) {
                *v = if v.is_finite() { v.clamp(field.min, field.max) } else { d };
            }
        }
        self
    }
}

pub fn path() -> PathBuf {
    crate::paths::game_dir().join(FILE_NAME)
}

/// Dosyadan okur (yoksa / bozuksa varsayilan)
pub fn load_file() -> Tuning {
    std::fs::read(path())
        .ok()
        .and_then(|b| serde_json::from_slice::<Tuning>(&b).ok())
        .unwrap_or_default()
        .clamped()
}

/// Dosyaya yazar (engine). Okunakli JSON.
pub fn save_file(t: &Tuning) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&t.clamped()).map_err(|e| e.to_string())?;
    std::fs::write(path(), text).map_err(|e| e.to_string())
}

static CURRENT: RwLock<Option<Tuning>> = RwLock::new(None);
static LAST_MTIME: RwLock<Option<SystemTime>> = RwLock::new(None);

/// Gecerli degerler (ilk cagrida dosyadan okunur)
pub fn get() -> Tuning {
    if let Some(t) = CURRENT.read().ok().and_then(|c| *c) {
        return t;
    }
    // Testler oyuncunun ayar dosyasindan etkilenmez: hep varsayilan
    let t = if cfg!(test) { Tuning::default() } else { load_file() };
    if let Ok(mut c) = CURRENT.write() {
        *c = Some(t);
    }
    t
}

/// Testler / engine onizlemesi icin degerleri dogrudan ayarlar
pub fn set(t: Tuning) {
    if let Ok(mut c) = CURRENT.write() {
        *c = Some(t.clamped());
    }
}

/// Dosya degistiyse yeniden okur (oyun saniyede bir cagirir). Degistiyse true.
pub fn reload_if_changed() -> bool {
    let mtime = std::fs::metadata(path()).and_then(|m| m.modified()).ok();
    let changed = LAST_MTIME.read().map_or(true, |l| *l != mtime);
    if !changed {
        return false;
    }
    if let Ok(mut l) = LAST_MTIME.write() {
        *l = mtime;
    }
    set(load_file());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_has_a_value_and_sane_range() {
        let def = Tuning::default();
        for field in &FIELDS {
            let v = def.value(field.key).expect(field.key);
            assert!(field.min <= v && v <= field.max, "{}", field.key);
            assert!(field.step > 0.0 && !field.label.is_empty() && !field.tip.is_empty());
        }
    }

    #[test]
    fn json_round_trip_fills_missing_and_clamps() {
        let t: Tuning = serde_json::from_str(r#"{"walk_speed": 2.5, "gravity": 99}"#).unwrap();
        let t = t.clamped();
        assert_eq!(t.walk_speed, 2.5);
        assert_eq!(t.gravity, 3.0);
        assert_eq!(t.jump_power, 1.0);
        let back: Tuning = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(back, t);
    }
}
