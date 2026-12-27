//! Oyuncunun renkleri: modelin dokusunu gorunum (`Look`) renkleriyle boyar.
//!
//! Modeller Blockbench'te duzenlenir (assets/models/*.bbmodel; ilk halleri:
//! tools/blockbench/modeller.py). player.bbmodel'in ikinci dokusu renk
//! maskesidir: hangi pikselin ten, sac, palto... oldugunu soyler (`TintMap`).
//! Eski surumlerin 16x16 paletli oyuncu modeli de taninir (`player_palette`).
//! Asagidaki kutu listeleri yalnizca testlerde kullanilir.
use crate::character::Look;
use macroquad::prelude::*;

/// Palet dokusunun kenari (piksel) ve hucre boyu
pub const PALETTE_SIDE: u32 = 16;
pub const CELL: u32 = 4;

// Oyuncu paletinin hucreleri
pub const P_SKIN: usize = 0;
pub const P_HAND: usize = 1;
pub const P_NOSE: usize = 2;
pub const P_HAIR: usize = 3;
pub const P_BROW: usize = 4;
pub const P_SHIRT: usize = 5;
pub const P_CUFF: usize = 6;
pub const P_PANTS: usize = 7;
pub const P_SHOES: usize = 8;
pub const P_EYES: usize = 9;
pub const P_EYE_WHITE: usize = 10;
pub const P_BELT: usize = 11;
pub const P_BUCKLE: usize = 12;
pub const P_MOUTH: usize = 13;
pub const P_SOLE: usize = 14;
pub const P_HAIR_LIGHT: usize = 15;

const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

fn darken(c: Color, f: f32) -> Color {
    Color::new(c.r * f, c.g * f, c.b * f, c.a)
}

/// Boyanabilir oyuncu dokusu: pikseller ve her pikselin renk bolgesi
pub struct TintMap {
    pub width: u16,
    pub height: u16,
    px: Vec<u8>,
    /// 0 = boyanmaz, 1 + `look_colors` sirasi
    region: Vec<u8>,
}

/// Gorunumun renkleri, maske bolgeleri sirasiyla
fn look_colors(l: &Look) -> [Color; 6] {
    [l.skin, l.hair, l.shirt, l.pants, l.shoes, l.eyes]
}

impl TintMap {
    /// `mask` renkleri: kirmizi ten, yesil sac, mavi ust, sari pantolon, pembe
    /// ayakkabi, turkuaz goz. Doku buyutulduyse maske oranlanir.
    pub fn new(texture: &Image, mask: &Image) -> Option<TintMap> {
        let (w, h) = (texture.width as usize, texture.height as usize);
        let (mw, mh) = (mask.width as usize, mask.height as usize);
        if w * h == 0 || mw * mh == 0 {
            return None;
        }
        let region = (0..w * h)
            .map(|i| {
                let at = (i / w * mh / h * mw + i % w * mw / w) * 4;
                let on = |k: usize| mask.bytes[at + k] > 127;
                match (on(3), on(0), on(1), on(2)) {
                    (true, true, false, false) => 1,
                    (true, false, true, false) => 2,
                    (true, false, false, true) => 3,
                    (true, true, true, false) => 4,
                    (true, true, false, true) => 5,
                    (true, false, true, true) => 6,
                    _ => 0,
                }
            })
            .collect();
        Some(TintMap { width: texture.width, height: texture.height, px: texture.bytes.clone(), region })
    }

    /// Dokunun `look` renkleriyle hali: piksel, varsayilan rengin yerine gelen
    /// rengin oraniyla carpilir (elle boyanan tonlar korunur)
    pub fn paint(&self, look: &Look) -> Vec<u8> {
        let (old, new) = (look_colors(&Look::local()).map(to_u8), look_colors(look).map(to_u8));
        let mut px = self.px.clone();
        for (p, r) in px.chunks_exact_mut(4).zip(&self.region) {
            if *r > 0 {
                let (o, n) = (old[*r as usize - 1], new[*r as usize - 1]);
                for k in 0..3 {
                    let base = (o[k] as u32).max(1);
                    p[k] = ((p[k] as u32 * n[k] as u32 + base / 2) / base).min(255) as u8;
                }
            }
        }
        px
    }

