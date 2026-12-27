//! Oyun ile launcher'in ORTAK gorunumu: gun batimi arka plani, piksel logo,
//! turuncu / kirmizi kalin cerceveli dugmeler ve paneller.
//! Hem `src/main.rs` hem `src/bin/new_dawn_launcher.rs` bu dosyayi kullanir,
//! boylece iki taraf hep ayni gorunur.
#![allow(dead_code)]
use macroquad::prelude::*;

// ======================= SURUM ADI =======================
/// Cargo surumunden ekranda gosterilen ad:
/// "0.1.0-pre-alpha" -> "Pre-Alpha v0.1.0", "0.4.0" -> "v0.4.0".
/// Launcher'da versions/<klasor> adlari icin de kullanilir.
pub fn version_label(v: &str) -> String {
    let (num, pre) = match v.split_once('-') {
        Some((n, p)) => (n, Some(p)),
        None => (v, None),
    };
    match pre {
        Some(p) if !p.is_empty() => {
            let stage: Vec<String> = p
                .split('-')
                .map(|w| {
                    let mut c = w.chars();
                    match c.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        None => String::new(),
                    }
                })
                .collect();
            format!("{} v{}", stage.join("-"), num)
        }
        _ => format!("v{}", num),
    }
}

/// Bu derlemenin surum adi (Cargo.toml'daki version'dan)
pub fn game_version() -> String {
    version_label(env!("CARGO_PKG_VERSION"))
}

// ======================= RENKLER =======================
/// Dugmenin dis cercevesi (koyu bordo)
pub const MAROON: Color = Color::new(0.30, 0.07, 0.10, 1.0);
/// Dugme yuzu (turuncu)
pub const ORANGE: Color = Color::new(0.82, 0.55, 0.30, 1.0);
pub const ORANGE_HOVER: Color = Color::new(0.91, 0.65, 0.37, 1.0);
/// Dugmenin alt kenari (golge)
pub const ORANGE_DARK: Color = Color::new(0.71, 0.30, 0.22, 1.0);
/// Ic ince cizgi (acik sari)
pub const CREAM: Color = Color::new(1.0, 0.90, 0.58, 1.0);
pub const RED: Color = Color::new(0.89, 0.24, 0.26, 1.0);
pub const RED_HOVER: Color = Color::new(0.97, 0.34, 0.34, 1.0);
pub const RED_DARK: Color = Color::new(0.62, 0.10, 0.15, 1.0);
pub const RED_LINE: Color = Color::new(1.0, 0.58, 0.52, 1.0);
pub const GOLD: Color = Color::new(1.0, 0.84, 0.45, 1.0);
/// Yazi golgesi
pub const TEXT_SHADOW: Color = Color::new(0.24, 0.08, 0.07, 1.0);

// ======================= ENGINE GORUNUMU =======================
// NewDawn Engine, Unity benzeri duz koyu gri arayuz kullanir. Bayrak aciksa
// dugmeler, paneller, yazi kutulari ve ipuclari duz gri cizilir, paket
// dokulari (skin) kullanilmaz, sicak renkler griye, altin vurgu maviye doner.
// Oyunun kendi gorunumu degismez (bayrak sadece engine'de acilir).

