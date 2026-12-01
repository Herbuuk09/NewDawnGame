//! Doku Paketi Editoru: bir paketin blok dokularini, esya simgelerini,
//! arayuz parcalarini (nisangah dahil) oyunun icinde boyar ve paket
//! bilgisini (ad, yapimci, aciklama, surum) duzenler. Simge ve arayuz
//! parcalari duz resimdir: ayni tuval `NetCanvas::new_flat` ile acilir.
//!
//! Ekran oyunun kalibina uyar: `TexEditor::draw` cizer ve bir `EditorAction`
//! dondurur; app/screens.rs eylemi uygular (paket listesini tazeler, kayittan
//! sonra paketi yeniden yukler). Dosyaya yazma packs.rs'te, sadece
//! ResourcePack/<paket>/ icine.
//!
//! | Dosya        | Icerik                                                   |
//! |--------------|----------------------------------------------------------|
//! | `canvas.rs`  | 3 x 4 acinim tuvali, kalem / kova / cizgi, yuz islemleri |
//! | `history.rs` | geri al / yinele                                         |
//! | `ruler.rs`   | cetvel cizgileri                                         |
//! | `color.rs`   | RGB / HSV, palet                                         |
//! | `packs.rs`   | paket listesi, yeni paket / kopya, okuma ve kaydetme     |
//! | `png.rs`     | PNG yazici                                               |
//! | `preview.rs` | 3B onizleme (render hedefi, fareyle dondurme)            |
mod canvas;
mod color;
mod history;
mod packs;
pub(crate) mod png;
mod preview;
mod ruler;

use crate::resource_packs::block_net::{NetFace, DIR_COUNT};
use crate::theme::{self, Style};
use crate::ui::{hit, panel, tooltip, UI_ACCENT, UI_DANGER, UI_MUTED};
use canvas::{face_key_color, face_label, NetCanvas, Rgba, CELL_SIZES, CLEAR, FACES};
use history::History;
use macroquad::prelude::*;
use packs::{BlockRef, FlatRef, PackEntry, PackInfo};
use preview::Orbit;

/// Ekranin ana uygulamaya bildirdigi is
pub enum EditorAction {
    None,
    /// Ana menuye don
    Back,
    /// Paket diske yazildi: paket listesi tazelensin, etkin paketse yeniden
    /// yuklensin (oyun yeni dokuyu hemen kullansin). `leave`: sonra ana menu.
    Saved { folder: String, leave: bool },
    /// Yeni paket olustu: paket listesi tazelensin
    PacksChanged,
    /// Bu paketi oyunda etkin paket yap
    UsePack(String),
    /// Oyundan cik (pencere kapatildi, degisiklikler kaydedildi / birakildi)
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pencil,
    Eraser,
    Picker,
    Fill,
    Line,
}

/// (arac, ad, ipucu, kisayol)
const TOOLS: [(Tool, &str, &str, KeyCode); 5] = [
    (Tool::Pencil, "Kalem", "Kalem (B): sol tıkla seçili renkle boya, sürükleyerek çiz.", KeyCode::B),
    (
        Tool::Eraser,
        "Silgi",
        "Silgi (E): pikseli saydam yapar. Tamamen silinen yüz oyunda Default paketinden gelir.",
        KeyCode::E,
    ),
    (
        Tool::Picker,
        "Damlalık",
        "Damlalık (I): tıklanan pikselin rengini seçer. Alt + tık her araçta çalışır.",
        KeyCode::I,
    ),
    (Tool::Fill, "Kova", "Kova (G): aynı renkteki komşu pikselleri boyar; yüzün karesinin dışına taşmaz.", KeyCode::G),
    (Tool::Line, "Çizgi", "Çizgi (L): basılı tutup sürükle, bırakınca düz çizgi çizilir.", KeyCode::L),
];

/// Editorun bolumu
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Blocks,
    Icons,
    Ui,
    Info,
}

/// (bolum, ad, ipucu)
const MODES: [(Mode, &str, &str); 4] = [
    (Mode::Blocks, "Bloklar", "Blok dokuları: her blok 3 x 4 açınımlı tek resim."),
    (
        Mode::Icons,
        "İkonlar",
        "Envanterde ve hızlı erişimde görünen eşya ve blok simgeleri (items/). Düz resim olarak boyanır.",
    ),
    (
        Mode::Ui,
        "Arayüz",
        "Düğmeler, paneller, yuvalar, kalpler, nişangah ve diğer arayüz parçaları (ui/). Kenar bilgileri korunur.",
    ),
    (Mode::Info, "Paket Bilgisi", "Paketin adı, yapımcısı, açıklaması ve sürümü (pack.json)."),
];

impl Mode {
    /// Duz resim listesinin sirasi
    fn flat_index(self) -> Option<usize> {
        match self {
            Mode::Icons => Some(0),
            Mode::Ui => Some(1),
            _ => None,
        }
    }
}

/// Duz resim listesi (simgeler ya da arayuz parcalari)
#[derive(Default)]
struct FlatList {
    refs: Vec<FlatRef>,
    own: Vec<bool>,
    icons: IconAtlas,
    sel: usize,
    scroll: usize,
}

/// Paket bilgisi alanlari: (ad, ipucu, en fazla karakter)
const INFO_FIELDS: [(&str, &str, usize); 4] = [
    ("Paket adı", "Paket listesinde görünen ad. Klasör adı değişmez.", 32),
    ("Yapımcı", "Paketi hazırlayanın adı.", 32),
    ("Açıklama", "Paket listesinde adın altında görünen kısa açıklama.", 120),
    ("Sürüm", "Paketin sürümü, ör. 1.0", 16),
];

/// Onizleme zemini: (ad, ipucu)
const PREVIEW_BGS: [(&str, &str); 3] = [
    ("Dama", "Önizleme zemini: saydam yerler damalı görünür."),
    ("Koyu", "Önizleme zemini: koyu (gece, mağara)."),
    ("Açık", "Önizleme zemini: açık (gökyüzü, kar)."),
];

/// Kaydedilmemis degisiklik varken istenen gecis
#[derive(Clone, Copy, PartialEq, Debug)]
enum Nav {
    Back,
    /// Listede (acik bolumde) bir girdi
    Block(usize),
    /// Tuvalin bolumu degisir (Bloklar / Ikonlar / Arayuz)
    Mode(Mode),
    Pack(usize),
    /// "Yeni Paket" penceresi (yeni pakete gecince acik blok yeniden okunur)
    NewPack,
    /// Pencere kapatildi (X / Alt+F4)
    Quit,
}

enum Modal {
    None,
    /// Yeni paket ya da secili paketin kopyasi
    NewPack { name: String, n: u32, copy: bool, error: String },
    Unsaved(Nav),
}

/// GPU'daki dokular: acinimin (duz resmin) tamami ve dunya yonlerindeki
/// yuzler (sadece acinimda)
struct Gpu {
    w: u32,
    h: u32,
    net: Texture2D,
    tiles: Option<[Texture2D; DIR_COUNT]>,
}

fn nearest_texture(w: u32, h: u32, bytes: &[u8]) -> Texture2D {
    let t = Texture2D::from_rgba8(w as u16, h as u16, bytes);
    t.set_filter(FilterMode::Nearest);
    t
}

/// Blok listesinin simgeleri tek dokuda: liste satirlari simge basina ayri
/// cizim (ve macroquad'in hic geri vermedigi bir GPU tamponu) acmasin.
#[derive(Default)]
struct IconAtlas {
    /// Liste sirasiyla (genislik, yukseklik, RGBA)
    pixels: Vec<(u32, u32, Vec<u8>)>,
    /// (doku, hucre genisligi, hucre yuksekligi, satirdaki hucre)
    tex: Option<(Texture2D, u32, u32, u32)>,
}

impl IconAtlas {
    /// Dokuyu simgelerden yeniden kurar (paket acilinca / blok kaydedilince)
    fn rebuild(&mut self) {
        self.tex = None;
        let cw = self.pixels.iter().map(|p| p.0).max().unwrap_or(0);
        let ch = self.pixels.iter().map(|p| p.1).max().unwrap_or(0);
        if cw == 0 || ch == 0 || self.pixels.is_empty() {
            return;
        }
        let cols = (4096 / cw).clamp(1, 32).min(self.pixels.len() as u32);
        let rows = (self.pixels.len() as u32).div_ceil(cols);
        let (w, h) = (cols * cw, rows * ch);
        if w > 16384 || h > 16384 {
            return;
        }
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        for (k, (pw, ph, px)) in self.pixels.iter().enumerate() {
            let (cx, cy) = ((k as u32 % cols) * cw, (k as u32 / cols) * ch);
            let row = (*pw * 4) as usize;
            for y in 0..*ph as usize {
                if px.len() < (y + 1) * row {
                    break;
                }
                let start = (((cy as usize + y) * w as usize) + cx as usize) * 4;
                bytes[start..start + row].copy_from_slice(&px[y * row..(y + 1) * row]);
            }
        }
        self.tex = Some((nearest_texture(w, h, &bytes), cw, ch, cols));
    }

    /// `i`. girdinin simgesi (x, y)'deki `s` boyundaki kareye, orani korunarak
    fn draw(&self, i: usize, x: f32, y: f32, s: f32) {
        let (Some((tex, cw, ch, cols)), Some((pw, ph, _))) = (&self.tex, self.pixels.get(i)) else {
            return;
        };
        let (cx, cy) = ((i as u32 % cols) * cw, (i as u32 / cols) * ch);
        let k = s / (*pw).max(*ph) as f32;
        let (dw, dh) = (*pw as f32 * k, *ph as f32 * k);
        draw_texture_ex(
            tex,
            x + (s - dw) / 2.0,
            y + (s - dh) / 2.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(dw, dh)),
                source: Some(Rect::new(cx as f32, cy as f32, *pw as f32, *ph as f32)),
                ..Default::default()
            },
        );
    }
}

/// Ekran bolgeleri
struct Layout {
    top: Rect,
    left: Rect,
    center: Rect,
    right: Rect,
}

impl Layout {
    fn new() -> Layout {
        Layout::within(Rect::new(0.0, 0.0, screen_width(), screen_height()))
    }

    /// Verilen alanin icinde (NewDawn Engine editoru bir sekmede gosterir)
    fn within(area: Rect) -> Layout {
        let (ox, oy, sw, sh) = (area.x, area.y, area.w, area.h);
        let m = 12.0;
        let top_h = 60.0;
        let left_w = (sw * 0.18).clamp(200.0, 270.0);
        let right_w = (sw * 0.23).clamp(260.0, 340.0);
        let y0 = m + top_h + m;
        let h = (sh - y0 - m).max(200.0);
        let left = Rect::new(ox + m, oy + y0, left_w, h);
        let right = Rect::new(ox + sw - m - right_w, oy + y0, right_w, h);
        let cx = left.x + left.w + m;
        Layout {
            top: Rect::new(ox + m, oy + m, sw - 2.0 * m, top_h),
            left,
            center: Rect::new(cx, oy + y0, (right.x - m - cx).max(200.0), h),
            right,
        }
    }
}

/// Cetvel kalinligi (piksel)
const RULER: f32 = 28.0;
/// Yakinlastirma basamaklari (bir doku pikselinin ekrandaki boyu)
const ZOOMS: [f32; 16] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0];
const RECENT_MAX: usize = 12;
const UI_FONT: f32 = 18.0;

fn rgba_color(c: Rgba) -> Color {
    Color::from_rgba(c[0], c[1], c[2], c[3])
}

fn ctrl_down() -> bool {
    is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl)
}

