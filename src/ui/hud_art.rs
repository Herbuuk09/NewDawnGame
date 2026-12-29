//! Gostergenin cizimleri: hizli erisim yuvasi, secili yuva ve ust simgeler
//! (dunya, gunun dort evresi). Hepsi ekran boyuna gore tek dokuya hazirlanir:
//! kenarlar yumusak kalir ve gosterge tek cizim cagrisinda cizilir.
use macroquad::prelude::*;
use std::cell::RefCell;

/// Simge seridi: dunya, safak, gunduz, alacakaranlik, gece (32x32)
const ICONS: &[u8] = include_bytes!("../../assets/ui/hud_icons.png");
const ICON_SRC: usize = 32;

#[derive(Clone, Copy)]
pub enum Art {
    Slot,
    SelectedSlot,
    World,
    /// Gunun evresi (daytime::phase)
    Sky(usize),
}

const PIECES: usize = 7;

struct Sheet {
    /// (yuva, simge) boyu
    sizes: (usize, usize),
    cell: usize,
    pad: usize,
    texture: Texture2D,
}

thread_local! {
    static SHEET: RefCell<Option<Sheet>> = const { RefCell::new(None) };
}

/// Yuvarlak koseli karenin kenarina uzaklik (icerisi eksi)
fn box_distance(x: f32, y: f32, size: f32, radius: f32) -> f32 {
    let h = size / 2.0;
    let q = vec2((x - h).abs(), (y - h).abs()) - Vec2::splat(h - radius);
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius
}

/// `over`, `under`in ustune (duz alfa)
fn blend(under: Vec4, over: Vec4) -> Vec4 {
    let a = over.w + under.w * (1.0 - over.w);
    if a <= 0.0 {
        return Vec4::ZERO;
    }
    ((over.truncate() * over.w + under.truncate() * under.w * (1.0 - over.w)) / a).extend(a)
}

/// Kutunun disina dusen yumusak golge
fn shadow(d: f32, strength: f32, reach: f32) -> Vec4 {
    vec4(0.0, 0.0, 0.0, strength * (-(d.max(0.0) / reach).powi(2)).exp())
}

/// Yuvanin (x, y) pikseli; `size` yuvanin boyu
fn slot_pixel(x: f32, y: f32, size: f32, selected: bool) -> Vec4 {
    let k = size / 72.0;
    let d = box_distance(x, y, size, 18.0 * k);
    let inside = (0.5 - d).clamp(0.0, 1.0);
    let line = if selected { 3.0 } else { 1.8 } * k.max(0.7);
    let edge = inside * (0.5 + d + line).clamp(0.0, 1.0);
    let rim = if selected { vec4(1.0, 1.0, 1.0, 1.0) } else { vec4(0.59, 0.60, 0.62, 0.47) };
    let out = shadow(box_distance(x, y - 3.0 * k, size, 18.0 * k), 0.26, 6.0 * k);
    let fill = vec4(0.133, 0.137, 0.149, 0.62);
    let glass = blend(fill, rim.truncate().extend(rim.w * if inside > 0.0 { edge / inside } else { 0.0 }));
    // Golge yalnizca disarida: yuvanin ici seffaf kalir
    let a = out.w * (1.0 - inside);
    blend(vec4(0.0, 0.0, 0.0, a), glass.truncate().extend(glass.w * inside))
}