static ENGINE_STYLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Engine gorunumunu ac / kapat (engine::run baslarken acar)
pub fn set_engine_style(on: bool) {
    ENGINE_STYLE.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn engine_style() -> bool {
    ENGINE_STYLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Unity benzeri gri palet
pub mod flat {
    use macroquad::prelude::Color;
    const fn g(v: f32) -> Color {
        Color::new(v, v, v, 1.0)
    }
    /// Pencere zemini
    pub const WINDOW: Color = g(0.157);
    /// Panel ici
    pub const PANEL: Color = g(0.22);
    /// Baslik / arac cubugu seridi
    pub const HEADER: Color = g(0.235);
    /// Kenar cizgisi
    pub const BORDER: Color = g(0.10);
    pub const BUTTON: Color = g(0.345);
    pub const BUTTON_HOVER: Color = g(0.405);
    pub const BUTTON_PRESSED: Color = g(0.275);
    pub const BUTTON_DISABLED: Color = g(0.26);
    /// Yazi kutusu zemini
    pub const FIELD: Color = g(0.165);
    /// 3B sahne zemini
    pub const SCENE: Color = g(0.28);
    pub const TEXT: Color = g(0.82);
    pub const TEXT_BRIGHT: Color = g(0.94);
    pub const TEXT_MUTED: Color = g(0.58);
    /// Secim / ana eylem mavisi
    pub const ACCENT: Color = Color::new(0.173, 0.365, 0.529, 1.0);
    pub const ACCENT_HOVER: Color = Color::new(0.227, 0.475, 0.733, 1.0);
    pub const DANGER: Color = Color::new(0.56, 0.20, 0.20, 1.0);
    pub const DANGER_HOVER: Color = Color::new(0.68, 0.25, 0.25, 1.0);
    pub const RED_TEXT: Color = Color::new(0.95, 0.45, 0.42, 1.0);

    // ---- NewDawn Engine yerlesimi (Stride / Xenko benzeri koyu gri)
    /// Pencere ve menu zemini (#2D2D30)
    pub const DOCK_BG: Color = g(0.176);
    /// Panel ici (#3C3C3C)
    pub const DOCK_PANEL: Color = g(0.235);
    /// Panel baslik seridi
    pub const DOCK_TITLE: Color = g(0.155);
    /// Panel ve satir ayirici ince cizgi
    pub const DOCK_LINE: Color = g(0.125);
    /// Yazi / sayi kutusu zemini
    pub const DOCK_FIELD: Color = g(0.165);
    /// Fare ustundeki satir
    pub const DOCK_HOVER: Color = Color::new(1.0, 1.0, 1.0, 0.07);
    /// Secili satir / kutucuk
    pub const DOCK_SELECT: Color = Color::new(0.20, 0.42, 0.63, 1.0);
    /// Ozellik bolumu basligi (mavi serit)
    pub const SECTION: Color = Color::new(0.16, 0.37, 0.56, 1.0);
    pub const SECTION_HOVER: Color = Color::new(0.20, 0.44, 0.65, 1.0);
    /// Durum noktasi: hazir / kendi dosyasi
    pub const STATUS_OK: Color = Color::new(0.33, 0.78, 0.33, 1.0);
}

fn near(a: Color, b: Color) -> bool {
    (a.r - b.r).abs() < 0.02 && (a.g - b.g).abs() < 0.02 && (a.b - b.b).abs() < 0.02
}

/// Engine gorunumunde zemin / cizgi rengi: altin vurgu maviye, kirmizi ve
/// yesil korunur, digerleri (kahve, bordo, krem) griye doner. Oyunda aynen.
pub fn tone(c: Color) -> Color {
    if !engine_style() {
        return c;
    }
    if near(c, GOLD) {
        return Color { a: c.a, ..flat::ACCENT_HOVER };
    }
    if c.r > 0.6 && c.r - c.g.max(c.b) > 0.35 {
        return Color { a: c.a, ..flat::RED_TEXT };
    }
    if c.g > 0.6 && c.g - c.r.max(c.b) > 0.3 {
        return c;
    }
    let mut l = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    // Cok koyu opak zeminler Unity pencere grisine
    if c.a >= 0.8 && l < flat::WINDOW.r {
        l = flat::WINDOW.r;
    }
    Color::new(l, l, l, c.a)
}

/// Engine gorunumunde yazi rengi: vurgu (altin / mavi) parlak beyaz, kirmizi /
/// yesil korunur, digerleri biraz kisik gri
fn text_tone(c: Color) -> Color {
    if !engine_style() {
        return c;
    }
    if near(c, GOLD) || near(c, flat::ACCENT_HOVER) || near(c, flat::ACCENT) {
        return Color { a: c.a, ..flat::TEXT_BRIGHT };
    }
    if (c.r > 0.6 && c.r - c.g.max(c.b) > 0.35) || (c.g > 0.6 && c.g - c.r.max(c.b) > 0.3) {
        return c;
    }
    let l = (0.299 * c.r + 0.587 * c.g + 0.114 * c.b) * 0.9;
    Color::new(l, l, l, c.a)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    /// Turuncu (normal)
    Normal,
    /// Turuncu ama altin cerceveli: ana eylem ("Oyna", "Kaydet")
    Primary,
    /// Ana menunun buyuk dugmesi: daha acik yuz, daha buyuk yazi
    Hero,
    /// Kirmizi: cikis / silme
    Danger,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn hash(i: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

// ======================= ARAYUZ DOKULARI (RESOURCE PACK) =======================
// Resource pack'ler arayuzun parcalarini (dugme, panel, kalp, yuva...) PNG olarak
// verebilir. Oyun (resource_packs.rs) paket yuklenince `set_skin` ile buraya
// yazar; cizim fonksiyonlari once burada doku arar, yoksa kodla cizer. Launcher
// bu dosyayi kendi basina derler ve hic doku kaydetmez: hep kodla cizilir.

/// Yuklenmis bir arayuz parcasi. `border` varsa 9 dilimle (kenarlar
/// gerilmeden) cizilir, yoksa tek parca gerilir.
#[derive(Clone)]
pub struct SkinPart {
    pub tex: Texture2D,
    /// Dokunun icindeki bolge (ortak atlasta)
    pub src: Rect,
    /// 9 dilim kenarlari (doku pikseli): sol, ust, sag, alt
    pub border: Option<[f32; 4]>,
    /// Dokunun hedef dikdortgenin disina tasan kismi (golge vb.): sol, ust, sag, alt
    pub pad: [f32; 4],
    /// Bir doku pikselinin ekrandaki boyu (kenarlar ve nisangah icin)
    pub scale: f32,
}

/// Paketten yuklenen butun arayuz parcalari ve esya simgeleri
#[derive(Default)]
pub struct Skin {
    pub parts: std::collections::HashMap<String, SkinPart>,
    pub items: std::collections::HashMap<String, SkinPart>,
}

thread_local! {
    static SKIN: std::cell::RefCell<Skin> = std::cell::RefCell::new(Skin::default());
}

/// Yeni paketin arayuz dokularini kaydeder (eskileri birakilir)
pub fn set_skin(skin: Skin) {
    SKIN.with(|s| *s.borrow_mut() = skin);
}

/// Bir arayuz parcasinin tanimi: anahtar (pack.json "ui" icindeki ad),
/// varsayilan 9 dilim kenarlari, golge payi ve yoksa bakilacak ust parca.
#[derive(Clone, Copy, Debug)]
pub struct PartSpec {
    pub key: &'static str,
    /// Varsayilan 9 dilim kenarlari (sol, ust, sag, alt); None = tek parca
    pub border: Option<[u16; 4]>,
    pub pad: [u16; 4],
    /// Bu parca yoksa kullanilan parca (or. "tab" yoksa "button")
    pub parent: Option<&'static str>,
    /// Ayri, yumusak filtreli buyuk resim (logo, arka plan); atlasa girmez
    pub image: bool,
    /// Doku paketi yapan icin onerilen boyut / aciklama
    pub hint: &'static str,
}

const fn slice(key: &'static str, b: [u16; 4], parent: Option<&'static str>, hint: &'static str) -> PartSpec {
    PartSpec { key, border: Some(b), pad: [0; 4], parent, image: false, hint }
}
const fn quad(key: &'static str, parent: Option<&'static str>, hint: &'static str) -> PartSpec {
    PartSpec { key, border: None, pad: [0; 4], parent, image: false, hint }
}

const fn panel_like(key: &'static str, hint: &'static str) -> PartSpec {
    PartSpec { key, border: Some([7, 7, 12, 14]), pad: [0, 0, 5, 7], parent: Some("panel"), image: false, hint }
}

/// Paketlerin degistirebildigi butun arayuz parcalari. Varsayilan degerler
/// ResourcePack/Default/ui icindeki resimlere uyar.
pub const UI_PARTS: &[PartSpec] = &[
    // ---- Menuler
    slice("button", [7, 7, 7, 11], None, "16x20, dugme"),
    slice("button_hover", [7, 7, 7, 11], Some("button"), "16x20, fare ustunde"),
    slice("button_pressed", [7, 7, 7, 11], Some("button_hover"), "16x20, basili"),
    slice("button_primary", [8, 8, 8, 12], Some("button"), "18x22, ana eylem (Oyna, Kaydet)"),
    slice("button_primary_hover", [8, 8, 8, 12], Some("button_hover"), "18x22"),
    slice("button_danger", [7, 7, 7, 11], Some("button"), "16x20, cikis / silme"),
    slice("button_danger_hover", [7, 7, 7, 11], Some("button_hover"), "16x20"),
    slice("button_disabled", [7, 7, 7, 11], Some("button"), "16x20, tiklanamaz"),
    PartSpec { key: "panel", border: Some([7, 7, 12, 14]), pad: [0, 0, 5, 7], parent: None, image: false, hint: "21x23, golge dahil" },
    slice("field", [6, 6, 6, 6], None, "14x14, yazi kutusu"),
    slice("field_hover", [6, 6, 6, 6], Some("field"), "14x14"),
    slice("field_focused", [6, 6, 6, 6], Some("field_hover"), "14x14, yazilirken"),
    slice("tab", [7, 7, 7, 11], Some("button"), "16x20, ayar sekmesi"),
    slice("tab_hover", [7, 7, 7, 11], Some("button_hover"), "16x20"),
    slice("tab_selected", [2, 2, 2, 2], None, "5x5, secili sekmenin cercevesi (ici saydam)"),
    slice("slider", [7, 7, 7, 8], Some("button"), "16x17, surgu zemini"),
    quad("slider_track", None, "4x8, surgu yolu (bos)"),
    quad("slider_fill", None, "4x8, surgu yolu (dolu)"),
    quad("slider_knob", None, "14x20, surgu topuzu"),
    slice("progress", [3, 3, 3, 3], None, "8x8, yukleme cubugu zemini"),
    quad("progress_fill", None, "4x20, yukleme cubugu dolgusu"),
    panel_like("tooltip", "ipucu kutusu"),
    PartSpec { key: "logo", border: None, pad: [0; 4], parent: None, image: true, hint: "ana menu logosu (en fazla 2048)" },
    PartSpec { key: "backdrop", border: None, pad: [0; 4], parent: None, image: true, hint: "menu arka plani, ekrani kaplar (en fazla 2048)" },
    // ---- Oyun ici gosterge
    quad("crosshair", None, "22x22, nisangah (gercek boyunda cizilir)"),
    slice("health_bar", [3, 3, 3, 3], None, "7x7, can cubugu zemini"),
    quad("health_fill", None, "4x18, can cubugu dolgusu"),
    quad("heart_full", None, "22x22, (su an kullanilmiyor)"),
    quad("heart_empty", None, "22x22, (su an kullanilmiyor)"),
    quad("heart_full_flash", Some("heart_full"), "22x22, (su an kullanilmiyor)"),
    quad("heart_empty_flash", Some("heart_empty"), "22x22, (su an kullanilmiyor)"),
    quad("heart_half", None, "22x22, (su an kullanilmiyor)"),
    quad("hotbar_slot", None, "48x48, hizli erisim yuvasi"),
    slice("hotbar_selected", [3, 3, 3, 3], None, "7x7, secili yuva cercevesi (ici saydam)"),
    slice("hotbar_group", [2, 2, 2, 2], None, "6x6, yuva grubunun kutusu"),
    quad("slot_hover", None, "4x4, fare ustundeki yuvanin ortusu"),
    // ---- Envanter / firin
    panel_like("inventory_window", "envanter penceresi"),
    panel_like("inventory_strip", "envanterin alt seridi"),
    quad("inventory_divider", None, "3x8, sol sutun ayirici"),
    slice("inner_box", [3, 3, 3, 3], None, "7x7, ic kutular"),
    quad("slot", None, "56x56, canta yuvasi (2 px cerceve dahil)"),
    slice("button_small", [2, 2, 2, 2], None, "6x6, Duzenle dugmesi"),
    slice("button_small_hover", [2, 2, 2, 2], Some("button_small"), "6x6"),
    slice("xp_bar", [3, 3, 3, 3], None, "7x7, tecrube cubugu zemini"),
    quad("xp_fill", None, "4x18, tecrube cubugu dolgusu"),
    quad("armor_full", None, "16x18, zirh"),
    quad("armor_empty", None, "16x18, bos zirh"),
    slice("recipe", [1, 1, 1, 1], None, "6x6, uretilebilir tarif"),
    slice("recipe_hover", [1, 1, 1, 1], Some("recipe"), "6x6"),
    slice("recipe_disabled", [1, 1, 1, 1], None, "6x6, malzeme yetmiyor"),
    slice("tooltip_small", [2, 2, 2, 2], None, "6x6, esya adi kutusu"),
    quad("furnace_fire_empty", None, "24x40, firin atesi (bos)"),
    quad("furnace_fire_full", None, "24x40, firin atesi (dolu; alttan kirpilir)"),
    quad("furnace_arrow_empty", None, "110x30, pisme oku (bos)"),
    quad("furnace_arrow_full", None, "110x30, pisme oku (dolu; soldan kirpilir)"),
    // ---- Doku Paketi Editoru
    slice("editor_canvas", [3, 3, 3, 3], Some("inner_box"), "7x7, tuval / onizleme / liste kutusu"),
    slice("editor_ruler", [2, 2, 2, 2], None, "6x6, cetvel zemini (cizgiler ustune cizilir)"),
];

/// Anahtarin tanimi
pub fn part_spec(key: &str) -> Option<&'static PartSpec> {
    UI_PARTS.iter().find(|p| p.key == key)
}

/// 9 dilim kenarlari gecerli mi: negatif degil ve ortada en az 1 piksel kaliyor
pub fn valid_border(w: f32, h: f32, b: [f32; 4]) -> bool {
    b.iter().all(|v| v.is_finite() && *v >= 0.0) && b[0] + b[2] < w && b[1] + b[3] < h
}

/// 9 dilim: dokudaki (0,0,tw,th) bolgesini `dest`e kenarlari gerilmeden
/// yerlestirir. Donen her eleman (kaynak, hedef) dikdortgen; bos parcalar
/// atlanir. Hedef kenarlardan kucukse kenarlar oranli kuculur.
pub fn nine_slice(dest: Rect, tw: f32, th: f32, border: [f32; 4], scale: f32) -> Vec<(Rect, Rect)> {
    let [l, t, r, b] = border;
    let (mut dl, mut dr) = (l * scale, r * scale);
    let (mut dt, mut db) = (t * scale, b * scale);
    if dl + dr > dest.w && dl + dr > 0.0 {
        let k = dest.w.max(0.0) / (dl + dr);
        dl *= k;
        dr *= k;
    }
    if dt + db > dest.h && dt + db > 0.0 {
        let k = dest.h.max(0.0) / (dt + db);
        dt *= k;
        db *= k;
    }
    let sx = [0.0, l, tw - r, tw];
    let sy = [0.0, t, th - b, th];
    let dx = [dest.x, dest.x + dl, dest.x + dest.w - dr, dest.x + dest.w];
    let dy = [dest.y, dest.y + dt, dest.y + dest.h - db, dest.y + dest.h];
    let mut out = Vec::with_capacity(9);
    for j in 0..3 {
        for i in 0..3 {
            let src = Rect::new(sx[i], sy[j], sx[i + 1] - sx[i], sy[j + 1] - sy[j]);
            let dst = Rect::new(dx[i], dy[j], dx[i + 1] - dx[i], dy[j + 1] - dy[j]);
            if src.w > 0.0 && src.h > 0.0 && dst.w > 0.0 && dst.h > 0.0 {
                out.push((src, dst));
            }
        }
    }
    out
}

/// Parcayi bulur; yoksa ust parcalara bakar. (bulunan anahtar, parca)
pub fn skin_part(key: &str) -> Option<(&'static str, SkinPart)> {
    SKIN.with(|s| {
        let s = s.borrow();
        if s.parts.is_empty() {
            return None;
        }
        let mut k = part_spec(key)?;
        // Zincir kisa; yine de dongu olmasin diye sinirli
        for _ in 0..6 {
            if let Some(p) = s.parts.get(k.key) {
                return Some((k.key, p.clone()));
            }
            k = part_spec(k.parent?)?;
        }
        None
    })
}

/// Paketin esya simgesi (items/<ad>.png)
pub fn skin_item(name: &str) -> Option<SkinPart> {
    SKIN.with(|s| s.borrow().items.get(name).cloned())
}

fn blit(p: &SkinPart, src: Rect, dst: Rect, color: Color) {
    draw_texture_ex(
        &p.tex,
        dst.x,
        dst.y,
        color,
        DrawTextureParams {
            dest_size: Some(vec2(dst.w, dst.h)),
            source: Some(Rect::new(p.src.x + src.x, p.src.y + src.y, src.w, src.h)),
            ..Default::default()
        },
    );
}

/// Parcayi (x, y, w, h) alanina cizer: kenarliysa 9 dilim (golge payi
/// alanin disina tasar), degilse tek parca gerilir.
pub fn draw_part(p: &SkinPart, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let s = p.scale;
    let dest = Rect::new(
        x - p.pad[0] * s,
        y - p.pad[1] * s,
        w + (p.pad[0] + p.pad[2]) * s,
        h + (p.pad[1] + p.pad[3]) * s,
    );
    match p.border {
        Some(b) => {
            for (src, dst) in nine_slice(dest, p.src.w, p.src.h, b, s) {
                blit(p, src, dst, color);
            }
        }
        None => blit(p, Rect::new(0.0, 0.0, p.src.w, p.src.h), dest, color),
    }
}

/// Paket bu parcayi veriyorsa cizer ve true doner; yoksa cagiran kodla cizer.
pub fn draw_skin(key: &str, x: f32, y: f32, w: f32, h: f32) -> bool {
    // Engine: paket dokulari yok, her sey duz gri
    if engine_style() {
        return false;
    }
    match skin_part(key) {
        Some((_, p)) => {
            draw_part(&p, x, y, w, h, WHITE);
            true
        }
        None => false,
    }
}

/// Tek parca dokunun bir kismini cizer: (u0, v0)-(u1, v1) dokunun 0..1
/// araligindaki bolgesi, alanin ayni oranli kismina gider (dolum cubuklari).
pub fn draw_skin_cropped(key: &str, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32) -> bool {
    let Some((_, p)) = skin_part(key) else {
        return false;
    };
    let (u0, u1) = (u0.clamp(0.0, 1.0), u1.clamp(0.0, 1.0));
    let (v0, v1) = (v0.clamp(0.0, 1.0), v1.clamp(0.0, 1.0));
    if u1 > u0 && v1 > v0 {
        let src = Rect::new(p.src.w * u0, p.src.h * v0, p.src.w * (u1 - u0), p.src.h * (v1 - v0));
        let dst = Rect::new(x + w * u0, y + h * v0, w * (u1 - u0), h * (v1 - v0));
        blit(&p, src, dst, WHITE);
    }
    true
}

/// Dokunun kendi boyunda (olcekli) ve (cx, cy)'ye ortali cizer (nisangah)
pub fn draw_skin_centered(key: &str, cx: f32, cy: f32) -> bool {
    let Some((_, p)) = skin_part(key) else {
        return false;
    };
    let (w, h) = (p.src.w * p.scale, p.src.h * p.scale);
    draw_part(&p, (cx - w / 2.0).round(), (cy - h / 2.0).round(), w, h, WHITE);
    true
}

// ======================= ARKA PLAN =======================
/// Gun batimi: lacivert gece gokyuzu, yildizlar, bloklu bulutlar,
/// ufukta batan gunes ve karanlik bloklu arazi silueti.
/// Paket "backdrop" verdiyse o resim ekrani kaplayacak sekilde cizilir.
pub fn draw_backdrop(time: f32) {
    draw_backdrop_scene(time, None);
}

/// Ufuk cizgisinin ekrandaki yeri (yukseklige oran)
const HORIZON: f32 = 0.80;

/// Ana menude ufuktan dogan buyuk logo gunesi: taban ortasi ve yuksekligi
#[derive(Clone, Copy)]
pub struct MenuSun {
    pub base: Vec2,
    pub height: f32,
}

/// Menu olcegi: tasarim 1536x864 ekrana gore yapildi
pub fn menu_scale() -> f32 {
    (screen_width() / 1536.0).min(screen_height() / 864.0).clamp(0.55, 1.6)
}

pub fn menu_sun() -> MenuSun {
    MenuSun {
        base: vec2(screen_width() * 0.70, screen_height() * HORIZON),
        height: 470.0 * menu_scale(),
    }
}

/// Ana menunun arka plani: ayni manzara, gunesin yerinde oyunun logosu
pub fn draw_menu_backdrop(time: f32) {
    draw_backdrop_scene(time, Some(menu_sun()));
}

/// Logo gunesini tabani ufukta olacak sekilde cizer
fn draw_menu_sun(sun: &MenuSun) {
    draw_logo_image(sun.base.x, sun.base.y - sun.height * 0.985, sun.height);
}

fn draw_backdrop_scene(time: f32, menu: Option<MenuSun>) {
    let (w, h) = (screen_width(), screen_height());
    if let Some((_, p)) = skin_part("backdrop") {
        // Ekrani kaplar (tasan kisim kirpilir), en-boy orani korunur
        let k = (w / p.src.w).max(h / p.src.h);
        let (sw, sh) = (w / k, h / k);
        let src = Rect::new((p.src.w - sw) / 2.0, (p.src.h - sh) / 2.0, sw, sh);
        blit(&p, src, Rect::new(0.0, 0.0, w, h), WHITE);
        if let Some(sun) = &menu {
            draw_menu_sun(sun);
        }
        return;
    }
    let horizon = h * HORIZON;

    // Gokyuzu gecisi
    let stops = [
        (0.0, Color::new(0.13, 0.15, 0.27, 1.0)),
        (0.45, Color::new(0.27, 0.25, 0.40, 1.0)),
        (0.75, Color::new(0.58, 0.42, 0.50, 1.0)),
        (0.93, Color::new(0.92, 0.66, 0.55, 1.0)),
        (1.0, Color::new(1.0, 0.80, 0.58, 1.0)),
    ];
    let bands = 72;
    for i in 0..bands {
        let f = i as f32 / (bands - 1) as f32;
        let mut c = stops[0].1;
        for k in 0..stops.len() - 1 {
            let (a, ca) = stops[k];
            let (b, cb) = stops[k + 1];
            if f >= a && f <= b {
                c = mix(ca, cb, (f - a) / (b - a));
            }
        }
        let y = horizon * i as f32 / bands as f32;
        draw_rectangle(0.0, y, w, horizon / bands as f32 + 1.0, c);
    }

    // Yildizlar (ust yarida, hafif parlayip soner)
    for i in 0..110u32 {
        let x = hash(i * 3 + 1) * w;
        let y = hash(i * 3 + 2) * horizon * 0.62;
        let twinkle = 0.55 + 0.45 * (time * (0.8 + hash(i * 7) * 1.6) + i as f32).sin();
        let fade = 1.0 - y / (horizon * 0.62);
        let s = if hash(i * 5) > 0.85 { 3.0 } else { 2.0 };
        draw_rectangle(x, y, s, s, Color::new(1.0, 1.0, 1.0, 0.75 * twinkle * fade));
    }

    // Gunes: ufukta yari batmis kare
    let sun_x = menu.map_or(w * 0.5, |s| s.base.x);
    // Tepe ve agaclarin acik birakacagi yari genislik (sadece menu gunesinde)
    let clear = menu.map_or(0.0, |s| s.height * 0.70);
    let (rings, ring_step) = menu.map_or((7, 26.0), |s| (10, s.height * 0.11));
    for r in (1..rings).rev() {
        let rr = 40.0 + r as f32 * ring_step;
        draw_rectangle(
            sun_x - rr,
            horizon - rr * 0.55,
            rr * 2.0,
            rr * 0.55 + 4.0,
            Color::new(1.0, 0.82, 0.55, 0.035),
        );
    }
    if menu.is_none() {
        draw_rectangle(sun_x - 46.0, horizon - 34.0, 92.0, 40.0, Color::new(1.0, 0.93, 0.72, 1.0));
    }

    // Bloklu bulutlar (yavasca kayar)
    let cloud = Color::new(0.33, 0.24, 0.32, 0.55);
    let cloud_top = Color::new(0.52, 0.38, 0.44, 0.35);
    for i in 0..14u32 {
        let cw = 90.0 + hash(i * 11) * 170.0;
        let ch = 26.0 + hash(i * 13) * 22.0;
        let speed = 6.0 + hash(i * 17) * 8.0;
        let span = w + cw + 200.0;
        let x = (hash(i * 19) * span + time * speed) % span - cw - 100.0;
        let y = 40.0 + hash(i * 23) * horizon * 0.55;
        draw_rectangle(x, y, cw, ch, cloud);
        draw_rectangle(x + cw * 0.15, y - ch * 0.45, cw * 0.5, ch * 0.5, cloud);
        draw_rectangle(x, y + ch - 6.0, cw, 6.0, cloud_top);
    }

    // Logo gunesi bulutlarin onunde: isinlari kapanmasin
    if let Some(sun) = &menu {
        draw_menu_sun(sun);
    }

    // Uzak tepe silueti (sisli)
    let block = 16.0;
    let cols = (w / block) as i32 + 2;
    for i in 0..cols {
        let fx = i as f32;
        if ((fx + 0.5) * block - sun_x).abs() < clear {
            continue;
        }
        let n = ((fx * 0.21).sin() * 1.6 + (fx * 0.07).cos() * 2.4).round().max(0.0);
        let top = horizon - n * block;
        draw_rectangle(fx * block, top, block, horizon - top + 1.0, Color::new(0.30, 0.22, 0.28, 1.0));
    }
    // Yakin arazi + agac siluetleri
    let ground = Color::new(0.12, 0.10, 0.13, 1.0);
    draw_rectangle(0.0, horizon, w, h - horizon, ground);
    let tree_block = 22.0;
    for i in 0..9u32 {
        let tx = hash(i * 29 + 3) * w;
        if (tx - sun_x).abs() < clear + tree_block {
            continue;
        }
        let trunk = 2.0 + (hash(i * 31) * 2.0).floor();
        let base = horizon;
        draw_rectangle(tx, base - trunk * tree_block, tree_block * 0.6, trunk * tree_block, ground);
        draw_rectangle(
            tx - tree_block * 1.2,
            base - (trunk + 2.0) * tree_block,
            tree_block * 3.0,
            tree_block * 2.0,
            ground,
        );
        draw_rectangle(
            tx - tree_block * 0.5,
            base - (trunk + 2.8) * tree_block,
            tree_block * 1.6,
            tree_block * 1.0,
            ground,
        );
    }
    // Ufuk parlamasi
    for k in 0..6 {
        let a = 0.10 - k as f32 * 0.016;
        draw_rectangle(0.0, horizon + k as f32 * 6.0, w, 6.0, Color::new(1.0, 0.70, 0.50, a));
    }
    // Hafif karartma: dugmeler one ciksin
    let dim = if menu.is_some() { 0.08 } else { 0.18 };
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.05, 0.03, 0.08, dim));
}

// ======================= LOGO GORSELI / PENCERE IKONU =======================
/// Oyunun logosu (saydam PNG, assets/logo.png) exe'nin icine gomulur.
const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

thread_local! {
    static LOGO_TEX: std::cell::OnceCell<Texture2D> = const { std::cell::OnceCell::new() };
}

fn logo_texture() -> Texture2D {
    LOGO_TEX.with(|c| {
        c.get_or_init(|| {
            let t = Texture2D::from_file_with_format(LOGO_PNG, Some(ImageFormat::Png));
            t.set_filter(FilterMode::Linear);
            t
        })
        .clone()
    })
}

/// Logo gorselini `cx` ortali, ustu `top` olacak sekilde `height` yuksekliginde cizer.
pub fn draw_logo_image(cx: f32, top: f32, height: f32) {
    if let Some((_, p)) = skin_part("logo") {
        let w = height * p.src.w / p.src.h.max(1.0);
        draw_part(&p, cx - w / 2.0, top, w, height, WHITE);
        return;
    }
    let t = logo_texture();
    let w = height * t.width() / t.height().max(1.0);
    draw_texture_ex(
        &t,
        cx - w / 2.0,
        top,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(w, height)),
            ..Default::default()
        },
    );
}