/// 2B cizim kirpma alani (None: kirpma yok)
fn clip(r: Option<Rect>) {
    // Biriken yazilar onceki kirpma alaniyla cizilsin
    theme::flush_text_batch();
    let rect = r.map(|r| (r.x.floor() as i32, r.y.floor() as i32, r.w.ceil().max(0.0) as i32, r.h.ceil().max(0.0) as i32));
    unsafe {
        get_internal_gl().quad_gl.scissor(rect);
    }
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// Saydamligi gosteren dama deseni (`origin`e hizali `s` piksellik kareler)
fn checker(r: Rect, origin: Vec2, s: f32, light: Color, dark: Color) {
    draw_rectangle(r.x, r.y, r.w, r.h, light);
    let i0 = ((r.x - origin.x) / s).floor() as i32;
    let i1 = ((r.x + r.w - origin.x) / s).ceil() as i32;
    let j0 = ((r.y - origin.y) / s).floor() as i32;
    let j1 = ((r.y + r.h - origin.y) / s).ceil() as i32;
    for j in j0..j1 {
        for i in i0..i1 {
            if (i + j).rem_euclid(2) == 0 {
                continue;
            }
            let q = Rect::new(origin.x + i as f32 * s, origin.y + j as f32 * s, s, s);
            if let Some(q) = intersect(q, r) {
                draw_rectangle(q.x, q.y, q.w, q.h, dark);
            }
        }
    }
}

/// Ic kutu zemini (paket "editor_canvas" verebilir)
fn inner_box(r: Rect) {
    if !theme::draw_skin("editor_canvas", r.x, r.y, r.w, r.h) {
        draw_rectangle(r.x, r.y, r.w, r.h, theme::tone(theme::MAROON));
        draw_rectangle(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h - 4.0, theme::tone(Color::new(0.09, 0.06, 0.07, 1.0)));
    }
}

fn section_label(s: &str, x: f32, y: f32) {
    theme::shadow_text(s, x, y, 20.0, theme::GOLD);
}

/// Yan yana dugmeler: dogal genislikleri sigmazsa hepsi oranla daralir.
/// `labels`: (yazi, oncesinde ayrac bosluk var mi). Doner: (x, genislik)
fn flow(x: f32, avail: f32, labels: &[(&str, bool)]) -> Vec<(f32, f32)> {
    let gap = 6.0;
    let sep = 18.0;
    let natural: Vec<f32> = labels.iter().map(|(l, _)| theme::text_width(l, UI_FONT) + 28.0).collect();
    let spaces: f32 = labels.iter().enumerate().map(|(i, (_, s))| if i == 0 { 0.0 } else if *s { sep } else { gap }).sum();
    let k = ((avail - spaces) / natural.iter().sum::<f32>()).min(1.0);
    let mut out = Vec::with_capacity(labels.len());
    let mut cx = x;
    for (i, (_, s)) in labels.iter().enumerate() {
        if i > 0 {
            cx += if *s { sep } else { gap };
        }
        let w = natural[i] * k;
        out.push((cx, w));
        cx += w;
    }
    out
}

pub struct TexEditor {
    /// Default paketi duzenlenebilir mi (sadece NewDawn Engine true yapar)
    pub allow_default_edit: bool,
    opened: bool,
    packs: Vec<PackEntry>,
    pack: usize,
    /// Bu paketin yeni bloklari acilirken kullanilan hucre boyu
    pack_n: u32,
    blocks: Vec<BlockRef>,
    /// Blogun bu pakette kendi dosyasi var mi
    own: Vec<bool>,
    /// Blok simgeleri (hucre boyu, on yuz pikselleri) ve hepsinin tek dokusu
    icons: IconAtlas,
    block: usize,
    block_scroll: usize,
    /// Gorunen bolum
    mode: Mode,
    /// Tuvaldeki resmin bolumu (Paket Bilgisi'nde tuval acik kalir)
    canvas_mode: Mode,
    /// Simgeler ve arayuz parcalari
    flats: [FlatList; 2],
    /// Acik arayuz parcasinin 9 dilim kenarlari (onizleme icin)
    flat_border: Option<[f32; 4]>,
    /// Duz resim onizlemesinin zemini (PREVIEW_BGS)
    preview_bg: usize,
    /// Paket bilgisi: duzenlenen ve diskteki hali
    info: PackInfo,
    info_saved: PackInfo,
    /// Yazilan bilgi alani
    info_focus: Option<usize>,
    canvas: NetCanvas,
    /// Diskteki hali (kaydedilmemis degisiklik = canvas != saved)
    saved: NetCanvas,
    history: History,
    tool: Tool,
    color: Rgba,
    /// Rengin HSV hali (gri renkte ton kaybolmasin diye ayri tutulur)
    hsv: (f32, f32, f32),
    recent: Vec<Rgba>,
    zoom: f32,
    pan: Vec2,
    fit: bool,
    grid: bool,
    /// Suren firca darbesi: son piksel ve darbeden onceki tuval
    stroke: Option<((i32, i32), NetCanvas)>,
    line_from: Option<(i32, i32)>,
    pan_drag: Option<Vec2>,
    orbit: Orbit,
    orbit_drag: Option<Vec2>,
    /// Kopyala / yapistir / tumune uygula bu yuzde calisir
    face: NetFace,
    /// (genislik, yukseklik, RGBA)
    clipboard: Option<(u32, u32, Vec<u8>)>,
    modal: Modal,
    /// Durum satiri: (yazi, kalan sure, hata mi)
    message: (String, f32, bool),
    gpu: Option<Gpu>,
    gpu_dirty: bool,
    slider_drag: Option<usize>,
    backspace: f32,
    /// NewDawn Engine'de: editorun cizildigi alan (None: tam ekran). Alan
    /// verilince "Geri" dugmesi ve Esc ile geri donus yoktur.
    area: Option<Rect>,
    /// NewDawn Engine: klavye kisayollari kapali (Engine'in yazi kutusu odakta)
    keys_off: bool,
}

impl Default for TexEditor {
    fn default() -> Self {
        let color = [95, 160, 60, 255];
        TexEditor {
            allow_default_edit: false,
            opened: false,
            packs: Vec::new(),
            pack: 0,
            pack_n: 16,
            blocks: Vec::new(),
            own: Vec::new(),
            icons: IconAtlas::default(),
            block: 0,
            block_scroll: 0,
            mode: Mode::Blocks,
            canvas_mode: Mode::Blocks,
            flats: Default::default(),
            flat_border: None,
            preview_bg: 0,
            info: PackInfo::default(),
            info_saved: PackInfo::default(),
            info_focus: None,
            canvas: NetCanvas::new(16),
            saved: NetCanvas::new(16),
            history: History::default(),
            tool: Tool::Pencil,
            color,
            hsv: color::rgb_to_hsv(color),
            recent: Vec::new(),
            zoom: 8.0,
            pan: Vec2::ZERO,
            fit: true,
            grid: true,
            stroke: None,
            line_from: None,
            pan_drag: None,
            orbit: Orbit::default(),
            orbit_drag: None,
            face: NetFace::Front,
            clipboard: None,
            modal: Modal::None,
            message: (String::new(), 0.0, false),
            gpu: None,
            gpu_dirty: true,
            slider_drag: None,
            backspace: 0.0,
            area: None,
            keys_off: false,
        }
    }
}

fn root() -> std::path::PathBuf {
    crate::resource_packs::resource_pack_dir()
}

impl TexEditor {
    // ---------------------------------------------------------------- durum

    /// Ekran acilirken: paketler ve bloklar okunur, etkin paket secilir
    pub fn open(&mut self, active_pack: &str) {
        self.opened = true;
        self.modal = Modal::None;
        self.info_focus = None;
        self.packs = packs::list_packs();
        if self.packs.is_empty() {
            self.packs.push(PackEntry { folder: packs::DEFAULT_PACK.into(), name: packs::DEFAULT_PACK.into() });
        }
        self.pack = self
            .packs
            .iter()
            .position(|p| p.folder == active_pack)
            .or_else(|| self.packs.iter().position(|p| p.read_only()))
            .unwrap_or(0);
        self.blocks = packs::block_list();
        self.block = self.block.min(self.blocks.len().saturating_sub(1));
        self.flats[0].refs = packs::item_list();
        self.flats[1].refs = packs::ui_list();
        for f in &mut self.flats {
            f.sel = f.sel.min(f.refs.len().saturating_sub(1));
        }
        self.load_pack_meta(16);
        self.load_current_block();
        self.orbit = Orbit::default();
    }

    fn pack_entry(&self) -> &PackEntry {
        &self.packs[self.pack.min(self.packs.len() - 1)]
    }

    fn read_only(&self) -> bool {
        self.pack_entry().read_only()
    }

    /// NewDawn Engine: editoru bu alana yerlestirir (None: tam ekran)
    pub fn set_area(&mut self, area: Option<Rect>) {
        self.area = area;
    }

    /// Kaydedilmemis degisiklik var mi (NewDawn Engine durum satiri)
    pub fn has_unsaved(&self) -> bool {
        self.opened && self.dirty()
    }

    fn layout(&self) -> Layout {
        self.area.map_or_else(Layout::new, Layout::within)
    }

    fn canvas_dirty(&self) -> bool {
        self.canvas != self.saved
    }

    fn info_dirty(&self) -> bool {
        self.info != self.info_saved
    }

    fn dirty(&self) -> bool {
        self.canvas_dirty() || self.info_dirty()
    }

    /// Acik tuvalin duz resim listesi (Bloklar'da None)
    fn flat_list(&self) -> Option<&FlatList> {
        self.canvas_mode.flat_index().map(|i| &self.flats[i])
    }

    /// Acik tuvaldeki girdinin adi
    fn entry_name(&self) -> &str {
        match self.flat_list() {
            Some(f) => f.refs.get(f.sel).map_or("", |r| r.name.as_str()),
            None => self.blocks.get(self.block).map_or("", |b| b.name.as_str()),
        }
    }

    /// Paketin hucre boyu, her girdinin "kendi dosyasi var mi" bilgisi,
    /// simgeleri ve paket bilgisi
    fn load_pack_meta(&mut self, n_default: u32) {
        let root = root();
        let folder = self.pack_entry().folder.clone();
        self.pack_n = packs::pack_cell_size(&root, &folder).unwrap_or(n_default);
        self.own.clear();
        self.icons.pixels.clear();
        for b in &self.blocks {
            let lb = packs::load_block(&root, &folder, b, self.pack_n);
            self.own.push(lb.own);
            self.icons.pixels.push(Self::icon_of(&lb.canvas));
        }
        self.icons.rebuild();
        for list in &mut self.flats {
            list.own.clear();
            list.icons.pixels.clear();
            for r in &list.refs {
                let lf = packs::load_flat(&root, &folder, r);
                list.own.push(lf.own);
                list.icons.pixels.push(Self::icon_of(&lf.canvas));
            }
            list.icons.rebuild();
        }
        self.info = packs::read_info(&root, &folder);
        self.info_saved = self.info.clone();
        self.info_focus = None;
    }

    /// Listedeki simge: blokta on yuz, duz resimde butun resim
    fn icon_of(c: &NetCanvas) -> (u32, u32, Vec<u8>) {
        let (w, h) = c.face_size();
        (w, h, c.face_pixels(NetFace::Front))
    }

    /// Acik girdinin bu paketteki (eksikse Default'taki) hali
    fn load_entry(&self, root: &std::path::Path, folder: &str, n: u32) -> Option<(NetCanvas, Option<[f32; 4]>)> {
        match self.flat_list() {
            Some(f) => {
                let lf = packs::load_flat(root, folder, f.refs.get(f.sel)?);
                Some((lf.canvas, lf.border))
            }
            None => Some((packs::load_block(root, folder, self.blocks.get(self.block)?, n).canvas, None)),
        }
    }

    fn load_current_block(&mut self) {
        let folder = self.pack_entry().folder.clone();
        let (canvas, border) = self.load_entry(&root(), &folder, self.pack_n).unwrap_or_else(|| {
            let c = if self.canvas_mode == Mode::Blocks { NetCanvas::new(self.pack_n) } else { NetCanvas::new_flat(16, 16) };
            (c, None)
        });
        self.canvas = canvas;
        self.flat_border = border;
        self.saved = self.canvas.clone();
        self.history.clear();
        self.stroke = None;
        self.line_from = None;
        self.gpu_dirty = true;
        self.fit = true;
    }

    /// Istenen gecis; kaydedilmemis degisiklik varsa once sorulur. Girdi /
    /// bolum degisince sadece tuval sorulur (paket bilgisi yerinde kalir).
    fn request(&mut self, nav: Nav) -> EditorAction {
        let canvas_only = matches!(nav, Nav::Block(_) | Nav::Mode(_));
        if if canvas_only { self.canvas_dirty() } else { self.dirty() } {
            self.modal = Modal::Unsaved(nav);
            return EditorAction::None;
        }
        self.perform(nav)
    }

    fn perform(&mut self, nav: Nav) -> EditorAction {
        match nav {
            Nav::Back => {
                self.opened = false;
                return EditorAction::Back;
            }
            Nav::Block(i) => {
                match self.canvas_mode.flat_index() {
                    Some(k) => self.flats[k].sel = i.min(self.flats[k].refs.len().saturating_sub(1)),
                    None => self.block = i.min(self.blocks.len().saturating_sub(1)),
                }
                self.load_current_block();
            }
            Nav::Mode(m) => {
                self.mode = m;
                if m != Mode::Info && m != self.canvas_mode {
                    self.canvas_mode = m;
                    self.load_current_block();
                }
            }
            Nav::Pack(i) => {
                self.pack = i.min(self.packs.len().saturating_sub(1));
                self.load_pack_meta(16);
                self.load_current_block();
            }
            Nav::NewPack => {
                self.modal = Modal::NewPack { name: "Yeni Paket".into(), n: self.modal_n(), copy: false, error: String::new() };
            }
            Nav::Quit => return EditorAction::Quit,
        }
        EditorAction::None
    }

    /// Bolum secimi: Paket Bilgisi ve tuvalin kendi bolumu sorusuz acilir
    fn select_mode(&mut self, m: Mode) -> EditorAction {
        if m == Mode::Info || m == self.canvas_mode {
            self.mode = m;
            self.info_focus = None;
            return EditorAction::None;
        }
        self.request(Nav::Mode(m))
    }

    /// Pencere kapatilmak istendi: kaydedilmemis degisiklik varsa sorar ve
    /// true doner (cikis bekler); yoksa false (hemen cikilabilir).
    pub fn confirm_quit(&mut self) -> bool {
        if self.opened && self.dirty() {
            self.modal = Modal::Unsaved(Nav::Quit);
            return true;
        }
        false
    }

    fn say(&mut self, text: impl Into<String>, error: bool) {
        self.message = (text.into(), if error { 5.0 } else { 3.0 }, error);
    }

    /// Kaydeder: tuval bolumunde acik girdiyi (ve degistiyse paket
    /// bilgisini), Paket Bilgisi'nde bilgiyi (ve degistiyse tuvali)
    fn save(&mut self) -> EditorAction {
        if self.read_only() {
            self.open_copy_modal(self.modal_n());
            return EditorAction::None;
        }
        let folder = self.pack_entry().folder.clone();
        let mut wrote = false;
        if self.mode != Mode::Info || self.canvas_dirty() {
            wrote |= self.save_canvas(&folder);
        }
        if self.mode == Mode::Info || self.info_dirty() {
            wrote |= self.save_info(&folder);
        }
        if wrote {
            EditorAction::Saved { folder, leave: false }
        } else {
            EditorAction::None
        }
    }

    /// Acik girdiyi pakete yazar
    fn save_canvas(&mut self, folder: &str) -> bool {
        let root = root();
        let (result, name) = match self.canvas_mode.flat_index() {
            Some(k) => {
                let Some(r) = self.flats[k].refs.get(self.flats[k].sel).cloned() else {
                    return false;
                };
                (packs::save_flat(&root, folder, &r, &self.canvas), r.name)
            }
            None => {
                let Some(block) = self.blocks.get(self.block).cloned() else {
                    return false;
                };
                (packs::save_block(&root, folder, &block, &self.canvas), block.name)
            }
        };
        match result {
            Ok(_) => {
                self.saved = self.canvas.clone();
                let icon = Self::icon_of(&self.canvas);
                let (own, icons, i) = match self.canvas_mode.flat_index() {
                    Some(k) => {
                        let f = &mut self.flats[k];
                        (&mut f.own, &mut f.icons, f.sel)
                    }
                    None => {
                        self.pack_n = self.canvas.n;
                        (&mut self.own, &mut self.icons, self.block)
                    }
                };
                if let Some(o) = own.get_mut(i) {
                    *o = true;
                }
                if let Some(slot) = icons.pixels.get_mut(i) {
                    *slot = icon;
                    icons.rebuild();
                }
                self.say(format!("Kaydedildi: {name}"), false);
                true
            }
            Err(e) => {
                self.say(format!("Kaydedilemedi: {e}"), true);
                false
            }
        }
    }

    /// Paket bilgisini pack.json'a yazar; paket listesi yeni adla tazelenir
    fn save_info(&mut self, folder: &str) -> bool {
        match packs::save_info(&root(), folder, &self.info) {
            Ok(()) => {
                self.info.name = self.info.name.trim().to_string();
                self.info_saved = self.info.clone();
                self.packs = packs::list_packs();
                if let Some(i) = self.packs.iter().position(|p| p.folder == folder) {
                    self.pack = i;
                }
                if self.mode == Mode::Info {
                    self.say(format!("Kaydedildi: {}", self.info.name), false);
                }
                true
            }
            Err(e) => {
                self.say(format!("Kaydedilemedi: {e}"), true);
                false
            }
        }
    }

    /// Yeni paket / kopya penceresinde onerilen hucre boyu
    fn modal_n(&self) -> u32 {
        if self.canvas_mode == Mode::Blocks {
            self.canvas.n
        } else {
            self.pack_n
        }
    }

    fn open_copy_modal(&mut self, n: u32) {
        let name = if self.read_only() { "Yeni Paket".to_string() } else { format!("{} Kopya", self.pack_entry().name) };
        self.modal = Modal::NewPack { name, n, copy: true, error: String::new() };
    }

    /// Duzenlenebilir mi; Default'ta kopya penceresini acar
    fn editable(&mut self) -> bool {
        if self.read_only() {
            self.open_copy_modal(self.modal_n());
            return false;
        }
        true
    }

    /// Tuvali degistiren islem: degistiyse geri alinabilir olur
    fn edit(&mut self, f: impl FnOnce(&mut NetCanvas) -> bool) {
        if !self.editable() {
            return;
        }
        let before = self.canvas.clone();
        if f(&mut self.canvas) {
            self.history.push(before);
            self.gpu_dirty = true;
        }
    }

    fn undo(&mut self) {
        if let Some(prev) = self.history.undo(&self.canvas) {
            self.canvas = prev;
            self.gpu_dirty = true;
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.history.redo(&self.canvas) {
            self.canvas = next;
            self.gpu_dirty = true;
        }
    }

    fn copy_face(&mut self) {
        let (w, h) = self.canvas.face_size();
        self.clipboard = Some((w, h, self.canvas.face_pixels(self.face)));
        if self.canvas.is_flat() {
            self.say(format!("Kopyalandı: {}", self.entry_name()), false);
        } else {
            self.say(format!("Kopyalandı: {}", face_label(self.face)), false);
        }
    }

    fn paste_face(&mut self) {
        let Some((w, h, px)) = self.clipboard.clone() else {
            return;
        };
        let face = self.face;
        self.edit(|c| {
            let (fw, fh) = c.face_size();
            let px = if (w, h) == (fw, fh) { px } else { canvas::resample(&px, w, h, fw, fh) };
            c.set_face_pixels(face, &px)
        });
    }

    fn set_cell_size(&mut self, n: u32) {
        if n == self.canvas.n && self.canvas.face_size() == (n, n) {
            return;
        }
        if self.read_only() {
            self.open_copy_modal(n);
            return;
        }
        // pack_n kayitta degisir (kaydedilmezse sonraki blok eski boyda acilir)
        let before = self.canvas.clone();
        self.canvas = if self.canvas.is_flat() { self.canvas.resized(n, n) } else { self.canvas.resampled(n) };
        self.history.push(before);
        self.gpu_dirty = true;
    }

    fn set_color(&mut self, c: Rgba) {
        self.color = c;
        let (h, s, v) = color::rgb_to_hsv(c);
        // Gri / siyah renkte ton (ve siyahta doygunluk) korunur
        self.hsv = (if s > 0.0 { h } else { self.hsv.0 }, if v > 0.0 { s } else { self.hsv.1 }, v);
    }

    fn remember_color(&mut self) {
        let c = self.color;
        self.recent.retain(|r| *r != c);
        self.recent.insert(0, c);
        self.recent.truncate(RECENT_MAX);
    }

    /// GPU dokularini tuvale esitler
    fn sync_gpu(&mut self) {
        let n = self.canvas.n;
        let (w, h, flat) = (self.canvas.width(), self.canvas.height(), self.canvas.is_flat());
        let fresh = self.gpu.as_ref().map_or(true, |g| g.w != w || g.h != h || g.tiles.is_some() == flat);
        if fresh {
            // Boy degisti (geri al / olcekle / baska girdi): yeniden sigdir
            if self.gpu.is_some() {
                self.fit = true;
            }
            let tiles = (!flat).then(|| {
                let t = self.canvas.dir_tiles();
                std::array::from_fn(|d| nearest_texture(n, n, &t[d].bytes))
            });
            self.gpu = Some(Gpu { w, h, net: nearest_texture(w, h, &self.canvas.px), tiles });
        } else if self.gpu_dirty {
            if let Some(g) = &self.gpu {
                g.net.update(&self.canvas.to_image());
                if let Some(tiles) = &g.tiles {
                    for (t, img) in tiles.iter().zip(self.canvas.dir_tiles()) {
                        t.update(&img);
                    }
                }
            }
        }
        self.gpu_dirty = false;
    }

    /// Ad kutusuna / paket bilgisi alanina yazi (app/input.rs'ten)
    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        if let Modal::NewPack { name, error, .. } = &mut self.modal {
            let before = name.clone();
            crate::screens::edit_text(name, typed, 32, &mut self.backspace, dt);
            if *name != before {
                error.clear();
            }
            return;
        }
        if !matches!(self.modal, Modal::None) || self.mode != Mode::Info {
            return;
        }
        let Some(i) = self.info_focus else {
            return;
        };
        if self.read_only() {
            if !typed.is_empty() {
                self.info_focus = None;
                self.open_copy_modal(self.modal_n());
            }
            return;
        }
        let max = INFO_FIELDS[i].2;
        let field = match i {
            0 => &mut self.info.name,
            1 => &mut self.info.author,
            2 => &mut self.info.description,
            _ => &mut self.info.version,
        };
        // Aciklamada noktalama da yazilabilir
        for &c in typed {
            let ok = crate::screens::name_char_allowed(c) || (i == 2 && ",:;?/+&%".contains(c));
            if ok && field.chars().count() < max {
                field.push(c);
            }
        }
        crate::screens::edit_text(field, &[], max, &mut self.backspace, dt);
    }

    // ---------------------------------------------------------------- cizim

    /// Ekrani cizer. `active_pack`: oyunda etkin paketin klasoru.
    pub fn draw(&mut self, active_pack: &str, mouse: Vec2, clicked: bool, dt: f32) -> EditorAction {
        // Default paketi sadece engine yazabilir
        packs::set_allow_default(self.allow_default_edit);
        if !self.opened {
            self.open(active_pack);
        }
        self.sync_gpu();
        if !is_mouse_button_down(MouseButton::Left) {
            self.slider_drag = None;
        }
        let modal = !matches!(self.modal, Modal::None);
        // Pencere acikken arkadaki her sey fareyi gormez
        let m = if modal { vec2(-1.0e5, -1.0e5) } else { mouse };
        let click = clicked && !modal;
        let bg = self.area.unwrap_or_else(|| Rect::new(0.0, 0.0, screen_width(), screen_height()));
        draw_rectangle(bg.x, bg.y, bg.w, bg.h, theme::tone(Color::new(0.07, 0.05, 0.07, 0.86)));

        let mut action = EditorAction::None;
        let mut tip: Option<String> = None;
        if modal {
            if is_key_pressed(KeyCode::Escape) {
                self.modal = Modal::None;
            }
        } else if !self.keys_off {
            action = self.shortcuts();
        }
        let l = self.layout();
        // Yazilar bolge bolge toplu cizilir (cizim cagrisi ve GPU tamponu az)
        theme::begin_text_batch();
        let a = self.draw_top(&l, active_pack, m, click, &mut tip);
        action = merge(action, a);
        theme::flush_text_batch();
        let a = self.draw_left(&l, m, click, &mut tip);
        action = merge(action, a);
        theme::flush_text_batch();
        if self.mode == Mode::Info {
            self.draw_info(&l, m, click, &mut tip);
            theme::flush_text_batch();
            self.draw_info_card(&l);
        } else {
            self.draw_center(&l, m, click, modal, &mut tip);
            theme::flush_text_batch();
            self.draw_right(&l, m, click, &mut tip);
        }
        theme::end_text_batch();
        if !matches!(self.modal, Modal::None) {
            theme::begin_text_batch();
            let a = self.draw_modal(mouse, clicked);
            theme::end_text_batch();
            action = merge(action, a);
        }
        if let Some(t) = tip {
            tooltip(&t, mouse);
        }
        self.message.1 -= dt;
        action
    }

    fn shortcuts(&mut self) -> EditorAction {
        let ctrl = ctrl_down();
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if self.mode == Mode::Info {
            // Yazi alanlari: Esc alandan cikar, Tab / Enter sonraki alana gecer
            if let Some(i) = self.info_focus {
                if is_key_pressed(KeyCode::Escape) {
                    self.info_focus = None;
                } else if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::Enter) {
                    let k = INFO_FIELDS.len();
                    self.info_focus = Some(if shift { (i + k - 1) % k } else { (i + 1) % k });
                } else if ctrl && is_key_pressed(KeyCode::S) {
                    return self.save();
                }
                return EditorAction::None;
            }
            if is_key_pressed(KeyCode::Escape) && self.area.is_none() {
                return self.request(Nav::Back);
            }
            if ctrl && is_key_pressed(KeyCode::S) {
                return self.save();
            }
            return EditorAction::None;
        }
        if is_key_pressed(KeyCode::Escape) && self.area.is_none() {
            return self.request(Nav::Back);
        }
        if ctrl {
            if is_key_pressed(KeyCode::Z) {
                if shift {
                    self.redo();
                } else {
                    self.undo();
                }
            } else if is_key_pressed(KeyCode::Y) {
                self.redo();
            } else if is_key_pressed(KeyCode::S) {
                return self.save();
            } else if is_key_pressed(KeyCode::C) {
                self.copy_face();
            } else if is_key_pressed(KeyCode::V) {
                self.paste_face();
            }
            return EditorAction::None;
        }
        for (tool, _, _, key) in TOOLS {
            if is_key_pressed(key) {
                self.tool = tool;
            }
        }
        EditorAction::None
    }

    fn draw_top(&mut self, l: &Layout, active_pack: &str, m: Vec2, click: bool, tip: &mut Option<String>) -> EditorAction {
        let r = l.top;
        panel(r.x, r.y, r.w, r.h);
        let base = r.y + r.h / 2.0 + 10.0;
        theme::shadow_text("Doku Paketi Editörü", r.x + 18.0, base, 30.0, theme::GOLD);
        let title_w = theme::text_width("Doku Paketi Editörü", 30.0);
        let entry = if self.mode == Mode::Info { "Paket Bilgisi" } else { self.entry_name() };
        let star = if self.dirty() { " *" } else { "" };
        let info = format!("{}  /  {}{}", self.pack_entry().name, entry, star);

        let mut action = EditorAction::None;
        let bh = 40.0;
        let by = r.y + (r.h - bh) / 2.0 - 2.0;
        let mut bx = r.x + r.w - 14.0;
        if self.area.is_none() {
            bx -= 110.0;
            if theme::draw_button("Geri", bx, by, 110.0, bh, m, click, Style::Normal, true) {
                action = self.request(Nav::Back);
            }
            if hit(m, bx, by, 110.0, bh) {
                *tip = Some("Ana menüye dön (Esc).".into());
            }
            bx -= 10.0;
        }
        bx -= 130.0;
        let can_save = !self.read_only();
        if theme::draw_button("Kaydet", bx, by, 130.0, bh, m, click, Style::Primary, can_save) {
            action = self.save();
        }
        if hit(m, bx, by, 130.0, bh) {
            *tip = Some(if can_save {
                match self.mode {
                    Mode::Blocks => "Bloğu pakete kaydeder (Ctrl+S); oyun yeni dokuyu hemen kullanır.".into(),
                    Mode::Icons => "Simgeyi pakete kaydeder (Ctrl+S); envanter yeni simgeyi hemen kullanır.".into(),
                    Mode::Ui => "Arayüz parçasını pakete kaydeder (Ctrl+S); oyun yeni görünümü hemen kullanır.".into(),
                    Mode::Info => "Paket bilgisini pack.json dosyasına kaydeder (Ctrl+S).".into(),
                }
            } else {
                "Default paketi salt okunurdur: değiştirmek için kopyasını oluştur.".into()
            });
        }
        if self.pack_entry().folder != active_pack {
            let w = 170.0;
            bx -= w + 10.0;
            if theme::draw_button("Paketi Kullan", bx, by, w, bh, m, click, Style::Normal, true) {
                action = EditorAction::UsePack(self.pack_entry().folder.clone());
            }
            if hit(m, bx, by, w, bh) {
                *tip = Some("Bu paketi oyunda etkin paket yap.".into());
            }
        }
        // Paket / blok adi ve durum yazisi, dugmelere kadar
        let ix = r.x + 18.0 + title_w + 28.0;
        let room = bx - 16.0 - ix;
        if room > 60.0 {
            if self.message.1 > 0.0 && !self.message.0.is_empty() {
                let c = if self.message.2 { theme::tone(UI_DANGER) } else { theme::tone(UI_ACCENT) };
                let s = theme::fit_text(&self.message.0, room, 20.0);
                theme::shadow_text(&s, ix, base - 2.0, 20.0, c);
            } else {
                let s = theme::fit_text(&info, room, 22.0);
                theme::shadow_text(&s, ix, base - 2.0, 22.0, theme::CREAM);
            }
        }
        action
    }

    fn draw_left(&mut self, l: &Layout, m: Vec2, click: bool, tip: &mut Option<String>) -> EditorAction {
        let r = l.left;
        panel(r.x, r.y, r.w, r.h);
        let x = r.x + 14.0;
        let w = r.w - 28.0;
        let mut y = r.y + 30.0;
        let mut action = EditorAction::None;
        section_label("Paket", x, y);
        y += 12.0;
        // < paket adi >
        let ab = 34.0;
        let count = self.packs.len();
        if theme::draw_button("<", x, y, ab, ab, m, click, Style::Normal, count > 1) {
            action = self.request(Nav::Pack((self.pack + count - 1) % count));
        }
        if hit(m, x, y, ab, ab) {
            *tip = Some("Önceki paket".into());
        }
        if theme::draw_button(">", x + w - ab, y, ab, ab, m, click, Style::Normal, count > 1) {
            action = self.request(Nav::Pack((self.pack + 1) % count));
        }
        if hit(m, x + w - ab, y, ab, ab) {
            *tip = Some("Sonraki paket".into());
        }
        let (nx, nw) = (x + ab + 6.0, w - 2.0 * ab - 12.0);
        theme::draw_field(nx, y, nw, ab, false, hit(m, nx, y, nw, ab));
        let name = theme::fit_text(&self.pack_entry().name, nw - 16.0, 20.0);
        let tw = theme::text_width(&name, 20.0);
        theme::text(&name, nx + (nw - tw) / 2.0, y + 23.0, 20.0, WHITE);
        if hit(m, nx, y, nw, ab) {
            *tip = Some(if self.read_only() {
                "Default paketi oyunla gelir ve salt okunurdur. Boyamaya başlayınca kopyasını oluşturman istenir.".into()
            } else {
                format!("Düzenlenen paket: ResourcePack/{}", self.pack_entry().folder)
            });
        }
        y += ab + 8.0;
        if self.read_only() {
            theme::text("Salt okunur", x, y + 14.0, 18.0, UI_MUTED);
            y += 22.0;
        }
        let bh = 34.0;
        if theme::draw_button("Yeni Paket", x, y, w, bh, m, click, Style::Normal, true) {
            // Yeni pakete gecince acik blok oradan okunur: once degisiklikler sorulur
            action = self.request(Nav::NewPack);
        }
        if hit(m, x, y, w, bh) {
            *tip = Some("Boş bir paket oluşturur; eksik dokular oyunda Default paketinden gelir.".into());
        }
        y += bh + 6.0;
        let copy_style = if self.read_only() { Style::Primary } else { Style::Normal };
        if theme::draw_button("Kopya Oluştur", x, y, w, bh, m, click, copy_style, true) {
            self.open_copy_modal(self.modal_n());
        }
        if hit(m, x, y, w, bh) {
            *tip = Some("Bu paketin kopyasını yeni bir adla oluşturur; açık resim kopyada düzenlenir.".into());
        }
        y += bh + 12.0;
        // Bolumler: 2 x 2 sekme
        let tw = (w - 6.0) / 2.0;
        for (i, (mode, label, help)) in MODES.iter().enumerate() {
            let bx = x + (i % 2) as f32 * (tw + 6.0);
            let by = y + (i / 2) as f32 * (bh + 6.0);
            if theme::draw_tab_button(label, bx, by, tw, bh, m, click, self.mode == *mode) && self.mode != *mode {
                action = self.select_mode(*mode);
            }
            if hit(m, bx, by, tw, bh) {
                *tip = Some((*help).into());
            }
        }
        y += 2.0 * bh + 6.0 + 12.0;
        if self.mode == Mode::Info {
            return action;
        }
        // Hucre boyu (blok) / simge boyu; arayuz parcasinin boyu sadece yazilir
        if self.mode == Mode::Ui {
            let (cw, ch) = self.canvas.face_size();
            theme::shadow_text(&format!("Boyut  {cw} x {ch}"), x, y + 22.0, 18.0, UI_MUTED);
            if hit(m, x, y, w, bh) {
                *tip = Some("Arayüz parçasının boyu Default paketindekiyle aynı kalır; kenar bilgileri bu boya göredir.".into());
            }
        } else {
            let label = if self.mode == Mode::Blocks { "Hücre" } else { "Boyut" };
            theme::shadow_text(label, x, y + 22.0, 18.0, UI_MUTED);
            let lw = theme::text_width("Hücre", 18.0).max(theme::text_width("Boyut", 18.0)) + 10.0;
            let sw = (w - lw - 12.0) / 3.0;
            let size = self.canvas.face_size();
            for (i, n) in CELL_SIZES.into_iter().enumerate() {
                let bx = x + lw + i as f32 * (sw + 6.0);
                if theme::draw_tab_button(&n.to_string(), bx, y, sw, bh, m, click, size == (n, n)) {
                    self.set_cell_size(n);
                }
                if hit(m, bx, y, sw, bh) {
                    *tip = Some(if self.mode == Mode::Blocks {
                        format!(
                            "Hücre boyu {n} piksel: bloğun her yüzü {n} x {n}, resim {} x {} olur. Değiştirmek bloğu piksel bozmadan ölçekler.",
                            3 * n,
                            4 * n
                        )
                    } else {
                        format!("Simge {n} x {n} piksel olur. Değiştirmek simgeyi piksel bozmadan ölçekler.")
                    });
                }
            }
        }
        y += bh + 18.0;

        // Liste: bloklar, simgeler ya da arayuz parcalari
        let title = match self.mode {
            Mode::Icons => "İkonlar",
            Mode::Ui => "Arayüz",
            _ => "Bloklar",
        };
        section_label(title, x, y + 6.0);
        y += 16.0;
        let list = Rect::new(x - 4.0, y, w + 8.0, r.y + r.h - 12.0 - y);
        inner_box(list);
        let row_h = 38.0;
        let visible = ((list.h - 8.0) / row_h).floor().max(1.0) as usize;
        let len = match self.mode.flat_index() {
            Some(k) => self.flats[k].refs.len(),
            None => self.blocks.len(),
        };
        let (sel, mut scroll) = match self.mode.flat_index() {
            Some(k) => (self.flats[k].sel, self.flats[k].scroll),
            None => (self.block, self.block_scroll),
        };
        let max_scroll = len.saturating_sub(visible);
        if hit(m, list.x, list.y, list.w, list.h) {
            let wheel = mouse_wheel().1;
            if wheel < 0.0 {
                scroll = (scroll + 1).min(max_scroll);
            } else if wheel > 0.0 {
                scroll = scroll.saturating_sub(1);
            }
        }
        scroll = scroll.min(max_scroll);
        match self.mode.flat_index() {
            Some(k) => self.flats[k].scroll = scroll,
            None => self.block_scroll = scroll,
        }
        let mut pick = None;
        // Simgeler satirlarin sekillerinden sonra, hepsi tek dokudan (tek cizim);
        // satirlar ust uste binmez, goruntu ayni
        let mut icon_spots: Vec<(usize, f32, f32, f32)> = Vec::new();
        for (row, i) in (scroll..len).take(visible).enumerate() {
            let ry = list.y + 4.0 + row as f32 * row_h;
            let (rx, rw) = (list.x + 4.0, list.w - 8.0);
            let hover = hit(m, rx, ry, rw, row_h - 2.0);
            if i == sel {
                draw_rectangle(rx, ry, rw, row_h - 2.0, theme::tone(Color::new(0.85, 0.55, 0.30, 0.35)));
                draw_rectangle_lines(rx, ry, rw, row_h - 2.0, 2.0, theme::tone(theme::GOLD));
            } else if hover {
                draw_rectangle(rx, ry, rw, row_h - 2.0, theme::tone(Color::new(1.0, 1.0, 1.0, 0.08)));
            }
            let s = 28.0;
            let (ix, iy) = (rx + 5.0, ry + (row_h - 2.0 - s) / 2.0);
            draw_rectangle(ix - 1.0, iy - 1.0, s + 2.0, s + 2.0, theme::tone(theme::MAROON));
            icon_spots.push((i, ix, iy, s));
            let (name, own) = match self.mode.flat_index() {
                Some(k) => (self.flats[k].refs[i].name.as_str(), self.flats[k].own.get(i).copied().unwrap_or(false)),
                None => (self.blocks[i].name.as_str(), self.own.get(i).copied().unwrap_or(false)),
            };
            let fitted = theme::fit_text(name, rw - s - 30.0, 20.0);
            theme::text(&fitted, ix + s + 10.0, ry + 25.0, 20.0, if i == sel { WHITE } else { theme::CREAM });
            if own {
                draw_rectangle(rx + rw - 12.0, ry + (row_h - 2.0) / 2.0 - 3.0, 6.0, 6.0, theme::tone(theme::GOLD));
            }
            if hover {
                *tip = Some(match self.mode.flat_index() {
                    Some(k) => {
                        let f = &self.flats[k].refs[i];
                        let from = if f.mod_id.is_some() { "modun kendi dokusundan" } else { "Default paketinden" };
                        if own {
                            format!("{name}: bu pakette kendi resmi var ({}).", f.rel_path())
                        } else {
                            format!("{name}: bu pakette resmi yok, oyunda {from} geliyor ({}).", f.rel_path())
                        }
                    }
                    None => {
                        let from = if self.blocks[i].is_vanilla() { "Default paketinden" } else { "modun kendi dokusundan" };
                        if own {
                            format!("{name}: bu pakette kendi dokusu var.")
                        } else {
                            format!("{name}: bu pakette dokusu yok, oyunda {from} geliyor.")
                        }
                    }
                });
                if click && i != sel {
                    pick = Some(i);
                }
            }
        }
        let atlas = match self.mode.flat_index() {
            Some(k) => &self.flats[k].icons,
            None => &self.icons,
        };
        for (i, ix, iy, s) in icon_spots {
            atlas.draw(i, ix, iy, s);
        }
        if len > visible {
            // Kaydirma cubugu
            let th = list.h - 8.0;
            let bar_h = (th * visible as f32 / len as f32).max(20.0);
            let t = scroll as f32 / max_scroll.max(1) as f32;
            draw_rectangle(list.x + list.w - 6.0, list.y + 4.0 + (th - bar_h) * t, 3.0, bar_h, theme::tone(Color::new(1.0, 0.85, 0.6, 0.5)));
        }
        if let Some(i) = pick {
            action = self.request(Nav::Block(i));
        }
        action
    }

    fn draw_center(&mut self, l: &Layout, m: Vec2, click: bool, modal: bool, tip: &mut Option<String>) {
        let r = l.center;
        panel(r.x, r.y, r.w, r.h);
        let x = r.x + 14.0;
        let w = r.w - 28.0;
        let bh = 34.0;
        let mut y = r.y + 14.0;

        // ---- 1. satir: araclar, geri al / yinele, izgara
        let mut labels: Vec<(&str, bool)> = TOOLS.iter().map(|t| (t.1, false)).collect();
        labels.extend([("Geri Al", true), ("Yinele", false), ("Izgara", true)]);
        let pos = flow(x, w, &labels);
        for (i, (tool, name, help, _)) in TOOLS.iter().enumerate() {
            let (bx, bw) = pos[i];
            if theme::draw_tab_button(name, bx, y, bw, bh, m, click, self.tool == *tool) {
                self.tool = *tool;
            }
            if hit(m, bx, y, bw, bh) {
                *tip = Some((*help).into());
            }
        }
        let (bx, bw) = pos[5];
        if theme::draw_button("Geri Al", bx, y, bw, bh, m, click, Style::Normal, self.history.can_undo()) {
            self.undo();
        }
        if hit(m, bx, y, bw, bh) {
            *tip = Some("Son değişikliği geri al (Ctrl+Z).".into());
        }
        let (bx, bw) = pos[6];
        if theme::draw_button("Yinele", bx, y, bw, bh, m, click, Style::Normal, self.history.can_redo()) {
            self.redo();
        }
        if hit(m, bx, y, bw, bh) {
            *tip = Some("Geri alınanı yinele (Ctrl+Y).".into());
        }
        let (bx, bw) = pos[7];
        if theme::draw_tab_button("Izgara", bx, y, bw, bh, m, click, self.grid) {
            self.grid = !self.grid;
        }
        if hit(m, bx, y, bw, bh) {
            *tip = Some("Piksel ızgarasını ve yüz etiketlerini göster / gizle.".into());
        }
        y += bh + 8.0;

        // ---- 2. satir: yuz secimi ve yuz islemleri (duz resimde kopyala / yapistir)
        let flat = self.canvas.is_flat();
        if flat {
            let pos = flow(x, w, &[("Kopyala", false), ("Yapıştır", false)]);
            let (bx, bw) = pos[0];
            if theme::draw_button("Kopyala", bx, y, bw, bh, m, click, Style::Normal, true) {
                self.copy_face();
            }
            if hit(m, bx, y, bw, bh) {
                *tip = Some("Resmin tamamını kopyala (Ctrl+C).".into());
            }
            let (bx, bw) = pos[1];
            if theme::draw_button("Yapıştır", bx, y, bw, bh, m, click, Style::Normal, self.clipboard.is_some()) {
                self.paste_face();
            }
            if hit(m, bx, y, bw, bh) {
                *tip = Some("Kopyalananı bu resme yapıştır; boyu farklıysa ölçeklenir (Ctrl+V).".into());
            }
        }
        let mut labels: Vec<(&str, bool)> = FACES.iter().map(|f| (face_label(*f), false)).collect();
        labels.extend([("Kopyala", true), ("Yapıştır", false), ("Tümüne Uygula", false)]);
        let pos = flow(x, w, &labels);
        for (i, face) in FACES.iter().enumerate() {
            if flat {
                break;
            }
            let (bx, bw) = pos[i];
            if theme::draw_tab_button(face_label(*face), bx, y, bw, bh, m, click, self.face == *face) {
                self.face = *face;
            }
            // Sablondaki renk: dugmenin altinda serit
            draw_rectangle(bx + 6.0, y + bh - 9.0, bw - 12.0, 4.0, rgba_color(face_key_color(*face)));
            if hit(m, bx, y, bw, bh) {
                *tip = Some(format!(
                    "{} yüzünü seç. Kopyala, Yapıştır ve Tümüne Uygula seçili yüzde çalışır; boyanan yüz de seçilir.",
                    face_label(*face)
                ));
            }
        }
        if !flat {
            let (bx, bw) = pos[6];
            if theme::draw_button("Kopyala", bx, y, bw, bh, m, click, Style::Normal, true) {
                self.copy_face();
            }
            if hit(m, bx, y, bw, bh) {
                *tip = Some("Seçili yüzü kopyala (Ctrl+C).".into());
            }
            let (bx, bw) = pos[7];
            if theme::draw_button("Yapıştır", bx, y, bw, bh, m, click, Style::Normal, self.clipboard.is_some()) {
                self.paste_face();
            }
            if hit(m, bx, y, bw, bh) {
                *tip = Some("Kopyalanan yüzü seçili yüze yapıştır (Ctrl+V).".into());
            }
            let (bx, bw) = pos[8];
            if theme::draw_button("Tümüne Uygula", bx, y, bw, bh, m, click, Style::Normal, true) {
                let face = self.face;
                self.edit(|c| c.apply_to_all(face));
            }
            if hit(m, bx, y, bw, bh) {
                *tip = Some("Seçili yüzü bloğun altı yüzüne de uygula.".into());
            }
        }
        y += bh + 10.0;

        // ---- Tuval ve cetveller
        let status_h = 26.0;
        let box_r = Rect::new(x, y, w, r.y + r.h - 12.0 - status_h - y);
        inner_box(box_r);
        let cx = box_r.x + 3.0;
        let cy = box_r.y + 3.0;
        let area = Rect::new(cx + RULER, cy + RULER, box_r.w - 6.0 - RULER, box_r.h - 6.0 - RULER);
        if area.w < 20.0 || area.h < 20.0 {
            return;
        }
        let n = self.canvas.n;
        let (nw, nh) = (self.canvas.width(), self.canvas.height());
        if self.fit {
            // Cetvelin sifirina dayali, tamami gorunur, tam sayi buyutme
            let z = ((area.w - 12.0) / nw as f32).min((area.h - 12.0) / nh as f32).floor().max(1.0);
            self.zoom = z.min(ZOOMS[ZOOMS.len() - 1]);
            self.pan = Vec2::ZERO;
            self.fit = false;
        }
        let z = self.zoom;
        let o = vec2(area.x, area.y) + self.pan;
        let over = !modal && area.contains(m);
        let tx = ((m.x - o.x) / z).floor() as i32;
        let ty = ((m.y - o.y) / z).floor() as i32;
        let hover_face = if over { self.canvas.face_at(tx, ty) } else { None };

        // -- fare: yakinlastirma, kaydirma, boyama
        if over {
            let wheel = mouse_wheel().1;
            if wheel != 0.0 {
                let i = ZOOMS.iter().position(|&s| s >= z).unwrap_or(ZOOMS.len() - 1);
                let ni = if wheel > 0.0 { (i + 1).min(ZOOMS.len() - 1) } else { i.saturating_sub(1) };
                let nz = ZOOMS[ni];
                // Imlecin altindaki doku pikseli yerinde kalsin
                let tex = (m - o) / z;
                self.pan = m - vec2(area.x, area.y) - tex * nz;
                self.zoom = nz;
            }
            if is_mouse_button_pressed(MouseButton::Right) || is_mouse_button_pressed(MouseButton::Middle) {
                self.pan_drag = Some(m);
            }
            if click {
                let alt = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
                if let Some(face) = hover_face {
                    if alt || self.tool == Tool::Picker {
                        self.set_color(self.canvas.get(tx as u32, ty as u32));
                    } else if self.editable() {
                        self.face = face;
                        match self.tool {
                            Tool::Pencil | Tool::Eraser => {
                                let before = self.canvas.clone();
                                let c = if self.tool == Tool::Eraser { CLEAR } else { self.color };
                                if self.tool == Tool::Pencil {
                                    self.remember_color();
                                }
                                if self.canvas.set(tx, ty, c) {
                                    self.gpu_dirty = true;
                                }
                                self.stroke = Some(((tx, ty), before));
                            }
                            Tool::Fill => {
                                let c = self.color;
                                self.remember_color();
                                self.edit(|cv| cv.fill(tx, ty, c));
                            }
                            Tool::Line => self.line_from = Some((tx, ty)),
                            Tool::Picker => {}
                        }
                    }
                }
            }
        }
        if let Some(last) = self.pan_drag {
            if is_mouse_button_down(MouseButton::Right) || is_mouse_button_down(MouseButton::Middle) {
                self.pan += m - last;
                self.pan_drag = Some(m);
            } else {
                self.pan_drag = None;
            }
        }
        let left_down = is_mouse_button_down(MouseButton::Left) && !modal;
        if let Some((last, before)) = self.stroke.take() {
            if left_down {
                let c = if self.tool == Tool::Eraser { CLEAR } else { self.color };
                if (tx, ty) != last && self.canvas.line(last, (tx, ty), c) {
                    self.gpu_dirty = true;
                }
                self.stroke = Some(((tx, ty), before));
            } else if self.canvas != before {
                self.history.push(before);
            }
        }
        if let Some(from) = self.line_from {
            if !left_down {
                self.line_from = None;
                let c = self.color;
                self.remember_color();
                self.edit(|cv| cv.line(from, (tx, ty), c));
            }
        }

        // -- tuval cizimi (alana kirpili)
        clip(Some(area));
        draw_rectangle(area.x, area.y, area.w, area.h, theme::tone(Color::new(0.05, 0.04, 0.05, 1.0)));
        let cell = n as f32 * z;
        if flat {
            let rect = Rect::new(o.x, o.y, nw as f32 * z, nh as f32 * z);
            if let Some(vis) = intersect(rect, area) {
                checker(vis, vec2(rect.x, rect.y), 8.0, theme::tone(Color::new(0.80, 0.80, 0.82, 1.0)), theme::tone(Color::new(0.64, 0.64, 0.67, 1.0)));
            }
        }
        for row in 0..if flat { 0 } else { 4u32 } {
            for col in 0..3u32 {
                let rect = Rect::new(o.x + col as f32 * cell, o.y + row as f32 * cell, cell, cell);
                let Some(vis) = intersect(rect, area) else {
                    continue;
                };
                let face = FACES.iter().find(|f| f.cell() == (col, row));
                if face.is_some() {
                    checker(vis, vec2(rect.x, rect.y), 8.0, theme::tone(Color::new(0.80, 0.80, 0.82, 1.0)), theme::tone(Color::new(0.64, 0.64, 0.67, 1.0)));
                } else {
                    // Bos hucre: koyu dama + capraz taramalar
                    checker(vis, vec2(rect.x, rect.y), 8.0, theme::tone(Color::new(0.16, 0.14, 0.16, 1.0)), theme::tone(Color::new(0.12, 0.10, 0.12, 1.0)));
                    let mut k = -cell;
                    while k < cell {
                        let (x0, y0) = (rect.x + k.max(0.0), rect.y + (-k).max(0.0));
                        let len = cell - k.abs();
                        draw_line(x0, y0, x0 + len, y0 + len, 1.0, theme::tone(Color::new(1.0, 1.0, 1.0, 0.05)));
                        k += 12.0;
                    }
                }
            }
        }
        if let Some(g) = &self.gpu {
            draw_texture_ex(&g.net, o.x, o.y, WHITE, DrawTextureParams { dest_size: Some(vec2(nw as f32 * z, nh as f32 * z)), ..Default::default() });
        }
        // Piksel izgarasi (duz resimde butun resim)
        if flat && self.grid && z >= 5.0 {
            let c = theme::tone(Color::new(0.55, 0.55, 0.58, 0.35));
            let (rx, ry) = (o.x.round(), o.y.round());
            let (fw, fh) = (nw as f32 * z, nh as f32 * z);
            for i in 1..nw {
                let d = i as f32 * z + 0.5;
                let c = if i % 4 == 0 { theme::tone(Color::new(0.85, 0.8, 0.7, 0.5)) } else { c };
                draw_line(rx + d, ry, rx + d, ry + fh, 1.0, c);
            }
            for i in 1..nh {
                let d = i as f32 * z + 0.5;
                let c = if i % 4 == 0 { theme::tone(Color::new(0.85, 0.8, 0.7, 0.5)) } else { c };
                draw_line(rx, ry + d, rx + fw, ry + d, 1.0, c);
            }
        }
        if flat {
            draw_rectangle_lines(o.x - 1.0, o.y - 1.0, nw as f32 * z + 2.0, nh as f32 * z + 2.0, 2.0, theme::tone(theme::GOLD));
        }
        // Piksel izgarasi (sadece yuz hucrelerinde)
        if !flat && self.grid && z >= 5.0 {
            // Orta gri: hem acik hem koyu piksellerde gorunur
            let c = theme::tone(Color::new(0.55, 0.55, 0.58, 0.35));
            for face in FACES {
                let (fx, fy) = self.canvas.face_origin(face);
                let (rx, ry) = ((o.x + fx as f32 * z).round(), (o.y + fy as f32 * z).round());
                for i in 1..n {
                    let d = i as f32 * z + 0.5;
                    let strong = i % 4 == 0;
                    let c = if strong { theme::tone(Color::new(0.85, 0.8, 0.7, 0.5)) } else { c };
                    draw_line(rx + d, ry, rx + d, ry + cell, 1.0, c);
                    draw_line(rx, ry + d, rx + cell, ry + d, 1.0, c);
                }
            }
        }
        // Acinim cizgileri (sablondaki gibi butun hucre sinirlari)
        let edge = theme::tone(Color::new(1.0, 0.92, 0.75, 0.22));
        for col in 0..if flat { 0 } else { 4 } {
            let lx = o.x + col as f32 * cell;
            draw_line(lx, o.y, lx, o.y + 4.0 * cell, 1.0, edge);
        }
        for row in 0..if flat { 0 } else { 5 } {
            let ly = o.y + row as f32 * cell;
            draw_line(o.x, ly, o.x + 3.0 * cell, ly, 1.0, edge);
        }
        // Yuz cerceveleri (kullanicinin renk anahtari) ve etiketler
        for face in if flat { [].as_slice() } else { FACES.as_slice() }.iter().copied() {
            let (fx, fy) = self.canvas.face_origin(face);
            let (rx, ry) = (o.x + fx as f32 * z, o.y + fy as f32 * z);
            let k = rgba_color(face_key_color(face));
            let selected = face == self.face;
            let t = if selected { 3.0 } else { 2.0 };
            draw_rectangle_lines(rx - t / 2.0, ry - t / 2.0, cell + t, cell + t, t, k);
            if self.grid && cell >= 40.0 {
                let label = face_label(face);
                let size = if cell >= 90.0 { 18.0 } else { 15.0 };
                let lw = theme::text_width(label, size) + 10.0;
                draw_rectangle(rx + 2.0, ry + 2.0, lw, size + 4.0, Color::new(k.r * 0.35, k.g * 0.35, k.b * 0.35, 0.85));
                draw_rectangle(rx + 2.0, ry + 2.0, 3.0, size + 4.0, k);
                theme::text(label, rx + 7.0, ry + size, size, WHITE);
            }
        }
        // Imlec: secili pikselin cercevesi, cizgi onizlemesi
        if let Some(from) = self.line_from {
            let c = rgba_color(self.color);
            for (px, py) in canvas::line_points(from, (tx, ty)) {
                if self.canvas.face_at(px, py).is_some() {
                    draw_rectangle(o.x + px as f32 * z, o.y + py as f32 * z, z, z, Color::new(c.r, c.g, c.b, 0.7));
                }
            }
        }
        if hover_face.is_some() {
            let (hx, hy) = (o.x + tx as f32 * z, o.y + ty as f32 * z);
            if matches!(self.tool, Tool::Pencil | Tool::Line) && self.stroke.is_none() && self.line_from.is_none() {
                let c = rgba_color(self.color);
                draw_rectangle(hx, hy, z, z, Color::new(c.r, c.g, c.b, 0.55 * c.a));
            }
            draw_rectangle_lines(hx - 1.0, hy - 1.0, z + 2.0, z + 2.0, 2.0, WHITE);
        }
        clip(None);

        // -- cetveller
        let top = Rect::new(area.x, cy, area.w, RULER);
        let left = Rect::new(cx, area.y, RULER, area.h);
        let mx = over.then_some(m.x);
        let my = over.then_some(m.y);
        // Duz resimde numarali cizgiler 8 / 16 / 64 pikselde (yazilar sigsin)
        let ruler_cell = if !flat {
            n
        } else if nw.max(nh) <= 32 {
            8
        } else if nw.max(nh) <= 128 {
            16
        } else {
            64
        };
        draw_ruler(top, true, o.x, z, nw, ruler_cell, mx);
        draw_ruler(left, false, o.y, z, nh, ruler_cell, my);
        // Kose: cetvellerin sifir noktasi
        draw_rectangle(cx, cy, RULER, RULER, theme::tone(Color::new(0.20, 0.13, 0.12, 1.0)));
        draw_rectangle_lines(cx, cy, RULER, RULER, 1.0, theme::tone(Color::new(1.0, 0.9, 0.6, 0.35)));
        if (hit(m, top.x, top.y, top.w, top.h) || hit(m, left.x, left.y, left.w, left.h)) && !modal {
            *tip = Some(if flat {
                format!("Cetvel: doku pikseli ölçeği. Kısa çizgi her piksel, uzunlar 4 ve 8 piksel, numaralılar {ruler_cell} pikselde. Resim cetvelin sıfırına dayalıdır.")
            } else {
                format!(
                    "Cetvel: doku pikseli ölçeği. Kısa çizgi her piksel, uzunlar 4 ve 8 piksel, en uzunlar hücre sınırları ({n} piksel). Açınım cetvelin sıfırına dayalıdır."
                )
            });
        }

        // -- durum satiri
        let sy = box_r.y + box_r.h + 20.0;
        let mut status = if flat {
            format!("{} x {}   x{}", nw, nh, z as u32)
        } else {
            format!("{} x {}   Hücre {}   x{}", nw, nh, n, z as u32)
        };
        if flat && hover_face.is_some() {
            let p = self.canvas.get(tx as u32, ty as u32);
            status = format!("{status}      x {}  y {}   {}", tx, ty, color::hex(p));
        } else if let Some(face) = hover_face {
            let (fx, fy) = self.canvas.face_origin(face);
            let p = self.canvas.get(tx as u32, ty as u32);
            status = format!(
                "{status}      {}  x {}  y {}   (yüzde {}, {})   {}",
                face_label(face),
                tx,
                ty,
                tx as u32 - fx,
                ty as u32 - fy,
                color::hex(p)
            );
        }
        theme::text(&status, x + 2.0, sy, 20.0, UI_MUTED);
        let fit_w = 92.0;
        let fx = x + w - fit_w;
        if theme::draw_button("Sığdır", fx, sy - 20.0, fit_w, 26.0, m, click, Style::Normal, true) {
            self.fit = true;
        }
        if hit(m, fx, sy - 20.0, fit_w, 26.0) {
            *tip = Some(
                if flat {
                    "Resmi cetvelin sıfırına dayayıp ekrana sığdır. Tekerlek: yakınlaştır, sağ / orta tuşla sürükle: kaydır."
                } else {
                    "Açınımı cetvelin sıfırına dayayıp ekrana sığdır. Tekerlek: yakınlaştır, sağ / orta tuşla sürükle: kaydır."
                }
                .into(),
            );
        }
    }

    fn draw_right(&mut self, l: &Layout, m: Vec2, click: bool, tip: &mut Option<String>) {
        let r = l.right;
        panel(r.x, r.y, r.w, r.h);
        let x = r.x + 14.0;
        let w = r.w - 28.0;
        // Renk bolumunun yuksekligi once hesaplanir; onizleme kalan yeri alir
        let sw_cell = 24.0;
        let pal_cols = (((w - 64.0) / sw_cell).floor() as usize).clamp(6, 12);
        let pal_rows = color::PALETTE.len().div_ceil(pal_cols);
        let slider_h = 22.0;
        let color_h = 28.0 + (pal_rows as f32 * sw_cell).max(56.0) + 10.0 + 7.0 * slider_h + 10.0 + 24.0 + 8.0;
        let prev_top = r.y + 30.0;
        let tools_h = 64.0;
        let size = (r.h - 30.0 - color_h - tools_h - 18.0).min(w).max(80.0);
        let flat = self.canvas.is_flat();
        section_label(if flat { "Önizleme" } else { "3B Önizleme" }, x, r.y + 28.0);
        let pr = Rect::new(x + (w - size) / 2.0, prev_top + 8.0, size, size);
        inner_box(pr);
        let ty = pr.y + pr.h + 8.0;
        let tile = tools_h - 8.0;
        if flat {
            self.draw_flat_preview(pr, m, tip);
            // Onizleme zemini
            let bw = (w - 12.0) / 3.0;
            let by = ty + (tile - 34.0) / 2.0;
            for (i, (label, help)) in PREVIEW_BGS.iter().enumerate() {
                let bx = x + i as f32 * (bw + 6.0);
                if theme::draw_tab_button(label, bx, by, bw, 34.0, m, click, self.preview_bg == i) {
                    self.preview_bg = i;
                }
                if hit(m, bx, by, bw, 34.0) {
                    *tip = Some((*help).into());
                }
            }
        } else {
            // Dondurme: sol tusla surukle; tekerlek yakinlastirir
            let over = hit(m, pr.x, pr.y, pr.w, pr.h);
            if over {
                if click {
                    self.orbit_drag = Some(m);
                }
                let wheel = mouse_wheel().1;
                if wheel != 0.0 {
                    self.orbit.zoom(wheel);
                }
                if self.orbit_drag.is_none() {
                    *tip = Some("Sürükleyerek her yöne döndür, tekerlekle yakınlaştır.".into());
                }
            }
            if let Some(last) = self.orbit_drag {
                if is_mouse_button_down(MouseButton::Left) {
                    self.orbit.drag(m - last);
                    self.orbit_drag = Some(m);
                } else {
                    self.orbit_drag = None;
                }
            }
            if let Some(tiles) = self.gpu.as_ref().and_then(|g| g.tiles.as_ref()) {
                preview::draw_block(pr.x + 2.0, pr.y + 2.0, pr.w - 4.0, pr.h - 4.0, &self.orbit, tiles, true);
            }

            // Sifirla + 2x2 doseme
            let tile_x = x + w - tile;
            if theme::draw_button("Sıfırla", x, ty + (tile - 34.0) / 2.0, 110.0, 34.0, m, click, Style::Normal, true) {
                self.orbit = Orbit::default();
            }
            if hit(m, x, ty, 110.0, tile) {
                *tip = Some("3B görünümü başa döndür.".into());
            }
            inner_box(Rect::new(tile_x - 2.0, ty - 2.0, tile + 4.0, tile + 4.0));
            if let Some(g) = &self.gpu {
                let (fx, fy) = self.canvas.face_origin(self.face);
                let n = self.canvas.n as f32;
                let h = tile / 2.0;
                for (i, j) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    draw_texture_ex(
                        &g.net,
                        tile_x + i * h,
                        ty + j * h,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(h, h)),
                            source: Some(Rect::new(fx as f32, fy as f32, n, n)),
                            ..Default::default()
                        },
                    );
                }
            }
            if hit(m, tile_x, ty, tile, tile) {
                *tip = Some(format!(
                    "{} yüzü 2 x 2 döşenmiş: yan yana konan blokların kenarları nasıl birleşiyor.",
                    face_label(self.face)
                ));
            }
            let lx = x + 118.0;
            let lw = tile_x - 8.0 - lx;
            if lw > 40.0 {
                let s = theme::fit_text(&format!("{} x 2", face_label(self.face)), lw, 18.0);
                theme::text(&s, lx, ty + tile / 2.0 + 6.0, 18.0, UI_MUTED);
            }
        }

        // ---- Renk
        let mut y = ty + tools_h + 6.0;
        section_label("Renk", x, y + 14.0);
        y += 24.0;
        // Secili renk kutusu
        let big = 52.0;
        checker(Rect::new(x, y, big, big), vec2(x, y), 6.0, theme::tone(Color::new(0.8, 0.8, 0.82, 1.0)), theme::tone(Color::new(0.6, 0.6, 0.63, 1.0)));
        draw_rectangle(x, y, big, big, rgba_color(self.color));
        draw_rectangle_lines(x, y, big, big, 2.0, theme::tone(theme::MAROON));
        if hit(m, x, y, big, big) {
            *tip = Some(format!("Seçili renk {}", color::hex(self.color)));
        }
        // Palet
        let px0 = x + big + 10.0;
        for (i, c) in color::PALETTE.iter().enumerate() {
            let (col, row) = ((i % pal_cols) as f32, (i / pal_cols) as f32);
            let (bx, by) = (px0 + col * sw_cell, y + row * sw_cell);
            let s = sw_cell - 3.0;
            draw_rectangle(bx, by, s, s, rgba_color(*c));
            let sel = *c == self.color;
            draw_rectangle_lines(bx, by, s, s, if sel { 2.0 } else { 1.0 }, if sel { WHITE } else { theme::tone(Color::new(0.0, 0.0, 0.0, 0.6)) });
            if hit(m, bx, by, s, s) {
                *tip = Some(color::hex(*c));
                if click {
                    self.set_color(*c);
                }
            }
        }
        y += (pal_rows as f32 * sw_cell).max(big) + 10.0;
        // Surguler: R G B, H S V, A
        let (h, s, v) = self.hsv;
        let c = self.color;
        let rows: [(&str, &str, f32); 7] = [
            ("R", "Kırmızı", c[0] as f32 / 255.0),
            ("G", "Yeşil", c[1] as f32 / 255.0),
            ("B", "Mavi", c[2] as f32 / 255.0),
            ("H", "Ton", h / 360.0),
            ("S", "Doygunluk", s),
            ("V", "Parlaklık", v),
            ("A", "Saydamlık: 0 tamamen saydam, 255 tamamen opak.", c[3] as f32 / 255.0),
        ];
        for (i, (label, help, t)) in rows.iter().enumerate() {
            let sy = y + i as f32 * slider_h;
            let grad = |k: f32| -> Color {
                let k = k.clamp(0.0, 1.0);
                match i {
                    0 => rgba_color([(k * 255.0) as u8, c[1], c[2], 255]),
                    1 => rgba_color([c[0], (k * 255.0) as u8, c[2], 255]),
                    2 => rgba_color([c[0], c[1], (k * 255.0) as u8, 255]),
                    3 => rgba_color(color::hsv_to_rgb(k * 360.0, 1.0, 1.0, 255)),
                    4 => rgba_color(color::hsv_to_rgb(h, k, v.max(0.2), 255)),
                    5 => rgba_color(color::hsv_to_rgb(h, s, k, 255)),
                    _ => rgba_color([c[0], c[1], c[2], (k * 255.0) as u8]),
                }
            };
            let value = match i {
                3 => format!("{}", h.round() as i32),
                4 | 5 => format!("{}", (t * 100.0).round() as i32),
                _ => format!("{}", (t * 255.0).round() as i32),
            };
            if let Some(nt) = self.color_slider(i, label, &value, x, sy, w, slider_h - 4.0, *t, m, grad) {
                let b = (nt * 255.0).round() as u8;
                match i {
                    0..=2 => {
                        let mut nc = self.color;
                        nc[i] = b;
                        self.set_color(nc);
                    }
                    3..=5 => {
                        let (mut h2, mut s2, mut v2) = self.hsv;
                        match i {
                            3 => h2 = nt * 360.0,
                            4 => s2 = nt,
                            _ => v2 = nt,
                        }
                        self.hsv = (h2, s2, v2);
                        self.color = color::hsv_to_rgb(h2, s2, v2, self.color[3]);
                    }
                    _ => self.color[3] = b,
                }
            }
            if hit(m, x, sy, w, slider_h) && self.slider_drag.is_none() {
                *tip = Some((*help).into());
            }
        }
        y += 7.0 * slider_h + 10.0;
        // Son kullanilan renkler
        let rs = 22.0;
        for (i, c) in self.recent.clone().iter().enumerate() {
            let bx = x + i as f32 * (rs + 2.0);
            if bx + rs > x + w {
                break;
            }
            checker(Rect::new(bx, y, rs, rs), vec2(bx, y), 5.5, theme::tone(Color::new(0.8, 0.8, 0.82, 1.0)), theme::tone(Color::new(0.6, 0.6, 0.63, 1.0)));
            draw_rectangle(bx, y, rs, rs, rgba_color(*c));
            draw_rectangle_lines(bx, y, rs, rs, 1.0, theme::tone(Color::new(0.0, 0.0, 0.0, 0.6)));
            if hit(m, bx, y, rs, rs) {
                *tip = Some(format!("Son kullanılan renk {}", color::hex(*c)));
                if click {
                    self.set_color(*c);
                }
            }
        }
    }

    /// Duz resim onizlemesi: ustte resmin tamami, altta oyundaki hali (9
    /// dilimli parca gerilmis, digerleri gercek boyunda 1x / 2x / 3x)
    fn draw_flat_preview(&self, pr: Rect, m: Vec2, tip: &mut Option<String>) {
        let Some(g) = &self.gpu else {
            return;
        };
        let inner = Rect::new(pr.x + 3.0, pr.y + 3.0, pr.w - 6.0, pr.h - 6.0);
        match self.preview_bg {
            0 => checker(inner, vec2(inner.x, inner.y), 10.0, theme::tone(Color::new(0.80, 0.80, 0.82, 1.0)), theme::tone(Color::new(0.64, 0.64, 0.67, 1.0))),
            1 => draw_rectangle(inner.x, inner.y, inner.w, inner.h, theme::tone(Color::new(0.10, 0.12, 0.16, 1.0))),
            _ => draw_rectangle(inner.x, inner.y, inner.w, inner.h, theme::tone(Color::new(0.62, 0.78, 0.92, 1.0))),
        }
        let (w, h) = (g.w as f32, g.h as f32);
        let half = inner.h * 0.5;
        let top = Rect::new(inner.x, inner.y, inner.w, half);
        let bottom = Rect::new(inner.x, inner.y + half, inner.w, inner.h - half);
        // Ust: tamami, mumkunse tam sayi buyutmeyle
        let k = ((top.w - 16.0) / w).min((top.h - 16.0) / h);
        let k = if k >= 1.0 { k.floor() } else { k.max(0.05) };
        let (dw, dh) = (w * k, h * k);
        draw_texture_ex(
            &g.net,
            (top.x + (top.w - dw) / 2.0).round(),
            (top.y + (top.h - dh) / 2.0).round(),
            WHITE,
            DrawTextureParams { dest_size: Some(vec2(dw, dh)), ..Default::default() },
        );
        draw_line(inner.x + 8.0, bottom.y, inner.x + inner.w - 8.0, bottom.y, 1.0, theme::tone(Color::new(0.5, 0.5, 0.5, 0.5)));
        let border = self.flat_border.filter(|b| theme::valid_border(w, h, *b));
        let help;
        if let Some(b) = border {
            // 9 dilim: kenarlar korunur, orta uzar
            let (dw, dh) = (bottom.w * 0.8, bottom.h * 0.6);
            let s = if (b[0] + b[2]) * 2.0 < dw && (b[1] + b[3]) * 2.0 < dh { 2.0 } else { 1.0 };
            let part = theme::SkinPart { tex: g.net.clone(), src: Rect::new(0.0, 0.0, w, h), border: Some(b), pad: [0.0; 4], scale: s };
            theme::draw_part(&part, (bottom.x + (bottom.w - dw) / 2.0).round(), (bottom.y + (bottom.h - dh) / 2.0).round(), dw, dh, WHITE);
            help = "Üstte resmin kendisi, altta oyundaki gibi gerilmiş hali: kenarlar korunur, orta uzar.";
        } else {
            // Gercek boyda 1x, 2x, 3x (sigmayanlar cizilmez)
            let gap = 12.0;
            let mut scales: Vec<f32> = vec![1.0, 2.0, 3.0];
            while scales.len() > 1 && scales.iter().map(|k| w * k).sum::<f32>() + gap * (scales.len() - 1) as f32 > bottom.w - 12.0 {
                scales.pop();
            }
            let total = scales.iter().map(|k| w * k).sum::<f32>() + gap * (scales.len() - 1) as f32;
            let mut bx = (bottom.x + (bottom.w - total) / 2.0).round();
            for k in scales {
                let (dw, dh) = (w * k, h * k);
                let by = (bottom.y + (bottom.h - dh) / 2.0).round();
                draw_texture_ex(&g.net, bx, by, WHITE, DrawTextureParams { dest_size: Some(vec2(dw, dh)), ..Default::default() });
                bx += dw + gap;
            }
            help = "Üstte resmin kendisi, altta oyundaki gerçek boyunda 1x, 2x ve 3x büyütmeyle.";
        }
        if hit(m, pr.x, pr.y, pr.w, pr.h) {
            *tip = Some(help.into());
        }
    }

    /// Paket Bilgisi: ad, yapimci, aciklama, surum alanlari
    fn draw_info(&mut self, l: &Layout, m: Vec2, click: bool, tip: &mut Option<String>) {
        let r = l.center;
        panel(r.x, r.y, r.w, r.h);
        let x = r.x + 24.0;
        let w = (r.w - 48.0).min(720.0);
        let mut y = r.y + 40.0;
        section_label("Paket Bilgisi", x, y);
        y += 54.0;
        let folder = self.pack_entry().folder.clone();
        let values = [&self.info.name, &self.info.author, &self.info.description, &self.info.version].map(|v| v.clone());
        let mut picked = None;
        for (i, (label, help, max)) in INFO_FIELDS.iter().enumerate() {
            let focused = self.info_focus == Some(i);
            // Sigmayan uzun yazinin sonu gorunur (yazilan yer)
            let room = w - 44.0;
            let mut shown = values[i].clone();
            while !shown.is_empty() && theme::text_width(&shown, 24.0) > room {
                shown.remove(0);
            }
            crate::ui::text_field(label, &shown, "", x, y, w, focused, m, click);
            if hit(m, x, y, w, 46.0) {
                picked = Some(i);
                let n = values[i].chars().count();
                *tip = Some(if i == 0 {
                    format!("{help} Klasör: ResourcePack/{folder}  ({n} / {max})")
                } else {
                    format!("{help}  ({n} / {max})")
                });
            }
            y += 46.0 + 44.0;
        }
        if click {
            self.info_focus = picked;
            if picked.is_some() && self.read_only() {
                self.info_focus = None;
                self.open_copy_modal(self.modal_n());
            }
        }
    }

    /// Paket Bilgisi'nde sag panel: paket listesindeki gibi kart
    fn draw_info_card(&self, l: &Layout) {
        let r = l.right;
        panel(r.x, r.y, r.w, r.h);
        let x = r.x + 14.0;
        let w = r.w - 28.0;
        section_label("Önizleme", x, r.y + 28.0);
        let info = &self.info;
        let tw = w - 24.0;
        let desc = crate::ui::wrap_text(&info.description, tw, |s| theme::text_width(s, 18.0));
        let lines = desc.len().min(6);
        let card = Rect::new(x, r.y + 44.0, w, 96.0 + lines as f32 * 22.0);
        inner_box(card);
        let tx = card.x + 12.0;
        let name = theme::fit_text(info.name.trim(), tw, 24.0);
        theme::shadow_text(&name, tx, card.y + 34.0, 24.0, theme::GOLD);
        let mut meta = Vec::new();
        if !info.author.trim().is_empty() {
            meta.push(info.author.trim().to_string());
        }
        if !info.version.trim().is_empty() {
            meta.push(format!("Sürüm {}", info.version.trim()));
        }
        let meta = theme::fit_text(&meta.join("  /  "), tw, 18.0);
        theme::text(&meta, tx, card.y + 60.0, 18.0, UI_MUTED);
        for (i, line) in desc.iter().take(lines).enumerate() {
            theme::text(line, tx, card.y + 88.0 + i as f32 * 22.0, 18.0, theme::CREAM);
        }
    }

    /// Ince renk surgusu. Suruklenince yeni deger (0..1).
    #[allow(clippy::too_many_arguments)]
    fn color_slider(
        &mut self,
        id: usize,
        label: &str,
        value: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        t: f32,
        m: Vec2,
        grad: impl Fn(f32) -> Color,
    ) -> Option<f32> {
        let lw = 20.0;
        let vw = 44.0;
        let (tx, tw) = (x + lw, w - lw - vw);
        theme::text(label, x + 2.0, y + h - 2.0, 20.0, theme::CREAM);
        let vtw = theme::text_width(value, 20.0);
        theme::text(value, x + w - vtw, y + h - 2.0, 20.0, UI_MUTED);
        if hit(m, tx, y, tw, h) && is_mouse_button_pressed(MouseButton::Left) {
            self.slider_drag = Some(id);
        }
        draw_rectangle(tx - 1.0, y - 1.0, tw + 2.0, h + 2.0, theme::tone(theme::MAROON));
        if id == 6 {
            checker(Rect::new(tx, y, tw, h), vec2(tx, y), h / 2.0, theme::tone(Color::new(0.8, 0.8, 0.82, 1.0)), theme::tone(Color::new(0.6, 0.6, 0.63, 1.0)));
        }
        let steps = 32;
        for k in 0..steps {
            let a = k as f32 / steps as f32;
            let c = grad((k as f32 + 0.5) / steps as f32);
            draw_rectangle(tx + a * tw, y, tw / steps as f32 + 0.5, h, c);
        }
        let kx = tx + t.clamp(0.0, 1.0) * tw;
        draw_rectangle(kx - 3.0, y - 3.0, 6.0, h + 6.0, theme::tone(theme::MAROON));
        draw_rectangle(kx - 1.5, y - 1.0, 3.0, h + 2.0, WHITE);
        if self.slider_drag == Some(id) && is_mouse_button_down(MouseButton::Left) {
            let nt = ((m.x - tx) / tw).clamp(0.0, 1.0);
            if (nt - t).abs() > 1e-4 {
                return Some(nt);
            }
        }
        None
    }

    fn draw_modal(&mut self, mouse: Vec2, clicked: bool) -> EditorAction {
        let (sw, sh) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, sw, sh, theme::tone(Color::new(0.0, 0.0, 0.0, 0.6)));
        match &self.modal {
            Modal::None => EditorAction::None,
            Modal::Unsaved(nav) => {
                let nav = *nav;
                let (pw, ph) = (600.0f32.min(sw - 40.0), 170.0);
                let (px, py) = ((sw - pw) / 2.0, (sh - ph) / 2.0);
                panel(px, py, pw, ph);
                draw_rectangle(px, py, pw, 3.0, theme::tone(UI_ACCENT));
                theme::shadow_text("Kaydedilmemiş değişiklikler var", px + 24.0, py + 50.0, 28.0, WHITE);
                let bw = (pw - 48.0 - 24.0) / 3.0;
                let by = py + ph - 64.0;
                let can_save = !self.read_only();
                if theme::draw_button("Kaydet", px + 24.0, by, bw, 44.0, mouse, clicked, Style::Primary, can_save)
                    || (can_save && is_key_pressed(KeyCode::Enter))
                {
                    self.modal = Modal::None;
                    let saved = self.save();
                    if self.dirty() {
                        return saved; // kaydedilemedi: hata yazisi gorunur, ekran kalir
                    }
                    if nav == Nav::Quit {
                        return EditorAction::Quit; // dosya yazildi; cikiliyor
                    }
                    let folder = self.pack_entry().folder.clone();
                    let leave = nav == Nav::Back;
                    let _ = self.perform(nav);
                    return EditorAction::Saved { folder, leave };
                }
                if theme::draw_button("Kaydetme", px + 36.0 + bw, by, bw, 44.0, mouse, clicked, Style::Danger, true) {
                    self.modal = Modal::None;
                    self.canvas = self.saved.clone();
                    self.gpu_dirty = true;
                    if !matches!(nav, Nav::Block(_) | Nav::Mode(_)) {
                        self.info = self.info_saved.clone();
                        self.info_focus = None;
                    }
                    return self.perform(nav);
                }
                if theme::draw_button("Vazgeç", px + 48.0 + 2.0 * bw, by, bw, 44.0, mouse, clicked, Style::Normal, true) {
                    self.modal = Modal::None;
                }
                EditorAction::None
            }
            Modal::NewPack { name, n, copy, error } => {
                let (name, n, copy, error) = (name.clone(), *n, *copy, error.clone());
                let (pw, ph) = (560.0f32.min(sw - 40.0), 300.0);
                let (px, py) = ((sw - pw) / 2.0, (sh - ph) / 2.0);
                panel(px, py, pw, ph);
                draw_rectangle(px, py, pw, 3.0, theme::tone(UI_ACCENT));
                let title = if copy { "Kopya Oluştur" } else { "Yeni Paket" };
                theme::shadow_text(title, px + 24.0, py + 48.0, 30.0, theme::GOLD);
                let fx = px + 24.0;
                let fw = pw - 48.0;
                crate::ui::text_field("Paket adı", &name, "", fx, py + 92.0, fw, true, mouse, clicked);
                // Hucre boyu
                let hy = py + 156.0;
                theme::shadow_text("Hücre", fx, hy + 23.0, 20.0, UI_MUTED);
                let lw = theme::text_width("Hücre", 20.0) + 14.0;
                let mut new_n = n;
                for (i, s) in CELL_SIZES.into_iter().enumerate() {
                    let bx = fx + lw + i as f32 * 76.0;
                    if theme::draw_tab_button(&s.to_string(), bx, hy, 70.0, 34.0, mouse, clicked, n == s) {
                        new_n = s;
                    }
                }
                if !error.is_empty() {
                    let e = theme::fit_text(&error, fw - (lw + 240.0), 18.0);
                    theme::text(&e, fx + lw + 240.0, hy + 23.0, 18.0, UI_DANGER);
                }
                let bw = (fw - 12.0) / 2.0;
                let by = py + ph - 62.0;
                let create = theme::draw_button("Oluştur", fx, by, bw, 44.0, mouse, clicked, Style::Primary, !name.trim().is_empty())
                    || (is_key_pressed(KeyCode::Enter) && !name.trim().is_empty());
                let cancel = theme::draw_button("Vazgeç", fx + bw + 12.0, by, bw, 44.0, mouse, clicked, Style::Normal, true);
                if let Modal::NewPack { n, .. } = &mut self.modal {
                    *n = new_n;
                }
                // Ipuclari (pencerenin ustunde)
                let mut tip = None;
                for (i, s) in CELL_SIZES.into_iter().enumerate() {
                    if hit(mouse, fx + lw + i as f32 * 76.0, hy, 70.0, 34.0) {
                        tip = Some(format!("Hücre boyu {s}: bloğun her yüzü {s} x {s} piksel."));
                    }
                }
                if hit(mouse, fx, py + 92.0, fw, 46.0) {
                    tip = Some(format!(
                        "Paketin görünen adı. Klasör adı Türkçe harfsiz yazılır: ResourcePack/{}",
                        packs::folder_name(&name)
                    ));
                }
                theme::flush_text_batch();
                if let Some(t) = tip {
                    tooltip(&t, mouse);
                }
                if cancel {
                    self.modal = Modal::None;
                    return EditorAction::None;
                }
                if create {
                    return self.create_pack(&name, new_n, copy);
                }
                EditorAction::None
            }
        }
    }

    /// Yeni paket ya da kopya; basarida o pakete gecilir
    fn create_pack(&mut self, name: &str, n: u32, copy: bool) -> EditorAction {
        let root = root();
        let from = self.pack_entry().folder.clone();
        let result = if copy { packs::copy_pack(&root, &from, name) } else { packs::create_pack(&root, name) };
        let folder = match result {
            Ok(f) => f,
            Err(e) => {
                if let Modal::NewPack { error, .. } = &mut self.modal {
                    *error = e;
                }
                return EditorAction::None;
            }
        };
        self.packs = packs::list_packs();
        let Some(i) = self.packs.iter().position(|p| p.folder == folder) else {
            if let Modal::NewPack { error, .. } = &mut self.modal {
                *error = "Paket okunamadı".into();
            }
            return EditorAction::None;
        };
        self.modal = Modal::None;
        self.pack = i;
        if copy {
            // Acik blok (degisiklikleriyle) kopyada duzenlenmeye devam eder
            let keep = self.canvas.clone();
            self.load_pack_meta(n);
            self.pack_n = n;
            if let Some((saved, _)) = self.load_entry(&root, &folder, n) {
                self.saved = saved;
            }
            // Blok yeni hucre boyuna olceklenir; duz resim oldugu gibi kalir
            self.canvas = if keep.is_flat() { keep.clone() } else { keep.resampled(n) };
            if self.canvas != keep {
                self.history.push(keep);
            }
            self.gpu_dirty = true;
        } else {
            self.load_pack_meta(n);
            self.pack_n = n;
            self.load_current_block();
            // Bos pakette blok Default'tan gelir: secilen boya olcekle
            if !self.canvas.is_flat() && self.canvas.n != n {
                self.canvas = self.canvas.resampled(n);
                self.saved = self.canvas.clone();
            }
        }
        self.say(format!("Paket oluşturuldu: {}", self.pack_entry().name), false);
        EditorAction::PacksChanged
    }

    // ---------------------------------------------------------------- olcum

    /// Ekran goruntusu icin (NEW_DAWN_BENCH_UI=editor...): Default, firin,
    /// donuk 3B gorunum. Hicbir sey yazilmaz. Turler:
    ///  * `editor_key`: yuzler kullanicinin renk anahtariyla boyali (sol ust
    ///    ceyrek beyaz isaret), yon kontrolu icin;
    ///  * `editor_zoom`: yakinlastirilmis (piksel cetveli), imlec ON yuzde;
    ///  * `editor_copy`: "Kopya Oluştur" penceresi.
    ///
    /// Doner: cizimde kullanilacak sahte fare konumu.
    pub fn bench_prepare(&mut self, variant: &str) -> Vec2 {
        let away = vec2(-100.0, -100.0);
        if self.opened {
            return if variant == "editor_zoom" { self.bench_mouse() } else { away };
        }
        let key_colors = variant == "editor_key";
        self.mode = Mode::Blocks;
        self.canvas_mode = Mode::Blocks;
        self.open(packs::DEFAULT_PACK);
        if let Some(i) = self.blocks.iter().position(|b| b.id == crate::FURNACE) {
            self.block = i;
            self.load_current_block();
        }
        if key_colors {
            let n = self.canvas.n;
            for face in FACES {
                let (x0, y0) = self.canvas.face_origin(face);
                for y in 0..n {
                    for x in 0..n {
                        let mark = x < n / 2 && y < n / 2;
                        let c = if mark { [255, 255, 255, 255] } else { face_key_color(face) };
                        self.canvas.set((x0 + x) as i32, (y0 + y) as i32, c);
                    }
                }
            }
            self.saved = self.canvas.clone();
            self.gpu_dirty = true;
        }
        self.orbit = Orbit { yaw: 0.72, pitch: 0.52, dist: 2.9 };
        self.face = NetFace::Front;
        for c in [[230, 60, 50, 255], [250, 230, 40, 255], [40, 190, 60, 255], [60, 120, 220, 255]] {
            self.set_color(c);
            self.remember_color();
        }
        self.set_color([245, 140, 40, 255]);
        match variant {
            "editor_copy" => self.open_copy_modal(self.modal_n()),
            "editor_zoom" => {
                // Sifirdan biraz kaymis, 16 kat: her piksel cizgisi gorunur
                self.fit = false;
                self.zoom = 16.0;
                self.pan = vec2(-140.0, -150.0);
                self.tool = Tool::Pencil;
                return self.bench_mouse();
            }
            _ => {}
        }
        away
    }

    /// `editor_zoom` ekran goruntusunde imlec: ON yuzun (5, 9) pikseli
    fn bench_mouse(&self) -> Vec2 {
        let l = Layout::new();
        // draw_center ile ayni yerlesim: iki dugme satiri + bosluklar
        let area_x = l.center.x + 14.0 + 3.0 + RULER;
        let area_y = l.center.y + 14.0 + (34.0 + 8.0) + (34.0 + 10.0) + 3.0 + RULER;
        let (fx, fy) = self.canvas.face_origin(NetFace::Front);
        vec2(area_x, area_y) + self.pan + vec2((fx + 5) as f32 + 0.5, (fy + 9) as f32 + 0.5) * self.zoom
    }
}

