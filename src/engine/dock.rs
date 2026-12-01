//! Pencere yerlesimi: menu, arac cubugu, sol (Hiyerarsi), orta (belgeler),
//! sag (Ozellikler), alt (Varliklar) paneller ve durum cubugu. Paneller
//! arasindaki ayiricilar surukleyerek boyutlanir; boyutlar ve hangi
//! panellerin acik oldugu `engine.txt`'de saklanir (`kaynak=` satiri korunur).
use macroquad::prelude::*;

pub const MENU_H: f32 = 24.0;
pub const TOOLBAR_H: f32 = 30.0;
pub const STATUS_H: f32 = 22.0;
/// Panel baslik seridi
pub const TITLE_H: f32 = 22.0;
/// Paneller arasi ayirici kalinligi
pub const GAP: f32 = 4.0;
/// Pencere kenari boslugu
pub const PAD: f32 = 2.0;

pub const MIN_LEFT: f32 = 150.0;
pub const MIN_RIGHT: f32 = 220.0;
pub const MIN_BOTTOM: f32 = 110.0;
pub const MIN_CENTER_W: f32 = 240.0;
pub const MIN_CENTER_H: f32 = 140.0;

const KEY_LEFT: &str = "sol_panel=";
const KEY_RIGHT: &str = "sag_panel=";
const KEY_BOTTOM: &str = "alt_panel=";
const KEY_SHOW: &str = "paneller=";

/// Panel boyutlari (piksel) ve gorunurlukleri
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockSizes {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub show_left: bool,
    pub show_right: bool,
    pub show_bottom: bool,
}

impl Default for DockSizes {
    fn default() -> Self {
        DockSizes { left: 250.0, right: 340.0, bottom: 230.0, show_left: true, show_right: true, show_bottom: true }
    }
}

/// Ayirici
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Splitter {
    Left,
    Right,
    Bottom,
}

/// Bir karenin bolgeleri
#[derive(Clone, Copy, Debug)]
pub struct Regions {
    pub menu: Rect,
    pub toolbar: Rect,
    pub status: Rect,
    pub left: Rect,
    pub center: Rect,
    pub right: Rect,
    pub bottom: Rect,
    pub split_left: Option<Rect>,
    pub split_right: Option<Rect>,
    pub split_bottom: Option<Rect>,
}

impl Regions {
    /// Farenin ustundeki ayirici (tutma payi birkac piksel genis)
    pub fn splitter_at(&self, m: Vec2) -> Option<Splitter> {
        let grow = |r: Rect| Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0);
        let over = |r: Option<Rect>| r.is_some_and(|r| grow(r).contains(m));
        if over(self.split_bottom) {
            Some(Splitter::Bottom)
        } else if over(self.split_left) {
            Some(Splitter::Left)
        } else if over(self.split_right) {
            Some(Splitter::Right)
        } else {
            None
        }
    }
}

/// Ekrana sigan gercek boyutlar: (sol, sag, alt). Kucuk pencerede yan
/// paneller oranla daralir, orta alan en az MIN_CENTER_* kalir (pencere
/// bundan da kucukse paneller sifira kadar iner).
pub fn fit(s: &DockSizes, sw: f32, sh: f32) -> (f32, f32, f32) {
    let work_w = (sw - 2.0 * PAD).max(0.0);
    let mut l = if s.show_left { s.left.max(MIN_LEFT) } else { 0.0 };
    let mut r = if s.show_right { s.right.max(MIN_RIGHT) } else { 0.0 };
    let gaps = if s.show_left { GAP } else { 0.0 } + if s.show_right { GAP } else { 0.0 };
    let avail = (work_w - MIN_CENTER_W - gaps).max(0.0);
    if l + r > avail && l + r > 0.0 {
        let k = avail / (l + r);
        l *= k;
        r *= k;
    }
    let work_h = (sh - MENU_H - TOOLBAR_H - STATUS_H - 2.0 * PAD).max(0.0);
    let mut b = if s.show_bottom { s.bottom.max(MIN_BOTTOM) } else { 0.0 };
    let avail_b = (work_h - MIN_CENTER_H - GAP).max(0.0);
    if s.show_bottom {
        b = b.min(avail_b);
    }
    (l.floor(), r.floor(), b.floor())
}

