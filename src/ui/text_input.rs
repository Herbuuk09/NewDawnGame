//! Ortak yazi kutusu: oyunun, doku editorunun, launcher'in ve NewDawn
//! Engine'in butun yazi alanlari bunu kullanir (tek uygulama).
//!
//! Masaustu yazi duzenleyicisi gibi davranir: imlec ve secim, Ctrl+A / C /
//! X / V / Z / Y (macOS'ta Command), Ctrl+Shift+Z, kelime kelime gezinme /
//! silme, Home / End, Shift ile secim, fareyle tikla / surukle / cift tik
//! (kelime) / uc tik (hepsi), sag tik menusu (Kopyala, Kes, Yapistir,
//! Tumunu Sec), geri al / yinele, tek satirda yatay, cok satirda dikey
//! kaydirma (satirlar sarilir).
//!
//! Yazi karakter kumesi sinirlarinda islenir (UTF-8 asla bolunmez; birlesen
//! isaretler, emoji degistiricileri ve bayraklar tek parca). AltGr (Ctrl+Alt)
//! ile yazilan harfler kisayol sayilmaz.
//!
//! Duzenleme modeli (TextInput'un yazi / imlec / secim / gecmis islemleri ve
//! `layout_rows`) cizimden bagimsizdir; testlerle sinanir. Sadece
//! `handle_keys`, `handle_mouse`, `draw` ve `draw_overlay` macroquad'a dokunur.
//! Bu dosya yalnizca `crate::theme`e dayanir: launcher da #[path] ile alir.
// Oyun, Engine ve launcher bu parcanin farkli kisimlarini kullanir
#![allow(dead_code)]
use crate::theme;
use macroquad::prelude::*;
use std::cell::RefCell;

// ======================= KARAKTER KUMELERI =======================

/// Onceki karaktere yapisan karakter (birlesen isaretler, degistiriciler)
fn is_extender(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x200D
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn is_regional(c: char) -> bool {
    (0x1F1E6..=0x1F1FF).contains(&(c as u32))
}

/// `i`den (bir sinir) sonraki kume siniri
pub fn next_boundary(s: &str, i: usize) -> usize {
    let mut j = i;
    let Some(c0) = s[i..].chars().next() else {
        return s.len();
    };
    j += c0.len_utf8();
    if c0 == '\n' {
        return j;
    }
    let mut prev = c0;
    if is_regional(c0) {
        if let Some(c) = s[j..].chars().next().filter(|c| is_regional(*c)) {
            j += c.len_utf8();
            prev = c;
        }
    }
    while let Some(c) = s[j..].chars().next() {
        if c != '\n' && (is_extender(c) || prev == '\u{200D}') {
            j += c.len_utf8();
            prev = c;
        } else {
            break;
        }
    }
    j
}

fn line_start(s: &str, i: usize) -> usize {
    s[..i].rfind('\n').map_or(0, |p| p + 1)
}

fn line_end(s: &str, i: usize) -> usize {
    s[i..].find('\n').map_or(s.len(), |p| i + p)
}

/// `i`den onceki kume siniri
pub fn prev_boundary(s: &str, i: usize) -> usize {
    if i == 0 {
        return 0;
    }
    let start = line_start(s, i);
    if start == i {
        return i - 1; // satir sonu (\n tek bayt)
    }
    let mut b = start;
    loop {
        let n = next_boundary(s, b);
        if n >= i {
            return b;
        }
        b = n;
    }
}

/// `i`yi (bayt) en yakin alttaki kume sinirina indirir
fn snap_down(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    let mut b = line_start(s, i);
    while b < i {
        let n = next_boundary(s, b);
        if n > i {
            return b;
        }
        b = n;
    }
    b
}

/// `i`yi en yakin ustteki kume sinirina cikarir
fn snap_up(s: &str, i: usize) -> usize {
    let d = snap_down(s, i);
    if d == i.min(s.len()) {
        d
    } else {
        next_boundary(s, d)
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Karakter sinifi: kelime, bosluk, isaret (kelime atlama / cift tik)
fn class(c: char) -> u8 {
    if is_word(c) {
        0
    } else if c.is_whitespace() {
        1
    } else {
        2
    }
}

fn char_before(s: &str, i: usize) -> Option<char> {
    s[..i].chars().next_back()
}

fn char_at(s: &str, i: usize) -> Option<char> {
    s[i..].chars().next()
}

/// Ctrl+Sol: onceki kelimenin basi (satir basinda onceki satirin sonu)
pub fn word_left(s: &str, i: usize) -> usize {
    if i == 0 {
        return 0;
    }
    if char_before(s, i) == Some('\n') {
        return i - 1;
    }
    let mut j = i;
    while let Some(c) = char_before(s, j).filter(|c| *c != '\n' && c.is_whitespace()) {
        j -= c.len_utf8();
    }
    if let Some(k) = char_before(s, j).filter(|c| *c != '\n').map(class) {
        while let Some(c) = char_before(s, j).filter(|c| *c != '\n' && class(*c) == k) {
            j -= c.len_utf8();
        }
    }
    snap_down(s, j)
}

/// Ctrl+Sag: sonraki kelimenin basi (satir sonunda sonraki satirin basi)
pub fn word_right(s: &str, i: usize) -> usize {
    match char_at(s, i) {
        None => return s.len(),
        Some('\n') => return i + 1,
        _ => {}
    }
    let mut j = i;
    let k = class(char_at(s, j).unwrap_or(' '));
    while let Some(c) = char_at(s, j).filter(|c| *c != '\n' && class(*c) == k) {
        j += c.len_utf8();
    }
    while let Some(c) = char_at(s, j).filter(|c| *c != '\n' && c.is_whitespace()) {
        j += c.len_utf8();
    }
    snap_up(s, j)
}

/// Cift tik: `i`deki kelimenin (ya da ayni sinif dizisinin) araligi
pub fn word_at(s: &str, i: usize) -> (usize, usize) {
    let (ls, le) = (line_start(s, i), line_end(s, i));
    if ls == le {
        return (i, i);
    }
    // Satir sonundaysa son karakteri al
    let at = if i >= le { prev_boundary(s, le) } else { i };
    let k = class(char_at(s, at).unwrap_or(' '));
    let mut a = at;
    while let Some(c) = char_before(s, a).filter(|c| *c != '\n' && class(*c) == k) {
        a -= c.len_utf8();
    }
    let mut b = at;
    while let Some(c) = char_at(s, b).filter(|c| *c != '\n' && class(*c) == k) {
        b += c.len_utf8();
    }
    (snap_down(s, a), snap_up(s, b))
}

// ======================= YERLESIM =======================

/// Gorunen bir satir: yazidaki bayt araligi (\n haric) ve her kume
/// sinirinin x konumu (ilk: (start, 0), son: (end, genislik))
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub start: usize,
    pub end: usize,
    pub xs: Vec<(usize, f32)>,
}

impl Row {
    pub fn width(&self) -> f32 {
        self.xs.last().map_or(0.0, |p| p.1)
    }

    /// Sinirin x konumu (sinir degilse alttaki sinirin)
    pub fn x_of(&self, i: usize) -> f32 {
        match self.xs.binary_search_by(|p| p.0.cmp(&i)) {
            Ok(k) => self.xs[k].1,
            Err(0) => 0.0,
            Err(k) => self.xs[k - 1].1,
        }
    }

    /// x'e en yakin sinir
    pub fn index_at(&self, x: f32) -> usize {
        let mut best = (self.start, f32::MAX);
        for &(b, bx) in &self.xs {
            let d = (bx - x).abs();
            if d < best.1 {
                best = (b, d);
            }
        }
        best.0
    }
}

/// Yaziyi satirlara boler. `wrap`: bu genislige sigmayan satirlar kelime
/// sinirindan (kelime tek basina sigmiyorsa harften) sarilir. `measure` bir
/// yazinin piksel genisligi (toplanabilir olmali: macroquad oyle olcer).
pub fn layout_rows(text: &str, wrap: Option<f32>, measure: &dyn Fn(&str) -> f32) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut ls = 0;
    loop {
        let le = line_end(text, ls);
        // Kumeler: (bas, son, genislik, bosluk mu)
        let mut cl: Vec<(usize, usize, f32, bool)> = Vec::new();
        let mut b = ls;
        while b < le {
            let n = next_boundary(text, b).min(le);
            let part = &text[b..n];
            cl.push((b, n, measure(part), part.chars().all(char::is_whitespace)));
            b = n;
        }
        let mut push_row = |from: usize, to: usize, cl: &[(usize, usize, f32, bool)]| {
            let start = if from < cl.len() { cl[from].0 } else { le };
            let mut xs = vec![(start, 0.0)];
            let mut x = 0.0;
            for c in &cl[from..to] {
                x += c.2;
                xs.push((c.1, x));
            }
            let end = xs.last().map_or(start, |p| p.0);
            rows.push(Row { start, end, xs });
        };
        let mut first = 0;
        if let Some(w) = wrap {
            let mut x = 0.0;
            let mut ws_end = 0; // son boslugun ardindaki kume
            for k in 0..cl.len() {
                let (_, _, cw, space) = cl[k];
                if !space && k > first && x + cw > w {
                    let brk = if ws_end > first { ws_end } else { k };
                    push_row(first, brk, &cl);
                    first = brk;
                    x = cl[brk..k].iter().map(|c| c.2).sum();
                    ws_end = first;
                }
                x += cw;
                if space {
                    ws_end = k + 1;
                }
            }
        }
        push_row(first, cl.len(), &cl);
        if le >= text.len() {
            break;
        }
        ls = le + 1;
    }
    rows
}

/// Bayt konumunun satiri (sarilan satir siniri sonraki satirin basi sayilir)
pub fn row_of(rows: &[Row], i: usize) -> usize {
    rows.iter().rposition(|r| r.start <= i).unwrap_or(0)
}

// ======================= PANO =======================

/// Pano (testlerde sahtesi kullanilir)
pub trait Clipboard {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: &str);
}

