//! Esya / blok simgeleri ve sesli sohbet isaretleri (HUD ve envanter ortak).
use crate::survival::Stack;
use crate::theme;
use crate::world::face_color;
use crate::{
    BED, CHEST, COAL, COAL_BLOCK, COAL_ORE, COBBLESTONE, COOKED_BEEF, CRAFTING_TABLE, DOOR, FURNACE, GLASS, IRON_ORE, RAW_BEEF,
    TORCH, WOODEN_AXE, WOODEN_PICKAXE, WOODEN_SHOVEL,
};
use crate::render::BlockAtlas;
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

/// Mikrofon simgesi (`s` x `s` kutu): kapsul, tutucu yay ve ayak
pub fn draw_mic_icon(x: f32, y: f32, s: f32, color: Color) {
    let cx = x + s / 2.0;
    let (w, h) = (s * 0.36, s * 0.52);
    let top = y + s * 0.06;
    let outline = theme::MAROON;
    // Kapsul (yuvarlak uclu dikdortgen) ve golgesi
    for (grow, c) in [(1.5, outline), (0.0, color)] {
        draw_circle(cx, top + w / 2.0, w / 2.0 + grow, c);
        draw_circle(cx, top + h - w / 2.0, w / 2.0 + grow, c);
        draw_rectangle(cx - w / 2.0 - grow, top + w / 2.0, w + grow * 2.0, h - w, c);
    }
    // Tutucu yay: U bicimi
    let arc_y = top + h * 0.55;
    let arc_w = s * 0.62;
    let t = (s * 0.08).max(1.5);
    draw_line(cx - arc_w / 2.0, arc_y, cx - arc_w / 2.0, arc_y + s * 0.12, t, color);
    draw_line(cx + arc_w / 2.0, arc_y, cx + arc_w / 2.0, arc_y + s * 0.12, t, color);
    draw_line(cx - arc_w / 2.0, arc_y + s * 0.12, cx - w / 2.0, top + h + s * 0.1, t, color);
    draw_line(cx + arc_w / 2.0, arc_y + s * 0.12, cx + w / 2.0, top + h + s * 0.1, t, color);
    draw_line(cx - w / 2.0, top + h + s * 0.1, cx + w / 2.0, top + h + s * 0.1, t, color);
    // Ayak
    draw_line(cx, top + h + s * 0.1, cx, y + s * 0.9, t, color);
    draw_line(cx - s * 0.2, y + s * 0.92, cx + s * 0.2, y + s * 0.92, t, color);
}

/// Konusma isareti (`s` boyunda): hoparlor ve ses dalgalari
pub fn draw_speaking_icon(x: f32, y: f32, s: f32, color: Color) {
    let cy = y + s / 2.0;
    draw_rectangle(x, cy - s * 0.15, s * 0.2, s * 0.3, color);
    draw_triangle(
        vec2(x + s * 0.15, cy),
        vec2(x + s * 0.45, cy - s * 0.38),
        vec2(x + s * 0.45, cy + s * 0.38),
        color,
    );
    let t = (s * 0.08).max(1.5);
    for (i, r) in [0.22f32, 0.38].iter().enumerate() {
        let r = s * r;
        let ox = x + s * 0.5;
        // Yay yerine iki kisa cizgi: kucuk boyda yeterli
        let a = 0.75 - i as f32 * 0.1;
        draw_line(ox + r * 0.4, cy - r * a, ox + r * 0.75, cy, t, color);
        draw_line(ox + r * 0.75, cy, ox + r * 0.4, cy + r * a, t, color);
    }
}

thread_local! {
    /// Mod simgeleri: ilk gerektiginde dosyadan yuklenir
    static MOD_ICONS: std::cell::RefCell<std::collections::HashMap<u8, Option<Texture2D>>> =
        Default::default();
}

/// Modlar yeniden yuklenince: simgeler yeni dokulardan tekrar okunsun
pub fn clear_mod_icons() {
    MOD_ICONS.with(|cache| cache.borrow_mut().clear());
}

/// Mod blogu / esyasinin simge dokusu (blok: ON yuzu, acinimdan kesilir;
/// esya: kendi dokusu)
fn mod_icon(id: u8) -> Option<Texture2D> {
    use crate::resource_packs::{mod_block_face, NetFace};
    MOD_ICONS.with(|cache| {
        cache
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| {
                let image = match crate::mods::block_def(id) {
                    Some(b) => mod_block_face(b, NetFace::Front).or_else(|| mod_block_face(b, NetFace::Up))?,
                    None => {
                        let path = crate::mods::item_def(id).and_then(|i| i.texture.clone())?;
                        let bytes = std::fs::read(path).ok()?;
                        Image::from_file_with_format(&bytes, None).ok()?
                    }
                };
                let t = Texture2D::from_image(&image);
                t.set_filter(FilterMode::Nearest);
                Some(t)
            })
            .clone()
    })
}