/// Pencere / gorev cubugu ikonu (assets/icon.png'den uretilmis ham RGBA)
pub fn window_icon() -> macroquad::miniquad::conf::Icon {
    macroquad::miniquad::conf::Icon {
        small: *include_bytes!("../assets/icon_16.rgba"),
        medium: *include_bytes!("../assets/icon_32.rgba"),
        big: *include_bytes!("../assets/icon_64.rgba"),
    }
}

// ======================= PIKSEL LOGO =======================
/// 5x7 bloklu harfler (sadece logoda gereken harfler)
fn glyph(c: char) -> Option<[&'static str; 7]> {
    Some(match c {
        'N' => ["10001", "11001", "11001", "10101", "10011", "10011", "10001"],
        'E' => ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
        'W' => ["10001", "10001", "10001", "10101", "10101", "11011", "10001"],
        'D' => ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
        'A' => ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
        'L' => ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
        'U' => ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
        'C' => ["01111", "10000", "10000", "10000", "10000", "10000", "01111"],
        'H' => ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
        'R' => ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
        'T' => ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
        'O' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        'S' => ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
        'I' => ["11111", "00100", "00100", "00100", "00100", "00100", "11111"],
        _ => return None,
    })
}

/// Logonun piksel cinsinden genisligi (bir "piksel" = `px` ekran pikseli)
pub fn logo_width(text: &str, px: f32) -> f32 {
    let cols: usize = text.chars().map(|c| if c == ' ' { 3 } else { 6 }).sum();
    (cols.saturating_sub(1)) as f32 * px
}