/// Isletim sisteminin panosu
pub struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn get(&mut self) -> Option<String> {
        os_clipboard::get().map(|s| normalize(&s))
    }

    fn set(&mut self, text: &str) {
        // Windows panosu satir sonlarini CRLF ister
        #[cfg(windows)]
        let text = &text.replace('\n', "\r\n");
        os_clipboard::set(text);
    }
}

/// Windows panosu dogrudan (miniquad'in pano kodu yazarken bellegin kilidini
/// yanlis acar: kopyalanan yazi panoya ulasmayabiliyor; okurken de kilidi
/// birakmiyor). Diger sistemlerde miniquad'inki.
pub mod os_clipboard {
    #[cfg(windows)]
    mod win {
        pub const CF_UNICODETEXT: u32 = 13;
        pub const GMEM_MOVEABLE: u32 = 0x0002;
        #[link(name = "user32")]
        extern "system" {
            pub fn OpenClipboard(owner: isize) -> i32;
            pub fn CloseClipboard() -> i32;
            pub fn EmptyClipboard() -> i32;
            pub fn GetClipboardData(format: u32) -> isize;
            pub fn SetClipboardData(format: u32, mem: isize) -> isize;
        }
        #[link(name = "kernel32")]
        extern "system" {
            pub fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
            pub fn GlobalLock(mem: isize) -> *mut u8;
            pub fn GlobalUnlock(mem: isize) -> i32;
            pub fn GlobalSize(mem: isize) -> usize;
            pub fn GlobalFree(mem: isize) -> isize;
        }

        /// Pano baska bir program tarafindan kisa sure acik olabilir: birkac deneme
        pub fn open() -> bool {
            for _ in 0..10 {
                if unsafe { OpenClipboard(0) } != 0 {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            false
        }
    }

    /// Panodaki yazi (yoksa None)
    #[cfg(windows)]
    pub fn get() -> Option<String> {
        use win::*;
        if !open() {
            return None;
        }
        let out = unsafe {
            let h = GetClipboardData(CF_UNICODETEXT);
            if h == 0 {
                None
            } else {
                let p = GlobalLock(h) as *const u16;
                if p.is_null() {
                    None
                } else {
                    // GlobalSize bayt: u16 sayisi yarisi; ilk 0'da biter
                    let n = GlobalSize(h) / 2;
                    let s = std::slice::from_raw_parts(p, n);
                    let len = s.iter().position(|c| *c == 0).unwrap_or(n);
                    let text = String::from_utf16_lossy(&s[..len]);
                    GlobalUnlock(h);
                    Some(text)
                }
            }
        };
        unsafe { CloseClipboard() };
        out
    }

    /// Yaziyi panoya koyar
    #[cfg(windows)]
    pub fn set(text: &str) {
        use win::*;
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        if !open() {
            return;
        }
        unsafe {
            EmptyClipboard();
            let bytes = wide.len() * 2;
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if h != 0 {
                let p = GlobalLock(h);
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, p, bytes);
                    GlobalUnlock(h);
                    if SetClipboardData(CF_UNICODETEXT, h) == 0 {
                        GlobalFree(h);
                    }
                } else {
                    GlobalFree(h);
                }
            }
            CloseClipboard();
        }
    }

    #[cfg(not(windows))]
    pub fn get() -> Option<String> {
        macroquad::miniquad::window::clipboard_get()
    }

    #[cfg(not(windows))]
    pub fn set(text: &str) {
        macroquad::miniquad::window::clipboard_set(text);
    }
}

/// Disaridan gelen yazi: satir sonlari tek \n
pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// ======================= TUSLAR =======================

/// Yazi kutusunun anladigi tuslar
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Enter,
    Insert,
    A,
    C,
    V,
    X,
    Y,
    Z,
}

/// Tus basimi: `cmd` Ctrl (macOS'ta Command)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub key: Key,
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyPress {
    pub fn new(key: Key) -> KeyPress {
        KeyPress { key, cmd: false, shift: false, alt: false }
    }
    pub fn cmd(mut self) -> KeyPress {
        self.cmd = true;
        self
    }
    pub fn shift(mut self) -> KeyPress {
        self.shift = true;
        self
    }
    pub fn alt(mut self) -> KeyPress {
        self.alt = true;
        self
    }
    /// Kisayol mu (AltGr = Ctrl+Alt kisayol degil)
    fn shortcut(&self) -> bool {
        self.cmd && !self.alt
    }
}

/// (tus, macroquad tusu, ikinci tus, basili tutunca tekrar eder mi)
const POLL: [(Key, KeyCode, Option<KeyCode>, bool); 18] = [
    (Key::Left, KeyCode::Left, None, true),
    (Key::Right, KeyCode::Right, None, true),
    (Key::Up, KeyCode::Up, None, true),
    (Key::Down, KeyCode::Down, None, true),
    (Key::Home, KeyCode::Home, None, false),
    (Key::End, KeyCode::End, None, false),
    (Key::PageUp, KeyCode::PageUp, None, true),
    (Key::PageDown, KeyCode::PageDown, None, true),
    (Key::Backspace, KeyCode::Backspace, None, true),
    (Key::Delete, KeyCode::Delete, None, true),
    (Key::Enter, KeyCode::Enter, Some(KeyCode::KpEnter), false),
    (Key::Insert, KeyCode::Insert, None, false),
    (Key::A, KeyCode::A, None, false),
    (Key::C, KeyCode::C, None, false),
    (Key::V, KeyCode::V, None, true),
    (Key::X, KeyCode::X, None, false),
    (Key::Y, KeyCode::Y, None, true),
    (Key::Z, KeyCode::Z, None, true),
];
/// Basili tutulan tusun tekrara baslamasi ve tekrar araligi (sn)
const REPEAT_DELAY: f32 = 0.45;
const REPEAT_RATE: f32 = 0.035;

fn down2(a: KeyCode, b: KeyCode) -> bool {
    is_key_down(a) || is_key_down(b)
}

/// Kisayol tusu basili mi (Ctrl; macOS'ta Command)
pub fn cmd_down() -> bool {
    #[cfg(target_os = "macos")]
    return down2(KeyCode::LeftSuper, KeyCode::RightSuper);
    #[cfg(not(target_os = "macos"))]
    return down2(KeyCode::LeftControl, KeyCode::RightControl);
}

fn shift_down() -> bool {
    down2(KeyCode::LeftShift, KeyCode::RightShift)
}

fn alt_down() -> bool {
    down2(KeyCode::LeftAlt, KeyCode::RightAlt)
}

// ======================= MODEL =======================

/// Geri alma adiminin turu: ayni turden art arda yapilanlar birlesir
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    Type,
    Back,
    Del,
    Other,
}

/// Bu kadar saniye icinde art arda yazilanlar tek geri alma adimi
const MERGE_SECS: f64 = 1.0;
const MAX_UNDO: usize = 200;

#[derive(Clone)]
struct Snap {
    text: String,
    caret: usize,
    anchor: usize,
}

/// Bir karede yazi kutusunda olan
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextEvent {
    /// Yazi degisti
    pub changed: bool,
    /// Enter (tek satirda) / Ctrl+Enter (cok satirda): gonder
    pub submit: bool,
}

impl TextEvent {
    fn merge(&mut self, o: TextEvent) {
        self.changed |= o.changed;
        self.submit |= o.submit;
    }
}

/// Her karakter (kontrol karakterleri haric) yazilabilir
pub fn any_char(c: char) -> Option<char> {
    Some(c)
}

/// Fontun cizebildigi karakterler (Turkce harfler dahil)
pub fn drawable_char(c: char) -> Option<char> {
    theme::has_glyph(c).then_some(c)
}

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Yazi kutusu: yazi, imlec / secim, gecmis ve gorunum durumu
pub struct TextInput {
    text: String,
    /// Imlec ve secimin diger ucu (bayt; ikisi esitse secim yok)
    caret: usize,
    anchor: usize,
    /// En fazla karakter
    pub max_chars: usize,
    /// Enter yeni satir; satirlar sarilir
    pub multiline: bool,
    /// Yazilan / yapistirilan her karakter: izinliyse (donusturulmus) hali
    pub filter: fn(char) -> Option<char>,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    last_edit: Option<(EditKind, f64)>,
    /// Her degisiklikte artar
    version: u64,
    // ---- gorunum ----
    /// Tek satirda yatay kaydirma (px), cok satirda ustteki satir
    scroll_x: f32,
    scroll_row: usize,
    /// Imlec degisti: gorunur olsun diye kaydirilacak
    reveal: bool,
    /// Yukari / asagi giderken korunan x
    pref_x: Option<f32>,
    rows: Vec<Row>,
    rows_key: (u64, u32, u32),
    visible_rows: usize,
    /// Surukleyerek secim suruyor
    dragging: bool,
    /// Son tiklama (an, yer, kacinci tik)
    clicks: (f64, Vec2, u32),
    drag_timer: f32,
    repeat: [f32; POLL.len()],
    /// Imlec yanip sonmesinin basladigi an (yazinca / gezinince sifirlanir)
    blink: f64,
    id: u64,
}

