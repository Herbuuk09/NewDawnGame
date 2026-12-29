//! Esyalarin voxel bicimleri: her esya bir alan fonksiyonudur (nokta ->
//! renk). Renkler bicimi izleyen kesintisiz bantlardir, tek tek nokta yoktur.
//! Eksen: sap / dik yon +Y (-0.5..0.5), aletin agzi +X, kalinlik Z.
use crate::blocks::*;
use crate::survival::{tool_info, ToolKind};
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

pub type Rgb = [u8; 3];

/// Bir voxelin rengi
#[derive(Clone, Copy)]
pub struct Cell {
    pub color: Rgb,
    /// Alev: isikla golgelenmez, parlak cizilir
    pub glow: bool,
}

type Hit = Option<Cell>;

const WOOD: [Rgb; 5] = [[104, 68, 40], [124, 82, 48], [144, 97, 58], [164, 114, 70], [184, 132, 84]];
const DARK: [Rgb; 4] = [[46, 50, 60], [60, 66, 78], [76, 83, 97], [94, 102, 117]];
const LEATHER: [Rgb; 3] = [[62, 34, 24], [92, 52, 34], [118, 70, 44]];
const ROPE: [Rgb; 4] = [[92, 70, 46], [124, 96, 62], [154, 122, 82], [184, 152, 106]];
const PEG: [Rgb; 4] = [[74, 46, 26], [92, 58, 33], [110, 71, 41], [130, 86, 52]];
const BONE: [Rgb; 4] = [[190, 172, 140], [216, 200, 168], [236, 224, 196], [248, 240, 220]];
/// Demir, tas ve ahsap agiz (tool_info seviyesi 2, 1, 0)
const STEEL: [Rgb; 6] = [[74, 82, 96], [104, 114, 130], [136, 147, 163], [168, 179, 193], [200, 209, 219], [230, 236, 241]];
const ROCK: [Rgb; 6] = [[74, 70, 66], [96, 91, 86], [118, 112, 106], [140, 134, 127], [162, 156, 148], [188, 182, 173]];
const PALE: [Rgb; 6] = [[126, 86, 46], [150, 105, 58], [174, 126, 72], [196, 147, 88], [214, 167, 106], [232, 190, 130]];
/// Mod esyasinin kristali: rengi cizerken esyanin rengiyle carpilir
const CRYSTAL: [Rgb; 5] = [[120, 120, 128], [152, 152, 160], [186, 186, 192], [218, 218, 222], [250, 250, 252]];

/// Esyanin modeli var mi
pub fn has_model(id: u8) -> bool {
    matches!(id, TORCH | LADDER) || crate::survival::is_tool_or_item(id)
}

/// Esyanin `p` noktasindaki voxeli
pub fn shape(id: u8, p: Vec3) -> Hit {
    if let Some((kind, tier)) = tool_info(id) {
        let (head, bind): (&[Rgb; 6], &[Rgb; 4]) = match tier {
            0 => (&PALE, &PEG),
            1 => (&ROCK, &ROPE),
            _ => (&STEEL, &DARK),
        };
        return match kind {
            ToolKind::Pickaxe => pickaxe(p, head, bind),
            ToolKind::Axe => axe(p, head, bind),
            ToolKind::Shovel => shovel(p, head, bind),
            ToolKind::Hoe => hoe(p, head, bind),
        };
    }
    match id {
        TORCH => torch(p),
        LADDER => ladder(p),
        STICK => stick(p),
        COAL => coal(p),
        IRON_INGOT => ingot(p),
        SEEDS => seeds(p),
        WHEAT => wheat(p),
        RAW_BEEF => {
            const MEAT: [Rgb; 4] = [[122, 26, 32], [148, 36, 38], [174, 48, 46], [196, 64, 58]];
            const FAT: [Rgb; 3] = [[214, 170, 146], [234, 198, 172], [247, 222, 198]];
            steak(p, &MEAT, &FAT)
        }
        COOKED_BEEF => {
            const MEAT: [Rgb; 4] = [[82, 44, 24], [104, 58, 32], [128, 74, 42], [152, 92, 54]];
            const FAT: [Rgb; 3] = [[142, 88, 44], [172, 112, 58], [200, 140, 78]];
            steak(p, &MEAT, &FAT)
        }
        RAW_MUTTON => leg(p, &[[176, 66, 72], [202, 86, 88], [222, 112, 108], [238, 146, 136]], [246, 214, 200]),
        COOKED_MUTTON => leg(p, &[[112, 60, 28], [142, 80, 38], [172, 104, 52], [200, 132, 72]], [90, 46, 22]),
        _ => crystal(p),
    }
}