/// Resource pack'teki simge dosyasinin adi (items/<ad>.png): oyunun
/// bloklari icin blok adi, esyalar icin "coal" / "wooden_pickaxe", mod
/// blok / esyalari icin "<modid>__<ad>".
pub fn item_icon_name(id: u8) -> Option<String> {
    match id {
        COAL => return Some("coal".into()),
        WOODEN_PICKAXE => return Some("wooden_pickaxe".into()),
        WOODEN_AXE => return Some("wooden_axe".into()),
        WOODEN_SHOVEL => return Some("wooden_shovel".into()),
        RAW_BEEF => return Some("raw_meat".into()),
        COOKED_BEEF => return Some("cooked_meat".into()),
        // Diger oyun esyalari: VANILLA_NAMES'teki adlari (iron_ingot, stone_axe...)
        _ if (100..=crate::protocol::ITEM_LAST).contains(&id) => {
            return crate::mods::VANILLA_NAMES.iter().find(|(_, v)| *v == id).map(|(n, _)| n.to_string());
        }
        _ => {}
    }
    let vanilla = crate::resource_packs::block_key(id);
    if !vanilla.is_empty() {
        return Some(vanilla.into());
    }
    crate::mods::block_def(id)
        .map(|b| b.key.as_str())
        .or_else(|| crate::mods::item_def(id).map(|i| i.key.as_str()))
        .map(|k| k.replace(':', "__").to_ascii_lowercase())
}

/// Esya / blok simgesi. Paket items/<ad>.png veriyorsa o cizilir, mod
/// esyasinin kendi dokusu; yoksa voxel modelin resmi ya da kodla cizilen simge.
pub fn draw_item_icon(id: u8, x: f32, y: f32, size: f32, alpha: f32) {
    let tint = Color::new(1.0, 1.0, 1.0, alpha);
    if let Some(p) = item_icon_name(id).and_then(|n| theme::skin_item(&n)) {
        theme::draw_part(&p, x, y, size, size, tint);
        return;
    }
    let is_mod = crate::mods::is_mod_block(id) || crate::mods::is_mod_item(id);
    match is_mod.then(|| mod_icon(id)).flatten() {
        Some(t) => draw_texture_ex(&t, x, y, tint, DrawTextureParams { dest_size: Some(vec2(size, size)), ..Default::default() }),
        None => super::pixel_art::item(id, x, y, size, tint),
    }
}

/// Kodla cizilen simge, 8x8 izgarada: (x, y, w, h, renk), alttan uste
pub(super) fn glyph_cells(id: u8) -> Vec<(f32, f32, f32, f32, Color)> {
    let mut cells = Vec::new();
    let mut cell = |x: f32, y: f32, w: f32, h: f32, c: Color| cells.push((x, y, w, h, c));
    match id {
        DOOR => {
            let wood = Color::new(0.62, 0.44, 0.22, 1.0);
            let dark = Color::new(0.40, 0.27, 0.12, 1.0);
            cell(2.0, 0.0, 4.0, 8.0, wood);
            cell(2.0, 0.0, 4.0, 0.5, dark);
            cell(2.0, 3.7, 4.0, 0.5, dark);
            cell(2.5, 1.0, 3.0, 2.0, Color::new(0.75, 0.88, 0.95, 1.0));
            cell(4.7, 4.6, 0.6, 0.6, Color::new(0.20, 0.20, 0.22, 1.0));
        }
        _ => {
            cell(0.0, 0.0, 8.0, 8.0, face_color(id, 1, 1.0, 1.0));
            match id {
                COAL_ORE => {
                    let c = Color::new(0.08, 0.08, 0.09, 1.0);
                    for (cx, cy) in [(1.0, 1.0), (5.0, 2.0), (2.0, 5.0), (6.0, 6.0)] {
                        cell(cx, cy, 1.5, 1.5, c);
                    }
                }
                COAL_BLOCK => {
                    let c = Color::new(0.24, 0.24, 0.26, 1.0);
                    cell(2.0, 2.0, 1.0, 1.0, c);
                    cell(5.0, 4.0, 1.0, 1.0, c);
                }
                BED => {
                    // Yastik ve ahsap ayaklar
                    cell(1.0, 1.0, 6.0, 2.0, Color::new(0.94, 0.93, 0.90, 1.0));
                    cell(0.0, 6.0, 8.0, 2.0, Color::new(0.55, 0.38, 0.18, 1.0));
                }
                COBBLESTONE => {
                    let c = Color::new(0.32, 0.32, 0.34, 1.0);
                    for (cx, cy) in [(0.5, 1.0), (3.0, 0.5), (5.5, 2.0), (1.5, 4.0), (4.0, 3.5), (6.0, 5.5), (2.5, 6.0)] {
                        cell(cx, cy, 1.5, 1.0, c);
                    }
                }
                IRON_ORE => {
                    let c = Color::new(0.85, 0.66, 0.50, 1.0);
                    for (cx, cy) in [(1.0, 1.0), (5.0, 2.0), (2.0, 5.0), (6.0, 6.0)] {
                        cell(cx, cy, 1.5, 1.5, c);
                    }
                }
                CRAFTING_TABLE => {
                    let c = Color::new(0.36, 0.24, 0.10, 1.0);
                    cell(0.0, 0.0, 8.0, 0.6, c);
                    cell(2.6, 0.0, 0.5, 8.0, c);
                    cell(5.2, 0.0, 0.5, 8.0, c);
                    cell(0.0, 2.6, 8.0, 0.5, c);
                }
                CHEST => {
                    let c = Color::new(0.40, 0.26, 0.10, 1.0);
                    cell(0.0, 3.0, 8.0, 0.6, c);
                    cell(3.4, 2.4, 1.2, 2.0, Color::new(0.80, 0.78, 0.72, 1.0));
                }
                GLASS => {
                    let c = Color::new(0.92, 0.97, 1.0, 1.0);
                    cell(0.0, 0.0, 8.0, 0.6, c);
                    cell(0.0, 7.4, 8.0, 0.6, c);
                    cell(0.0, 0.0, 0.6, 8.0, c);
                    cell(7.4, 0.0, 0.6, 8.0, c);
                    cell(2.0, 2.0, 1.0, 1.0, WHITE);
                }
                FURNACE => {
                    cell(2.0, 4.0, 4.0, 3.0, Color::new(0.08, 0.07, 0.07, 1.0));
                    cell(2.5, 5.5, 3.0, 1.0, Color::new(0.95, 0.50, 0.12, 1.0));
                    cell(2.0, 1.5, 4.0, 0.6, Color::new(0.25, 0.25, 0.27, 1.0));
                }
                _ => {}
            }
            // Ust yuz golgesi: blok gibi gorunsun
            cell(0.0, 5.0, 8.0, 3.0, Color::new(0.0, 0.0, 0.0, 0.22));
        }
    }
    cells
}