/// NewDawn Engine panellerinin gordugu girdi bilgisi (blok, simge, arayuz)
#[derive(Clone, Debug, PartialEq)]
pub struct EntryInfo {
    pub name: String,
    /// Blok kimligi (yalnizca bloklarda)
    pub block_id: Option<u8>,
    /// Paketteki goreli dosya
    pub file: String,
    /// Paketin bu girdi icin kendi dosyasi var mi
    pub own: bool,
    /// Resim boyu (blokta bir yuzun boyu)
    pub size: (u32, u32),
}

/// NewDawn Engine: editordeki paketin bilgisi
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackSummary {
    pub folder: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
    pub read_only: bool,
}

/// NewDawn Engine'in editoru barindirmasi icin (hiyerarsi, ozellikler,
/// varlik gorunumu, menuler)
impl TexEditor {
    /// Gorunen bolum
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Editorun kendi penceresi (kaydedilmemis degisiklik / yeni paket) acik mi
    pub fn modal_open(&self) -> bool {
        !matches!(self.modal, Modal::None)
    }

    /// Bolumdeki girdi sayisi (Paket Bilgisi'nde 0)
    pub fn entry_count(&self, m: Mode) -> usize {
        match m {
            Mode::Blocks => self.blocks.len(),
            Mode::Icons | Mode::Ui => m.flat_index().map_or(0, |k| self.flats[k].refs.len()),
            Mode::Info => 0,
        }
    }