impl Default for TextInput {
    fn default() -> Self {
        TextInput::new(256)
    }
}

impl TextInput {
    /// Tek satirlik bos kutu, en fazla `max_chars` karakter
    pub fn new(max_chars: usize) -> TextInput {
        TextInput {
            text: String::new(),
            caret: 0,
            anchor: 0,
            max_chars,
            multiline: false,
            filter: any_char,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            version: 0,
            scroll_x: 0.0,
            scroll_row: 0,
            reveal: true,
            pref_x: None,
            rows: Vec::new(),
            rows_key: (u64::MAX, 0, 0),
            visible_rows: 1,
            dragging: false,
            clicks: (-10.0, Vec2::ZERO, 0),
            drag_timer: 0.0,
            repeat: [REPEAT_DELAY; POLL.len()],
            blink: 0.0,
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    pub fn with_filter(mut self, f: fn(char) -> Option<char>) -> TextInput {
        self.filter = f;
        self
    }

    pub fn multiline(mut self) -> TextInput {
        self.multiline = true;
        self
    }

    pub fn with_text(mut self, s: &str) -> TextInput {
        self.set_text(s);
        self
    }

    // ---------- yazi ----------

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Yaziyi disaridan koyar: imlec sona, gecmis silinir
    pub fn set_text(&mut self, s: &str) {
        self.text = if self.multiline { normalize(s) } else { normalize(s).replace('\n', " ") };
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.version += 1;
        self.scroll_x = 0.0;
        self.scroll_row = 0;
        self.reveal = true;
        self.pref_x = None;
    }

    pub fn clear(&mut self) {
        self.set_text("");
    }

    // ---------- imlec / secim ----------

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    /// Secim (bas, son) bayt
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn selected_text(&self) -> &str {
        let (a, b) = self.selection();
        &self.text[a..b]
    }

    fn moved(&mut self) {
        self.last_edit = None;
        self.reveal = true;
        self.blink = now();
    }

    /// Imleci koyar (`extend`: secimi genislet). Kume sinirina yuvarlanir.
    pub fn set_caret(&mut self, i: usize, extend: bool) {
        self.caret = snap_down(&self.text, i);
        if !extend {
            self.anchor = self.caret;
        }
        self.pref_x = None;
        self.moved();
    }

    pub fn set_selection(&mut self, anchor: usize, caret: usize) {
        self.anchor = snap_down(&self.text, anchor);
        self.caret = snap_down(&self.text, caret);
        self.pref_x = None;
        self.moved();
    }

    /// Secimi kaldirir (imlec yerinde kalir)
    pub fn collapse(&mut self) {
        self.anchor = self.caret;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.pref_x = None;
        self.moved();
    }

    pub fn select_word_at(&mut self, i: usize) {
        let (a, b) = word_at(&self.text, snap_down(&self.text, i));
        self.set_selection(a, b);
    }

    /// Uc tik: satirin tamami (tek satirda butun yazi)
    pub fn select_line_at(&mut self, i: usize) {
        let i = i.min(self.text.len());
        self.set_selection(line_start(&self.text, i), line_end(&self.text, i));
    }

    /// Imlec hareketi. Yukari / asagi son cizimdeki satirlara gore.
    pub fn move_caret(&mut self, m: Motion, extend: bool) {
        let s = &self.text;
        let c = self.caret;
        if !extend && self.has_selection() && matches!(m, Motion::Left | Motion::Right) {
            let (a, b) = self.selection();
            self.set_caret(if m == Motion::Left { a } else { b }, false);
            return;
        }
        let vertical = matches!(m, Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown);
        let new = match m {
            Motion::Left => prev_boundary(s, c),
            Motion::Right => next_boundary(s, c),
            Motion::WordLeft => word_left(s, c),
            Motion::WordRight => word_right(s, c),
            Motion::LineStart => line_start(s, c),
            Motion::LineEnd => line_end(s, c),
            Motion::Start => 0,
            Motion::End => s.len(),
            Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown => {
                let n = match m {
                    Motion::Up | Motion::Down => 1,
                    _ => self.visible_rows.max(1),
                };
                let up = matches!(m, Motion::Up | Motion::PageUp);
                self.vertical(up, n)
            }
        };
        let keep = self.pref_x;
        self.caret = new;
        if !extend {
            self.anchor = new;
        }
        self.moved();
        self.pref_x = if vertical { keep } else { None };
    }

    /// Satirlarda `n` yukari / asagi; ilk / son satirda yazinin basi / sonu
    fn vertical(&mut self, up: bool, n: usize) -> usize {
        if !self.multiline || self.rows.is_empty() || self.rows_key.0 != self.version {
            return if up { 0 } else { self.text.len() };
        }
        let r = row_of(&self.rows, self.caret);
        let x = *self.pref_x.get_or_insert(self.rows[r].x_of(self.caret));
        let target = if up {
            if r == 0 {
                return 0;
            }
            r.saturating_sub(n)
        } else {
            if r + 1 >= self.rows.len() {
                return self.text.len();
            }
            (r + n).min(self.rows.len() - 1)
        };
        self.rows[target].index_at(x)
    }

    // ---------- duzenleme ----------

    /// Disaridan gelen yaziyi kutuya uygun hale getirir (suzgec, satirlar)
    fn sanitize(&self, s: &str) -> String {
        let s = normalize(s);
        let s = if self.multiline { s } else { s.trim_end_matches('\n').replace('\n', " ") };
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            if c == '\n' {
                out.push('\n');
            } else if c == '\t' {
                if let Some(m) = (self.filter)(' ') {
                    out.push(m);
                }
            } else if !c.is_control() {
                if let Some(m) = (self.filter)(c) {
                    if m == '\n' && !self.multiline {
                        continue;
                    }
                    out.push(m);
                }
            }
        }
        out
    }

    /// Geri alma adimi: gerekirse simdiki hali kaydeder
    fn record(&mut self, kind: EditKind, now: f64) {
        let merge = matches!(self.last_edit, Some((k, t)) if k == kind && kind != EditKind::Other && now - t < MERGE_SECS);
        if !merge {
            self.undo.push(Snap { text: self.text.clone(), caret: self.caret, anchor: self.anchor });
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_edit = Some((kind, now));
    }

    /// [a, b) yerine `s`; imlec yazilanin sonuna
    fn splice(&mut self, a: usize, b: usize, s: &str, kind: EditKind, now: f64) {
        self.record(kind, now);
        self.text.replace_range(a..b, s);
        self.caret = a + s.len();
        self.anchor = self.caret;
        self.version += 1;
        self.pref_x = None;
        self.reveal = true;
        self.blink = now;
    }

    fn insert_kind(&mut self, s: &str, kind: EditKind, now: f64) -> bool {
        let clean = self.sanitize(s);
        let (a, b) = self.selection();
        let keep = self.text.chars().count() - self.text[a..b].chars().count();
        let room = self.max_chars.saturating_sub(keep);
        let clean: String = clean.chars().take(room).collect();
        if clean.is_empty() && a == b {
            return false;
        }
        let kind = if a != b || clean.contains('\n') { EditKind::Other } else { kind };
        self.splice(a, b, &clean, kind, now);
        true
    }

    /// Secimin yerine yazi koyar (yapistirma). Suzgecten gecmeyenler atilir,
    /// sigmayan kisim kesilir. Doner: bir sey degisti mi.
    pub fn insert(&mut self, s: &str, now: f64) -> bool {
        self.insert_kind(s, EditKind::Other, now)
    }

    /// Yazilan tek karakter (art arda yazilanlar tek geri alma adimi)
    pub fn type_char(&mut self, c: char, now: f64) -> bool {
        if c.is_control() {
            return false;
        }
        let mut b = [0u8; 4];
        self.insert_kind(c.encode_utf8(&mut b), EditKind::Type, now)
    }

    /// Yeni satir (cok satirli kutuda)
    pub fn newline(&mut self, now: f64) -> bool {
        self.multiline && self.insert_kind("\n", EditKind::Other, now)
    }

    fn delete_range(&mut self, a: usize, b: usize, kind: EditKind, now: f64) -> bool {
        if a == b {
            return false;
        }
        let kind = if self.has_selection() { EditKind::Other } else { kind };
        self.splice(a.min(b), a.max(b), "", kind, now);
        true
    }

    pub fn backspace(&mut self, now: f64) -> bool {
        if self.has_selection() {
            let (a, b) = self.selection();
            return self.delete_range(a, b, EditKind::Other, now);
        }
        let p = prev_boundary(&self.text, self.caret);
        self.delete_range(p, self.caret, EditKind::Back, now)
    }

    pub fn delete(&mut self, now: f64) -> bool {
        if self.has_selection() {
            let (a, b) = self.selection();
            return self.delete_range(a, b, EditKind::Other, now);
        }
        let n = next_boundary(&self.text, self.caret);
        self.delete_range(self.caret, n, EditKind::Del, now)
    }

    /// Ctrl+Backspace / Ctrl+Delete: kelime siler (secim varsa secimi)
    pub fn delete_word(&mut self, forward: bool, now: f64) -> bool {
        if self.has_selection() {
            return self.backspace(now);
        }
        let c = self.caret;
        let p = if forward { word_right(&self.text, c) } else { word_left(&self.text, c) };
        self.delete_range(c, p, EditKind::Other, now)
    }

    /// Kopyalanacak yazi (secim yoksa None)
    pub fn copy(&self) -> Option<String> {
        self.has_selection().then(|| self.selected_text().to_string())
    }

    /// Kesme: secimi siler ve doner (secim yoksa None)
    pub fn cut(&mut self, now: f64) -> Option<String> {
        let s = self.copy()?;
        let (a, b) = self.selection();
        self.delete_range(a, b, EditKind::Other, now);
        Some(s)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn snap(&self) -> Snap {
        Snap { text: self.text.clone(), caret: self.caret, anchor: self.anchor }
    }

    fn restore(&mut self, s: Snap) {
        self.text = s.text;
        self.caret = s.caret.min(self.text.len());
        self.anchor = s.anchor.min(self.text.len());
        self.version += 1;
        self.last_edit = None;
        self.pref_x = None;
        self.reveal = true;
        self.blink = now();
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snap());
        self.restore(s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snap());
        self.restore(s);
        true
    }

    /// Bir tus basimini uygular (pano disaridan verilir: testlerde sahte)
    pub fn apply_key(&mut self, p: KeyPress, clip: &mut dyn Clipboard, now: f64) -> TextEvent {
        let before = self.version;
        let sc = p.shortcut();
        let ext = p.shift;
        let mut submit = false;
        match p.key {
            Key::Left => self.move_caret(if sc { Motion::WordLeft } else { Motion::Left }, ext),
            Key::Right => self.move_caret(if sc { Motion::WordRight } else { Motion::Right }, ext),
            Key::Up => self.move_caret(Motion::Up, ext),
            Key::Down => self.move_caret(Motion::Down, ext),
            Key::Home => self.move_caret(if sc { Motion::Start } else { Motion::LineStart }, ext),
            Key::End => self.move_caret(if sc { Motion::End } else { Motion::LineEnd }, ext),
            Key::PageUp => self.move_caret(Motion::PageUp, ext),
            Key::PageDown => self.move_caret(Motion::PageDown, ext),
            Key::Backspace if sc => {
                self.delete_word(false, now);
            }
            Key::Backspace => {
                self.backspace(now);
            }
            // Shift+Delete: kes (Windows)
            Key::Delete if p.shift && !p.cmd => {
                if let Some(s) = self.cut(now) {
                    clip.set(&s);
                }
            }
            Key::Delete if sc => {
                self.delete_word(true, now);
            }
            Key::Delete => {
                self.delete(now);
            }
            Key::Enter if self.multiline && !sc => {
                self.newline(now);
            }
            Key::Enter => submit = true,
            Key::Insert if sc => {
                if let Some(s) = self.copy() {
                    clip.set(&s);
                }
            }
            Key::Insert if p.shift => {
                if let Some(s) = clip.get() {
                    self.insert(&s, now);
                }
            }
            Key::A if sc => self.select_all(),
            Key::C if sc => {
                if let Some(s) = self.copy() {
                    clip.set(&s);
                }
            }
            Key::X if sc => {
                if let Some(s) = self.cut(now) {
                    clip.set(&s);
                }
            }
            Key::V if sc => {
                if let Some(s) = clip.get() {
                    self.insert(&s, now);
                }
            }
            Key::Z if sc && p.shift => {
                self.redo();
            }
            Key::Z if sc => {
                self.undo();
            }
            Key::Y if sc => {
                self.redo();
            }
            _ => {}
        }
        TextEvent { changed: self.version != before, submit }
    }

    /// Bir menu secenegini uygular
    pub fn apply_menu(&mut self, item: MenuItem, clip: &mut dyn Clipboard, now: f64) -> TextEvent {
        let before = self.version;
        match item {
            MenuItem::Copy => {
                if let Some(s) = self.copy() {
                    clip.set(&s);
                }
            }
            MenuItem::Cut => {
                if let Some(s) = self.cut(now) {
                    clip.set(&s);
                }
            }
            MenuItem::Paste => {
                if let Some(s) = clip.get() {
                    self.insert(&s, now);
                }
            }
            MenuItem::SelectAll => self.select_all(),
        }
        TextEvent { changed: self.version != before, submit: false }
    }

    /// Yazilan karakterleri ekler (Ctrl basiliyken gelenler kisayoldur;
    /// AltGr = Ctrl+Alt ise harftir)
    pub fn type_chars(&mut self, typed: &[char], cmd: bool, alt: bool, now: f64) -> bool {
        if cmd && !alt {
            return false;
        }
        let mut any = false;
        for &c in typed {
            any |= self.type_char(c, now);
        }
        any
    }

    // ---------- yerlesim ----------

    /// Satirlari (gerekirse) yeniden hesaplar. `wrap_w`: cok satirda kutunun
    /// ic genisligi. `size`: yazi boyu (onbellek anahtari).
    pub fn relayout(&mut self, wrap_w: f32, size: f32, measure: &dyn Fn(&str) -> f32) {
        let key = (self.version, wrap_w.to_bits(), size.to_bits());
        if self.rows_key == key && !self.rows.is_empty() {
            return;
        }
        let wrap = self.multiline.then_some(wrap_w.max(1.0));
        self.rows = layout_rows(&self.text, wrap, measure);
        self.rows_key = key;
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Imlecin satiri ve x'i (son yerlesime gore)
    pub fn caret_pos(&self) -> (usize, f32) {
        if self.rows.is_empty() {
            return (0, 0.0);
        }
        let r = row_of(&self.rows, self.caret);
        (r, self.rows[r].x_of(self.caret))
    }

    /// Kutunun icinde (kaydirma dahil) yerel (x, y) noktasindaki sinir.
    /// `line_h`: satir yuksekligi (tek satirda y kullanilmaz).
    pub fn index_at(&self, x: f32, y: f32, line_h: f32) -> usize {
        if self.rows.is_empty() {
            return 0;
        }
        let r = if self.multiline {
            let k = (y / line_h).floor();
            if k < 0.0 {
                0
            } else {
                (k as usize + self.scroll_row).min(self.rows.len() - 1)
            }
        } else {
            0
        };
        self.rows[r].index_at(x + if self.multiline { 0.0 } else { self.scroll_x })
    }

    /// Imleci gorunur tutan kaydirma (ic genislik / gorunen satir sayisi)
    pub fn update_scroll(&mut self, inner_w: f32, visible_rows: usize) {
        self.visible_rows = visible_rows.max(1);
        if self.rows.is_empty() {
            return;
        }
        let (r, x) = self.caret_pos();
        if self.multiline {
            let max_row = self.rows.len().saturating_sub(self.visible_rows);
            if self.reveal {
                if r < self.scroll_row {
                    self.scroll_row = r;
                } else if r >= self.scroll_row + self.visible_rows {
                    self.scroll_row = r + 1 - self.visible_rows;
                }
            }
            self.scroll_row = self.scroll_row.min(max_row);
        } else {
            let room = (inner_w - 2.0).max(1.0);
            if self.reveal {
                if x - self.scroll_x > room {
                    self.scroll_x = x - room;
                } else if x < self.scroll_x {
                    self.scroll_x = x;
                }
            }
            let max = (self.rows[0].width() - room).max(0.0);
            self.scroll_x = self.scroll_x.clamp(0.0, max);
        }
        self.reveal = false;
    }

    pub fn scroll(&self) -> (f32, usize) {
        (self.scroll_x, self.scroll_row)
    }
}

/// Imlec hareketleri
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Start,
    End,
    Up,
    Down,
    PageUp,
    PageDown,
}

fn now() -> f64 {
    #[cfg(test)]
    return 0.0;
    #[cfg(not(test))]
    return get_time();
}

// ======================= GORUNUM =======================

/// Yazi kutusunun gorunumu: oyunun sicak temasi (`game`) ya da Engine'in
/// duz gri temasi (`flat`). Kutunun zemini / cercevesi cagirana aittir.
#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub size: f32,
    pub color: Color,
    pub placeholder: Color,
    pub placeholder_size: f32,
    pub selection: Color,
    pub caret: Color,
    pub caret_w: f32,
    /// Yazinin kutu kenarina uzakligi (yatay / dikey)
    pub pad_x: f32,
    pub pad_y: f32,
    /// Cok satirda satir yuksekligi
    pub line_h: f32,
    /// Tek satirda baseline'in kutunun ustune uzakligi (None: ortala)
    pub baseline: Option<f32>,
    /// Kutu odaktayken de bos kutuda soluk yazi gorunur
    pub placeholder_focused: bool,
    /// Golgeli yazi (launcher)
    pub shadow: bool,
}

impl TextStyle {
    /// Oyunun sicak temasi (koyu kahve kutu, beyaz yazi, altin secim)
    pub fn game(size: f32) -> TextStyle {
        TextStyle {
            size,
            color: WHITE,
            placeholder: Color::new(0.38, 0.42, 0.48, 1.0),
            placeholder_size: size - 2.0,
            selection: Color::new(0.93, 0.62, 0.25, 0.55),
            caret: WHITE,
            caret_w: 2.0,
            pad_x: 12.0,
            pad_y: 8.0,
            line_h: (size * 1.15).round(),
            baseline: None,
            placeholder_focused: true,
            shadow: false,
        }
    }