    /// `paint`in gozleri kapali hali: goz bebegi ve yanindaki ak, yanlarindaki
    /// tenin rengini alir; en alt sirasi kirpik cizgisidir
    pub fn paint_closed(&self, look: &Look) -> Vec<u8> {
        let mut px = self.paint(look);
        let (w, h) = (self.width as usize, self.height as usize);
        let mut eye: Vec<bool> = self.region.iter().map(|r| *r == 6).collect();
        for y in 0..h {
            let white = |i: usize| self.region[i] == 0 && self.px[i * 4 + 3] > 127 && self.px[i * 4..i * 4 + 3].iter().all(|c| *c > 170);
            for x in 1..w {
                eye[y * w + x] |= eye[y * w + x - 1] && white(y * w + x);
            }
            for x in (0..w - 1).rev() {
                eye[y * w + x] |= eye[y * w + x + 1] && white(y * w + x);
            }
        }
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if !eye[i] {
                    continue;
                }
                let row = y * w..(y + 1) * w;
                let left = (row.start..i).rev().find(|&k| !eye[k]).filter(|&k| self.region[k] == 1);
                let Some(skin) = left.or_else(|| (i..row.end).find(|&k| !eye[k])) else {
                    continue;
                };
                let lash = y + 1 >= h || !eye[i + w];
                for k in 0..3 {
                    px[i * 4 + k] = (px[skin * 4 + k] as f32 * if lash { 0.45 } else { 0.94 }) as u8;
                }
            }
        }
        px
    }
}

/// 0.20.0 ve oncesinin varsayilan gorunumu: o surumlerin player.bbmodel
/// dosyasindaki 16x16 palet bununla taninir
pub fn old_default_look() -> Look {
    Look {
        skin: rgb(0.90, 0.72, 0.56),
        hair: rgb(0.14, 0.10, 0.08),
        shirt: rgb(0.90, 0.48, 0.18),
        pants: rgb(0.36, 0.34, 0.24),
        shoes: rgb(0.30, 0.18, 0.10),
        eyes: rgb(0.24, 0.48, 0.30),
    }
}

/// Eski oyuncu modelinin 16x16 paleti: gorunum renkleri ve onlardan turetilen tonlar
pub fn player_palette(look: &Look) -> [Color; 16] {
    let mut p = [WHITE; 16];
    p[P_SKIN] = look.skin;
    p[P_HAND] = darken(look.skin, 0.93);
    p[P_NOSE] = darken(look.skin, 0.9);
    p[P_HAIR] = look.hair;
    p[P_BROW] = darken(look.hair, 0.9);
    p[P_SHIRT] = look.shirt;
    p[P_CUFF] = darken(look.shirt, 0.75);
    p[P_PANTS] = look.pants;
    p[P_SHOES] = look.shoes;
    p[P_EYES] = look.eyes;
    p[P_EYE_WHITE] = WHITE;
    p[P_BELT] = rgb(0.26, 0.17, 0.10);
    p[P_BUCKLE] = rgb(0.85, 0.72, 0.35);
    p[P_MOUTH] = rgb(0.55, 0.30, 0.26);
    p[P_SOLE] = rgb(0.82, 0.78, 0.70);
    p[P_HAIR_LIGHT] = darken(look.hair, 1.7);
    p
}