    /// Bolumde secili (tuvalde acik ya da en son acilan) girdi
    pub fn current_entry(&self, m: Mode) -> Option<usize> {
        match m {
            Mode::Blocks => (!self.blocks.is_empty()).then_some(self.block),
            Mode::Icons | Mode::Ui => m.flat_index().filter(|&k| !self.flats[k].refs.is_empty()).map(|k| self.flats[k].sel),
            Mode::Info => None,
        }
    }

    /// Girdinin bilgisi
    pub fn entry_info(&self, m: Mode, i: usize) -> Option<EntryInfo> {
        match m {
            Mode::Blocks => {
                let b = self.blocks.get(i)?;
                Some(EntryInfo {
                    name: b.name.clone(),
                    block_id: Some(b.id),
                    file: format!("blocks/{}.png", b.file_key),
                    own: self.own.get(i).copied().unwrap_or(false),
                    size: (self.pack_n, self.pack_n),
                })
            }
            Mode::Icons | Mode::Ui => {
                let f = &self.flats[m.flat_index()?];
                let r = f.refs.get(i)?;
                let size = f.icons.pixels.get(i).map_or(r.size, |p| (p.0, p.1));
                Some(EntryInfo {
                    name: r.name.clone(),
                    block_id: None,
                    file: r.rel_path(),
                    own: f.own.get(i).copied().unwrap_or(false),
                    size,
                })
            }
            Mode::Info => None,
        }
    }