/// Altin renkli, bordo cerceveli, alta dogru kabartmali piksel yazi
pub fn draw_logo(text: &str, cx: f32, top: f32, px: f32) {
    let x0 = cx - logo_width(text, px) / 2.0;
    let depth = px * 0.9; // kabartma derinligi
    let outline = (px * 0.32).max(2.0);
    // Dolu hucreler
    let mut cells: Vec<(f32, f32, usize)> = Vec::new();
    let mut x = x0;
    for c in text.chars() {
        if c == ' ' {
            x += 3.0 * px;
            continue;
        }
        if let Some(g) = glyph(c.to_ascii_uppercase()) {
            for (row, line) in g.iter().enumerate() {
                for (col, b) in line.bytes().enumerate() {
                    if b == b'1' {
                        cells.push((x + col as f32 * px, top + row as f32 * px, row));
                    }
                }
            }
        }
        x += 6.0 * px;
    }
    // 1) Golge
    for &(cx, cy, _) in &cells {
        draw_rectangle(cx + px * 0.25, cy + depth + px * 0.35, px, px, Color::new(0.0, 0.0, 0.0, 0.25));
    }
    // 2) Bordo dis cerceve (yuz + kabartma birlikte)
    for &(cx, cy, _) in &cells {
        draw_rectangle(cx - outline, cy - outline, px + outline * 2.0, px + depth + outline * 2.0, MAROON);
    }
    // 3) Kabartma (koyu turuncu yan yuz)
    for &(cx, cy, _) in &cells {
        draw_rectangle(cx, cy + px * 0.5, px, px * 0.5 + depth, Color::new(0.78, 0.36, 0.16, 1.0));
    }
    // 4) On yuz: yukaridan asagi acik sariden turuncuya + parlak capraz seritler
    for &(cx, cy, row) in &cells {
        let t = row as f32 / 6.0;
        let face = mix(Color::new(1.0, 0.95, 0.66, 1.0), Color::new(0.98, 0.66, 0.24, 1.0), t);
        draw_rectangle(cx, cy, px, px, face);
        let shine = ((cx - x0) * 0.6 + (cy - top)) / px;
        if (shine as i32).rem_euclid(9) == 0 {
            draw_rectangle(cx, cy, px, px, Color::new(1.0, 1.0, 1.0, 0.22));
        }
    }
}

