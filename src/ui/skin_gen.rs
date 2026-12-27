//! Gelistirici araci: Default paketin arayuz dokularini (ResourcePack/Default/ui
//! ve items) bugunku kodla cizilen gorunumden uretir ve pack.json'u yazar.
//! Normal testlerde calismaz; elle calistirilir:
//!   cargo test --bin new_dawn export_default_ui_textures -- --ignored
//! Cizim kurallari macroquad'inkine uyar: piksel merkezi sekle duserse boyanir
//! (cokluornekleme yok), draw_rectangle_lines kalinligin yarisi kadar iceri cizer.
use crate::theme::{self, UI_PARTS};
use crate::world::face_color;
use crate::{
    COAL, COAL_BLOCK, COAL_ORE, COOKED_BEEF, COOKED_MUTTON, RAW_BEEF, RAW_MUTTON, DIRT, FURNACE, GRASS, LEAVES, PLANKS, SAND, SNOW, STONE, WOOD,
    WOODEN_PICKAXE,
};
use macroquad::prelude::*;
use std::path::Path;

const E: f32 = 1e-3;

/// Duz alfali (premultiplied olmayan) basit tuval
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

fn in_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32) -> bool {
    px >= x - E && px <= x + w + E && py >= y - E && py <= y + h + E
}

fn tri_sign(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y)
}