    /// Girdinin simgesi (x, y)'deki `s` boyundaki kareye
    pub fn draw_entry_icon(&self, m: Mode, i: usize, x: f32, y: f32, s: f32) {
        match m {
            Mode::Blocks => self.icons.draw(i, x, y, s),
            Mode::Icons | Mode::Ui => {
                if let Some(k) = m.flat_index() {
                    self.flats[k].icons.draw(i, x, y, s);
                }
            }
            Mode::Info => {}
        }
    }

    /// Editordeki paketin bilgisi (kaydedilmis hali)
    pub fn pack_summary(&self) -> PackSummary {
        if self.packs.is_empty() {
            return PackSummary::default();
        }
        let p = self.pack_entry();
        PackSummary {
            folder: p.folder.clone(),
            name: self.info_saved.name.clone(),
            author: self.info_saved.author.clone(),
            description: self.info_saved.description.clone(),
            version: self.info_saved.version.clone(),
            read_only: p.read_only(),
        }
    }

    /// Engine'den bolum / girdi secimi. Tuvalde kaydedilmemis degisiklik
    /// varsa editorun kendi sorusu acilir.
    pub fn engine_select(&mut self, m: Mode, entry: Option<usize>) {
        if !self.opened || !matches!(self.modal, Modal::None) {
            return;
        }
        if m == Mode::Info {
            self.mode = m;
            self.info_focus = None;
            return;
        }
        let len = self.entry_count(m);
        let now = self.current_entry(m).unwrap_or(0);
        let target = entry.unwrap_or(now).min(len.saturating_sub(1));
        if m == self.canvas_mode && target == now {
            self.mode = m;
            self.info_focus = None;
            return;
        }
        if self.canvas_dirty() {
            self.modal = Modal::Unsaved(if m == self.canvas_mode { Nav::Block(target) } else { Nav::Mode(m) });
            return;
        }
        self.mode = m;
        self.canvas_mode = m;
        self.info_focus = None;
        match m.flat_index() {
            Some(k) => self.flats[k].sel = target,
            None => self.block = target,
        }
        self.load_current_block();
    }