// ======================= YAZI (FONT) =======================
// Oyunun ve launcher'in BUTUN yazilari buradan cizilir / olculur; baska
// dosyada `draw_text` / `measure_text` kullanilmaz. Boylece font tek yerde
// degisir (ileride wgpu cizicisine gecerken de sadece burasi tasinir).
//
// Font: Pixelify Sans (SIL Open Font License 1.1, assets/fonts/OFL.txt).
// Turkce harfleri (c s g i I o u ve buyukleri) icerir; exe'nin icine gomulur.

/// Gomulu font dosyasi
pub const UI_FONT_TTF: &[u8] = include_bytes!("../assets/fonts/PixelifySans.ttf");

/// Cagiranin verdigi "boyut" -> fontun piksel boyu. Boyutlar eski
/// (macroquad varsayilan) fontla ayarlanmisti; bu oranla yazilar yaklasik
/// ayni genislikte kalir, boylece yerlesimler sigar.
pub const FONT_SCALE: f32 = 0.85;

/// Gomulu (varsayilan) fontun ayardaki adi
pub const DEFAULT_FONT: &str = "Pixelify Sans";

/// Windows'ta yuklu olabilen, Turkce harfleri iceren fontlar (ad, dosya).
/// Oyunla dagitilmaz: oyuncunun bilgisayarindan okunur.
const SYSTEM_FONTS: [(&str, &str); 9] = [
    ("Arial", "arial.ttf"),
    ("Segoe UI", "segoeui.ttf"),
    ("Verdana", "verdana.ttf"),
    ("Tahoma", "tahoma.ttf"),
    ("Calibri", "calibri.ttf"),
    ("Trebuchet MS", "trebuc.ttf"),
    ("Consolas", "consola.ttf"),
    ("Georgia", "georgia.ttf"),
    ("Comic Sans MS", "comic.ttf"),
];

/// Oyuncunun kendi fontlarinin klasoru (oyun: <oyun klasoru>/fonts)
static FONT_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Kendi fontlarin aranacagi klasor (bir kez ayarlanir)
pub fn set_font_dir(dir: std::path::PathBuf) {
    let _ = FONT_DIR.set(dir);
}

/// Secilebilir fontlar: once gomulu font, sonra bilgisayarda bulunan sistem
/// fontlari, sonra oyun klasorundeki `fonts/` icine konan .ttf / .otf dosyalari.
/// (ad, dosya yolu; gomulu fontta yol yok)
pub fn font_choices() -> Vec<(String, Option<std::path::PathBuf>)> {
    let mut out = vec![(DEFAULT_FONT.to_string(), None)];
    if let Some(win) = std::env::var_os("WINDIR") {
        let dir = std::path::Path::new(&win).join("Fonts");
        for (name, file) in SYSTEM_FONTS {
            let path = dir.join(file);
            if path.is_file() {
                out.push((name.to_string(), Some(path)));
            }
        }
    }
    if let Some(rd) = FONT_DIR.get().and_then(|d| std::fs::read_dir(d).ok()) {
        let mut own: Vec<(String, Option<std::path::PathBuf>)> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
            })
            .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), Some(p))))
            .filter(|(n, _)| !out.iter().any(|(o, _)| o == n))
            .collect();
        own.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        out.extend(own);
    }
    out
}

thread_local! {
    /// (yuklenen fontun adi, font). None: henuz yuklenmedi.
    static UI_FONT: std::cell::RefCell<Option<(String, Option<Font>)>> = const { std::cell::RefCell::new(None) };
    static FONT_CHOICE: std::cell::RefCell<String> = std::cell::RefCell::new(DEFAULT_FONT.to_string());
}

/// Arayuz fontunu secer (ayardaki ad). Bir sonraki yazida yuklenir; dosya
/// okunamazsa gomulu fonta duser.
pub fn set_ui_font(name: &str) {
    FONT_CHOICE.with(|c| *c.borrow_mut() = name.to_string());
}

fn load_font(name: &str) -> Option<Font> {
    let path = if name == DEFAULT_FONT {
        None
    } else {
        font_choices().into_iter().find(|(n, _)| n == name).and_then(|(_, p)| p)
    };
    if let Some(bytes) = path.and_then(|p| std::fs::read(p).ok()) {
        if let Ok(mut font) = load_ttf_font_from_bytes(&bytes) {
            // Piksel olmayan fontlar yumusak (dogrusal) suzgecle daha okunur
            font.set_filter(FilterMode::Linear);
            return Some(font);
        }
    }
    match load_ttf_font_from_bytes(UI_FONT_TTF) {
        Ok(mut font) => {
            // Yazilar tam piksele oturtulur; en yakin komsu = keskin piksel
            font.set_filter(FilterMode::Nearest);
            Some(font)
        }
        Err(_) => None,
    }
}

/// Fontu (ilk cagrida / secim degisince yukleyip) verir. Yuklenemezse None:
/// macroquad'in varsayilan fontuna duser (Turkce harfler o zaman kutu cikar).
fn with_font<R>(f: impl FnOnce(Option<&Font>) -> R) -> R {
    let choice = FONT_CHOICE.with(|c| c.borrow().clone());
    UI_FONT.with(|cell| {
        let stale = cell.borrow().as_ref().map_or(true, |(n, _)| *n != choice);
        if stale {
            let font = load_font(&choice);
            *cell.borrow_mut() = Some((choice, font));
        }
        let b = cell.borrow();
        f(b.as_ref().and_then(|(_, font)| font.as_ref()))
    })
}