    /// Engine'in duz gri temasi
    pub fn flat(size: f32) -> TextStyle {
        TextStyle {
            size,
            color: theme::flat::TEXT_BRIGHT,
            placeholder: Color::new(0.45, 0.45, 0.45, 1.0),
            placeholder_size: size,
            selection: Color::from_rgba(0x26, 0x4F, 0x78, 255),
            caret: theme::flat::TEXT_BRIGHT,
            caret_w: 1.0,
            pad_x: 6.0,
            pad_y: 4.0,
            line_h: 18.0,
            baseline: None,
            placeholder_focused: false,
            shadow: false,
        }
    }

    fn put_text(&self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        if self.shadow {
            theme::shadow_text(s, x, y, size, color);
        } else {
            theme::text(s, x, y, size, color);
        }
    }

    fn inner(&self, r: Rect) -> Rect {
        Rect::new(r.x + self.pad_x, r.y + self.pad_y, (r.w - 2.0 * self.pad_x).max(1.0), (r.h - 2.0 * self.pad_y).max(1.0))
    }

    fn line_h(&self, multiline: bool, r: Rect) -> f32 {
        if multiline {
            self.line_h.max(1.0)
        } else {
            r.h
        }
    }

    fn visible_rows(&self, multiline: bool, r: Rect) -> usize {
        if multiline {
            ((self.inner(r).h / self.line_h.max(1.0)).floor() as usize).max(1)
        } else {
            1
        }
    }
}

impl TextInput {
    fn layout_for(&mut self, rect: Rect, style: &TextStyle) -> Rect {
        let inner = style.inner(rect);
        let size = style.size;
        self.relayout(inner.w, size, &|s: &str| theme::text_width(s, size));
        inner
    }