fn in_tri(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let (d1, d2, d3) = (tri_sign(p, a, b), tri_sign(p, b, c), tri_sign(p, c, a));
    let neg = d1 < -E || d2 < -E || d3 < -E;
    let pos = d1 > E || d2 > E || d3 > E;
    !(neg && pos)
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, px: vec![[0.0; 4]; w * h] }
    }

    /// "Uzerine" karistirma (macroquad'in alfa karistirmasiyla ayni sonuc)
    fn put(&mut self, i: usize, j: usize, c: Color) {
        let d = &mut self.px[j * self.w + i];
        let a = c.a + d[3] * (1.0 - c.a);
        if a <= 0.0 {
            return;
        }
        for (k, s) in [c.r, c.g, c.b].into_iter().enumerate() {
            d[k] = (s * c.a + d[k] * d[3] * (1.0 - c.a)) / a;
        }
        d[3] = a;
    }

    /// Her piksel 4x4 alt ornekle: ekran karti kenarlari (ve yarim piksellik
    /// ince cizgileri) boyle yumusatiyor; olcumle ekran goruntusune uyduruldu.
    fn fill(&mut self, c: Color, inside: impl Fn(f32, f32) -> bool) {
        const N: usize = 4;
        for j in 0..self.h {
            for i in 0..self.w {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let px = i as f32 + (sx as f32 + 0.5) / N as f32;
                        let py = j as f32 + (sy as f32 + 0.5) / N as f32;
                        if inside(px, py) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    let cov = hits as f32 / (N * N) as f32;
                    self.put(i, j, Color::new(c.r, c.g, c.b, c.a * cov));
                }
            }
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.fill(c, |px, py| in_rect(px, py, x, y, w, h));
    }

    /// draw_rectangle_lines: kalinligin yarisi kadar iceri cerceve
    fn lines(&mut self, x: f32, y: f32, w: f32, h: f32, thickness: f32, c: Color) {
        let t = thickness / 2.0;
        self.fill(c, |px, py| {
            in_rect(px, py, x, y, w, t)
                || in_rect(px, py, x, y + h - t, w, t)
                || in_rect(px, py, x, y, t, h)
                || in_rect(px, py, x + w - t, y, t, h)
        });
    }

    fn tri(&mut self, a: Vec2, b: Vec2, c: Vec2, col: Color) {
        self.fill(col, |px, py| in_tri(vec2(px, py), a, b, c));
    }

    /// draw_line: uclari kesik kalin cizgi
    fn line(&mut self, a: Vec2, b: Vec2, width: f32, c: Color) {
        let d = b - a;
        let len = d.length();
        let dir = d / len;
        self.fill(c, |px, py| {
            let p = vec2(px, py) - a;
            let along = p.dot(dir);
            let across = (p.x * dir.y - p.y * dir.x).abs();
            along >= 0.0 && along <= len && across <= width / 2.0 + E
        });
    }

    /// Kalp (sol ve sag yari)
    fn heart(&mut self, x: f32, y: f32, size: f32, c: Color, half: bool) {
        let k = size / 18.0;
        self.fill(c, |px, py| {
            let p = vec2(px, py);
            let left = (p - vec2(x + 5.0 * k, y + 5.0 * k)).length() <= 5.0 * k
                || in_tri(p, vec2(x, y + 6.5 * k), vec2(x + 9.0 * k, y + 6.5 * k), vec2(x + 9.0 * k, y + 18.0 * k))
                || in_rect(px, py, x + 5.0 * k, y + 3.0 * k, 4.0 * k, 4.0 * k);
            let right = !half
                && ((p - vec2(x + 13.0 * k, y + 5.0 * k)).length() <= 5.0 * k
                    || in_tri(p, vec2(x + 9.0 * k, y + 6.5 * k), vec2(x + 18.0 * k, y + 6.5 * k), vec2(x + 9.0 * k, y + 18.0 * k))
                    || in_rect(px, py, x + 9.0 * k, y + 3.0 * k, 4.0 * k, 4.0 * k));
            left || right
        });
    }

    fn save(&self, path: &Path) {
        // export_png resmi dikeyde cevirir (render hedefleri icin); once biz ceviririz
        let mut img = Image::gen_image_color(self.w as u16, self.h as u16, Color::new(0.0, 0.0, 0.0, 0.0));
        for j in 0..self.h {
            for i in 0..self.w {
                let p = self.px[j * self.w + i];
                let o = ((self.h - 1 - j) * self.w + i) * 4;
                for k in 0..4 {
                    img.bytes[o + k] = (p[k].clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                if p[3] <= 0.0 {
                    img.bytes[o..o + 4].copy_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
        img.export_png(&path.to_string_lossy());
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::new(r, g, b, a)
}

/// theme::draw_button_shape, alt golge 5 px (56 px'lik dugme)
fn button(face: Color, dark: Color, line: Color, thickness: f32) -> Canvas {
    let (w, h) = if thickness > 2.0 { (18, 22) } else { (16, 20) };
    let mut c = Canvas::new(w, h);
    let (wf, hf, bottom) = (w as f32, h as f32, 5.0);
    c.rect(0.0, 0.0, wf, hf, theme::MAROON);
    c.rect(3.0, 3.0, wf - 6.0, hf - 6.0, dark);
    c.rect(3.0, 3.0, wf - 6.0, hf - 6.0 - bottom, face);
    c.lines(6.0, 6.0, wf - 12.0, hf - 12.0 - bottom + 1.0, thickness, line);
    c
}

fn field(edge: Color, thickness: f32) -> Canvas {
    let mut c = Canvas::new(14, 14);
    c.rect(0.0, 0.0, 14.0, 14.0, theme::MAROON);
    c.rect(3.0, 3.0, 8.0, 8.0, rgba(0.10, 0.06, 0.07, 1.0));
    c.lines(5.0, 5.0, 4.0, 4.0, thickness, edge);
    c
}

/// Iki renkli kutu: dis renk + `inset` iceride ic renk
fn framed(w: usize, h: usize, outer: Color, inset: f32, inner: Color) -> Canvas {
    let mut c = Canvas::new(w, h);
    c.rect(0.0, 0.0, w as f32, h as f32, outer);
    c.rect(inset, inset, w as f32 - inset * 2.0, h as f32 - inset * 2.0, inner);
    c
}

fn solid(w: usize, h: usize, col: Color) -> Canvas {
    let mut c = Canvas::new(w, h);
    c.rect(0.0, 0.0, w as f32, h as f32, col);
    c
}

/// HUD kalbi: 22 px kutu, cerceve + ic renk (hud::draw_heart_box)
fn heart(outline: Color, inner: Color, half_red: bool) -> Canvas {
    let bx = 22.0;
    let size = bx * 18.0 / 21.0;
    let o = (bx - size) / 2.0;
    let mut c = Canvas::new(22, 22);
    c.heart(0.0, 0.0, bx, outline, false);
    c.heart(o, o, size, inner, false);
    if half_red {
        c.heart(o, o, size, rgba(0.88, 0.1, 0.12, 1.0), true);
    }
    c
}

/// inventory::draw_shield
fn shield(color: Color) -> Canvas {
    let mut c = Canvas::new(16, 18);
    for (d, col) in [(0.0f32, rgba(0.05, 0.03, 0.03, 1.0)), (2.0, color)] {
        let p = [
            vec2(d, d),
            vec2(16.0 - d, d),
            vec2(16.0 - d, 9.0),
            vec2(8.0, 18.0 - d * 1.4),
            vec2(d, 9.0),
        ];
        c.rect(p[0].x, p[0].y, p[1].x - p[0].x, p[2].y - p[0].y, col);
        c.tri(p[4], p[2], p[3], col);
    }
    c
}

fn recipe(fill: Color, thickness: f32, line: Color) -> Canvas {
    let mut c = Canvas::new(6, 6);
    c.rect(0.0, 0.0, 6.0, 6.0, fill);
    c.lines(0.0, 0.0, 6.0, 6.0, thickness, line);
    c
}

fn arrow(col: Color) -> Canvas {
    let aw = 94.0;
    let mut c = Canvas::new(110, 30);
    c.rect(0.0, 8.0, aw, 14.0, col);
    c.tri(vec2(aw, 0.0), vec2(aw, 30.0), vec2(aw + 16.0, 15.0), col);
    c
}

/// icons::draw_item_glyph, 16x16 (8x8 izgaranin her hucresi 2 piksel)
fn item_icon(id: u8) -> Canvas {
    let mut c = Canvas::new(16, 16);
    let px = 2.0;
    let cell = |c: &mut Canvas, cx: f32, cy: f32, w: f32, h: f32, col: Color| {
        c.rect(cx * px, cy * px, w * px, h * px, col);
    };
    match id {
        COAL => {
            let dark = rgba(0.10, 0.10, 0.11, 1.0);
            let mid = rgba(0.22, 0.22, 0.24, 1.0);
            cell(&mut c, 2.0, 1.0, 4.0, 6.0, dark);
            cell(&mut c, 1.0, 2.0, 6.0, 4.0, dark);
            cell(&mut c, 2.0, 2.0, 2.0, 1.0, mid);
            cell(&mut c, 5.0, 4.0, 1.0, 1.0, mid);
            cell(&mut c, 3.0, 5.0, 1.0, 1.0, mid);
        }
        WOODEN_PICKAXE => {
            let stick = rgba(0.45, 0.30, 0.14, 1.0);
            let head = rgba(0.76, 0.56, 0.30, 1.0);
            let edge = rgba(0.36, 0.24, 0.11, 1.0);
            for i in 0..6 {
                cell(&mut c, 1.0 + i as f32, 6.0 - i as f32, 1.0, 1.0, stick);
            }
            cell(&mut c, 2.0, 0.0, 5.0, 1.0, head);
            cell(&mut c, 6.0, 1.0, 2.0, 1.0, head);
            cell(&mut c, 7.0, 2.0, 1.0, 3.0, head);
            cell(&mut c, 1.0, 1.0, 1.0, 1.0, edge);
            cell(&mut c, 7.0, 5.0, 1.0, 1.0, edge);
        }
        RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON => {
            let (meat, light) = super::icons::meat_colors(id);
            let bone = rgba(0.93, 0.90, 0.82, 1.0);
            for (cx, cy, w, h, col) in super::icons::meat_cells(meat, light, bone) {
                cell(&mut c, cx, cy, w, h, col);
            }
        }
        _ => {
            c.rect(0.0, 0.0, 16.0, 16.0, face_color(id, 1, 1.0, 1.0));
            match id {
                COAL_ORE => {
                    for (cx, cy) in [(1.0, 1.0), (5.0, 2.0), (2.0, 5.0), (6.0, 6.0)] {
                        cell(&mut c, cx, cy, 1.5, 1.5, rgba(0.08, 0.08, 0.09, 1.0));
                    }
                }
                COAL_BLOCK => {
                    let col = rgba(0.24, 0.24, 0.26, 1.0);
                    cell(&mut c, 2.0, 2.0, 1.0, 1.0, col);
                    cell(&mut c, 5.0, 4.0, 1.0, 1.0, col);
                }
                FURNACE => {
                    cell(&mut c, 2.0, 4.0, 4.0, 3.0, rgba(0.08, 0.07, 0.07, 1.0));
                    cell(&mut c, 2.5, 5.5, 3.0, 1.0, rgba(0.95, 0.50, 0.12, 1.0));
                    cell(&mut c, 2.0, 1.5, 4.0, 0.6, rgba(0.25, 0.25, 0.27, 1.0));
                }
                _ => {}
            }
            // Ust yuz golgesi
            c.rect(0.0, 16.0 - 16.0 * 0.35, 16.0, 16.0 * 0.35, rgba(0.0, 0.0, 0.0, 0.22));
        }
    }
    c
}

/// Default paketin arayuz parcalari: (anahtar, resim)
fn default_parts() -> Vec<(&'static str, Canvas)> {
    use theme::{CREAM, GOLD, ORANGE, ORANGE_DARK, ORANGE_HOVER, RED, RED_DARK, RED_HOVER, RED_LINE};
    let panel = {
        let mut c = Canvas::new(21, 23);
        c.rect(5.0, 7.0, 16.0, 16.0, rgba(0.0, 0.0, 0.0, 0.30));
        c.rect(0.0, 0.0, 16.0, 16.0, theme::MAROON);
        c.rect(3.0, 3.0, 10.0, 10.0, rgba(0.17, 0.11, 0.12, 0.94));
        c.lines(6.0, 6.0, 4.0, 4.0, 1.0, rgba(0.85, 0.60, 0.36, 0.45));
        c
    };
    let slider = {
        let mut c = Canvas::new(16, 17);
        c.rect(0.0, 0.0, 16.0, 17.0, theme::MAROON);
        c.rect(3.0, 3.0, 10.0, 11.0, ORANGE_DARK);
        c.rect(3.0, 3.0, 10.0, 7.0, ORANGE);
        c.lines(6.0, 6.0, 4.0, 4.0, 2.0, CREAM);
        c
    };
    let crosshair = {
        let mut c = Canvas::new(22, 22);
        let (cx, cy, len) = (11.0, 11.0, 8.0);
        for (width, col) in [(4.5, rgba(0.0, 0.0, 0.0, 0.75)), (2.0, WHITE)] {
            for sy in [1.0f32, -1.0] {
                c.line(vec2(cx - len, cy - sy * len), vec2(cx + len, cy + sy * len), width, col);
            }
        }
        c
    };
    let hotbar_slot = {
        let mut c = Canvas::new(48, 48);
        c.rect(0.0, 0.0, 48.0, 48.0, rgba(0.30, 0.20, 0.18, 0.55));
        c.lines(0.0, 0.0, 48.0, 48.0, 1.0, rgba(0.75, 0.50, 0.32, 0.55));
        c
    };
    let hotbar_selected = {
        let mut c = Canvas::new(7, 7);
        c.lines(0.0, 0.0, 7.0, 7.0, 4.0, GOLD);
        c.lines(2.0, 2.0, 3.0, 3.0, 1.0, WHITE);
        c
    };
    let tab_selected = {
        let mut c = Canvas::new(5, 5);
        c.lines(0.0, 0.0, 5.0, 5.0, 3.0, GOLD);
        c
    };
    let slot = {
        let mut c = Canvas::new(56, 56);
        c.rect(0.0, 0.0, 56.0, 56.0, theme::MAROON);
        c.rect(2.0, 2.0, 52.0, 52.0, rgba(0.30, 0.20, 0.18, 0.9));
        c.lines(2.0, 2.0, 52.0, 52.0, 1.0, rgba(0.75, 0.50, 0.32, 0.6));
        c
    };
    let progress_fill = {
        let mut c = solid(4, 20, ORANGE);
        c.rect(0.0, 0.0, 4.0, 7.0, rgba(1.0, 0.85, 0.55, 0.5));
        c
    };
    let xp_fill = {
        let mut c = solid(4, 18, rgba(0.45, 0.85, 0.25, 1.0));
        c.rect(0.0, 0.0, 4.0, 6.0, rgba(0.75, 1.0, 0.5, 0.5));
        c
    };
    let health_fill = {
        let mut c = solid(4, 18, rgba(0.80, 0.13, 0.13, 1.0));
        c.rect(0.0, 0.0, 4.0, 6.0, rgba(1.0, 0.55, 0.45, 0.45));
        c
    };
    let fire_full = {
        let mut c = solid(24, 40, rgba(0.95, 0.45, 0.10, 1.0));
        c.rect(6.0, 16.0, 12.0, 24.0, rgba(1.0, 0.82, 0.25, 1.0));
        c
    };
    let gray = (rgba(0.47, 0.40, 0.37, 1.0), rgba(0.33, 0.26, 0.25, 1.0), rgba(0.62, 0.56, 0.50, 1.0));
    let red = rgba(0.88, 0.1, 0.12, 1.0);
    let dark_red = rgba(0.22, 0.06, 0.06, 1.0);
    let outline = rgba(0.08, 0.02, 0.02, 1.0);
    let knob = framed(14, 20, theme::MAROON, 3.0, WHITE);
    vec![
        ("button", button(ORANGE, ORANGE_DARK, CREAM, 2.0)),
        ("button_hover", button(ORANGE_HOVER, ORANGE_DARK, WHITE, 2.0)),
        ("button_primary", button(ORANGE, ORANGE_DARK, GOLD, 3.0)),
        ("button_primary_hover", button(ORANGE_HOVER, ORANGE_DARK, WHITE, 3.0)),
        ("button_danger", button(RED, RED_DARK, RED_LINE, 2.0)),
        ("button_danger_hover", button(RED_HOVER, RED_DARK, WHITE, 2.0)),
        ("button_disabled", button(gray.0, gray.1, gray.2, 2.0)),
        ("panel", panel),
        ("field", field(rgba(0.70, 0.45, 0.30, 0.6), 1.0)),
        ("field_hover", field(rgba(0.95, 0.75, 0.50, 0.8), 1.0)),
        ("field_focused", field(GOLD, 2.0)),
        ("tab_selected", tab_selected),
        ("slider", slider),
        ("slider_track", solid(4, 8, theme::MAROON)),
        ("slider_fill", solid(4, 8, GOLD)),
        ("slider_knob", knob),
        ("progress", framed(8, 8, theme::MAROON, 3.0, rgba(0.10, 0.06, 0.07, 1.0))),
        ("progress_fill", progress_fill),
        ("crosshair", crosshair),
        ("health_bar", framed(7, 7, theme::MAROON, 3.0, rgba(0.16, 0.05, 0.05, 1.0))),
        ("health_fill", health_fill),
        ("heart_full", heart(outline, red, false)),
        ("heart_empty", heart(outline, dark_red, false)),
        ("heart_full_flash", heart(WHITE, red, false)),
        ("heart_empty_flash", heart(WHITE, dark_red, false)),
        ("heart_half", heart(outline, dark_red, true)),
        ("hotbar_slot", hotbar_slot),
        ("hotbar_selected", hotbar_selected),
        ("hotbar_group", framed(6, 6, theme::MAROON, 2.0, rgba(0.12, 0.08, 0.09, 0.80))),
        ("slot_hover", solid(4, 4, rgba(1.0, 1.0, 1.0, 0.18))),
        ("inventory_divider", solid(3, 8, theme::MAROON)),
        ("inner_box", framed(7, 7, theme::MAROON, 3.0, rgba(0.11, 0.07, 0.08, 0.92))),
        ("slot", slot),
        ("button_small", framed(6, 6, theme::MAROON, 2.0, ORANGE)),
        ("button_small_hover", framed(6, 6, theme::MAROON, 2.0, ORANGE_HOVER)),
        ("xp_bar", framed(7, 7, theme::MAROON, 3.0, rgba(0.08, 0.10, 0.05, 1.0))),
        ("xp_fill", xp_fill),
        ("armor_full", shield(rgba(0.80, 0.82, 0.86, 1.0))),
        ("armor_empty", shield(rgba(0.20, 0.17, 0.18, 1.0))),
        ("recipe", recipe(rgba(0.30, 0.20, 0.18, 0.9), 1.0, GOLD)),
        ("recipe_hover", recipe(rgba(0.55, 0.32, 0.18, 1.0), 2.0, GOLD)),
        ("recipe_disabled", recipe(rgba(0.30, 0.20, 0.18, 0.9), 1.0, theme::MAROON)),
        ("tooltip_small", framed(6, 6, theme::MAROON, 2.0, rgba(0.17, 0.11, 0.12, 0.97))),
        ("furnace_fire_empty", solid(24, 40, rgba(0.10, 0.08, 0.06, 1.0))),
        ("furnace_fire_full", fire_full),
        ("furnace_arrow_empty", arrow(rgba(0.10, 0.10, 0.12, 1.0))),
        ("furnace_arrow_full", arrow(WHITE)),
    ]
}

const DEFAULT_ITEMS: [(u8, &str); 17] = [
    (GRASS, "grass"),
    (STONE, "stone"),
    (DIRT, "dirt"),
    (SAND, "sand"),
    (WOOD, "wood"),
    (LEAVES, "leaves"),
    (SNOW, "snow"),
    (PLANKS, "planks"),
    (COAL_ORE, "coal_ore"),
    (COAL_BLOCK, "coal_block"),
    (FURNACE, "furnace"),
    (COAL, "coal"),
    (WOODEN_PICKAXE, "wooden_pickaxe"),
    (RAW_BEEF, "raw_meat"),
    (COOKED_BEEF, "cooked_meat"),
    (RAW_MUTTON, "raw_mutton"),
    (COOKED_MUTTON, "cooked_mutton"),
];

#[test]
fn default_parts_match_specs() {
    // Her uretilen parcanin tanimi var ve varsayilan kenarlari resme uyuyor
    for (key, c) in default_parts() {
        let spec = theme::part_spec(key).unwrap_or_else(|| panic!("{key}"));
        if let Some(b) = spec.border {
            let b = b.map(|v| v as f32);
            assert!(theme::valid_border(c.w as f32, c.h as f32, b), "{key}");
        }
    }
    for (id, name) in DEFAULT_ITEMS {
        assert_eq!(super::icons::item_icon_name(id).as_deref(), Some(name));
    }
}

#[test]
#[ignore]
fn export_default_ui_textures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("ResourcePack").join("Default");
    let ui_dir = root.join("ui");
    let items_dir = root.join("items");
    std::fs::create_dir_all(&ui_dir).unwrap();
    std::fs::create_dir_all(&items_dir).unwrap();

    let mut ui = serde_json::Map::new();
    for (key, canvas) in default_parts() {
        canvas.save(&ui_dir.join(format!("{key}.png")));
        let spec = theme::part_spec(key).unwrap();
        let file = serde_json::json!(format!("ui/{key}.png"));
        let entry = match spec.border {
            Some(b) if spec.pad != [0; 4] => serde_json::json!({ "file": file, "border": b, "pad": spec.pad }),
            Some(b) => serde_json::json!({ "file": file, "border": b }),
            None => file,
        };
        ui.insert(key.to_string(), entry);
    }
    // Logo: oyuna gomulu olanin kopyasi
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("logo.png"),
        ui_dir.join("logo.png"),
    )
    .unwrap();
    ui.insert("logo".into(), serde_json::json!("ui/logo.png"));

    let mut items = serde_json::Map::new();
    for (id, name) in DEFAULT_ITEMS {
        item_icon(id).save(&items_dir.join(format!("{name}.png")));
        items.insert(name.into(), serde_json::json!(format!("items/{name}.png")));
    }

    // Tanimli ama Default'ta olmayanlar ust parcaya / koda duser
    let shipped: Vec<&str> = ui.keys().map(|k| k.as_str()).collect();
    let missing: Vec<&str> = UI_PARTS.iter().map(|p| p.key).filter(|k| !shipped.contains(k)).collect();
    println!("Default'ta olmayan (ust parca / kod): {missing:?}");

    let blocks = [
        "grass", "stone", "dirt", "sand", "wood", "leaves", "snow", "planks", "water", "coal_ore",
        "coal_block", "furnace", "furnace_side",
    ];
    let mut block_map = serde_json::Map::new();
    for b in blocks {
        block_map.insert(b.into(), serde_json::json!(format!("blocks/{b}.png")));
    }
    let manifest = serde_json::json!({
        "name": "Default",
        "description": "Oyunun varsayilan piksel texture paketi",
        "version": "2.0",
        "author": "NewDawnDefault",
        "format": crate::resource_packs::PACK_FORMAT,
        "blocks": block_map,
        "ui": ui,
        "items": items,
    });
    // Sayi dizileri tek satirda kalsin ("border": [7, 7, 7, 11]): elle okumasi kolay
    let pretty = serde_json::to_string_pretty(&manifest).unwrap();
    let mut out = String::new();
    let mut open: Option<String> = None;
    for line in pretty.lines() {
        if let Some(acc) = open.as_mut() {
            let t = line.trim();
            if t.starts_with(']') {
                acc.push_str(t);
                out.push_str(acc);
                out.push('\n');
                open = None;
            } else {
                acc.push_str(t);
                if t.ends_with(',') {
                    acc.push(' ');
                }
            }
        } else if line.trim_end().ends_with('[') {
            open = Some(line.trim_end().to_string());
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    std::fs::write(root.join("pack.json"), out).unwrap();
}