/// Fontun bir "pikseli" em'in 1/10'u: 20, 30, 40 px'te her font pikseli tam
/// 2x2, 3x3, 4x4 ekran pikseline oturur (bulaniksiz, keskin piksel yazi).
const FONT_GRID: f32 = 10.0;

/// Boyut -> fontun gercek piksel boyu. Izgaraya (10'un katlari) yakin
/// boylar ona yapistirilir: dugmeler ve basliklar keskin cizilir; kucuk
/// yazilar (17 px alti) oldugu gibi kalir.
pub fn font_px(size: f32) -> u16 {
    let px = (size * FONT_SCALE).round().clamp(1.0, 400.0);
    let grid = (px / FONT_GRID).round() * FONT_GRID;
    let snapped = if grid >= 2.0 * FONT_GRID && (px - grid).abs() <= grid * 0.12 {
        grid
    } else {
        px
    };
    snapped as u16
}

thread_local! {
    /// Biriktirilen yazilar (bkz. `begin_text_batch`)
    static TEXT_BATCH: std::cell::RefCell<Option<Vec<(String, f32, f32, f32, Color)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Yazilari biriktirmeye basla: `flush_text_batch`e kadar `text` cizmez,
/// sonra hepsi art arda (tek cizim cagrisinda) cizilir. macroquad her ayri
/// cizim cagrisi icin kalici bir GPU tamponu (~0.7 MB) acar ve geri vermez;
/// sekil / yazi sekil / yazi diye giden kalabalik ekranlarda (doku editoru)
/// bu yuzlerce MB eder. Yazilar ayni bolgedeki sekillerin USTUNE cizilir.
pub fn begin_text_batch() {
    TEXT_BATCH.with(|b| {
        let mut b = b.borrow_mut();
        if b.is_none() {
            *b = Some(Vec::new());
        }
    });
}

/// Biriken yazilari simdi cizer (biriktirme suruyor)
pub fn flush_text_batch() {
    let items = TEXT_BATCH.with(|b| b.borrow_mut().as_mut().map(std::mem::take));
    for (s, x, y, size, color) in items.into_iter().flatten() {
        draw_text_now(&s, x, y, size, color);
    }
}

/// Biriktirmeyi bitirir (kalanlar cizilir)
pub fn end_text_batch() {
    flush_text_batch();
    TEXT_BATCH.with(|b| *b.borrow_mut() = None);
}

/// Yazi cizer. (x, y) yazinin SOL ALT cizgisi (baseline), eski `draw_text`
/// ile ayni. Konum tam piksele yuvarlanir (piksel font bulanmasin).
pub fn text(s: &str, x: f32, y: f32, size: f32, color: Color) -> TextDimensions {
    if s.is_empty() {
        return TextDimensions::default();
    }
    let queued = TEXT_BATCH.with(|b| match b.borrow_mut().as_mut() {
        Some(q) => {
            q.push((s.to_string(), x, y, size, color));
            true
        }
        None => false,
    });
    if queued {
        return measure(s, size);
    }
    draw_text_now(s, x, y, size, color)
}

fn draw_text_now(s: &str, x: f32, y: f32, size: f32, color: Color) -> TextDimensions {
    let color = text_tone(color);
    with_font(|font| {
        draw_text_ex(
            s,
            x.round(),
            y.round(),
            TextParams {
                font,
                font_size: font_px(size),
                font_scale: 1.0,
                color,
                ..Default::default()
            },
        )
    })
}

/// Yazinin boyutlari (genislik, yukseklik, baseline ustundeki kisim)
pub fn measure(s: &str, size: f32) -> TextDimensions {
    if s.is_empty() {
        return TextDimensions::default();
    }
    with_font(|font| measure_text(s, font, font_px(size), 1.0))
}

/// Buyuk harf yuksekligi (baseline ustu); yazilari dikey ortalamak icin
pub fn cap_height(size: f32) -> f32 {
    measure("H", size).offset_y
}

/// Yazinin genisligi
pub fn text_width(s: &str, size: f32) -> f32 {
    measure(s, size).width
}

/// Yazi `max_w`ye sigmazsa sonunu "..." ile kirpar
pub fn fit_text(s: &str, max_w: f32, size: f32) -> String {
    if text_width(s, size) <= max_w {
        return s.to_string();
    }
    // Sigan en uzun bas kisim ikili aramayla (harf harf kisaltmak uzun
    // yollarda her karede yuzlerce olcum demekti)
    let ends: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
    let fits = |n: usize| text_width(&format!("{}...", &s[..ends[n]]), size) <= max_w;
    let (mut lo, mut hi) = (0usize, ends.len() - 1);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    format!("{}...", s[..ends[lo]].trim_end())
}

/// Golgeli yazi
pub fn shadow_text(s: &str, x: f32, y: f32, size: f32, color: Color) {
    // Engine: duz yazi (golgesiz)
    if engine_style() {
        text(s, x, y, size, color);
        return;
    }
    let off = (size / 12.0).max(1.5).round();
    text(s, x + off, y + off, size, TEXT_SHADOW);
    text(s, x, y, size, color);
}

/// `cx`e ortali golgeli yazi
pub fn centered_shadow_text(s: &str, cx: f32, y: f32, size: f32, color: Color) {
    let w = text_width(s, size);
    shadow_text(s, cx - w / 2.0, y, size, color);
}

/// `cx`e ortali yazi (golgesiz)
pub fn centered_text(s: &str, cx: f32, y: f32, size: f32, color: Color) {
    let w = text_width(s, size);
    text(s, cx - w / 2.0, y, size, color);
}

/// Fontun karakter tablosu (GPU gerekmez; sunucu / test / giris suzgeci icin)
fn glyph_table() -> &'static fontdue::Font {
    static TABLE: std::sync::OnceLock<fontdue::Font> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        fontdue::Font::from_bytes(UI_FONT_TTF, fontdue::FontSettings::default()).expect("gomulu font okunamadi")
    })
}

/// Font bu karakteri cizebiliyor mu (bosluk dahil; kontrol karakterleri hayir)
pub fn has_glyph(c: char) -> bool {
    c == ' ' || (!c.is_control() && glyph_table().lookup_glyph_index(c) != 0)
}

/// Yazinin butun karakterleri cizilebiliyor mu
pub fn renderable(s: &str) -> bool {
    s.chars().all(|c| c == '\n' || has_glyph(c))
}

// ======================= DUGMELER / PANELLER =======================

/// Kalin bordo cerceveli dugme. Tiklandiysa true.
pub fn draw_button(
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    mouse: Vec2,
    clicked: bool,
    style: Style,
    enabled: bool,
) -> bool {
    let hover = enabled && mouse.x >= x && mouse.x <= x + w && mouse.y >= y && mouse.y <= y + h;
    let pressed = hover && is_mouse_button_down(MouseButton::Left);
    let key = button_key("button", style, enabled, hover, pressed);
    draw_button_with(key, label, x, y, w, h, style, enabled, hover);
    hover && clicked
}

/// Dugmenin durumuna gore doku anahtari: <on ek>[_primary|_danger][_hover|_pressed]
/// ya da <on ek>_disabled. Sekmeler "tab" on ekini kullanir.
pub fn button_key(prefix: &str, style: Style, enabled: bool, hover: bool, pressed: bool) -> &'static str {
    match (prefix, style) {
        _ if !enabled => "button_disabled",
        ("tab", _) if hover => "tab_hover",
        ("tab", _) => "tab",
        (_, Style::Danger) if hover => "button_danger_hover",
        (_, Style::Danger) => "button_danger",
        (_, Style::Primary | Style::Hero) if hover => "button_primary_hover",
        (_, Style::Primary | Style::Hero) => "button_primary",
        _ if pressed => "button_pressed",
        _ if hover => "button_hover",
        _ => "button",
    }
}