/// `t` (0..1) degerinin paletteki bandi
fn band(t: f32, palette: &[Rgb]) -> Hit {
    let i = (t.clamp(0.0, 0.9999) * palette.len() as f32) as usize;
    Some(Cell { color: palette[i], glow: false })
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Kosesi kirik kare kesitte merkezden uzaklik
fn chamfer(x: f32, z: f32) -> f32 {
    x.abs().max(z.abs()).max((x.abs() + z.abs()) * 0.74)
}

/// Damarlar sapin boyunca kesintisiz uzanir
fn grain(y: f32, angle: f32) -> Hit {
    let g = (angle * 2.0 + 0.8 * (y * 5.0).sin() + y * 1.5).sin() * 0.55 + (angle * 3.0 + 1.1 * (y * 4.0 + 1.0).sin()).sin() * 0.25;
    band(0.5 + 0.5 * g, &WOOD)
}

/// Sap: `lo`..`hi` arasi, altta topuz; `wrap` arasi deri sargili
fn handle(p: Vec3, lo: f32, hi: f32, wrap: Option<(f32, f32)>, cap: &[Rgb; 4]) -> Hit {
    if p.y < lo || p.y > hi {
        return None;
    }
    let (x, z) = (p.x - 0.012 * (p.y * 5.0 + 0.6).sin(), p.z);
    let r = 0.036 + 0.006 * smooth(lo + 0.16, lo, p.y);
    let (d, angle) = (chamfer(x, z), z.atan2(x));
    if p.y < lo + 0.045 {
        return if d < r + 0.008 { band(0.5 + 0.4 * (angle - 0.9).cos(), cap) } else { None };
    }
    if wrap.is_some_and(|(a, b)| p.y > a && p.y < b) {
        let k = (p.y * 17.0 + angle / TAU).rem_euclid(1.0);
        let tone = if k < 0.24 { 0.1 } else if k < 0.62 { 0.5 } else { 0.9 };
        return if d < r + 0.009 { band(tone, &LEATHER) } else { None };
    }
    if d < r { grain(p.y, angle) } else { None }
}

const GRIP: Option<(f32, f32)> = Some((-0.44, -0.20));

fn pickaxe(p: Vec3, head: &[Rgb; 6], bind: &[Rgb; 4]) -> Hit {
    let ax = p.x.abs();
    let up = (p.y - 0.37).abs();
    if ax < 0.062 && up < 0.088 && p.z.abs() < 0.066 {
        return band(if up > 0.06 { 0.9 } else if up > 0.045 { 0.1 } else { 0.55 }, bind);
    }
    let v = (p.y - 0.375 + 0.95 * p.x * p.x) / (0.068 * (1.0 - (ax / 0.41).powf(2.2)).max(0.0) + 0.006);
    let thick = (0.050 * (1.0 - (ax / 0.42).powi(2)) + 0.008) * (1.0 - 0.45 * v.abs().powi(3));
    if ax < 0.40 && v.abs() < 1.0 && p.z.abs() < thick {
        let tip = smooth(0.26, 0.40, ax);
        return band((0.50 + 0.36 * v + 0.10 * (ax * 9.0).cos()) * (1.0 - tip) + tip * 0.95, head);
    }
    handle(p, -0.5, 0.47, GRIP, bind)
}

fn axe(p: Vec3, head: &[Rgb; 6], bind: &[Rgb; 4]) -> Hit {
    let y = p.y - 0.30;
    let to_edge = 0.325 - 1.15 * y * y - p.x;
    if p.x > -0.115 && to_edge > 0.0 {
        let k = ((p.x - 0.02) / 0.30).clamp(0.0, 1.0);
        let v = (y + 0.028 * k) / (0.072 + 0.135 * k.powf(1.7));
        let thick = if p.x < 0.05 { 0.062 } else { (0.012 + 0.16 * to_edge).min(0.050) };
        if v.abs() < 1.0 && p.z.abs() < thick {
            if p.x < 0.052 {
                let groove = (p.x + 0.055).abs() < 0.012 || p.x > 0.036;
                return band(if p.x < -0.085 { 0.95 } else if groove { 0.05 } else { 0.55 }, bind);
            }
            let face = 0.36 + 0.26 * (1.0 - v.abs()) + 0.16 * v;
            return band(if to_edge < 0.034 { 0.99 } else if to_edge < 0.062 { 0.72 } else { face }, head);
        }
    }
    handle(p, -0.5, 0.42, GRIP, bind)
}

fn shovel(p: Vec3, head: &[Rgb; 6], bind: &[Rgb; 4]) -> Hit {
    let y = p.y - 0.10;
    if (0.0..0.40).contains(&y) {
        let half = 0.142 * smooth(-0.02, 0.05, y) * (1.0 - ((y - 0.16).max(0.0) / 0.245).powf(2.4)).max(0.0).sqrt();
        let inside = half - p.x.abs();
        let middle = 1.5 * p.x * p.x - 0.02 + 0.05 * smooth(0.2, 0.4, y);
        let ridge = p.x.abs() < 0.034 * (1.0 - y / 0.34);
        if inside > 0.0 && (p.z - middle).abs() < if ridge { 0.034 } else { 0.018 } {
            return band(if inside < 0.020 || y > 0.375 { 0.98 } else if ridge { 0.30 } else { 0.72 - inside * 2.6 }, head);
        }
    }
    if p.y > 0.03 && p.y < 0.15 && p.x.hypot(p.z) < 0.052 {
        return band(if (p.y - 0.045).abs() < 0.015 { 0.95 } else { 0.5 }, bind);
    }
    handle(p, -0.5, 0.16, GRIP, bind)
}

fn hoe(p: Vec3, head: &[Rgb; 6], bind: &[Rgb; 4]) -> Hit {
    let up = (p.y - 0.37).abs();
    if p.x.abs() < 0.060 && up < 0.075 && p.z.abs() < 0.062 {
        return band(if up > 0.05 { 0.9 } else if up > 0.036 { 0.1 } else { 0.55 }, bind);
    }
    // Boyundan cikan kol
    let arm = p.y - 0.385 + 0.35 * p.x * p.x;
    if (0.05..0.27).contains(&p.x) && arm.abs() < 0.030 && p.z.abs() < 0.030 {
        return band(0.55 + 9.0 * arm, head);
    }
    // Asagi inen, ucuna dogru genisleyen agiz
    let down = 0.40 - p.y;
    if (0.0..0.28).contains(&down) {
        let middle = 0.275 - 0.55 * down * down;
        let half = 0.075 + 0.075 * smooth(0.0, 0.24, down);
        if (p.x - middle).abs() < 0.021 - 0.030 * down && p.z.abs() < half {
            return band(if down > 0.245 { 0.99 } else if down > 0.215 { 0.75 } else { 0.58 - 1.3 * down + 0.8 * p.z.abs() }, head);
        }
    }
    handle(p, -0.5, 0.44, GRIP, bind)
}

fn stick(p: Vec3) -> Hit {
    // Kopmus kucuk dal
    let twig = p - vec3(0.0, 0.10, 0.0);
    if (0.0..0.15).contains(&twig.x) && chamfer(twig.y - twig.x * 0.9, twig.z) < 0.030 - 0.05 * twig.x {
        return grain(p.y, twig.z.atan2(twig.y - twig.x * 0.9));
    }
    if p.y.abs() > 0.47 {
        return None;
    }
    let (x, z) = (p.x - 0.022 * (p.y * 6.0 + 0.4).sin(), p.z - 0.012 * (p.y * 7.0).cos());
    let d = chamfer(x, z);
    if d >= 0.043 - 0.012 * p.y {
        return None;
    }
    // Kesik uclarda odunun ici gorunur
    if p.y.abs() > 0.45 { band(0.95 - d * 8.0, &PALE) } else { grain(p.y, z.atan2(x)) }
}

fn ladder(p: Vec3) -> Hit {
    let rail = vec2(p.x.abs() - 0.27, p.z);
    if p.y.abs() < 0.47 && chamfer(rail.x, rail.y) < 0.055 {
        // Uclarda kesik odun
        return if p.y.abs() > 0.445 { band(0.8, &PALE) } else { grain(p.y + p.x.signum(), rail.y.atan2(rail.x)) };
    }
    let y = (p.y + 0.5).rem_euclid(0.25) - 0.125;
    if p.x.abs() < 0.27 && p.y.abs() < 0.47 && chamfer(y, p.z) < 0.034 {
        return band(0.55 + 6.0 * y, &PALE);
    }
    None
}

fn torch(p: Vec3) -> Hit {
    const CLOTH: [Rgb; 4] = [[38, 30, 28], [66, 50, 42], [104, 80, 62], [140, 112, 86]];
    const FIRE: [Rgb; 5] = [[255, 246, 196], [255, 222, 118], [255, 184, 62], [250, 134, 34], [226, 84, 24]];
    let angle = p.z.atan2(p.x);
    if p.y > 0.05 && p.y < 0.24 && p.x.hypot(p.z) < 0.072 + 0.010 * ((p.y - 0.05) * 16.5).sin().abs() {
        let k = (p.y * 13.0 + angle / TAU).rem_euclid(1.0);
        return band(if k < 0.25 { 0.1 } else if k < 0.7 { 0.6 } else { 0.9 }, &CLOTH);
    }
    if p.y >= 0.20 {
        let h = (p.y - 0.20) / 0.30;
        let (x, z) = (p.x - 0.03 * (h * 4.0).sin() * h, p.z - 0.02 * (h * 5.0).cos() * h);
        let lick = 0.5 + 0.5 * (z.atan2(x) * 3.0 + h * 5.0).sin();
        let top = 0.62 + 0.38 * lick;
        if h < top && x.hypot(z) < 0.115 * (0.55 + 0.45 * smooth(0.0, 0.22, h)) * (1.0 - (h / top).powf(1.7)) {
            return band(h / top * 0.95 + 0.12 * lick - 0.05, &FIRE).map(|c| Cell { glow: true, ..c });
        }
    }
    handle(p, -0.5, 0.10, None, &DARK)
}

fn steak(p: Vec3, meat: &[Rgb; 4], fat: &[Rgb; 3]) -> Hit {
    const MARROW: [Rgb; 3] = [[176, 92, 78], [226, 208, 178], [246, 236, 214]];
    let a = p.y.atan2(p.x);
    let inside = 0.36 + 0.055 * (a - 0.6).cos() + 0.035 * (2.0 * a + 0.8).sin() + 0.018 * (3.0 * a).cos() - p.x.hypot(p.y);
    let half = 0.088 * (1.0 - (1.0 - (inside / 0.07).clamp(0.0, 1.0)).powi(2)).sqrt();
    if inside <= 0.0 || p.z.abs() > half {
        return None;
    }
    if inside < 0.046 + 0.022 * (a * 2.0 + 1.0).sin() {
        return band(0.35 + inside * 9.0, fat);
    }
    let bone = (p.x + 0.10).hypot(p.y - 0.09);
    if bone < 0.088 {
        return band(if bone < 0.036 { 0.1 } else if bone < 0.056 { 0.5 } else { 0.95 }, &MARROW);
    }
    let vein = 7.0 * (p.y + 0.10 * (p.x * 9.0).sin() + p.x * 0.55);
    if (vein + 0.25).rem_euclid(1.0) < 0.17 && p.x > -0.04 {
        return band(0.4, fat);
    }
    band(0.45 + 0.36 * (vein * PI + 0.6).sin() + inside * 0.5, meat)
}

/// But: altta kemik, ustte et; `stripe` eti saran yag ya da kizarma cizgisi
fn leg(p: Vec3, meat: &[Rgb; 4], stripe: Rgb) -> Hit {
    let y = p.y - 0.13;
    let r = p.x.hypot(p.z);
    // Asagi dogru incelen govde
    let half = 0.245 * (1.0 - (y / 0.33).powi(2)).max(0.0).sqrt() * (0.80 + 0.55 * (y + 0.12)).min(1.0);
    if y.abs() < 0.33 && r < half {
        let turn = (p.z.atan2(p.x) + y * 4.0).sin();
        if (y + 0.05 * turn - 0.02).rem_euclid(0.19) < 0.030 {
            return Some(Cell { color: stripe, glow: false });
        }
        return band(0.48 + 0.85 * y + 0.18 * turn, meat);
    }
    let knob = |x: f32| (p - vec3(x, -0.44, 0.0)).length() < 0.052;
    if knob(0.034) || knob(-0.034) {
        return band(0.55 + 3.0 * (p.y + 0.44), &BONE);
    }
    if (-0.44..-0.05).contains(&p.y) && r < 0.036 { band(0.75 + 6.0 * p.x, &BONE) } else { None }
}

fn ingot(p: Vec3) -> Hit {
    let k = (p.y + 0.13) / 0.26;
    if !(0.0..1.0).contains(&k) {
        return None;
    }
    let (ex, ez) = (0.43 - 0.10 * k - p.x.abs(), 0.215 - 0.075 * k - p.z.abs());
    if ex < 0.0 || ez < 0.0 || ex + ez < 0.022 {
        return None;
    }
    // Ustteki cukur
    let (tx, tz) = (0.33 - p.x.abs(), 0.14 - p.z.abs());
    if k > 0.90 && tx > 0.055 && tz > 0.045 {
        return None;
    }
    if k > 0.80 && tx > 0.045 && tz > 0.035 {
        return band(0.55 + 0.28 * ((p.x + p.z * 0.9) * 7.5).sin(), &STEEL);
    }
    band(if k > 0.90 { 0.97 } else { 0.16 + 0.55 * k + 0.10 * (p.x * 6.0 + 1.0).sin() }, &STEEL)
}

/// Duz yuzlu tas: her yuzu tek renk. Donen: yuzun numarasi
fn facets(p: Vec3, count: usize, size: f32) -> Option<usize> {
    let mut best = (f32::MAX, 0);
    for i in 0..count {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
        let (s, c) = (i as f32 * 2.39996 + 0.5).sin_cos();
        let flat = (1.0 - y * y).sqrt();
        let inside = size + 0.045 * (i as f32 * 2.7).sin() - p.dot(vec3(flat * c, y, flat * s));
        if inside < 0.0 {
            return None;
        }
        if inside < best.0 {
            best = (inside, i);
        }
    }
    Some(best.1)
}

fn coal(p: Vec3) -> Hit {
    const COALS: [Rgb; 5] = [[34, 36, 45], [44, 47, 58], [56, 60, 74], [72, 77, 94], [96, 103, 124]];
    let face = facets(p * vec3(0.88, 1.12, 1.0), 19, 0.335)?;
    band([0.10, 0.45, 0.28, 0.80, 0.55, 0.20, 0.65][face % 7], &COALS)
}

fn crystal(p: Vec3) -> Hit {
    let face = facets(p * vec3(1.45, 0.80, 1.45), 14, 0.34)?;
    band([0.25, 0.70, 0.45, 0.95, 0.10, 0.60][face % 6], &CRYSTAL)
}

/// Bir avuc tohum: her tane tek parca, ustu acik alti koyu
fn seeds(p: Vec3) -> Hit {
    const HUSK: [Rgb; 4] = [[104, 116, 44], [136, 148, 60], [168, 180, 80], [200, 208, 112]];
    const GRAINS: [(f32, f32, f32, f32); 9] = [
        (-0.24, -0.20, 0.03, 0.5),
        (0.02, -0.23, 0.09, -0.6),
        (0.26, -0.17, -0.02, 1.1),
        (-0.12, -0.02, -0.07, -1.0),
        (0.14, -0.01, 0.06, 0.4),
        (-0.29, 0.10, 0.02, 0.9),
        (0.03, 0.17, -0.02, -0.3),
        (0.29, 0.13, 0.03, -0.9),
        (-0.12, 0.31, 0.03, 0.6),
    ];
    GRAINS.iter().find_map(|&(x, y, z, turn)| {
        let q = p - vec3(x, y, z);
        let (s, c) = turn.sin_cos();
        let (u, v) = (q.x * c + q.y * s, q.y * c - q.x * s);
        // Bir ucu sivri
        let half = 0.068 * (1.0 - 2.2 * v.max(0.0));
        if (v / 0.115).powi(2) + (u / half).powi(2) + (q.z / half).powi(2) >= 1.0 {
            return None;
        }
        band(if u.abs() < 0.013 && q.z.abs() > 0.02 { 0.05 } else { 0.62 + 3.2 * v }, &HUSK)
    })
}

fn wheat(p: Vec3) -> Hit {
    const STEM: [Rgb; 4] = [[120, 92, 34], [158, 124, 46], [192, 156, 62], [218, 184, 84]];
    const EAR: [Rgb; 4] = [[166, 112, 32], [200, 144, 44], [228, 178, 66], [246, 210, 104]];
    const STRING: [Rgb; 2] = [[112, 58, 34], [150, 84, 48]];
    let h = p.y + 0.10;
    if h.abs() < 0.040 && (p.x * p.x + p.z * p.z * 1.4).sqrt() < 0.102 {
        return band(if ((h + 0.04) * 25.0 + p.x * 1.5).rem_euclid(1.0) < 0.4 { 0.2 } else { 0.8 }, &STRING);
    }
    // En yakin sap ya da basak kazanir
    let (mut out, mut near) = (None, f32::MAX);
    for i in 0..11 {
        let n = i as f32;
        let t = n / 5.0 - 1.0;
        let top = 0.46 - 0.10 * t * t + 0.03 * (n * 1.9).cos();
        let spread = t * if h > 0.0 { 0.055 + 0.42 * h + 0.35 * h * h } else { 0.055 - 0.30 * h };
        let (x, z) = (p.x - spread, p.z - (n * 2.4).sin() * (0.035 + 0.10 * h.abs()));
        let d = x.hypot(z);
        if p.y > -0.49 && p.y < top - 0.16 && d < 0.017 && d < near {
            near = d;
            out = band(0.35 + 0.25 * (i % 3) as f32, &STEM);
        }
        let e = (p.y - top + 0.24) / 0.24;
        if (0.0..1.0).contains(&e) {
            let row = (e * 6.0 + if x > 0.0 { 0.5 } else { 0.0 }).fract();
            let wide = 0.041 * (e * 5.0).min(1.0) * (1.0 - e.powi(4)) * (1.04 - 0.24 * row);
            if d < wide && d - 0.02 < near {
                near = d - 0.02;
                out = band(0.90 - 0.62 * row, &EAR);
            }
        }
    }
    out
}