/// Rengin bayt hali (palet ve PNG ayni sonucu versin)
fn to_u8(c: Color) -> [u8; 4] {
    [c.r, c.g, c.b, c.a].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Palet dokusu (16x16 RGBA, ust satir once): i. renk i. hucreye; bos hucreler beyaz
pub fn palette_rgba(colors: &[Color]) -> Vec<u8> {
    let side = PALETTE_SIDE as usize;
    let per_row = (PALETTE_SIDE / CELL) as usize;
    let mut px = vec![255u8; side * side * 4];
    for (i, c) in colors.iter().enumerate().take(per_row * per_row) {
        let (cx, cy) = ((i % per_row) * CELL as usize, (i / per_row) * CELL as usize);
        for y in cy..cy + CELL as usize {
            for x in cx..cx + CELL as usize {
                px[(y * side + x) * 4..][..4].copy_from_slice(&to_u8(*c));
            }
        }
    }
    px
}

#[cfg(test)]
pub use generator::*;

#[cfg(test)]
mod generator {
    use super::*;

    /// Hucre adlari (Blockbench'te eleman adi olur)
    pub const PLAYER_ROLES: [&str; 16] =
        ["skin", "hand", "nose", "hair", "brow", "shirt", "cuff", "pants", "shoes", "eyes", "eye_white", "belt", "buckle", "mouth", "sole", "hair_light"];

    // Inek renkleri
    const COW_BROWN: usize = 0;
    const COW_WHITE: usize = 1;
    const COW_SNOUT: usize = 2;
    const COW_HORN: usize = 3;
    const COW_HOOF: usize = 4;
    const COW_EYE: usize = 5;
    pub const COW_COLORS: [Color; 6] =
        [rgb(0.42, 0.27, 0.16), rgb(0.93, 0.91, 0.87), rgb(0.86, 0.66, 0.60), rgb(0.86, 0.83, 0.72), rgb(0.18, 0.13, 0.10), rgb(0.06, 0.05, 0.05)];
    pub const COW_ROLES: [&str; 6] = ["brown", "white", "snout", "horn", "hoof", "eye"];
    // Koyun renkleri
    const WOOL: usize = 0;
    const SHEEP_FACE: usize = 1;
    const SHEEP_LEG: usize = 2;
    const SHEEP_EYE: usize = 3;
    pub const SHEEP_COLORS: [Color; 4] = [rgb(0.91, 0.89, 0.83), rgb(0.33, 0.30, 0.28), rgb(0.24, 0.21, 0.19), rgb(0.85, 0.82, 0.75)];
    pub const SHEEP_ROLES: [&str; 4] = ["wool", "face", "leg", "eye"];

    /// Kutu (blok, model ekseni: +Z ileri, +X canlinin solu, taban y = 0)
    pub struct GBox {
        pub min: Vec3,
        pub max: Vec3,
        pub color: usize,
    }

    /// Grup (kemik): pivot model ekseninde
    pub struct GGroup {
        pub name: &'static str,
        pub pivot: Vec3,
        pub boxes: Vec<GBox>,
        pub children: Vec<GGroup>,
    }

    impl GGroup {
        fn new(name: &'static str, pivot: Vec3) -> Self {
            GGroup { name, pivot, boxes: Vec::new(), children: Vec::new() }
        }

        /// Pivota gore kutu
        fn add(&mut self, min: Vec3, max: Vec3, color: usize) {
            self.boxes.push(GBox { min: self.pivot + min, max: self.pivot + max, color });
        }

        /// Butun kutular (alt gruplar dahil)
        pub fn all_boxes(&self) -> Vec<&GBox> {
            let mut v: Vec<&GBox> = self.boxes.iter().collect();
            for c in &self.children {
                v.extend(c.all_boxes());
            }
            v
        }
    }

    // ---- Oyuncu (eski character::draw_character olculeri) ----
    const LEG_H: f32 = 0.72;
    const LEG_W: f32 = 0.22;
    const BODY_H: f32 = 0.66;
    const BODY_W: f32 = 0.46;
    const BODY_D: f32 = 0.25;
    const ARM_W: f32 = 0.19;
    const ARM_H: f32 = 0.66;
    const HEAD: f32 = 0.44;

    pub fn player_groups() -> Vec<GGroup> {
        let mut groups = Vec::new();
        // Bacaklar (kalcadan doner); +X karakterin solu
        for (name, side) in [("leg_left", 1.0f32), ("leg_right", -1.0)] {
            let mut g = GGroup::new(name, vec3(side * LEG_W * 0.52, LEG_H, 0.0));
            let w = LEG_W;
            g.add(vec3(-w * 0.5, -LEG_H + 0.13, -w * 0.5), vec3(w * 0.5, 0.0, w * 0.5), P_PANTS);
            g.add(vec3(-w * 0.5 - 0.008, -LEG_H, -w * 0.5 - 0.008), vec3(w * 0.5 + 0.008, -LEG_H + 0.13, w * 0.5 + 0.04), P_SHOES);
            groups.push(g);
        }
        // Govde (kalcadan egilir)
        let mut body = GGroup::new("body", vec3(0.0, LEG_H, 0.0));
        body.add(vec3(-BODY_W * 0.5, 0.0, -BODY_D * 0.5), vec3(BODY_W * 0.5, BODY_H, BODY_D * 0.5), P_SHIRT);
        body.add(vec3(-BODY_W * 0.5 - 0.01, 0.0, -BODY_D * 0.5 - 0.01), vec3(BODY_W * 0.5 + 0.01, 0.07, BODY_D * 0.5 + 0.01), P_BELT);
        body.add(vec3(-0.04, 0.012, BODY_D * 0.5), vec3(0.04, 0.058, BODY_D * 0.5 + 0.02), P_BUCKLE);
        body.add(vec3(-0.07, BODY_H - 0.08, BODY_D * 0.5), vec3(0.07, BODY_H, BODY_D * 0.5 + 0.006), P_SKIN);
        body.add(vec3(-0.035, BODY_H - 0.13, BODY_D * 0.5), vec3(0.035, BODY_H - 0.08, BODY_D * 0.5 + 0.006), P_SKIN);
        // Kollar (omuzdan doner)
        for (name, side) in [("arm_left", 1.0f32), ("arm_right", -1.0)] {
            let pivot = body.pivot + vec3(side * (BODY_W * 0.5 + ARM_W * 0.5), BODY_H - 0.04, 0.0);
            let mut g = GGroup::new(name, pivot);
            let (w, sleeve_h) = (ARM_W, 0.30);
            g.add(vec3(-w * 0.5 - 0.01, -sleeve_h, -w * 0.5 - 0.01), vec3(w * 0.5 + 0.01, 0.02, w * 0.5 + 0.01), P_SHIRT);
            g.add(vec3(-w * 0.5 - 0.012, -sleeve_h, -w * 0.5 - 0.012), vec3(w * 0.5 + 0.012, -sleeve_h + 0.04, w * 0.5 + 0.012), P_CUFF);
            g.add(vec3(-w * 0.5, -ARM_H + 0.12, -w * 0.5), vec3(w * 0.5, -sleeve_h, w * 0.5), P_SKIN);
            g.add(vec3(-w * 0.5 - 0.004, -ARM_H, -w * 0.5 - 0.004), vec3(w * 0.5 + 0.004, -ARM_H + 0.12, w * 0.5 + 0.004), P_HAND);
            if side < 0.0 {
                // Eldeki esyanin baglandigi nokta (kutusuz grup)
                g.children.push(GGroup::new("hand_right", pivot + vec3(0.0, -ARM_H + 0.06, 0.12)));
            }
            body.children.push(g);
        }
        // Kafa (boyundan doner)
        let mut head = GGroup::new("head", body.pivot + vec3(0.0, BODY_H, 0.0));
        let (h, e) = (HEAD, 0.02);
        head.add(vec3(-h * 0.5, 0.0, -h * 0.5), vec3(h * 0.5, h, h * 0.5), P_SKIN);
        // Sac: ust, arka ve yanlar, onde perce
        head.add(vec3(-h * 0.5 - e, h - 0.1, -h * 0.5 - e), vec3(h * 0.5 + e, h + e, h * 0.5 + e), P_HAIR);
        head.add(vec3(-h * 0.5 - e, 0.1, -h * 0.5 - e), vec3(h * 0.5 + e, h - 0.1, -h * 0.5 + 0.08), P_HAIR);
        for side in [1.0f32, -1.0] {
            head.add(
                vec3(if side > 0.0 { h * 0.5 - 0.02 } else { -h * 0.5 - e }, h * 0.55, -h * 0.5),
                vec3(if side > 0.0 { h * 0.5 + e } else { -h * 0.5 + 0.02 }, h - 0.1, h * 0.5 - 0.1),
                P_HAIR,
            );
        }
        head.add(vec3(-h * 0.5 - e, h - 0.15, h * 0.5 - 0.02), vec3(h * 0.5 + e, h - 0.08, h * 0.5 + e), P_HAIR);
        // Yuz: gozler (beyaz + iris), kaslar, burun, agiz
        let fz = h * 0.5;
        for side in [1.0f32, -1.0] {
            let cx = side * 0.1;
            head.add(vec3(cx - 0.055, 0.19, fz), vec3(cx + 0.055, 0.25, fz + 0.008), P_EYE_WHITE);
            let ix = cx - side * 0.022;
            head.add(vec3(ix - 0.03, 0.19, fz + 0.004), vec3(ix + 0.03, 0.25, fz + 0.012), P_EYES);
            head.add(vec3(cx - 0.06, 0.275, fz), vec3(cx + 0.06, 0.3, fz + 0.01), P_BROW);
        }
        head.add(vec3(-0.03, 0.14, fz), vec3(0.03, 0.19, fz + 0.03), P_NOSE);
        head.add(vec3(-0.07, 0.075, fz), vec3(0.07, 0.1, fz + 0.008), P_MOUTH);
        body.children.push(head);
        groups.push(body);
        groups
    }

    /// Dort bacak (eski mobs::render::legs): +X sol, +Z on
    #[allow(clippy::too_many_arguments)]
    fn legs(groups: &mut Vec<GGroup>, x: f32, z: f32, top: f32, w: f32, color: usize, hoof: Option<usize>) {
        for (name, sx, sz) in [("leg_fl", 1.0f32, 1.0f32), ("leg_fr", -1.0, 1.0), ("leg_bl", 1.0, -1.0), ("leg_br", -1.0, -1.0)] {
            let mut g = GGroup::new(name, vec3(sx * x, top, sz * z));
            let hw = w * 0.5;
            match hoof {
                Some(h) => {
                    g.add(vec3(-hw, -top + 0.1, -hw), vec3(hw, 0.0, hw), color);
                    g.add(vec3(-hw, -top, -hw), vec3(hw, -top + 0.1, hw), h);
                }
                None => g.add(vec3(-hw, -top, -hw), vec3(hw, 0.0, hw), color),
            }
            groups.push(g);
        }
    }

    /// Inek: kahverengi govde, beyaz lekeler, acik renk burun, kucuk boynuzlar
    pub fn cow_groups() -> Vec<GGroup> {
        const LEG_TOP: f32 = 0.55;
        let mut groups = Vec::new();
        let mut body = GGroup::new("body", vec3(0.0, LEG_TOP, 0.0));
        body.add(vec3(-0.33, 0.0, -0.6), vec3(0.33, 1.15 - LEG_TOP, 0.6), COW_BROWN);
        body.add(vec3(-0.335, 0.72 - LEG_TOP, -0.35), vec3(0.1, 1.155 - LEG_TOP, 0.05), COW_WHITE);
        body.add(vec3(0.05, 0.62 - LEG_TOP, 0.15), vec3(0.335, 1.155 - LEG_TOP, 0.48), COW_WHITE);
        groups.push(body);
        let mut head = GGroup::new("head", vec3(0.0, 1.05, 0.62));
        head.add(vec3(-0.22, -0.2, 0.0), vec3(0.22, 0.24, 0.36), COW_BROWN);
        head.add(vec3(-0.16, -0.2, 0.36), vec3(0.16, -0.02, 0.44), COW_SNOUT);
        head.add(vec3(-0.2, 0.06, 0.36), vec3(-0.12, 0.13, 0.37), COW_EYE);
        head.add(vec3(0.12, 0.06, 0.36), vec3(0.2, 0.13, 0.37), COW_EYE);
        head.add(vec3(-0.3, 0.18, 0.1), vec3(-0.2, 0.34, 0.18), COW_HORN);
        head.add(vec3(0.2, 0.18, 0.1), vec3(0.3, 0.34, 0.18), COW_HORN);
        groups.push(head);
        legs(&mut groups, 0.22, 0.42, LEG_TOP, 0.2, COW_BROWN, Some(COW_HOOF));
        groups
    }

    /// Koyun: kabarik kirli beyaz yun, koyu gri yuz, koyu bacaklar
    pub fn sheep_groups() -> Vec<GGroup> {
        const LEG_TOP: f32 = 0.5;
        let mut groups = Vec::new();
        let mut body = GGroup::new("body", vec3(0.0, LEG_TOP, 0.0));
        body.add(vec3(-0.37, 0.42 - LEG_TOP, -0.52), vec3(0.37, 1.12 - LEG_TOP, 0.52), WOOL);
        groups.push(body);
        let mut head = GGroup::new("head", vec3(0.0, 0.95, 0.48));
        head.add(vec3(-0.17, -0.22, 0.0), vec3(0.17, 0.16, 0.34), SHEEP_FACE);
        head.add(vec3(-0.2, 0.08, -0.02), vec3(0.2, 0.22, 0.26), WOOL);
        head.add(vec3(-0.15, -0.02, 0.34), vec3(-0.08, 0.04, 0.35), SHEEP_EYE);
        head.add(vec3(0.08, -0.02, 0.34), vec3(0.15, 0.04, 0.35), SHEEP_EYE);
        groups.push(head);
        legs(&mut groups, 0.2, 0.34, LEG_TOP, 0.16, SHEEP_LEG, None);
        groups
    }

    /// Blok -> Blockbench pikseli (model 180 derece cevrilir: onu -Z)
    fn bb(v: Vec3) -> [f64; 3] {
        let r = |x: f32| ((x as f64) * 16.0 * 10_000.0).round() / 10_000.0 + 0.0;
        [r(-v.x), r(v.y), r(-v.z)]
    }

    struct Writer<'a> {
        model: &'a str,
        roles: &'a [&'a str],
        next: u32,
        elements: Vec<serde_json::Value>,
    }

    impl Writer<'_> {
        fn uuid(&mut self) -> String {
            self.next += 1;
            let h = self.model.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
            format!("{h:08x}-0000-4000-8000-{:012x}", self.next)
        }

        fn group(&mut self, g: &GGroup) -> serde_json::Value {
            let uuid = self.uuid();
            let mut children = Vec::new();
            for b in &g.boxes {
                let id = self.uuid();
                let (lo, hi) = (bb(b.max), bb(b.min));
                let from = [lo[0], hi[1], lo[2]];
                let to = [hi[0], lo[1], hi[2]];
                let per_row = PALETTE_SIDE / CELL;
                let (cx, cy) = ((b.color as u32 % per_row) * CELL, (b.color as u32 / per_row) * CELL);
                let uv = serde_json::json!([cx + 1, cy + 1, cx + CELL - 1, cy + CELL - 1]);
                let face = serde_json::json!({"uv": uv, "texture": 0});
                self.elements.push(serde_json::json!({
                    "name": self.roles.get(b.color).copied().unwrap_or("cube"),
                    "box_uv": false,
                    "rescale": false,
                    "locked": false,
                    "render_order": "default",
                    "allow_mirror_modeling": true,
                    "from": from,
                    "to": to,
                    "autouv": 0,
                    "color": b.color % 8,
                    "origin": bb(g.pivot),
                    "faces": {"north": face, "east": face, "south": face, "west": face, "up": face, "down": face},
                    "type": "cube",
                    "uuid": id,
                }));
                children.push(serde_json::json!(id));
            }
            for c in &g.children {
                children.push(self.group(c));
            }
            serde_json::json!({
                "name": g.name,
                "origin": bb(g.pivot),
                "color": 0,
                "uuid": uuid,
                "export": true,
                "mirror_uv": false,
                "isOpen": true,
                "locked": false,
                "visibility": true,
                "autouv": 0,
                "children": children,
            })
        }
    }

    /// .bbmodel dosyasi (Blockbench "Generic Model", gruplar outliner icinde)
    pub fn bbmodel(name: &str, groups: &[GGroup], colors: &[Color], roles: &[&str]) -> String {
        let png = crate::editor::png::encode_rgba(PALETTE_SIDE, PALETTE_SIDE, &palette_rgba(colors)).expect("palet png");
        let mut w = Writer { model: name, roles, next: 0, elements: Vec::new() };
        let outliner: Vec<serde_json::Value> = groups.iter().map(|g| w.group(g)).collect();
        let texture_uuid = w.uuid();
        let doc = serde_json::json!({
            "meta": {"format_version": "4.10", "model_format": "free", "box_uv": false},
            "name": name,
            "model_identifier": "",
            "resolution": {"width": PALETTE_SIDE, "height": PALETTE_SIDE},
            "elements": w.elements,
            "outliner": outliner,
            "textures": [{
                "name": format!("{name}.png"),
                "path": "",
                "folder": "",
                "namespace": "",
                "id": "0",
                "width": PALETTE_SIDE,
                "height": PALETTE_SIDE,
                "uv_width": PALETTE_SIDE,
                "uv_height": PALETTE_SIDE,
                "particle": false,
                "render_mode": "default",
                "render_sides": "auto",
                "visible": true,
                "internal": true,
                "saved": true,
                "uuid": texture_uuid,
                "source": format!("data:image/png;base64,{}", crate::protocol::base64_encode(&png)),
            }],
        });
        serde_json::to_string(&doc).expect("json")
    }

    /// Uc gomulu modelin dosya adi ve icerigi
    pub fn builtin_files() -> [(&'static str, String); 3] {
        [
            ("player.bbmodel", bbmodel("player", &player_groups(), &player_palette(&Look::local()), &PLAYER_ROLES)),
            ("cow.bbmodel", bbmodel("cow", &cow_groups(), &COW_COLORS, &COW_ROLES)),
            ("sheep.bbmodel", bbmodel("sheep", &sheep_groups(), &SHEEP_COLORS, &SHEEP_ROLES)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::models::parse;

    #[test]
    fn generated_files_are_readable() {
        for (file, text) in builtin_files() {
            assert!(crate::mobs::models::parse(text.as_bytes(), file).is_some(), "{file} uretilemedi");
        }
    }

    /// Gruplarin kutu sinirlari
    fn bounds(groups: &[GGroup]) -> (Vec3, Vec3) {
        let boxes: Vec<&GBox> = groups.iter().flat_map(|g| g.all_boxes()).collect();
        let min = boxes.iter().fold(Vec3::splat(f32::MAX), |m, b| m.min(b.min));
        let max = boxes.iter().fold(Vec3::splat(f32::MIN), |m, b| m.max(b.max));
        (min, max)
    }

    fn flat(groups: &[GGroup]) -> Vec<(&'static str, Vec3)> {
        let mut out = Vec::new();
        fn walk(g: &GGroup, out: &mut Vec<(&'static str, Vec3)>) {
            out.push((g.name, g.pivot));
            for c in &g.children {
                walk(c, out);
            }
        }
        for g in groups {
            walk(g, &mut out);
        }
        out
    }

    #[test]
    fn generated_models_round_trip_with_old_extents() {
        for (file, text) in builtin_files() {
            let groups = match file {
                "player.bbmodel" => player_groups(),
                "cow.bbmodel" => cow_groups(),
                _ => sheep_groups(),
            };
            let m = parse(text.as_bytes(), file).expect("okunmali");
            let (lo, hi) = bounds(&groups);
            assert!(((m.max - m.min) - (hi - lo)).length() < 1e-3, "{file}: {:?} != {:?}", m.max - m.min, hi - lo);
            assert!(lo.y.abs() < 1e-6 && m.min.y.abs() < 1e-6, "{file}: ayaklar yerde");
            let boxes: usize = groups.iter().map(|g| g.all_boxes().len()).sum();
            assert_eq!(m.tris.len(), boxes * 12, "{file}");
            assert!(m.png.is_some());
            // Her grup bir parca; pivotlar `anchor` ile eski yerinde
            for (name, pivot) in flat(&groups) {
                let i = m.part(name).unwrap_or_else(|| panic!("{file}: {name} yok"));
                let back = m.anchor().transform_point3(m.parts[i].pivot);
                assert!((back - pivot).length() < 1e-3, "{file} {name}: {back:?} != {pivot:?}");
            }
            // Kutular da anchor ile eski yerinde
            let tmin = m.tris.iter().flatten().fold(Vec3::splat(f32::MAX), |a, (p, _)| a.min(m.anchor().transform_point3(*p)));
            assert!((tmin - lo).length() < 1e-3, "{file}: {tmin:?} != {lo:?}");
        }
    }

    #[test]
    fn palette_recolors_cells_from_look() {
        let base = Look::local();
        let mut red = base;
        red.shirt = Color::new(1.0, 0.0, 0.0, 1.0);
        let (a, b) = (palette_rgba(&player_palette(&base)), palette_rgba(&player_palette(&red)));
        let cell = |px: &[u8], i: usize| {
            let (x, y) = ((i % 4) * 4 + 1, (i / 4) * 4 + 1);
            px[(y * 16 + x) * 4..][..4].to_vec()
        };
        assert_eq!(cell(&b, P_SHIRT), [255, 0, 0, 255]);
        assert_eq!(cell(&b, P_CUFF), [191, 0, 0, 255]);
        assert_eq!(cell(&a, P_SKIN), cell(&b, P_SKIN));
        assert_ne!(cell(&a, P_SHIRT), cell(&b, P_SHIRT));
    }

    /// player.bbmodel'in maskesi: varsayilan gorunum dokuyu hic degistirmez,
    /// her renk yalnizca kendi bolgesini boyar
    #[test]
    fn player_mask_tints_only_its_region() {
        let m = parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/player.bbmodel")).unwrap(), "player").unwrap();
        let t = m.tint.as_ref().expect("renk maskesi");
        assert!(t.paint(&Look::local()) == t.px, "varsayilan renkler dosyadaki doku");
        // Goz kapaninca yalniz iki goz (3 satir, 2 sutun) degisir
        let shut = t.paint_closed(&Look::local());
        assert_eq!(shut.chunks(4).zip(t.px.chunks(4)).filter(|(a, b)| a != b).count(), 12);
        for r in 1..=6u8 {
            let mut look = Look::local();
            let c = [&mut look.skin, &mut look.hair, &mut look.shirt, &mut look.pants, &mut look.shoes, &mut look.eyes];
            *c.into_iter().nth(r as usize - 1).unwrap() = Color::new(0.9, 0.1, 0.6, 1.0);
            let new = t.paint(&look);
            let mut changed = 0;
            for (i, (a, b)) in t.px.chunks_exact(4).zip(new.chunks_exact(4)).enumerate() {
                assert!(a == b || t.region[i] == r, "bolge {r} disinda piksel {i} degisti");
                changed += (a != b) as usize;
            }
            assert!(changed > 0, "bolge {r} bos");
        }
    }

    /// Blockbench oyuncusu: animasyonun kullandigi gruplar yerinde
    #[test]
    fn player_model_keeps_animation_pivots() {
        let m = parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/player.bbmodel")).unwrap(), "player").unwrap();
        // hand_right artik avucun ortasi (bkz. character.rs testleri)
        for (name, pivot) in flat(&player_groups()).into_iter().filter(|(n, _)| *n != "hand_right") {
            let i = m.part(name).unwrap_or_else(|| panic!("{name} yok"));
            let at = m.anchor().transform_point3(m.parts[i].pivot);
            assert!((at - pivot).length() < 0.03, "{name}: {at:?} != {pivot:?}");
        }
        let height = m.max.y - m.min.y;
        assert!((1.8..2.0).contains(&height), "boy {height}");
        assert!(m.tris.len() < 3500, "her karede CPU'da donusturulur: {}", m.tris.len());
    }
}