/// Ayarlar sekmesi: dugme gibi, secili olan cerceveli. Tiklandiysa true.
pub fn draw_tab_button(label: &str, x: f32, y: f32, w: f32, h: f32, mouse: Vec2, clicked: bool, selected: bool) -> bool {
    let hover = mouse.x >= x && mouse.x <= x + w && mouse.y >= y && mouse.y <= y + h;
    if engine_style() {
        // Unity sekmesi: secili olan acik zemin + mavi ust cizgi
        let bg = if selected {
            flat::PANEL
        } else if hover {
            flat::BUTTON_PRESSED
        } else {
            flat::HEADER
        };
        draw_rectangle(x, y, w, h, bg);
        draw_rectangle_lines(x, y, w, h, 1.0, flat::BORDER);
        if selected {
            draw_rectangle(x, y, w, 2.0, flat::ACCENT_HOVER);
        }
        flat_label(label, x, y, w, h, if selected { flat::TEXT_BRIGHT } else { flat::TEXT });
        return hover && clicked;
    }
    let key = button_key("tab", Style::Normal, true, hover, false);
    draw_button_with(key, label, x, y, w, h, Style::Normal, true, hover);
    if selected && !draw_skin("tab_selected", x - 3.0, y - 3.0, w + 6.0, h + 6.0) {
        draw_rectangle_lines(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 3.0, GOLD);
    }
    hover && clicked
}

fn draw_button_with(
    key: &str,
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    style: Style,
    enabled: bool,
    hover: bool,
) {
    if engine_style() {
        draw_flat_button(label, x, y, w, h, style, enabled, hover);
        return;
    }
    let bottom = (h * 0.09).clamp(3.0, 6.0);
    let inset = 3.0 + 3.0;
    match skin_part(key) {
        Some((found, p)) => {
            // Paket "button_disabled" vermediyse normal dugme soluk cizilir
            let tint = if !enabled && found != "button_disabled" {
                Color::new(0.6, 0.6, 0.6, 1.0)
            } else {
                WHITE
            };
            draw_part(&p, x, y, w, h, tint);
        }
        None => draw_button_shape(x, y, w, h, style, enabled, hover),
    }
    // Yazi dugmeye sigmazsa kuculur
    let largest = if style == Style::Hero { 60.0 } else { 32.0 };
    let mut size = (h * 0.50).clamp(16.0, largest);
    let mut d = measure(label, size);
    while d.width > w - inset * 2.0 - 10.0 && size > 12.0 {
        size -= 1.0;
        d = measure(label, size);
    }
    let color = if enabled { WHITE } else { Color::new(0.80, 0.76, 0.72, 1.0) };
    // Dikey ortalama buyuk harf yuksekligine gore: noktali / sapkali harfler
    // (I, O, U ...) yaziyi kaydirmasin
    shadow_text(
        label,
        x + (w - d.width) / 2.0,
        y + (h - bottom) / 2.0 + cap_height(size) / 2.0,
        size,
        color,
    );
}

/// Engine dugme yazisi: kucuk, ortali, golgesiz
fn flat_label(label: &str, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let mut size = (h * 0.44).clamp(14.0, 20.0);
    let mut d = measure(label, size);
    while d.width > w - 12.0 && size > 11.0 {
        size -= 1.0;
        d = measure(label, size);
    }
    text(label, (x + (w - d.width) / 2.0).round(), (y + h / 2.0 + cap_height(size) / 2.0).round(), size, color);
}

/// Unity benzeri duz dugme: gri yuz, ince koyu kenar, ustte ince parlak cizgi
#[allow(clippy::too_many_arguments)]
fn draw_flat_button(label: &str, x: f32, y: f32, w: f32, h: f32, style: Style, enabled: bool, hover: bool) {
    let pressed = hover && is_mouse_button_down(MouseButton::Left);
    let face = match (style, enabled) {
        (_, false) => flat::BUTTON_DISABLED,
        (Style::Primary | Style::Hero, _) if hover => flat::ACCENT_HOVER,
        (Style::Primary | Style::Hero, _) => flat::ACCENT,
        (Style::Danger, _) if hover => flat::DANGER_HOVER,
        (Style::Danger, _) => flat::DANGER,
        _ if pressed => flat::BUTTON_PRESSED,
        _ if hover => flat::BUTTON_HOVER,
        _ => flat::BUTTON,
    };
    draw_rectangle(x, y, w, h, flat::BORDER);
    draw_rectangle(x + 1.0, y + 1.0, w - 2.0, h - 2.0, face);
    if enabled && !pressed {
        draw_rectangle(x + 1.0, y + 1.0, w - 2.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.08));
    }
    let tc = if enabled { flat::TEXT_BRIGHT } else { flat::TEXT_MUTED };
    flat_label(label, x, y, w, h, tc);
}

/// Kodla cizilen dugme (paket dokusu yoksa)
fn draw_button_shape(x: f32, y: f32, w: f32, h: f32, style: Style, enabled: bool, hover: bool) {
    let (face, face_hover, dark, line) = match style {
        Style::Danger => (RED, RED_HOVER, RED_DARK, RED_LINE),
        Style::Primary => (ORANGE, ORANGE_HOVER, ORANGE_DARK, GOLD),
        Style::Hero => (ORANGE_HOVER, mix(ORANGE_HOVER, WHITE, 0.22), ORANGE_DARK, CREAM),
        Style::Normal => (ORANGE, ORANGE_HOVER, ORANGE_DARK, CREAM),
    };
    let (face, dark, line) = if !enabled {
        (
            Color::new(0.47, 0.40, 0.37, 1.0),
            Color::new(0.33, 0.26, 0.25, 1.0),
            Color::new(0.62, 0.56, 0.50, 1.0),
        )
    } else if hover {
        (face_hover, dark, WHITE)
    } else {
        (face, dark, line)
    };
    let border = 3.0;
    let bottom = (h * 0.09).clamp(3.0, 6.0);
    draw_rectangle(x, y, w, h, MAROON);
    draw_rectangle(x + border, y + border, w - border * 2.0, h - border * 2.0, dark);
    draw_rectangle(x + border, y + border, w - border * 2.0, h - border * 2.0 - bottom, face);
    // Ic ince cizgi
    let inset = border + 3.0;
    draw_rectangle_lines(
        x + inset,
        y + inset,
        w - inset * 2.0,
        h - inset * 2.0 - bottom + 1.0,
        if style == Style::Primary && enabled { 3.0 } else { 2.0 },
        line,
    );
}

/// Kare simge dugmesi (icini cagiran cizer). Tiklandiysa true.
pub fn icon_button(x: f32, y: f32, s: f32, mouse: Vec2, clicked: bool) -> (bool, bool) {
    let hover = mouse.x >= x && mouse.x <= x + s && mouse.y >= y && mouse.y <= y + s;
    draw_button("", x, y, s, s, mouse, false, Style::Normal, true);
    (hover && clicked, hover)
}

/// Yari saydam koyu kahve panel, bordo cerceve
pub fn draw_panel(x: f32, y: f32, w: f32, h: f32) {
    draw_panel_keyed("panel", x, y, w, h);
}

/// Panel; paket `key` parcasini verdiyse onu cizer (or. "tooltip")
pub fn draw_panel_keyed(key: &str, x: f32, y: f32, w: f32, h: f32) {
    if engine_style() {
        // Ipucu: koyu kutu; panel: gri zemin, ince koyu kenar
        let fill = if key == "tooltip" { Color::new(0.11, 0.11, 0.11, 0.97) } else { flat::PANEL };
        draw_rectangle(x, y, w, h, flat::BORDER);
        draw_rectangle(x + 1.0, y + 1.0, w - 2.0, h - 2.0, fill);
        return;
    }
    if draw_skin(key, x, y, w, h) {
        return;
    }
    draw_rectangle(x + 5.0, y + 7.0, w, h, Color::new(0.0, 0.0, 0.0, 0.30));
    draw_rectangle(x, y, w, h, MAROON);
    draw_rectangle(x + 3.0, y + 3.0, w - 6.0, h - 6.0, Color::new(0.17, 0.11, 0.12, 0.94));
    draw_rectangle_lines(x + 6.0, y + 6.0, w - 12.0, h - 12.0, 1.0, Color::new(0.85, 0.60, 0.36, 0.45));
}