/// Asinmis aletin dayaniklilik cubugu (yesilden kirmiziya)
pub fn draw_durability(s: Stack, x: f32, y: f32, w: f32, h: f32) {
    if let Some(left) = s.durability_left() {
        draw_rectangle(x, y, w, h, Color::new(0.0, 0.0, 0.0, 0.85));
        let c = Color::new((1.0 - left) * 1.6, left * 1.2, 0.1, 1.0);
        draw_rectangle(x, y, (w * left).max(1.0), h * 0.6, c);
    }
}

/// Kup olarak gorunen blok mu (kapi, yatak ve bitkiler duz simgedir)
pub fn is_cube_icon(id: u8) -> bool {
    use crate::blocks::{SHORT_GRASS, TALL_GRASS};
    let flat = matches!(id, DOOR | BED | TORCH | SHORT_GRASS | TALL_GRASS) || crate::survival::is_tool_or_item(id);
    !flat && crate::render::atlas_slot((id, 0)).is_some()
}

/// Blok simgeleri: ust ve iki yan yuzu gorunen kupler, hepsi tek cizimde.
/// (blok, kutu, saydamlik)
pub fn draw_cube_icons(atlas: &BlockAtlas, blocks: impl Iterator<Item = (u8, Rect, f32)>) {
    let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: Some(atlas.texture.clone()) };
    for (id, b, alpha) in blocks {
        let at = |u: f32, v: f32| vec3(b.x + b.w * u, b.y + b.h * v, 0.0);
        // Yuz, isik, koseler: sol ust, sag ust, sag alt, sol alt
        let faces = [
            (0, 1.0, [at(0.5, 0.02), at(0.96, 0.25), at(0.5, 0.48), at(0.04, 0.25)]),
            (4, 0.8, [at(0.04, 0.25), at(0.5, 0.48), at(0.5, 0.98), at(0.04, 0.75)]),
            (2, 0.6, [at(0.5, 0.48), at(0.96, 0.25), at(0.96, 0.75), at(0.5, 0.98)]),
        ];
        for (face, light, corners) in faces {
            let r = atlas.face_rect((id, face));
            let uv = [(r.x, r.y), (r.x + r.w, r.y), (r.x + r.w, r.y + r.h), (r.x, r.y + r.h)];
            let base = mesh.vertices.len() as u16;
            for (p, (u, v)) in corners.into_iter().zip(uv) {
                mesh.vertices.push(Vertex::new2(p, vec2(u, v), Color::new(light, light, light, alpha)));
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }
    if !mesh.indices.is_empty() {
        draw_mesh(&mesh);
    }
}