    /// Kutunun icindeki nokta -> yerel (x, y)
    fn local(&self, inner: Rect, m: Vec2) -> (f32, f32) {
        (m.x - inner.x, m.y - inner.y)
    }

    /// Klavye: tuslar (basili tutunca tekrar eder) ve yazilan karakterler.
    /// Kutu odaktayken her kare cagrilir. Sag tik menusunde secilen de
    /// burada uygulanir.
    pub fn handle_keys(&mut self, typed: &[char]) -> TextEvent {
        let t = get_time();
        let mut ev = TextEvent::default();
        if let Some(item) = take_menu_choice(self.id) {
            ev.merge(self.apply_menu(item, &mut SystemClipboard, t));
        }
        let (cmd, shift, alt) = (cmd_down(), shift_down(), alt_down());
        let dt = get_frame_time().min(0.1);
        let mut presses = Vec::new();
        for (i, &(key, a, b, rep)) in POLL.iter().enumerate() {
            let pressed = is_key_pressed(a) || b.is_some_and(is_key_pressed);
            let down = is_key_down(a) || b.is_some_and(is_key_down);
            let mut n = 0;
            if pressed {
                n = 1;
                self.repeat[i] = REPEAT_DELAY;
            } else if down && rep {
                self.repeat[i] -= dt;
                while self.repeat[i] <= 0.0 && n < 3 {
                    n += 1;
                    self.repeat[i] += REPEAT_RATE;
                }
            } else if !down {
                self.repeat[i] = REPEAT_DELAY;
            }
            for _ in 0..n {
                presses.push(KeyPress { key, cmd, shift, alt });
            }
        }
        let mut submit = false;
        for p in presses {
            let e = self.apply_key(p, &mut SystemClipboard, t);
            ev.changed |= e.changed;
            submit |= e.submit;
        }
        ev.changed |= self.type_chars(typed, cmd, alt, t);
        ev.submit |= submit;
        #[cfg(target_os = "android")]
        if ev.submit {
            macroquad::miniquad::window::show_keyboard(false);
        }
        ev
    }

    /// Fare: tikla (imlec), surukle (secim; kenardan disari cikinca kayar),
    /// cift tik (kelime), uc tik (satir), sag tik (menu), tekerlek (cok
    /// satirda kaydirma). `clicked`: bu karede sol tik (pencere / menu
    /// acikken cagiran false verir). Doner: kutuya tiklandi (sol / sag),
    /// cagiran odagi buraya almali.
    pub fn handle_mouse(&mut self, rect: Rect, style: &TextStyle, mouse: Vec2, clicked: bool) -> bool {
        let inner = self.layout_for(rect, style);
        let line_h = style.line_h(self.multiline, rect);
        self.visible_rows = style.visible_rows(self.multiline, rect);
        let blocked = blocks_mouse(mouse);
        let over = !blocked && rect.contains(mouse);
        let t = get_time();
        let mut hit = false;
        if clicked && over {
            #[cfg(target_os = "android")]
            macroquad::miniquad::window::show_keyboard(true);
            let (lx, ly) = self.local(inner, mouse);
            let i = self.index_at(lx, ly, line_h);
            let near = (mouse - self.clicks.1).length() < 6.0;
            let count = if t - self.clicks.0 < 0.45 && near { self.clicks.2 + 1 } else { 1 };
            self.clicks = (t, mouse, count);
            if shift_down() && count == 1 {
                self.set_caret(i, true);
                self.dragging = true;
            } else if count == 2 {
                self.select_word_at(i);
                self.dragging = false;
            } else if count >= 3 {
                self.select_line_at(i);
                self.dragging = false;
            } else {
                self.set_caret(i, false);
                self.dragging = true;
            }
            self.drag_timer = 0.0;
            hit = true;
        }
        if self.dragging {
            if is_mouse_button_down(MouseButton::Left) {
                let dt = get_frame_time().min(0.1);
                // Kenardan disari: o yone kay
                if self.multiline {
                    self.drag_timer -= dt;
                    if self.drag_timer <= 0.0 {
                        if mouse.y < inner.y && self.scroll_row > 0 {
                            self.scroll_row -= 1;
                            self.drag_timer = 0.06;
                        } else if mouse.y > inner.y + inner.h && self.scroll_row + self.visible_rows < self.rows.len() {
                            self.scroll_row += 1;
                            self.drag_timer = 0.06;
                        }
                    }
                } else {
                    let out = if mouse.x < inner.x {
                        mouse.x - inner.x
                    } else if mouse.x > inner.x + inner.w {
                        mouse.x - inner.x - inner.w
                    } else {
                        0.0
                    };
                    if out != 0.0 {
                        let speed = (out.abs() * 12.0).clamp(120.0, 1500.0);
                        let max = (self.rows.first().map_or(0.0, Row::width) - inner.w + 2.0).max(0.0);
                        self.scroll_x = (self.scroll_x + out.signum() * speed * dt).clamp(0.0, max);
                    }
                }
                let cx = mouse.x.clamp(inner.x, inner.x + inner.w);
                let cy = mouse.y.clamp(inner.y, inner.y + (self.visible_rows as f32 * line_h - 1.0).max(0.0));
                let (lx, ly) = self.local(inner, vec2(cx, cy));
                let i = self.index_at(lx, ly, line_h);
                if i != self.caret {
                    let keep_scroll = (self.scroll_x, self.scroll_row);
                    self.set_caret(i, true);
                    // Surukleme kaydirmayi kendisi yapar
                    if !self.multiline {
                        self.scroll_x = keep_scroll.0;
                    }
                    self.reveal = self.multiline;
                }
            } else {
                self.dragging = false;
            }
        }
        if over && !blocked && is_mouse_button_pressed(MouseButton::Right) {
            let (lx, ly) = self.local(inner, mouse);
            let i = self.index_at(lx, ly, line_h);
            let (a, b) = self.selection();
            if !(self.has_selection() && i >= a && i <= b) {
                self.set_caret(i, false);
            }
            open_menu(self, mouse);
            hit = true;
        }
        if over && self.multiline {
            let wheel = mouse_wheel().1;
            if wheel != 0.0 {
                let max_row = self.rows.len().saturating_sub(self.visible_rows);
                self.scroll_row = if wheel > 0.0 { self.scroll_row.saturating_sub(1) } else { (self.scroll_row + 1).min(max_row) };
            }
        }
        hit
    }