/// Yazi kutusu zemini
pub fn draw_field(x: f32, y: f32, w: f32, h: f32, focused: bool, hover: bool) {
    if engine_style() {
        let edge = if focused {
            flat::ACCENT_HOVER
        } else if hover {
            flat::BUTTON_HOVER
        } else {
            flat::BORDER
        };
        draw_rectangle(x, y, w, h, edge);
        draw_rectangle(x + 1.0, y + 1.0, w - 2.0, h - 2.0, flat::FIELD);
        return;
    }
    let key = if focused {
        "field_focused"
    } else if hover {
        "field_hover"
    } else {
        "field"
    };
    if draw_skin(key, x, y, w, h) {
        return;
    }
    draw_rectangle(x, y, w, h, MAROON);
    draw_rectangle(x + 3.0, y + 3.0, w - 6.0, h - 6.0, Color::new(0.10, 0.06, 0.07, 1.0));
    let edge = if focused {
        GOLD
    } else if hover {
        Color::new(0.95, 0.75, 0.50, 0.8)
    } else {
        Color::new(0.70, 0.45, 0.30, 0.6)
    };
    draw_rectangle_lines(x + 5.0, y + 5.0, w - 10.0, h - 10.0, if focused { 2.0 } else { 1.0 }, edge);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_labels() {
        assert_eq!(version_label("0.1.0-pre-alpha"), "Pre-Alpha v0.1.0");
        assert_eq!(version_label("0.4.0"), "v0.4.0");
        assert_eq!(version_label("1.2.0-beta"), "Beta v1.2.0");
    }

    fn area(parts: &[(Rect, Rect)]) -> f32 {
        parts.iter().map(|(_, d)| d.w * d.h).sum()
    }

    #[test]
    fn nine_slice_keeps_corners_and_fills_dest() {
        // 16x20 doku, kenarlar 7,7,7,11; 100x56 hedef
        let dest = Rect::new(10.0, 20.0, 100.0, 56.0);
        let p = nine_slice(dest, 16.0, 20.0, [7.0, 7.0, 7.0, 11.0], 1.0);
        assert_eq!(p.len(), 9);
        // Sol ust kose aynen kopyalanir
        assert_eq!(p[0].0, Rect::new(0.0, 0.0, 7.0, 7.0));
        assert_eq!(p[0].1, Rect::new(10.0, 20.0, 7.0, 7.0));
        // Sag alt kose dokunun sag altindan, hedefin sag altina
        assert_eq!(p[8].0, Rect::new(9.0, 9.0, 7.0, 11.0));
        assert_eq!(p[8].1, Rect::new(103.0, 65.0, 7.0, 11.0));
        // Orta gerilir
        assert_eq!(p[4].0, Rect::new(7.0, 7.0, 2.0, 2.0));
        assert_eq!(p[4].1, Rect::new(17.0, 27.0, 86.0, 38.0));
        assert!((area(&p) - 100.0 * 56.0).abs() < 1e-3);
    }

    #[test]
    fn nine_slice_scale_and_small_dest() {
        // Olcek 2: kenarlar ekranda iki kat
        let p = nine_slice(Rect::new(0.0, 0.0, 40.0, 40.0), 6.0, 6.0, [2.0; 4], 2.0);
        assert_eq!(p[0].1, Rect::new(0.0, 0.0, 4.0, 4.0));
        assert_eq!(p[4].1, Rect::new(4.0, 4.0, 32.0, 32.0));
        // Hedef kenarlardan kucuk: kenarlar oranli kuculur, orta kaybolur, tasma yok
        let p = nine_slice(Rect::new(0.0, 0.0, 10.0, 6.0), 16.0, 20.0, [7.0, 7.0, 7.0, 11.0], 1.0);
        assert!(p.iter().all(|(_, d)| d.x >= 0.0 && d.x + d.w <= 10.0 + 1e-4 && d.y + d.h <= 6.0 + 1e-4));
        assert!((area(&p) - 60.0).abs() < 1e-3);
        // Kenarsiz: tek parca
        assert_eq!(nine_slice(Rect::new(0.0, 0.0, 5.0, 5.0), 4.0, 4.0, [0.0; 4], 1.0).len(), 1);
    }

    #[test]
    fn border_validation() {
        assert!(valid_border(16.0, 20.0, [7.0, 7.0, 7.0, 11.0]));
        assert!(!valid_border(16.0, 20.0, [8.0, 7.0, 8.0, 11.0]));
        assert!(!valid_border(16.0, 20.0, [7.0, 9.0, 7.0, 11.0]));
        assert!(!valid_border(16.0, 20.0, [-1.0, 0.0, 0.0, 0.0]));
        assert!(!valid_border(16.0, 20.0, [f32::NAN, 0.0, 0.0, 0.0]));
    }

    #[test]
    fn font_covers_ascii_and_turkish() {
        for c in (0x20u8..0x7F).map(char::from) {
            assert!(has_glyph(c), "fontta yok: {:?}", c);
        }
        for c in "çğıöşüÇĞİÖŞÜâîûÂÎÛ".chars() {
            assert!(has_glyph(c), "fontta yok: {:?}", c);
        }
        assert!(!has_glyph('\n') && !has_glyph('\u{7}'));
        assert!(renderable("Dünyayı Oluştur") && !renderable("Ж😀"));
        assert_eq!(font_px(16.0), 14);
        assert_eq!(font_px(20.0), 17);
        // Izgaraya yakin boylar keskin katlara yapisir
        assert_eq!(font_px(24.0), 20);
        assert_eq!(font_px(26.0), 20);
        assert_eq!(font_px(36.0), 30);
        assert_eq!(font_px(48.0), 40);
    }

    /// Kaynak dosyadaki string sabitlerinin icerigi (yorumlar ve char
    /// sabitleri atlanir; kaba ama UI metinleri icin yeterli)
    fn string_literals(src: &str) -> Vec<String> {
        let chars: Vec<char> = src.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '/' if chars.get(i + 1) == Some(&'/') => {
                    while i < chars.len() && chars[i] != '\n' {
                        i += 1;
                    }
                }
                // Char sabiti: 'x' ya da '\x'; omur ('a) degil
                '\'' if chars.get(i + 1) == Some(&'\\') || chars.get(i + 2) == Some(&'\'') => {
                    i += 2;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                }
                '"' => {
                    let mut s = String::new();
                    i += 1;
                    while i < chars.len() && chars[i] != '"' {
                        if chars[i] == '\\' {
                            i += 1;
                        }
                        if let Some(c) = chars.get(i) {
                            s.push(*c);
                        }
                        i += 1;
                    }
                    out.push(s);
                    i += 1;
                }
                _ => i += 1,
            }
        }
        out
    }

    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn every_ui_string_in_sources_is_renderable() {
        // Testler disindaki butun kaynak kodun string sabitleri: icindeki her
        // harf gomulu fontta olmali (yoksa oyunda kutu cizilir)
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rs_files(&root, &mut files);
        assert!(files.len() > 20);
        let mut turkish_seen = 0;
        for f in files {
            if f.file_name().is_some_and(|n| n == "tests.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&f).unwrap();
            let code = src.split("#[cfg(test)]").next().unwrap_or("");
            for lit in string_literals(code) {
                let bad: Vec<char> = lit.chars().filter(|c| !c.is_ascii() && !has_glyph(*c)).collect();
                assert!(bad.is_empty(), "{}: fontta olmayan harf {:?} in {:?}", f.display(), bad, lit);
                turkish_seen += lit.chars().filter(|c| "çğıöşüÇĞİÖŞÜ".contains(*c)).count();
            }
        }
        // Tarayici gercekten metinleri buluyor mu
        assert!(turkish_seen > 100, "{}", turkish_seen);
    }

    #[test]
    fn string_literal_scanner() {
        let lits = string_literals("let a = '\"'; // \"yorum\"\nf(\"Dünya \\\"x\\\"\", 'ş', \"İ\"); fn g<'a>() {}");
        assert_eq!(lits, vec!["Dünya \"x\"".to_string(), "İ".to_string()]);
    }

    #[test]
    fn part_specs_are_consistent() {
        for p in UI_PARTS {
            if let Some(parent) = p.parent {
                assert!(part_spec(parent).is_some(), "{} -> {}", p.key, parent);
            }
            if let Some(b) = p.border {
                for i in 0..4 {
                    assert!(p.pad[i] <= b[i], "{} pad", p.key);
                }
            }
            assert_eq!(UI_PARTS.iter().filter(|q| q.key == p.key).count(), 1, "{}", p.key);
        }
        assert_eq!(button_key("button", Style::Normal, true, true, true), "button_pressed");
        assert_eq!(button_key("button", Style::Danger, false, false, false), "button_disabled");
        assert_eq!(button_key("tab", Style::Normal, true, true, false), "tab_hover");
    }
}