/// Simgenin (x, y) pikseli: kaynak pikseller 4x4 ornekle kucultulup buyutulur
fn icon_pixel(strip: &Image, index: usize, x: usize, y: usize, size: usize, pad: usize) -> Vec4 {
    const N: usize = 4;
    let (mut rgb, mut a) = (Vec3::ZERO, 0.0);
    for s in 0..N * N {
        let at = |v: usize, sub: usize| (v as f32 - pad as f32 + (sub as f32 + 0.5) / N as f32) * ICON_SRC as f32 / size as f32;
        let (u, v) = (at(x, s % N), at(y, s / N));
        if u < 0.0 || v < 0.0 || u >= ICON_SRC as f32 || v >= ICON_SRC as f32 {
            continue;
        }
        let c = strip.get_pixel((index * ICON_SRC) as u32 + u as u32, v as u32);
        rgb += vec3(c.r, c.g, c.b) * c.a;
        a += c.a;
    }
    let color = if a > 0.0 { (rgb / a).extend(a / (N * N) as f32) } else { Vec4::ZERO };
    let (px, py) = (x as f32 - pad as f32 + 0.5, y as f32 - pad as f32 + 0.5);
    let k = size as f32 / 64.0;
    blend(shadow(box_distance(px, py - 2.0 * k, size as f32, 9.0 * k), 0.22, 4.0 * k), color)
}

fn paint(slot: usize, icon: usize) -> (Image, usize, usize) {
    let pad = (slot / 5).max(4);
    let cell = slot.max(icon) + pad * 2;
    let strip = Image::from_file_with_format(ICONS, Some(ImageFormat::Png)).unwrap_or_else(|_| Image::gen_image_color(160, 32, BLANK));
    let mut img = Image::gen_image_color((cell * PIECES) as u16, cell as u16, BLANK);
    for y in 0..cell {
        for x in 0..cell {
            for piece in 0..PIECES {
                let c = match piece {
                    0 | 1 => slot_pixel(x as f32 - pad as f32 + 0.5, y as f32 - pad as f32 + 0.5, slot as f32, piece == 1),
                    _ => icon_pixel(&strip, piece - 2, x, y, icon, pad),
                };
                img.set_pixel((piece * cell + x) as u32, y as u32, Color::new(c.x, c.y, c.z, c.w));
            }
        }
    }
    (img, cell, pad)
}

/// Parcalari cizer: (parca, sol ust kose). `slot` ve `icon`: ekrandaki boylar
pub fn draw(slot: f32, icon: f32, pieces: impl Iterator<Item = (Art, f32, f32)>) {
    let sizes = (slot as usize, icon as usize);
    SHEET.with(|cell| {
        let mut sheet = cell.borrow_mut();
        if sheet.as_ref().is_none_or(|s| s.sizes != sizes) {
            let (img, cell, pad) = paint(sizes.0, sizes.1);
            let texture = Texture2D::from_image(&img);
            texture.set_filter(FilterMode::Nearest);
            *sheet = Some(Sheet { sizes, cell, pad, texture });
        }
        let Some(s) = sheet.as_ref() else { return };
        for (art, x, y) in pieces {
            let index = match art {
                Art::Slot => 0,
                Art::SelectedSlot => 1,
                Art::World => 2,
                Art::Sky(phase) => 3 + phase.min(3),
            };
            let (c, p) = (s.cell as f32, s.pad as f32);
            let source = Some(Rect::new(index as f32 * c, 0.0, c, c));
            draw_texture_ex(&s.texture, x.round() - p, y.round() - p, WHITE, DrawTextureParams { source, ..Default::default() });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_is_see_through_and_selected_rim_is_white() {
        for size in [41.0, 58.0, 72.0, 115.0] {
            let c = slot_pixel(size / 2.0, size / 2.0, size, false);
            assert!((c.w - 0.62).abs() < 1e-3 && c.x < 0.2, "{size}: {c}");
            assert!(slot_pixel(0.5, 0.5, size, false).w < 0.3, "kose bos");
            let rim = slot_pixel(size / 2.0, 1.5, size, true);
            assert!(rim.x > 0.95 && rim.w > 0.95, "{size}: {rim}");
        }
    }

    #[test]
    fn every_icon_is_painted_with_cut_corners() {
        let (img, cell, pad) = paint(58, 51);
        for piece in 2..PIECES {
            let at = |x: usize, y: usize| img.get_pixel((piece * cell + pad + x) as u32, (pad + y) as u32);
            assert!(at(25, 25).a > 0.99, "{piece}");
            assert!(at(0, 0).a < 0.4, "{piece}");
        }
    }
}