/// Ekranin bolgeleri
pub fn compute(s: &DockSizes, sw: f32, sh: f32) -> Regions {
    let (l, r, b) = fit(s, sw, sh);
    let top = MENU_H + TOOLBAR_H + PAD;
    let bot = (sh - STATUS_H - PAD).max(top);
    let work_h = bot - top;
    let (x0, x1) = (PAD, (sw - PAD).max(PAD));
    let right = if s.show_right { Rect::new(x1 - r, top, r, work_h) } else { Rect::new(x1, top, 0.0, work_h) };
    let mid_x1 = if s.show_right { right.x - GAP } else { x1 };
    let mid_w = (mid_x1 - x0).max(0.0);
    let bottom = if s.show_bottom { Rect::new(x0, bot - b, mid_w, b) } else { Rect::new(x0, bot, mid_w, 0.0) };
    let upper_y1 = if s.show_bottom { (bottom.y - GAP).max(top) } else { bot };
    let upper_h = upper_y1 - top;
    let left = Rect::new(x0, top, if s.show_left { l } else { 0.0 }, upper_h);
    let cx = if s.show_left { x0 + l + GAP } else { x0 };
    let center = Rect::new(cx, top, (mid_x1 - cx).max(0.0), upper_h);
    Regions {
        menu: Rect::new(0.0, 0.0, sw, MENU_H),
        toolbar: Rect::new(0.0, MENU_H, sw, TOOLBAR_H),
        status: Rect::new(0.0, sh - STATUS_H, sw, STATUS_H),
        left,
        center,
        right,
        bottom,
        split_left: s.show_left.then(|| Rect::new(x0 + l, top, GAP, upper_h)),
        split_right: s.show_right.then(|| Rect::new(mid_x1, top, GAP, work_h)),
        split_bottom: s.show_bottom.then(|| Rect::new(x0, upper_y1, mid_w, GAP)),
    }
}

/// Ayirici surukleniyor: boyutu farenin yerine gore ayarlar
pub fn drag(s: &mut DockSizes, which: Splitter, m: Vec2, sw: f32, sh: f32) {
    match which {
        Splitter::Left => s.left = (m.x - PAD - GAP / 2.0).clamp(MIN_LEFT, (sw * 0.6).max(MIN_LEFT)),
        Splitter::Right => s.right = (sw - PAD - m.x - GAP / 2.0).clamp(MIN_RIGHT, (sw * 0.6).max(MIN_RIGHT)),
        Splitter::Bottom => s.bottom = (sh - STATUS_H - PAD - m.y - GAP / 2.0).clamp(MIN_BOTTOM, (sh * 0.7).max(MIN_BOTTOM)),
    }
    s.left = s.left.round();
    s.right = s.right.round();
    s.bottom = s.bottom.round();
}

/// `engine.txt` metninden boyutlar (eksik / bozuk satirlar varsayilan)
pub fn parse(text: &str) -> DockSizes {
    let mut s = DockSizes::default();
    let num = |v: &str| v.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0 && *v < 10000.0);
    for line in text.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix(KEY_LEFT).and_then(num) {
            s.left = v;
        } else if let Some(v) = line.strip_prefix(KEY_RIGHT).and_then(num) {
            s.right = v;
        } else if let Some(v) = line.strip_prefix(KEY_BOTTOM).and_then(num) {
            s.bottom = v;
        } else if let Some(v) = line.strip_prefix(KEY_SHOW) {
            let b: Vec<bool> = v.trim().chars().map(|c| c != '0').collect();
            if b.len() == 3 {
                (s.show_left, s.show_right, s.show_bottom) = (b[0], b[1], b[2]);
            }
        }
    }
    s
}

/// `engine.txt`'ye boyutlari yazar; diger satirlar (or. `kaynak=`) korunur
pub fn write(text: &str, s: &DockSizes) -> String {
    let ours = [KEY_LEFT, KEY_RIGHT, KEY_BOTTOM, KEY_SHOW];
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| !ours.iter().any(|k| l.trim().starts_with(k)))
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    let bit = |b: bool| if b { '1' } else { '0' };
    out.push(format!("{KEY_LEFT}{}", s.left.round()));
    out.push(format!("{KEY_RIGHT}{}", s.right.round()));
    out.push(format!("{KEY_BOTTOM}{}", s.bottom.round()));
    out.push(format!("{KEY_SHOW}{}{}{}", bit(s.show_left), bit(s.show_right), bit(s.show_bottom)));
    out.join("\n") + "\n"
}

fn config_path() -> std::path::PathBuf {
    crate::paths::game_dir().join(super::vscode::CONFIG_FILE)
}

pub fn load() -> DockSizes {
    parse(&std::fs::read_to_string(config_path()).unwrap_or_default())
}