    /// Yaziyi, secimi ve (odaktaysa) yanip sonen imleci cizer. Zemin /
    /// cerceve cagirandan. Bos kutuda `placeholder` soluk gorunur.
    pub fn draw(&mut self, rect: Rect, style: &TextStyle, focused: bool, placeholder: &str) {
        let inner = self.layout_for(rect, style);
        let rows_n = style.visible_rows(self.multiline, rect);
        // Odakta degilken kaydirma imlece gitmez (odaklaninca gider)
        let pending = self.reveal;
        if !focused {
            self.reveal = false;
        }
        self.update_scroll(inner.w, rows_n);
        if !focused {
            self.reveal = pending;
        }
        touch_menu(self.id);
        let size = style.size;
        let cap = theme::cap_height(size);
        let line_h = style.line_h(self.multiline, rect);
        // Satirin baseline'i
        let baseline = |k: usize| -> f32 {
            if self.multiline {
                (inner.y + k as f32 * line_h + (line_h + cap) / 2.0).round()
            } else {
                match style.baseline {
                    Some(b) => rect.y + b,
                    None => (rect.y + (rect.h + cap) / 2.0).round(),
                }
            }
        };
        if self.text.is_empty()
            && !placeholder.is_empty() && (!focused || style.placeholder_focused) {
                let ps = style.placeholder_size;
                let p = theme::fit_text(placeholder, inner.w - 4.0, ps);
                style.put_text(&p, inner.x + if focused { 4.0 } else { 0.0 }, baseline(0), ps, style.placeholder);
            }
        let (sel_a, sel_b) = self.selection();
        let show_sel = focused && sel_a != sel_b;
        let first = if self.multiline { self.scroll_row } else { 0 };
        let last = (first + rows_n).min(self.rows.len());
        let sx = if self.multiline { 0.0 } else { self.scroll_x };
        let sel_h = if self.multiline { line_h } else { (cap * 1.6).round() };
        for k in first..last {
            let row = &self.rows[k];
            let by = baseline(k - first);
            let top = if self.multiline { inner.y + (k - first) as f32 * line_h } else { by - cap - (sel_h - cap) / 2.0 };
            if show_sel && sel_a <= row.end && sel_b >= row.start {
                let a = sel_a.max(row.start);
                let b = sel_b.min(row.end);
                let mut x0 = row.x_of(a) - sx;
                let mut x1 = row.x_of(b) - sx;
                // Satir sonundaki secili \n
                if sel_b > row.end && self.text[row.end..].starts_with('\n') {
                    x1 += (size * 0.3).round();
                }
                x0 = x0.clamp(0.0, inner.w);
                x1 = x1.clamp(0.0, inner.w);
                if x1 > x0 {
                    draw_rectangle((inner.x + x0).round(), top.round(), (x1 - x0).round().max(1.0), sel_h, style.selection);
                }
            }
            // Sadece tam gorunen kumeler cizilir (kirpma yok: yazilar toplu cizilebilir)
            let lo = row.xs.iter().position(|p| p.1 >= sx - 0.5);
            let hi = row.xs.iter().rposition(|p| p.1 <= sx + inner.w + 0.5);
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if hi > lo {
                    let (a, ax) = row.xs[lo];
                    let b = row.xs[hi].0;
                    style.put_text(&self.text[a..b], inner.x + ax - sx, by, size, style.color);
                }
            }
        }
        if focused && ((get_time() - self.blink) * 2.0) as i64 % 2 == 0 {
            let (r, x) = self.caret_pos();
            if r >= first && r < last.max(first + 1) {
                let cx = (inner.x + x - sx).round().clamp(inner.x - 1.0, inner.x + inner.w);
                let by = baseline(r - first);
                let (top, h) = if self.multiline {
                    (inner.y + (r - first) as f32 * line_h + 2.0, line_h - 4.0)
                } else {
                    (by - cap - (sel_h - cap) / 2.0, sel_h)
                };
                draw_rectangle(cx, top.round(), style.caret_w, h.round(), style.caret);
            }
        }
    }

    /// Cerceve dahil hepsi: fare, cizim. Doner: kutuya tiklandi.
    pub fn ui(&mut self, rect: Rect, style: &TextStyle, focused: bool, placeholder: &str, mouse: Vec2, clicked: bool) -> bool {
        let hit = self.handle_mouse(rect, style, mouse, clicked);
        self.draw(rect, style, focused, placeholder);
        hit
    }
}

// ======================= SAG TIK MENUSU =======================

/// Sag tik menusunun secenekleri
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Copy,
    Cut,
    Paste,
    SelectAll,
}

const MENU_ITEMS: [(MenuItem, &str); 4] =
    [(MenuItem::Copy, "Kopyala"), (MenuItem::Cut, "Kes"), (MenuItem::Paste, "Yapıştır"), (MenuItem::SelectAll, "Tümünü Seç")];

struct Menu {
    owner: u64,
    rect: Rect,
    enabled: [bool; 4],
    /// Sahibi bu karede cizildi (cizilmezse menu kapanir)
    alive: bool,
    /// Bu karede acildi (acan tik menuyu kapatmasin)
    fresh: bool,
}

thread_local! {
    static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) };
    static CHOICE: RefCell<Option<(u64, MenuItem)>> = const { RefCell::new(None) };
}

fn menu_metrics() -> (f32, f32, f32) {
    // (yazi boyu, satir yuksekligi, kenar boslugu)
    if theme::engine_style() {
        (15.0, 22.0, 10.0)
    } else {
        (20.0, 30.0, 14.0)
    }
}

fn open_menu(input: &TextInput, at: Vec2) {
    let paste = os_clipboard::get().is_some_and(|s| !s.is_empty());
    let sel = input.has_selection();
    let enabled = [sel, sel, paste, !input.text.is_empty()];
    let (fs, ih, pad) = menu_metrics();
    let w = MENU_ITEMS.iter().map(|(_, l)| theme::text_width(l, fs)).fold(0.0f32, f32::max) + pad * 2.0;
    let w = w.max(130.0);
    let h = ih * MENU_ITEMS.len() as f32 + 8.0;
    let (sw, sh) = (screen_width(), screen_height());
    let x = (at.x + 2.0).min(sw - w - 2.0).max(2.0);
    let y = if at.y + 2.0 + h > sh - 2.0 { (at.y - h - 2.0).max(2.0) } else { at.y + 2.0 };
    MENU.with(|m| {
        *m.borrow_mut() = Some(Menu { owner: input.id, rect: Rect::new(x, y, w, h), enabled, alive: true, fresh: true });
    });
}

fn touch_menu(id: u64) {
    MENU.with(|m| {
        if let Some(menu) = m.borrow_mut().as_mut().filter(|menu| menu.owner == id) {
            menu.alive = true;
        }
    });
}

fn take_menu_choice(id: u64) -> Option<MenuItem> {
    CHOICE.with(|c| {
        let mut c = c.borrow_mut();
        match *c {
            Some((owner, item)) if owner == id => {
                *c = None;
                Some(item)
            }
            _ => None,
        }
    })
}

/// Acik sag tik menusu farenin altinda mi: oyleyse arkadaki seyler tiklamayi
/// gormemeli (kare basinda `clicked` buna gore kapatilir)
pub fn blocks_mouse(mouse: Vec2) -> bool {
    MENU.with(|m| m.borrow().as_ref().is_some_and(|menu| menu.rect.contains(mouse)))
}

/// Sag tik menusu acik mi
pub fn menu_open() -> bool {
    MENU.with(|m| m.borrow().is_some())
}

/// Sag tik menusunu cizer ve tiklamasini alir. Her seyin ustunde gorunsun
/// diye karenin EN SONUNDA (yazi toplama kapaliyken) cagrilmali.
pub fn draw_overlay() {
    let Some(mut menu) = MENU.with(|m| m.borrow_mut().take()) else {
        return;
    };
    let fresh = std::mem::replace(&mut menu.fresh, false);
    if !menu.alive || (!fresh && is_key_pressed(KeyCode::Escape)) {
        return;
    }
    menu.alive = false;
    let mouse: Vec2 = mouse_position().into();
    let r = menu.rect;
    let (fs, ih, pad) = menu_metrics();
    let flat = theme::engine_style();
    if flat {
        draw_rectangle(r.x + 2.0, r.y + 3.0, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.35));
        draw_rectangle(r.x, r.y, r.w, r.h, theme::flat::BORDER);
        draw_rectangle(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, theme::flat::PANEL);
    } else {
        draw_rectangle(r.x + 4.0, r.y + 5.0, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.35));
        draw_rectangle(r.x, r.y, r.w, r.h, theme::MAROON);
        draw_rectangle(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0, Color::new(0.13, 0.08, 0.09, 0.98));
    }
    let mut chosen = None;
    let pressed = is_mouse_button_pressed(MouseButton::Left);
    for (k, (item, label)) in MENU_ITEMS.iter().enumerate() {
        let ir = Rect::new(r.x + 4.0, r.y + 4.0 + k as f32 * ih, r.w - 8.0, ih);
        let on = menu.enabled[k];
        let over = ir.contains(mouse);
        if over && on {
            let c = if flat { theme::flat::DOCK_SELECT } else { Color::new(0.82, 0.55, 0.30, 0.85) };
            draw_rectangle(ir.x, ir.y, ir.w, ir.h, c);
        }
        let color = match (on, flat) {
            (false, true) => theme::flat::TEXT_MUTED,
            (false, false) => Color::new(0.55, 0.48, 0.44, 1.0),
            (true, true) => theme::flat::TEXT_BRIGHT,
            (true, false) => theme::CREAM,
        };
        let by = (ir.y + (ir.h + theme::cap_height(fs)) / 2.0).round();
        theme::text(label, ir.x + pad - 4.0, by, fs, color);
        if over && on && pressed && !fresh {
            chosen = Some(*item);
        }
    }
    if let Some(item) = chosen {
        CHOICE.with(|c| *c.borrow_mut() = Some((menu.owner, item)));
        return;
    }
    // Disariya tik: menu kapanir (tik arkaya gecer)
    let any_press = is_mouse_button_pressed(MouseButton::Left) || is_mouse_button_pressed(MouseButton::Right);
    if !fresh && any_press && !r.contains(mouse) {
        return;
    }
    MENU.with(|m| *m.borrow_mut() = Some(menu));
}

// ======================= TESTLER =======================

#[cfg(test)]
mod tests {
    use super::*;

    /// Sahte pano
    #[derive(Default)]
    struct Fake(Option<String>);

    impl Clipboard for Fake {
        fn get(&mut self) -> Option<String> {
            self.0.clone()
        }
        fn set(&mut self, text: &str) {
            self.0 = Some(text.to_string());
        }
    }