    /// Kaydet (menu / arac cubugu)
    pub fn engine_save(&mut self) -> EditorAction {
        self.save()
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn engine_undo(&mut self) {
        self.undo();
    }

    pub fn engine_redo(&mut self) {
        self.redo();
    }

    /// Klavye kisayollari (araclar B / E / I / G / L, Ctrl+Z ...) acik mi:
    /// Engine'in yazi kutusu odaktayken kapatilir
    pub fn set_keys_enabled(&mut self, on: bool) {
        self.keys_off = !on;
    }
}

fn merge(a: EditorAction, b: EditorAction) -> EditorAction {
    match a {
        EditorAction::None => b,
        _ => a,
    }
}

/// Cetvel: `horizontal` ise ust kenar (x ekseni). `origin`: acinimin 0
/// pikselinin ekrandaki yeri, `z` bir pikselin boyu, `len` piksel sayisi.
fn draw_ruler(strip: Rect, horizontal: bool, origin: f32, z: f32, len: u32, cell: u32, mouse: Option<f32>) {
    if !theme::draw_skin("editor_ruler", strip.x, strip.y, strip.w, strip.h) {
        draw_rectangle(strip.x, strip.y, strip.w, strip.h, theme::tone(Color::new(0.20, 0.13, 0.12, 1.0)));
    }
    clip(Some(strip));
    let thick = if horizontal { strip.h } else { strip.w } - 2.0;
    let (lo, hi) = if horizontal { (strip.x, strip.x + strip.w) } else { (strip.y, strip.y + strip.h) };
    for t in ruler::ticks(len, cell) {
        let p = (origin + t.pos as f32 * z).round() + 0.5;
        if p < lo - 1.0 || p > hi + 1.0 || !ruler::tick_visible(t.kind, z) {
            continue;
        }
        let l = ruler::tick_length(t.kind) * thick;
        let (c, width) = match t.kind {
            ruler::TickKind::Cell => (theme::tone(theme::GOLD), 2.0),
            ruler::TickKind::Eight => (theme::tone(Color::new(1.0, 0.9, 0.58, 0.95)), 1.0),
            ruler::TickKind::Four => (theme::tone(Color::new(1.0, 0.9, 0.58, 0.75)), 1.0),
            ruler::TickKind::Pixel => (theme::tone(Color::new(1.0, 0.9, 0.58, 0.45)), 1.0),
        };
        if horizontal {
            let b = strip.y + strip.h;
            draw_line(p, b, p, b - l, width, c);
        } else {
            let b = strip.x + strip.w;
            draw_line(b, p, b - l, p, width, c);
        }
        if let Some(v) = t.label {
            let s = v.to_string();
            if horizontal {
                theme::text(&s, p + 4.0, strip.y + 15.0, 20.0, WHITE);
            } else {
                theme::text(&s, strip.x + 3.0, p + 17.0, 20.0, WHITE);
            }
        }
    }
    if let Some(mp) = mouse {
        let c = theme::tone(Color::new(1.0, 1.0, 1.0, 0.9));
        if horizontal {
            draw_line(mp, strip.y, mp, strip.y + strip.h, 1.0, c);
        } else {
            draw_line(strip.x, mp, strip.x + strip.w, mp, 1.0, c);
        }
    }
    clip(None);
    // Tuvale bakan kenar
    let e = theme::tone(Color::new(1.0, 0.9, 0.6, 0.35));
    if horizontal {
        draw_line(strip.x, strip.y + strip.h, strip.x + strip.w, strip.y + strip.h, 1.0, e);
    } else {
        draw_line(strip.x + strip.w, strip.y, strip.x + strip.w, strip.y + strip.h, 1.0, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_have_tooltips_and_unique_keys() {
        for (i, t) in TOOLS.iter().enumerate() {
            assert!(!t.2.is_empty());
            assert!(TOOLS.iter().skip(i + 1).all(|u| u.3 != t.3 && u.0 != t.0));
        }
        assert_eq!(crate::resource_packs::block_net::face_for_dir(4), NetFace::Front);
    }
}