pub fn save(s: &DockSizes) {
    let text = std::fs::read_to_string(config_path()).unwrap_or_default();
    let _ = std::fs::write(config_path(), write(&text, s));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.w >= 0.0
            && inner.h >= 0.0
            && inner.x >= outer.x - 0.01
            && inner.y >= outer.y - 0.01
            && inner.x + inner.w <= outer.x + outer.w + 0.01
            && inner.y + inner.h <= outer.y + outer.h + 0.01
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.w > 0.0 && b.w > 0.0 && a.h > 0.0 && b.h > 0.0 && a.overlaps(&b)
    }

    #[test]
    fn engine_dock_regions_fit_and_do_not_overlap() {
        for (sw, sh) in [(1920.0, 1080.0), (1280.0, 720.0), (800.0, 600.0), (500.0, 360.0), (200.0, 120.0)] {
            for show in 0..8u8 {
                let s = DockSizes { show_left: show & 1 != 0, show_right: show & 2 != 0, show_bottom: show & 4 != 0, ..Default::default() };
                let g = compute(&s, sw, sh);
                let screen = Rect::new(0.0, 0.0, sw, sh);
                let panels = [g.left, g.center, g.right, g.bottom];
                for p in panels {
                    assert!(inside(p, screen), "{sw}x{sh} {show}: {p:?}");
                }
                for i in 0..4 {
                    for j in i + 1..4 {
                        assert!(!overlap(panels[i], panels[j]), "{sw}x{sh} {show}: {i} {j}");
                    }
                }
                if sw >= 800.0 {
                    assert!(g.center.w >= MIN_CENTER_W - 1.0 && g.center.h >= MIN_CENTER_H - 1.0, "{sw}x{sh}");
                }
                assert_eq!(g.split_left.is_some(), s.show_left);
                assert_eq!(g.split_bottom.is_some(), s.show_bottom);
            }
        }
    }

    #[test]
    fn engine_dock_side_panels_shrink_in_small_windows() {
        let s = DockSizes::default();
        let (l, r, _) = fit(&s, 1920.0, 1080.0);
        assert_eq!((l, r), (250.0, 340.0));
        let (l, r, b) = fit(&s, 700.0, 400.0);
        assert!(l + r + 2.0 * GAP + MIN_CENTER_W <= 700.0 - 2.0 * PAD + 1.0);
        assert!(l < 250.0 && r < 340.0 && l > 0.0 && r > 0.0);
        assert!(b <= 400.0 - MENU_H - TOOLBAR_H - STATUS_H - MIN_CENTER_H);
    }

    #[test]
    fn engine_dock_drag_and_splitter_hit() {
        let mut s = DockSizes::default();
        drag(&mut s, Splitter::Left, vec2(400.0, 300.0), 1600.0, 900.0);
        assert!((s.left - (400.0 - PAD - GAP / 2.0).round()).abs() < 1.0);
        drag(&mut s, Splitter::Left, vec2(5.0, 300.0), 1600.0, 900.0);
        assert_eq!(s.left, MIN_LEFT);
        drag(&mut s, Splitter::Right, vec2(1200.0, 300.0), 1600.0, 900.0);
        assert!((s.right - 396.0).abs() < 2.0, "{}", s.right);
        drag(&mut s, Splitter::Bottom, vec2(300.0, 10.0), 1600.0, 900.0);
        assert_eq!(s.bottom, (900.0f32 * 0.7).round());
        let g = compute(&s, 1600.0, 900.0);
        let sl = g.split_left.unwrap();
        assert_eq!(g.splitter_at(vec2(sl.x + 1.0, sl.y + 20.0)), Some(Splitter::Left));
        let sb = g.split_bottom.unwrap();
        assert_eq!(g.splitter_at(vec2(sb.x + 30.0, sb.y + 1.0)), Some(Splitter::Bottom));
        assert_eq!(g.splitter_at(vec2(g.center.x + 50.0, g.center.y + 50.0)), None);
    }

    #[test]
    fn engine_config_keeps_source_line() {
        let old = "kaynak=C:\\Oyun\\New Dawn\n";
        let s = DockSizes { left: 300.0, right: 280.0, bottom: 200.0, show_left: true, show_right: false, show_bottom: true };
        let text = write(old, &s);
        assert_eq!(super::super::vscode::parse_config(&text), Some(std::path::PathBuf::from("C:\\Oyun\\New Dawn")));
        assert_eq!(parse(&text), s);
        // Tekrar yazinca satirlar cogalmaz; vscode'un yazdigi satir da bizi bozmaz
        let again = write(&text, &s);
        assert_eq!(again.matches(KEY_LEFT).count(), 1);
        let with_src = super::super::vscode::config_with(&again, std::path::Path::new("D:\\Yeni"));
        assert_eq!(parse(&with_src), s);
        assert_eq!(super::super::vscode::parse_config(&with_src), Some(std::path::PathBuf::from("D:\\Yeni")));
        // Bos / bozuk metin: varsayilanlar
        assert_eq!(parse(""), DockSizes::default());
        assert_eq!(parse("sol_panel=abc\nparneller=1\npaneller=10"), DockSizes::default());
    }
}
