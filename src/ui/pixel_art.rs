//! Oyun ici arayuzun piksel cizimleri: paneller, yuvalar, cubuklar, simgeler
//! ve kodla cizilen esyalar. Parca ilk gerektiginde boyanir ve tek dokuya
//! konur: gosterge ve envanter az cizim cagrisiyla cizilir.
use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// Ust simge seridi: dunya, safak, gunduz, alacakaranlik, gece (32x32)
const TOP_ICONS: &[u8] = include_bytes!("../../assets/ui/hud_icons.png");
const TOP_SRC: usize = 32;
/// Dunya, gunun dort evresi, dort aclik hali (tools/doku/aclik.py)
const TOP_COUNT: usize = 9;
/// Piksel simgeler (28x28), `Sprite` sirasiyla
const SPRITES: &[u8] = include_bytes!("../../assets/ui/pixel_icons.png");
const SPRITE: usize = 28;
const SPRITE_COUNT: usize = 18;

const ATLAS_W: usize = 2048;
const ATLAS_H: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sprite {
    Heart,
    Bolt,
    Helmet,
    Chestplate,
    Leggings,
    Boots,
    Necklace,
    Ring,
    Bracelet,
    Cape,
    Skills,
    Journal,
    Character,
    SortRows,
    SortColumns,
    SortGroups,
    Flame,
    Arrow,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Style {
    Panel,
    /// Panelin icine gomulu alan
    Well,
    Slot,
    SlotHover,
    /// Surukleyerek dagitilacak yuva
    SlotMark,
    SlotSelected,
    Button,
    ButtonHover,
    ButtonOn,
    ButtonOnHover,
    Tip,
    Bar,
    /// Hasar alinca yanip sonen cubuk
    BarFlash,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BarKind {
    Health,
    Energy,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    White,
    Sprites,
    Box(Style, usize, usize),
    Fill(BarKind, usize, usize),
    Hexagon(bool, usize),
    Top(usize, usize),
    Item(u8, usize),
}

type Px = [u8; 4];

/// `over`, `under`in ustune (duz alfa)
fn blend(under: Px, over: Px) -> Px {
    let (a, b) = (over[3] as f32 / 255.0, under[3] as f32 / 255.0);
    let t = a + b * (1.0 - a);
    if t <= 0.0 {
        return [0; 4];
    }
    let mix = |i: usize| ((over[i] as f32 * a + under[i] as f32 * b * (1.0 - a)) / t).round() as u8;
    [mix(0), mix(1), mix(2), (t * 255.0).round() as u8]
}

fn mix(a: Px, b: Px, t: f32) -> Px {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn paint(w: usize, h: usize, at: impl Fn(i32, i32) -> Px) -> Image {
    let bytes = (0..w * h).flat_map(|i| at((i % w) as i32, (i / w) as i32)).collect();
    Image { bytes, width: w as u16, height: h as u16 }
}

fn read(png: &[u8], w: usize, h: usize) -> Image {
    Image::from_file_with_format(png, Some(ImageFormat::Png)).unwrap_or_else(|_| paint(w, h, |_, _| [0; 4]))
}

/// Resmin pikseli; disarisi bos
fn pixel(img: &Image, x: i32, y: i32) -> Px {
    if x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 {
        return [0; 4];
    }
    let i = (y as usize * img.width as usize + x as usize) * 4;
    [img.bytes[i], img.bytes[i + 1], img.bytes[i + 2], img.bytes[i + 3]]
}

struct Look {
    fill: Px,
    rim: Px,
    /// Aydinlik ve golgeli kenar
    light: Px,
    dark: Px,
    /// Kenar kalinligi (piksel)
    line: i32,
    grain: i32,
    shadow: u8,
}

impl Style {
    fn look(self) -> Look {
        let raised = |fill: Px, light: u8, dark: u8| Look {
            fill,
            rim: [10, 11, 13, 235],
            light: [255, 255, 255, light],
            dark: [0, 0, 0, dark],
            line: 1,
            grain: 0,
            shadow: 0,
        };
        // Gomuk: ust kenar golgede, alt kenar isikta
        let sunk = |fill: Px, rim: Px, light: u8, dark: u8| Look {
            rim,
            light: [0, 0, 0, dark],
            dark: [255, 255, 255, light],
            ..raised(fill, 0, 0)
        };
        let slot = |fill: Px| sunk(fill, [12, 13, 15, 220], 40, 120);
        let white = |look: Look| Look { rim: [255; 4], line: 2, ..look };
        match self {
            Style::Panel => Look { grain: 2, shadow: 80, ..raised([46, 47, 52, 226], 46, 90) },
            Style::Well => sunk([20, 21, 24, 190], [12, 13, 15, 200], 26, 110),
            Style::Slot => slot([27, 28, 32, 200]),
            Style::SlotHover => slot([72, 74, 82, 215]),
            Style::SlotMark => slot([128, 102, 44, 215]),
            Style::SlotSelected => white(slot([27, 28, 32, 200])),
            Style::Button => raised([62, 64, 70, 240], 80, 100),
            Style::ButtonHover => raised([88, 91, 100, 245], 90, 100),
            Style::ButtonOn => raised([82, 150, 72, 245], 80, 100),
            Style::ButtonOnHover => raised([100, 176, 88, 250], 90, 100),
            Style::Tip => Look { rim: [150, 152, 160, 255], ..raised([18, 19, 22, 248], 12, 60) },
            Style::Bar => sunk([16, 17, 20, 235], [8, 8, 10, 255], 26, 120),
            Style::BarFlash => white(sunk([16, 17, 20, 235], [255; 4], 26, 120)),
        }
    }
}

/// Golgenin kaymasi (piksel)
const SHADOW: (i32, i32) = (2, 3);

/// Basamakli yuvarlak koseli kutu (`w` x `h` piksel, golge payi haric)
fn paint_box(style: Style, w: usize, h: usize) -> Image {
    let look = style.look();
    let (cw, ch) = (w as i32, h as i32);
    let radius = match w.min(h) {
        81.. => 10,
        26.. => 7,
        16.. => 5,
        _ => 3,
    };
    // (i, j) kenardan `k` piksel iceride mi
    let inside = |i: i32, j: i32, k: i32| {
        if i < k || j < k || i >= cw - k || j >= ch - k {
            return false;
        }
        let r = (radius - k).max(0) as f32;
        let over = |v: i32, n: i32| {
            let v = v as f32 + 0.5;
            ((k as f32 + r) - v).max(v - ((n - k) as f32 - r)).max(0.0)
        };
        let (a, b) = (over(i, cw), over(j, ch));
        a * a + b * b <= r * r + 0.3
    };
    let body = |i: i32, j: i32| -> Px {
        if !inside(i, j, 0) {
            return [0; 4];
        }
        let n = look.line;
        if !inside(i, j, n) {
            return look.rim;
        }
        // Yukaridan asagi hafif koyulasan sekiz basamak ve seyrek benek
        let mut g = ((0.5 - (j * 8 / ch) as f32 / 7.0) * 10.0) as i32;
        let hash = (i as u32).wrapping_mul(374_761_393).wrapping_add((j as u32).wrapping_mul(668_265_263));
        match ((hash ^ (hash >> 13)).wrapping_mul(1_274_126_177) >> 24) % 100 {
            0..=9 => g -= look.grain,
            88.. => g += look.grain,
            _ => {}
        }
        let f = look.fill;
        let shade = |v: u8| (v as i32 + g).clamp(0, 255) as u8;
        let c = [shade(f[0]), shade(f[1]), shade(f[2]), f[3]];
        if !inside(i - 1, j, n) || !inside(i, j - 1, n) {
            blend(c, look.light)
        } else if !inside(i + 1, j, n) || !inside(i, j + 1, n) {
            blend(c, look.dark)
        } else {
            c
        }
    };
    if look.shadow == 0 {
        return paint(w, h, body);
    }
    paint(w + SHADOW.0 as usize, h + SHADOW.1 as usize, |i, j| {
        let under = if inside(i - SHADOW.0, j - SHADOW.1, 0) { [0, 0, 0, look.shadow] } else { [0; 4] };
        blend(under, body(i, j))
    })
}

/// Cubugun dolgusu: ustu parlak, onda birlik bolmeler
fn paint_fill(kind: BarKind, w: usize, h: usize) -> Image {
    let (top, bottom) = match kind {
        BarKind::Health => ([240, 66, 66, 255], [158, 20, 42, 255]),
        BarKind::Energy => ([255, 208, 66, 255], [212, 116, 18, 255]),
    };
    let part = (w as f32 / 10.0).round().max(2.0) as i32;
    paint(w, h, |i, j| {
        let c = mix(top, bottom, ((j * 5) as f32 / (h as f32 - 1.0).max(1.0)).floor() / 5.0);
        let c = match j {
            0 => mix(c, [255; 4], 0.45),
            1 | 2 => mix(c, [255; 4], 0.16),
            _ => c,
        };
        if (i + 1) % part == 0 && i + 1 < w as i32 {
            mix(c, [0, 0, 0, 255], 0.16)
        } else {
            c
        }
    })
}

/// Altigenin genisligine gore yuksekligi
fn hexagon_height(w: usize) -> usize {
    (w as f32 * 58.0 / 54.0).round() as usize
}

fn paint_hexagon(lit: bool, width: usize) -> Image {
    let (w, h) = (width as i32, hexagon_height(width) as i32);
    let inside = |i: i32, j: i32, k: i32| {
        let d = (i as f32 - (w - 1) as f32 / 2.0).abs();
        i >= k && i < w - k && j.min(h - 1 - j) as f32 >= d / 2.0 + k as f32 * 1.12 - 0.3
    };
    paint(width, h as usize, |i, j| {
        if !inside(i, j, 0) {
            return [0; 4];
        }
        let line = if lit { 2 } else { 1 };
        if !inside(i, j, line) {
            return if lit { [255; 4] } else { [12, 13, 15, 245] };
        }
        let g = ((0.5 - (j * 8 / h) as f32 / 7.0) * 14.0) as i32;
        let base = if lit { [84, 86, 95] } else { [56, 58, 64] }.map(|v| (v + g) as u8);
        let c = [base[0], base[1], base[2], 245];
        match inside(i, j, line + 1) {
            true => c,
            false if j < h / 2 => blend(c, [255, 255, 255, 70]),
            false => blend(c, [0, 0, 0, 90]),
        }
    })
}

/// `src`nin (x0, y0) kosesindeki `side` karesini `size` boyuna getirir
/// (piksel basina 4x4 ornek: tam kat olmayan boyda da esit gorunur)
fn resample(src: &Image, x0: usize, y0: usize, side: usize, size: usize) -> Image {
    const N: usize = 4;
    paint(size, size, |x, y| {
        let (mut rgb, mut a) = ([0.0f32; 3], 0.0f32);
        for s in 0..N * N {
            let at = |v: i32, sub: usize| ((v as f32 + (sub as f32 + 0.5) / N as f32) * side as f32 / size as f32) as i32;
            let c = pixel(src, x0 as i32 + at(x, s % N), y0 as i32 + at(y, s / N));
            for (sum, v) in rgb.iter_mut().zip(c) {
                *sum += v as f32 * c[3] as f32;
            }
            a += c[3] as f32;
        }
        let rgb = rgb.map(|v| if a > 0.0 { (v / a).round() as u8 } else { 0 });
        [rgb[0], rgb[1], rgb[2], (a / (N * N) as f32).round() as u8]
    })
}

/// Resmi iki katina cikarir, capraz basamaklari yumusatir (EPX)
fn double(src: &Image) -> Image {
    paint(src.width as usize * 2, src.height as usize * 2, |i, j| {
        let (x, y) = (i / 2, j / 2);
        let c = pixel(src, x, y);
        // Bu ceyrege bakan iki komsu ve karsilarindaki ikisi
        let (dx, dy) = (i % 2 * 2 - 1, j % 2 * 2 - 1);
        let (side, up) = (pixel(src, x + dx, y), pixel(src, x, y + dy));
        let (other_side, other_up) = (pixel(src, x - dx, y), pixel(src, x, y - dy));
        if side == up && side != other_up && up != other_side {
            up
        } else {
            c
        }
    })
}

/// Esya: voxel modelinin resmi. Modeli olmayan duz simgelerde 8x8 hucreler
/// inceltilir, ust ve alt kenari isiklanir
fn paint_item(id: u8, size: usize) -> Image {
    if let Some((model, tint)) = crate::item_models::find(id) {
        let icon = resample(&model.icon, 0, 0, model.icon.width as usize, size);
        let tint: Px = tint.into();
        return paint(size, size, |x, y| {
            let c = pixel(&icon, x, y);
            std::array::from_fn(|i| (c[i] as u32 * tint[i] as u32 / 255) as u8)
        });
    }
    let cells = super::icons::glyph_cells(id);
    let coarse = paint(16, 16, |x, y| {
        let (cx, cy) = ((x as f32 + 0.5) / 2.0, (y as f32 + 0.5) / 2.0);
        cells
            .iter()
            .filter(|(l, t, w, h, _)| cx >= *l && cx < l + w && cy >= *t && cy < t + h)
            .fold([0; 4], |under, (.., c)| blend(under, [c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8)))
    });
    let fine = double(&coarse);
    let lit = paint(32, 32, |x, y| {
        let c = pixel(&fine, x, y);
        if c[3] == 0 {
            c
        } else if pixel(&fine, x, y - 1)[3] == 0 {
            blend(c, [255, 255, 255, 56])
        } else if pixel(&fine, x, y + 1)[3] == 0 {
            blend(c, [0, 0, 0, 64])
        } else {
            c
        }
    });
    resample(&lit, 0, 0, 32, size)
}

struct Atlas {
    texture: Texture2D,
    places: HashMap<Key, Rect>,
    /// Siradaki bos yer ve satirin yuksekligi
    x: usize,
    y: usize,
    row: usize,
}

impl Atlas {
    fn new() -> Self {
        let texture = Texture2D::from_image(&paint(ATLAS_W, ATLAS_H, |_, _| [0; 4]));
        texture.set_filter(FilterMode::Nearest);
        Atlas { texture, places: HashMap::new(), x: 0, y: 0, row: 0 }
    }

    fn put(&mut self, key: Key, img: &Image) -> Rect {
        let (w, h) = (img.width as usize, img.height as usize);
        if self.x + w > ATLAS_W {
            (self.x, self.y, self.row) = (0, self.y + self.row, 0);
        }
        if self.y + h > ATLAS_H {
            // Doldu (pencere boyu cok degisti): bastan baslar
            self.places.clear();
            (self.x, self.y, self.row) = (0, 0, 0);
        }
        self.texture.update_part(img, self.x as i32, self.y as i32, w as i32, h as i32);
        let place = Rect::new(self.x as f32, self.y as f32, w as f32, h as f32);
        self.x += w + 1;
        self.row = self.row.max(h + 1);
        self.places.insert(key, place);
        place
    }
}

thread_local! {
    static ATLAS: RefCell<Option<Atlas>> = const { RefCell::new(None) };
}

/// `key` parcasini ekrana koyar; `part`: parcanin cizilecek bolumu
fn stamp(key: Key, make: impl FnOnce() -> Image, part: Option<Rect>, dest: Rect, tint: Color) {
    ATLAS.with(|cell| {
        let mut slot = cell.borrow_mut();
        let atlas = slot.get_or_insert_with(Atlas::new);
        let place = match atlas.places.get(&key) {
            Some(p) => *p,
            None => atlas.put(key, &make()),
        };
        let source = part.map_or(place, |r| Rect::new(place.x + r.x, place.y + r.y, r.w, r.h));
        let params = DrawTextureParams { source: Some(source), dest_size: Some(dest.size()), ..Default::default() };
        draw_texture_ex(&atlas.texture, dest.x, dest.y, tint, params);
    });
}

/// Piksel cizimlerin ekrandaki boyu. Bir cizim pikseli tam sayi ekran
/// pikselidir: kenarlar her cozunurlukte esit kalinlikta durur.
#[derive(Clone, Copy)]
pub struct Pen {
    pub p: f32,
}

impl Pen {
    /// `k`: arayuzun 900 piksel yuksek ekrana gore olcegi
    pub fn new(k: f32) -> Self {
        Pen { p: (k * 2.0).round().max(1.0) }
    }

    fn count(&self, v: f32) -> usize {
        (v / self.p).round().max(4.0) as usize
    }

    /// Olcuyu cizim pikselinin katina yuvarlar
    pub fn snap(&self, v: f32) -> f32 {
        self.count(v) as f32 * self.p
    }

    pub fn draw_box(&self, style: Style, r: Rect) {
        let (w, h) = (self.count(r.w), self.count(r.h));
        let pad = if style.look().shadow > 0 { SHADOW } else { (0, 0) };
        let dest = Rect::new(r.x.round(), r.y.round(), (w as f32 + pad.0 as f32) * self.p, (h as f32 + pad.1 as f32) * self.p);
        stamp(Key::Box(style, w, h), || paint_box(style, w, h), None, dest, WHITE);
    }

    /// Duz renkli dikdortgen (ayni dokudan)
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let middle = Some(Rect::new(1.0, 1.0, 1.0, 1.0));
        stamp(Key::White, || paint(3, 3, |_, _| [255; 4]), middle, Rect::new(x, y, w, h), color);
    }

    /// Simge, ortasi (cx, cy)
    pub fn sprite(&self, sprite: Sprite, cx: f32, cy: f32, tint: Color) {
        self.sprite_part(sprite, cx, cy, Rect::new(0.0, 0.0, 1.0, 1.0), tint);
    }

    /// Simgenin bir bolumu (oranla), yerini koruyarak
    pub fn sprite_part(&self, sprite: Sprite, cx: f32, cy: f32, part: Rect, tint: Color) {
        let n = SPRITE as f32;
        let (x0, y0) = ((part.x * n).round(), (part.y * n).round());
        let (w, h) = ((part.w * n).round(), (part.h * n).round());
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let corner = vec2(cx - n * self.p / 2.0, cy - n * self.p / 2.0).round();
        let dest = Rect::new(corner.x + x0 * self.p, corner.y + y0 * self.p, w * self.p, h * self.p);
        let source = Rect::new(sprite as usize as f32 * n + x0, y0, w, h);
        stamp(Key::Sprites, || read(SPRITES, SPRITE * SPRITE_COUNT, SPRITE), Some(source), dest, tint);
    }

    /// Altigen dugme, ortasi (cx, cy)
    pub fn hexagon(&self, cx: f32, cy: f32, width: f32, lit: bool) {
        let n = self.count(width);
        let size = vec2(n as f32, hexagon_height(n) as f32) * self.p;
        let at = (vec2(cx, cy) - size / 2.0).round();
        stamp(Key::Hexagon(lit, n), || paint_hexagon(lit, n), None, Rect::new(at.x, at.y, size.x, size.y), WHITE);
    }

    /// Dolan cubuk; `value` 0..1
    pub fn bar(&self, kind: BarKind, r: Rect, value: f32, flash: bool) {
        self.draw_box(if flash { Style::BarFlash } else { Style::Bar }, r);
        let (w, h) = (self.count(r.w) - 3, self.count(r.h).max(5) - 4);
        let w = w.saturating_sub(1).max(1);
        let full = (w as f32 * value.clamp(0.0, 1.0)).round();
        let (x, y) = (r.x.round() + 2.0 * self.p, r.y.round() + 2.0 * self.p);
        if full >= 1.0 {
            let dest = Rect::new(x, y, full * self.p, h as f32 * self.p);
            stamp(Key::Fill(kind, w, h), || paint_fill(kind, w, h), Some(Rect::new(0.0, 0.0, full, h as f32)), dest, WHITE);
        }
        if full >= 1.0 && full < w as f32 {
            self.fill(x + (full - 1.0) * self.p, y, self.p, h as f32 * self.p, Color::new(1.0, 1.0, 1.0, 0.4));
        }
    }
}

/// Ust bilgi simgesi: 0 dunya, 1 + gunun evresi (daytime::phase) gokyuzu,
/// 5 + aclik hali (0 tok .. 3 cok ac)
pub fn top_icon(index: usize, x: f32, y: f32, size: f32) {
    let (index, n) = (index.min(TOP_COUNT - 1), size.max(1.0) as usize);
    let make = || resample(&read(TOP_ICONS, TOP_SRC * TOP_COUNT, TOP_SRC), index * TOP_SRC, 0, TOP_SRC, n);
    let at = Rect::new(x.round(), y.round(), n as f32, n as f32);
    // Golge simgenin kendi bicimiyle: saydam koseleri dolmasin
    stamp(Key::Top(index, n), make, None, at.offset(vec2(2.0, 3.0)), Color::new(0.0, 0.0, 0.0, 0.25));
    stamp(Key::Top(index, n), make, None, at, WHITE);
}

/// Kodla cizilen esya simgesi
pub fn item(id: u8, x: f32, y: f32, size: f32, tint: Color) {
    let n = size.max(8.0) as usize;
    stamp(Key::Item(id, n), || paint_item(id, n), None, Rect::new(x.round(), y.round(), n as f32, n as f32), tint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_is_see_through_and_selected_rim_is_white() {
        for n in [28, 36, 40] {
            let slot = paint_box(Style::Slot, n, n);
            let mid = pixel(&slot, n as i32 / 2, n as i32 / 2);
            assert!(mid[3] == 200 && mid[0] < 50, "{mid:?}");
            assert_eq!(pixel(&slot, 0, 0)[3], 0, "kose bos");
            let selected = paint_box(Style::SlotSelected, n, n);
            assert_eq!(pixel(&selected, n as i32 / 2, 1), [255; 4]);
        }
    }

    #[test]
    fn panel_has_shadow_below() {
        let img = paint_box(Style::Panel, 100, 90);
        assert_eq!((img.width, img.height), (102, 93));
        assert_eq!(pixel(&img, 50, 92), [0, 0, 0, 80]);
    }

    #[test]
    fn strips_match_their_enums() {
        let img = read(SPRITES, 1, 1);
        assert_eq!((img.width as usize, img.height as usize), (SPRITE * SPRITE_COUNT, SPRITE));
        assert_eq!(Sprite::Arrow as usize + 1, SPRITE_COUNT);
        let filled = |i: usize| (0..SPRITE * SPRITE).any(|k| pixel(&img, (i * SPRITE + k % SPRITE) as i32, (k / SPRITE) as i32)[3] > 0);
        assert!((0..SPRITE_COUNT).all(filled));
        let top = read(TOP_ICONS, 1, 1);
        assert_eq!((top.width as usize, top.height as usize), (TOP_SRC * TOP_COUNT, TOP_SRC));
    }

    #[test]
    fn stick_icon_stays_in_one_piece() {
        let img = paint_item(crate::STICK, 32);
        // Her satirda en az bir dolu piksel: cubuk kopmaz
        let row = |y: i32| (0..32).any(|x| pixel(&img, x, y)[3] > 0);
        assert!((4..28).all(row));
    }
}