    /// Sabit genislikli sahte font: her kume 10 piksel
    fn mono(s: &str) -> f32 {
        let mut n = 0;
        let mut b = 0;
        while b < s.len() {
            b = next_boundary(s, b);
            n += 1;
        }
        n as f32 * 10.0
    }

    fn input(s: &str) -> TextInput {
        TextInput::new(1000).with_text(s)
    }

    fn key(t: &mut TextInput, k: KeyPress) -> TextEvent {
        t.apply_key(k, &mut Fake::default(), 0.0)
    }

    /// Karakter sirasi -> bayt
    fn at(s: &str, chars: usize) -> usize {
        s.char_indices().nth(chars).map_or(s.len(), |(b, _)| b)
    }

    #[test]
    fn text_input_insert_middle_and_replace_selection() {
        let mut t = input("Merhaba dünya");
        t.set_caret(at("Merhaba dünya", 7), false);
        t.type_char(',', 0.0);
        assert_eq!(t.text(), "Merhaba, dünya");
        // Secimin yerine yazi gelir
        let s = t.text().to_string();
        t.set_selection(at(&s, 9), s.len());
        t.type_char('ş', 0.0);
        assert_eq!(t.text(), "Merhaba, ş");
        assert_eq!(t.caret(), t.text().len());
        assert!(!t.has_selection());
    }

    #[test]
    fn text_input_turkish_and_emoji_never_split() {
        let s = "çğıöşü İ 👍🏽 a\u{301} 🇹🇷 👨\u{200D}👩\u{200D}👧";
        let mut t = input(s);
        // Her sinir gecerli UTF-8 siniri; sondan basa tek tek
        let mut steps = 0;
        while t.caret() > 0 {
            key(&mut t, KeyPress::new(Key::Left));
            assert!(t.text().is_char_boundary(t.caret()));
            steps += 1;
        }
        // 6 harf + bosluk + İ + bosluk + emoji(ten) + bosluk + a´ + bosluk + bayrak + bosluk + aile
        assert_eq!(steps, 16);
        // Backspace butun kumeyi siler
        let mut t = input("x👍🏽");
        t.backspace(0.0);
        assert_eq!(t.text(), "x");
        let mut t = input("🇹🇷🇹🇷");
        t.backspace(0.0);
        assert_eq!(t.text(), "🇹🇷");
        let mut t = input("ağaç");
        t.set_caret(0, false);
        t.delete(0.0);
        t.delete(0.0);
        assert_eq!(t.text(), "aç");
        // Bayt ortasina konan imlec sinira yuvarlanir
        let mut t = input("ş");
        t.set_caret(1, false);
        assert_eq!(t.caret(), 0);
    }

    #[test]
    fn text_input_word_moves_select_and_delete() {
        let s = "let ağaç_1 = foo(bar);";
        let mut t = input(s);
        t.set_caret(0, false);
        key(&mut t, KeyPress::new(Key::Right).cmd());
        assert_eq!(t.caret(), 4);
        key(&mut t, KeyPress::new(Key::Right).cmd().shift());
        assert_eq!(t.selected_text(), "ağaç_1 ");
        t.select_word_at(at(s, 6));
        assert_eq!(t.selected_text(), "ağaç_1");
        t.select_word_at(s.len()); // satir sonu: son kelime / isaret
        assert_eq!(t.selected_text(), ");");
        t.set_caret(s.len(), false);
        key(&mut t, KeyPress::new(Key::Left).cmd());
        assert_eq!(&s[t.caret()..], ");");
        key(&mut t, KeyPress::new(Key::Left).cmd());
        assert_eq!(&s[t.caret()..], "bar);");
        // Ctrl+Backspace / Ctrl+Delete
        let mut t = input("foo bar baz");
        key(&mut t, KeyPress::new(Key::Backspace).cmd());
        assert_eq!(t.text(), "foo bar ");
        key(&mut t, KeyPress::new(Key::Backspace).cmd());
        assert_eq!(t.text(), "foo ");
        t.set_caret(0, false);
        key(&mut t, KeyPress::new(Key::Delete).cmd());
        assert_eq!(t.text(), "");
    }

    #[test]
    fn text_input_home_end_and_shift_selection() {
        let mut t = input("abc def");
        t.set_caret(3, false);
        key(&mut t, KeyPress::new(Key::Home).shift());
        assert_eq!(t.selected_text(), "abc");
        key(&mut t, KeyPress::new(Key::End).shift());
        assert_eq!(t.selected_text(), " def");
        key(&mut t, KeyPress::new(Key::Left));
        assert_eq!(t.caret(), 3, "secimin basina");
        key(&mut t, KeyPress::new(Key::Right).shift());
        key(&mut t, KeyPress::new(Key::Right).shift());
        assert_eq!(t.selected_text(), " d");
        key(&mut t, KeyPress::new(Key::Home).cmd());
        assert_eq!(t.caret(), 0);
        key(&mut t, KeyPress::new(Key::End).cmd().shift());
        assert_eq!(t.selected_text(), "abc def");
        key(&mut t, KeyPress::new(Key::A).cmd());
        assert_eq!(t.selected_text(), "abc def");
    }

