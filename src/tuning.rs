//! Oyun degerleri (hiz, ziplama, yercekimi, aclik...): kod okumadan
//! NewDawn Engine'den ya da `oyun_ayarlari.json` dosyasindan degistirilir.
//!
//! Dosya oyun klasorunde durur. Oyun dosyayi saniyede bir kontrol eder;
//! degistiyse yeniden okur (oyunu yeniden baslatmak gerekmez). Eksik / bozuk
//! alan varsayilan degeri alir, sinir disindaki deger sinira cekilir. Dosya
//! JSON olarak bozuksa (elle duzenlerken) gecerli degerler korunur.
//!
//! Yeni bir deger eklemek: asagidaki `tuning_fields!` listesine TEK satir
//! (alan, varsayilan, ad, ipucu, en az, en cok, adim). Struct, varsayilanlar,
//! engine formu (`FIELDS`) ve `value_mut` bu listeden uretilir; oyunda
//! `crate::tuning::get().<alan>` ile okunur.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;
use std::time::SystemTime;

pub const FILE_NAME: &str = "oyun_ayarlari.json";

/// Bir ayar satiri: (anahtar, ekranda adi, ipucu, en az, en cok, adim)
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

macro_rules! tuning_fields {
    ($( $(#[doc = $doc:literal])* $name:ident = $def:expr, $label:literal, $tip:literal, $min:expr, $max:expr, $step:expr; )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Tuning {
            $( $(#[doc = $doc])* pub $name: f32, )*
        }

        impl Default for Tuning {
            fn default() -> Self {
                Tuning { $( $name: $def, )* }
            }
        }

        /// Engine'in ayar formu bu listeden kurulur (sira = ekrandaki sira)
        pub const FIELDS: &[Field] = &[
            $( Field { key: stringify!($name), label: $label, tip: $tip, min: $min, max: $max, step: $step }, )*
        ];

        impl Tuning {
            /// Anahtara gore deger (engine formu icin)
            pub fn value_mut(&mut self, key: &str) -> Option<&mut f32> {
                match key {
                    $( stringify!($name) => Some(&mut self.$name), )*
                    _ => None,
                }
            }
        }
    };
}

tuning_fields! {
    /// Yurume hizi carpani
    walk_speed = 1.0, "Yürüme hızı", "Oyuncunun yürüme hızı (1 = normal, 2 = iki kat).", 0.1, 5.0, 0.05;
    /// Kosma hizi carpani
    sprint_speed = 1.0, "Koşma hızı", "Koşarken hız (1 = normal).", 0.1, 5.0, 0.05;
    /// Ucma hizi carpani (god modu)
    fly_speed = 1.0, "Uçma hızı", "God modunda uçarken hız (1 = normal).", 0.1, 10.0, 0.1;
    /// Ziplama gucu carpani
    jump_power = 1.0, "Zıplama gücü", "Zıplama yüksekliği çarpanı (1 = normal, yaklaşık 1.25 blok).", 0.5, 3.0, 0.05;
    /// Yercekimi carpani (oyuncu)
    gravity = 1.0, "Yerçekimi", "Oyuncunun düşme hızı çarpanı (1 = normal).", 0.1, 3.0, 0.05;
    /// Hasar almadan dusulebilen yukseklik (blok)
    safe_fall = 3.0, "Hasarsız düşme", "Bu kadar bloktan düşünce hasar alınmaz.", 0.0, 50.0, 1.0;
    /// Bir kalp yenilenme suresi (sn)
    regen_secs = 8.0, "Can yenilenmesi", "Tok iken bir kalbin yenilenme süresi (saniye).", 1.0, 120.0, 1.0;
    /// Acikma hizi carpani
    hunger_rate = 1.0, "Acıkma hızı", "Açlık çubuğunun azalma hızı (0 = hiç acıkmaz).", 0.0, 10.0, 0.1;
    /// Bir oyun gununun gercek suresi (dakika)
    day_minutes = 60.0, "Gün süresi", "Bir oyun gününün (gece dahil) gerçek süresi (dakika).", 1.0, 600.0, 1.0;
    /// Hayvan hizi carpani
    mob_speed = 1.0, "Hayvan hızı", "Hayvanların yürüme ve kaçma hızı çarpanı.", 0.1, 5.0, 0.05;
    /// Hayvan cani carpani
    mob_health = 1.0, "Hayvan canı", "Hayvanların can çarpanı (yeni doğanlara uygulanır).", 0.1, 10.0, 0.1;
    /// Yerdeki esyanin kaybolma suresi (sn)
    item_lifetime = 300.0, "Eşya kalma süresi", "Yere atılan eşyanın kaybolma süresi (saniye).", 10.0, 3600.0, 10.0;
    /// Isiksiz yerin parlakligi
    light_min = 0.06, "En karanlık", "Hiç ışık almayan yerin (mağara, kapalı oda) parlaklığı. 0 zifiri karanlık.", 0.0, 0.6, 0.01;
    /// Isik egrisi
    light_curve = 1.6, "Işık eğrisi", "Işığın uzaklaştıkça azalma şekli. 1 doğrusal; büyüdükçe gölgeler koyulaşır.", 0.5, 4.0, 0.05;
    /// Gece gokyuzu isigi
    light_moon = 0.2, "Ay ışığı", "Gece açık havadaki aydınlık (1 = gündüz kadar).", 0.0, 1.0, 0.01;
    /// Mesale isiginin gucu
    light_torch = 1.0, "Meşale gücü", "Meşale (ve ışık veren bloklar) ışığının parlaklık çarpanı.", 0.0, 2.0, 0.05;
    /// Mesale isiginin sicakligi
    light_warm = 0.7, "Meşale rengi", "Meşale ışığının sarı / turuncu tonu. 0 beyaz ışık.", 0.0, 1.0, 0.05;
}

// ---------------------------------------------------------------- isik kaynaklari
/// Isik veren bloklar dosyasi: { "blok_adi": seviye 0..15 }. Motor duzenler,
/// oyun saniyede bir okur (bkz. reload_lights_if_changed).
pub const LIGHTS_FILE: &str = "isik_kaynaklari.json";

pub fn lights_path() -> PathBuf {
    crate::paths::game_dir().join(LIGHTS_FILE)
}

/// Varsayilan isik kaynaklari (dosya yoksa)
pub fn default_lights() -> std::collections::BTreeMap<String, u8> {
    crate::world::light::DEFAULT_EMISSION
        .iter()
        .filter_map(|&(id, l)| crate::mods::VANILLA_NAMES.iter().find(|(_, v)| *v == id).map(|(n, _)| (n.to_string(), l)))
        .collect()
}

/// Dosyadan okur (yoksa / bozuksa varsayilan)
pub fn load_lights() -> std::collections::BTreeMap<String, u8> {
    std::fs::read(lights_path())
        .ok()
        .and_then(|b| serde_json::from_slice::<std::collections::BTreeMap<String, u8>>(&b).ok())
        .map(|m| m.into_iter().map(|(k, v)| (k, v.min(15))).collect())
        .unwrap_or_else(default_lights)
}

/// Dosyaya yazar (motor)
pub fn save_lights(map: &std::collections::BTreeMap<String, u8>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&lights_path(), text.as_bytes()).map_err(|e| e.to_string())
}

/// Isik seviyelerini mesh iscilerinin tablosuna yazar (bilinmeyen ad atlanir)
pub fn apply_lights(map: &std::collections::BTreeMap<String, u8>) {
    let reg = crate::mods::registry();
    for id in 0..=255u8 {
        crate::world::light::set_emission(id, 0);
    }
    for (name, level) in map {
        if let Some(id) = reg.resolve(name, "") {
            crate::world::light::set_emission(id, *level);
        }
    }
}

static LIGHTS_MTIME: RwLock<Option<Option<SystemTime>>> = RwLock::new(None);

/// Isik dosyasi degistiyse (ya da ilk kez) okuyup uygular. Degistiyse true:
/// cagiran dunyayi yeniden mesh'ler.
pub fn reload_lights_if_changed() -> bool {
    let mtime = std::fs::metadata(lights_path()).and_then(|m| m.modified()).ok();
    let changed = LIGHTS_MTIME.read().map_or(true, |l| *l != Some(mtime));
    if !changed {
        return false;
    }
    if let Ok(mut l) = LIGHTS_MTIME.write() {
        *l = Some(mtime);
    }
    apply_lights(&load_lights());
    true
}

impl Tuning {
    pub fn value(&self, key: &str) -> Option<f32> {
        let mut c = *self;
        c.value_mut(key).map(|v| *v)
    }

    /// Sonlu olmayan degerler varsayilana, sinir disindakiler sinira
    pub fn clamped(mut self) -> Tuning {
        let def = Tuning::default();
        for field in FIELDS {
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
    try_load_file().unwrap_or_default()
}

/// Dosyadan okur; dosya yoksa varsayilan, bozuksa (JSON hatasi) None.
pub fn try_load_file() -> Option<Tuning> {
    match std::fs::read(path()) {
        Ok(b) => serde_json::from_slice::<Tuning>(&b).ok().map(Tuning::clamped),
        Err(_) => Some(Tuning::default()),
    }
}

/// Dosyaya yazar (engine). Okunakli JSON.
pub fn save_file(t: &Tuning) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&t.clamped()).map_err(|e| e.to_string())?;
    // Oyun dosyayi saniyede bir okur: yarim yazilmis dosya gormesin
    crate::paths::write_atomic(&path(), text.as_bytes()).map_err(|e| e.to_string())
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
    // Elle duzenlerken bozulan dosya gecerli degerleri sifirlamaz: dosya
    // duzelip yeniden kaydedilince okunur
    match try_load_file() {
        Some(t) => {
            set(t);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_has_a_value_and_sane_range() {
        let def = Tuning::default();
        for field in FIELDS {
            let v = def.value(field.key).expect(field.key);
            assert!(field.min <= v && v <= field.max, "{}", field.key);
            assert!(field.step > 0.0 && !field.label.is_empty() && !field.tip.is_empty());
        }
    }

    #[test]
    fn fields_cover_every_struct_field() {
        // Yeni alan eklenip FIELDS'e (engine formu) eklenmeyi unutulmasin
        let v = serde_json::to_value(Tuning::default()).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), FIELDS.len());
        for k in keys {
            assert!(FIELDS.iter().any(|f| f.key == k), "FIELDS'te yok: {k}");
            assert!(Tuning::default().value(k).is_some(), "value_mut'ta yok: {k}");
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