    /// Gercek Windows panosu: yaz, oku (Turkce ve satir sonu dahil); onceki
    /// pano icerigi geri konur
    #[cfg(windows)]
    #[test]
    fn os_clipboard_round_trip() {
        let before = os_clipboard::get();
        os_clipboard::set("Şafak ğüşıöç
ikinci satır ✓");
        assert_eq!(os_clipboard::get().as_deref(), Some("Şafak ğüşıöç
ikinci satır ✓"));
        os_clipboard::set("");
        assert_eq!(os_clipboard::get().as_deref(), Some(""));
        if let Some(b) = before {
            os_clipboard::set(&b);
        }
    }

    #[test]
    fn text_input_clipboard_copy_cut_paste() {
        let mut clip = Fake::default();
        let mut t = input("Şafak vakti");
        t.set_selection(0, at("Şafak vakti", 5));
        t.apply_key(KeyPress::new(Key::C).cmd(), &mut clip, 0.0);
        assert_eq!(clip.0.as_deref(), Some("Şafak"));
        t.apply_key(KeyPress::new(Key::X).cmd(), &mut clip, 0.0);
        assert_eq!(t.text(), " vakti");
        t.apply_key(KeyPress::new(Key::End), &mut clip, 0.0);
        let e = t.apply_key(KeyPress::new(Key::V).cmd(), &mut clip, 0.0);
        assert!(e.changed);
        assert_eq!(t.text(), " vaktiŞafak");
        // Secim yokken kopyala / kes bir sey yapmaz
        clip.0 = Some("x".into());
        t.apply_key(KeyPress::new(Key::C).cmd(), &mut clip, 0.0);
        let e = t.apply_key(KeyPress::new(Key::X).cmd(), &mut clip, 0.0);
        assert_eq!(clip.0.as_deref(), Some("x"));
        assert!(!e.changed);
        // Tek satira yapistirilan satir sonlari bosluk olur, suzgec uygulanir
        let mut t = TextInput::new(100).with_filter(|c| (c.is_ascii_alphanumeric() || c == '.' || c == ':').then_some(c));
        clip.0 = Some("  85.1.2.3:5000\r\n".into());
        t.apply_key(KeyPress::new(Key::V).cmd(), &mut clip, 0.0);
        assert_eq!(t.text(), "85.1.2.3:5000");
        // En fazla karakter: sigmayan kisim kesilir
        let mut t = TextInput::new(5);
        clip.0 = Some("çok uzun yazı".into());
        t.apply_key(KeyPress::new(Key::V).cmd(), &mut clip, 0.0);
        assert_eq!(t.text(), "çok u");
        assert!(!t.type_char('x', 0.0));
        // Menu secenekleri
        let mut t = input("abc");
        t.apply_menu(MenuItem::SelectAll, &mut clip, 0.0);
        t.apply_menu(MenuItem::Cut, &mut clip, 0.0);
        assert_eq!((t.text(), clip.0.as_deref()), ("", Some("abc")));
        t.apply_menu(MenuItem::Paste, &mut clip, 0.0);
        t.apply_menu(MenuItem::Paste, &mut clip, 0.0);
        assert_eq!(t.text(), "abcabc");
    }

    #[test]
    fn text_input_undo_redo_groups() {
        let mut t = TextInput::new(100);
        for (i, c) in "yaz".chars().enumerate() {
            t.type_char(c, i as f64 * 0.1);
        }
        t.type_char('ı', 5.0); // uzun aradan sonra yeni adim
        assert_eq!(t.text(), "yazı");
        key(&mut t, KeyPress::new(Key::Z).cmd());
        assert_eq!(t.text(), "yaz");
        key(&mut t, KeyPress::new(Key::Z).cmd());
        assert_eq!(t.text(), "");
        assert!(!t.can_undo());
        key(&mut t, KeyPress::new(Key::Y).cmd());
        assert_eq!(t.text(), "yaz");
        key(&mut t, KeyPress::new(Key::Z).cmd().shift());
        assert_eq!(t.text(), "yazı");
        assert_eq!(t.caret(), t.text().len());
        // Yeni yazi yinele listesini siler
        key(&mut t, KeyPress::new(Key::Z).cmd());
        t.type_char('!', 9.0);
        assert!(!t.can_redo());
        // Gezinme gruplamayi boler
        let mut t = TextInput::new(100);
        t.type_char('a', 0.0);
        key(&mut t, KeyPress::new(Key::Home));
        t.type_char('b', 0.1);
        assert_eq!(t.text(), "ba");
        t.undo();
        assert_eq!(t.text(), "a");
        // Backspace patlamasi tek adim; bos islem adim eklemez
        let mut t = input("abcdef");
        t.backspace(0.0);
        t.backspace(0.1);
        t.backspace(0.2);
        assert_eq!(t.text(), "abc");
        t.undo();
        assert_eq!(t.text(), "abcdef");
        let mut t = input("");
        t.backspace(0.0);
        assert!(!t.can_undo());
    }

    #[test]
    fn text_input_ctrl_letters_are_shortcuts_but_altgr_types() {
        let mut t = TextInput::new(100);
        assert!(!t.type_chars(&['\u{1}', 'a'], true, false, 0.0), "Ctrl+A harf yazmaz");
        assert!(t.type_chars(&['@'], true, true, 0.0), "AltGr+Q = @");
        assert!(t.type_chars(&['\r', '\u{8}', '\u{7f}', 'x'], false, false, 0.0));
        assert_eq!(t.text(), "@x");
        // AltGr ile basilan harf kisayol sayilmaz
        let mut clip = Fake(Some("YAPISTIR".into()));
        t.apply_key(KeyPress::new(Key::V).cmd().alt(), &mut clip, 0.0);
        assert_eq!(t.text(), "@x");
    }

    #[test]
    fn text_input_enter_submit_or_newline() {
        let mut t = input("mesaj");
        let e = key(&mut t, KeyPress::new(Key::Enter));
        assert!(e.submit && !e.changed);
        assert_eq!(t.text(), "mesaj");
        let mut t = TextInput::new(100).multiline().with_text("bir");
        let e = key(&mut t, KeyPress::new(Key::Enter));
        assert!(!e.submit && e.changed);
        key(&mut t, KeyPress::new(Key::Enter).shift());
        t.type_char('i', 0.0);
        assert_eq!(t.text(), "bir\n\ni");
        assert!(key(&mut t, KeyPress::new(Key::Enter).cmd()).submit);
        // Tek satira konan yazida satir sonu kalmaz
        let t = TextInput::new(100).with_text("a\nb");
        assert_eq!(t.text(), "a b");
    }

    #[test]
    fn text_input_click_positions_with_measure() {
        let mut t = input("abcdef");
        t.relayout(1000.0, 1.0, &mono);
        assert_eq!(t.index_at(0.0, 0.0, 20.0), 0);
        assert_eq!(t.index_at(14.0, 0.0, 20.0), 1);
        assert_eq!(t.index_at(16.0, 0.0, 20.0), 2);
        assert_eq!(t.index_at(500.0, 0.0, 20.0), 6);
        assert_eq!(t.index_at(-50.0, 0.0, 20.0), 0);
        // Cok baytli harfler: konum hep bir kume siniri
        let s = "çşğ👍🏽ü";
        let mut t = input(s);
        t.relayout(1000.0, 1.0, &mono);
        assert_eq!(t.index_at(21.0, 0.0, 20.0), at(s, 2));
        assert_eq!(t.index_at(31.0, 0.0, 20.0), at(s, 3));
        assert_eq!(t.index_at(39.0, 0.0, 20.0), at(s, 5), "emoji ve ten rengi tek kume");
        t.set_caret(t.index_at(39.0, 0.0, 20.0), false);
        assert_eq!(t.caret_pos(), (0, 40.0));
    }

    #[test]
    fn text_input_long_text_scroll_keeps_caret_visible() {
        let s = "a".repeat(100); // 1000 px
        let mut t = input(&s);
        t.relayout(200.0, 1.0, &mono);
        t.update_scroll(200.0, 1);
        // Imlec sonda: kaydirma imleci gosterir
        assert_eq!(t.scroll().0, 1000.0 - 198.0);
        // Kaydirilmis yazida tiklama dogru harfe
        let i = t.index_at(50.0, 0.0, 20.0);
        assert_eq!(i, ((1000.0 - 198.0 + 50.0) / 10.0f32).round() as usize);
        // Basa donunce kaydirma sifirlanir
        key(&mut t, KeyPress::new(Key::Home));
        t.update_scroll(200.0, 1);
        assert_eq!(t.scroll().0, 0.0);
        // Uzun secim: Shift+End butun yaziyi secer, imlec sonda gorunur
        key(&mut t, KeyPress::new(Key::End).shift());
        t.update_scroll(200.0, 1);
        assert_eq!(t.selected_text().len(), 100);
        let (_, x) = t.caret_pos();
        assert!(x - t.scroll().0 <= 200.0 && x - t.scroll().0 >= 0.0);
        // Yazi silinince kaydirma geri gelir
        t.backspace(0.0);
        t.relayout(200.0, 1.0, &mono);
        t.update_scroll(200.0, 1);
        assert_eq!(t.scroll().0, 0.0);
    }

    #[test]
    fn text_input_multiline_wrap_and_vertical_moves() {
        let rows = layout_rows("bir iki üç dört", Some(75.0), &mono);
        let shown: Vec<&str> = rows.iter().map(|r| &"bir iki üç dört"[r.start..r.end]).collect();
        assert_eq!(shown, vec!["bir iki ", "üç dört"]);
        let rows = layout_rows("aaaaaaaaaa", Some(35.0), &mono);
        assert_eq!(rows.len(), 4, "sigmayan kelime harften bolunur");
        assert!(rows.iter().all(|r| r.width() <= 35.0));
        let rows = layout_rows("a\n\nb", None, &mono);
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[1].start, rows[1].end), (2, 2));
        assert_eq!(layout_rows("", Some(10.0), &mono).len(), 1);

        let mut t = TextInput::new(500).multiline().with_text("birinci satır\nikinci\nüçüncü satır");
        t.relayout(1000.0, 1.0, &mono);
        assert_eq!(t.rows().len(), 3);
        // Sondan yukari: istenen sutun korunur
        key(&mut t, KeyPress::new(Key::Up));
        assert_eq!(&t.text()[..t.caret()], "birinci satır\nikinci");
        key(&mut t, KeyPress::new(Key::Up));
        assert_eq!(&t.text()[..t.caret()], "birinci satı", "ayni x (12 harf)");
        key(&mut t, KeyPress::new(Key::Down));
        key(&mut t, KeyPress::new(Key::Down));
        assert_eq!(t.caret(), t.text().len(), "sutun korundu");
        key(&mut t, KeyPress::new(Key::Down));
        assert_eq!(t.caret(), t.text().len());
        // Home / End satirin basi / sonu; Ctrl+Home yazinin basi
        key(&mut t, KeyPress::new(Key::Home));
        assert_eq!(&t.text()[t.caret()..], "üçüncü satır");
        key(&mut t, KeyPress::new(Key::Home).cmd());
        assert_eq!(t.caret(), 0);
        key(&mut t, KeyPress::new(Key::End));
        assert_eq!(&t.text()[..t.caret()], "birinci satır");
        // Satir sonunda Delete satirlari birlestirir; Ctrl+Sag sonraki satira
        key(&mut t, KeyPress::new(Key::Right).cmd());
        assert_eq!(&t.text()[t.caret()..t.caret() + 6], "ikinci");
        key(&mut t, KeyPress::new(Key::Left));
        key(&mut t, KeyPress::new(Key::Delete));
        assert_eq!(t.text(), "birinci satırikinci\nüçüncü satır");
        // Satirlara tiklama
        t.relayout(1000.0, 1.0, &mono);
        let i = t.index_at(30.0, 25.0, 20.0);
        assert_eq!(&t.text()[i..], "ncü satır");
        // Uc tik: satir
        t.select_line_at(i);
        assert_eq!(t.selected_text(), "üçüncü satır");
    }

    #[test]
    fn text_input_multiline_scroll_rows() {
        let text = (0..10).map(|i| format!("satır {i}")).collect::<Vec<_>>().join("\n");
        let mut t = TextInput::new(500).multiline().with_text(&text);
        t.relayout(1000.0, 1.0, &mono);
        t.update_scroll(1000.0, 3);
        assert_eq!(t.scroll().1, 7, "imlec son satirda: alt 3 satir gorunur");
        key(&mut t, KeyPress::new(Key::Home).cmd());
        t.update_scroll(1000.0, 3);
        assert_eq!(t.scroll().1, 0);
        key(&mut t, KeyPress::new(Key::PageDown));
        assert!(t.text()[t.caret()..].starts_with("satır 3"));
        // Kaydirilmis kutuda tiklama
        t.update_scroll(1000.0, 3);
        let first = t.scroll().1;
        let i = t.index_at(0.0, 5.0, 20.0);
        assert!(t.text()[i..].starts_with(&format!("satır {first}")));
    }

    #[test]
    fn text_input_filter_maps_and_rejects() {
        fn lower(c: char) -> Option<char> {
            c.is_ascii_alphabetic().then(|| c.to_ascii_lowercase())
        }
        let mut t = TextInput::new(10).with_filter(lower);
        t.type_chars(&['A', '1', 'b', ' '], false, false, 0.0);
        assert_eq!(t.text(), "ab");
        assert!(t.insert("C-D", 0.0));
        assert_eq!(t.text(), "abcd");
        assert!(!t.insert("123", 0.0), "hic bir sey eklenmedi");
    }
}
