//! Esya / blok simgeleri, kalp ve kucuk dunya simgesi (HUD ve envanter ortak).
use crate::survival::Stack;
use crate::theme;
use crate::world::face_color;
use crate::{
    BED, CHEST, COAL, COAL_BLOCK, COAL_ORE, COBBLESTONE, COOKED_BEEF, COOKED_MUTTON, CRAFTING_TABLE, DOOR, FURNACE, GLASS, IRON_INGOT,
    IRON_ORE, RAW_BEEF, RAW_MUTTON, SEEDS, STICK, TORCH, WHEAT, WOODEN_AXE, WOODEN_PICKAXE, WOODEN_SHOVEL,
};
use crate::render::BlockAtlas;
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

/// Kucuk piksel dunya simgesi
pub fn draw_globe_icon(x: f32, y: f32, s: f32) {
    let c = vec2(x + s / 2.0, y + s / 2.0);
    let r = s / 2.0;
    draw_circle(c.x, c.y, r + 1.5, theme::MAROON);
    draw_circle(c.x, c.y, r, Color::new(0.20, 0.50, 0.90, 1.0));
    let land = Color::new(0.30, 0.68, 0.30, 1.0);
    draw_rectangle(c.x - r * 0.55, c.y - r * 0.55, r * 0.55, r * 0.45, land);
    draw_rectangle(c.x - r * 0.75, c.y - r * 0.15, r * 0.6, r * 0.55, land);
    draw_rectangle(c.x + r * 0.15, c.y - r * 0.05, r * 0.5, r * 0.65, land);
    draw_rectangle(c.x + r * 0.05, c.y - r * 0.7, r * 0.35, r * 0.25, land);
    // Parlama
    draw_circle(
        c.x - r * 0.35,
        c.y - r * 0.4,
        r * 0.18,
        Color::new(1.0, 1.0, 1.0, 0.35),
    );
}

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

/// Simgenin kutu kenarina biraktigi pay (boyun orani)
pub const GLYPH_PAD: f32 = 0.18;

/// Esya / blok simgesi (sayi olmadan). Paket items/<ad>.png veriyorsa o
/// cizilir; yoksa (ya da mod esyasinin dokusu yoksa) kodla cizilen glif.
pub fn draw_item_glyph(id: u8, x: f32, y: f32, size: f32) {
    let pad = size * GLYPH_PAD;
    let (bx, by, bs) = (x + pad, y + pad, size - pad * 2.0);
    if let Some(p) = item_icon_name(id).and_then(|n| theme::skin_item(&n)) {
        theme::draw_part(&p, bx, by, bs, bs, WHITE);
        return;
    }
    let px = bs / 8.0; // simge 8x8 "piksel" izgarasi
    let cell = |cx: f32, cy: f32, w: f32, h: f32, c: Color| {
        draw_rectangle(bx + cx * px, by + cy * px, w * px, h * px, c);
    };
    let is_mod_block = crate::mods::is_mod_block(id);
    if is_mod_block || crate::mods::is_mod_item(id) {
        match mod_icon(id) {
            Some(t) => draw_texture_ex(
                &t,
                bx,
                by,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(bs, bs)),
                    ..Default::default()
                },
            ),
            None if is_mod_block => draw_rectangle(bx, by, bs, bs, face_color(id, 1, 1.0, 1.0)),
            None => {
                // Dokusuz mod esyasi: renkli kristal
                let c = face_color(id, 1, 1.0, 1.0);
                let light = face_color(id, 1, 1.35, 1.0);
                cell(3.0, 0.0, 2.0, 8.0, c);
                cell(1.0, 2.0, 6.0, 4.0, c);
                cell(2.0, 1.0, 4.0, 6.0, c);
                cell(3.0, 1.0, 1.0, 2.0, light);
            }
        }
        if is_mod_block {
            draw_rectangle(bx, by + bs * 0.65, bs, bs * 0.35, Color::new(0.0, 0.0, 0.0, 0.22));
        }
        return;
    }
    match id {
        COAL => {
            let dark = Color::new(0.10, 0.10, 0.11, 1.0);
            let mid = Color::new(0.22, 0.22, 0.24, 1.0);
            cell(2.0, 1.0, 4.0, 6.0, dark);
            cell(1.0, 2.0, 6.0, 4.0, dark);
            cell(2.0, 2.0, 2.0, 1.0, mid);
            cell(5.0, 4.0, 1.0, 1.0, mid);
            cell(3.0, 5.0, 1.0, 1.0, mid);
        }
        _ if crate::survival::is_tool(id) => {
            let stick = Color::new(0.45, 0.30, 0.14, 1.0);
            let (head, edge) = tool_head_colors(id);
            // Sap: sol alttan sag uste capraz
            for i in 0..6 {
                cell(1.0 + i as f32, 6.0 - i as f32, 1.0, 1.0, stick);
            }
            match crate::survival::tool_info(id).map(|(k, _)| k) {
                Some(crate::survival::ToolKind::Pickaxe) => {
                    // Bas: ustte yay
                    cell(2.0, 0.0, 5.0, 1.0, head);
                    cell(6.0, 1.0, 2.0, 1.0, head);
                    cell(7.0, 2.0, 1.0, 3.0, head);
                    cell(1.0, 1.0, 1.0, 1.0, edge);
                    cell(7.0, 5.0, 1.0, 1.0, edge);
                }
                Some(crate::survival::ToolKind::Axe) => {
                    // Bas: sapin ust ucunda yana acilan genis agiz
                    cell(4.0, 0.0, 3.0, 3.0, head);
                    cell(5.0, 3.0, 2.0, 1.0, head);
                    cell(7.0, 0.0, 1.0, 3.0, edge);
                }
                Some(crate::survival::ToolKind::Hoe) => {
                    // Capa: sapin ucundan geriye uzanan ince agiz
                    cell(3.0, 0.0, 4.0, 1.0, head);
                    cell(6.0, 1.0, 1.0, 1.0, head);
                    cell(2.0, 0.0, 1.0, 2.0, edge);
                }
                _ => {
                    // Kurek: sapin ucunda yassi agiz
                    cell(5.0, 0.0, 3.0, 3.0, head);
                    cell(6.0, 0.0, 2.0, 1.0, edge);
                }
            }
        }
        SEEDS => {
            let (light, dark) = (Color::new(0.62, 0.68, 0.28, 1.0), Color::new(0.38, 0.44, 0.16, 1.0));
            for (cx, cy) in [(2.0, 1.0), (5.0, 2.0), (1.0, 4.0), (3.5, 4.0), (6.0, 5.0), (2.5, 6.5)] {
                cell(cx, cy, 1.0, 1.5, dark);
                cell(cx, cy, 1.0, 0.7, light);
            }
        }
        WHEAT => {
            let (stem, grain, light) = (
                Color::new(0.70, 0.55, 0.20, 1.0),
                Color::new(0.86, 0.70, 0.28, 1.0),
                Color::new(0.97, 0.86, 0.48, 1.0),
            );
            // Sap sol alttan, basak sag ustte
            for i in 0..4 {
                cell(1.0 + i as f32, 6.5 - i as f32, 1.0, 1.0, stem);
            }
            for (cx, cy) in [(4.0, 2.0), (5.0, 3.0), (5.0, 1.0), (6.0, 2.0), (6.0, 0.0)] {
                cell(cx, cy, 1.0, 1.0, grain);
                cell(cx, cy, 0.5, 0.5, light);
            }
        }
        STICK => {
            let stick = Color::new(0.50, 0.34, 0.16, 1.0);
            for i in 0..7 {
                cell(0.5 + i as f32, 6.5 - i as f32, 1.0, 1.0, stick);
            }
        }
        IRON_INGOT => {
            let (light, dark) = (Color::new(0.88, 0.88, 0.90, 1.0), Color::new(0.58, 0.58, 0.62, 1.0));
            cell(1.0, 3.0, 6.0, 3.0, dark);
            cell(2.0, 2.0, 5.0, 3.0, light);
            cell(2.0, 2.0, 5.0, 1.0, WHITE);
        }
        TORCH => {
            cell(3.5, 3.0, 1.0, 5.0, Color::new(0.45, 0.30, 0.14, 1.0));
            cell(3.0, 1.0, 2.0, 2.0, Color::new(1.0, 0.72, 0.22, 1.0));
            cell(3.5, 0.5, 1.0, 1.0, Color::new(1.0, 0.95, 0.65, 1.0));
        }
        DOOR => {
            let wood = Color::new(0.62, 0.44, 0.22, 1.0);
            let dark = Color::new(0.40, 0.27, 0.12, 1.0);
            cell(2.0, 0.0, 4.0, 8.0, wood);
            cell(2.0, 0.0, 4.0, 0.5, dark);
            cell(2.0, 3.7, 4.0, 0.5, dark);
            cell(2.5, 1.0, 3.0, 2.0, Color::new(0.75, 0.88, 0.95, 1.0));
            cell(4.7, 4.6, 0.6, 0.6, Color::new(0.20, 0.20, 0.22, 1.0));
        }
        RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON => {
            let (meat, light) = meat_colors(id);
            let bone = Color::new(0.93, 0.90, 0.82, 1.0);
            for (cx, cy, w, h, c) in meat_cells(meat, light, bone) {
                cell(cx, cy, w, h, c);
            }
        }
        _ => {
            draw_rectangle(bx, by, bs, bs, face_color(id, 1, 1.0, 1.0));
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
            draw_rectangle(
                bx,
                by + bs - bs * 0.35,
                bs,
                bs * 0.35,
                Color::new(0.0, 0.0, 0.0, 0.22),
            );
        }
    }
}

/// Aletin bas renkleri seviyesine gore: (bas, kenar)
pub fn tool_head_colors(id: u8) -> (Color, Color) {
    match crate::survival::tool_info(id).map(|(_, t)| t) {
        Some(1) => (Color::new(0.58, 0.58, 0.60, 1.0), Color::new(0.38, 0.38, 0.40, 1.0)),
        Some(2) => (Color::new(0.88, 0.88, 0.90, 1.0), Color::new(0.62, 0.62, 0.66, 1.0)),
        _ => (Color::new(0.76, 0.56, 0.30, 1.0), Color::new(0.36, 0.24, 0.11, 1.0)),
    }
}

/// Et simgesinin renkleri: (et, parlak kenar)
pub fn meat_colors(id: u8) -> (Color, Color) {
    match id {
        COOKED_BEEF => (Color::new(0.55, 0.32, 0.18, 1.0), Color::new(0.74, 0.48, 0.26, 1.0)),
        COOKED_MUTTON => (Color::new(0.70, 0.46, 0.26, 1.0), Color::new(0.88, 0.66, 0.40, 1.0)),
        RAW_MUTTON => (Color::new(0.91, 0.50, 0.50, 1.0), Color::new(1.0, 0.80, 0.77, 1.0)),
        _ => (Color::new(0.80, 0.27, 0.30, 1.0), Color::new(0.95, 0.55, 0.55, 1.0)),
    }
}

/// Et simgesi (8x8 izgara): (x, y, w, h, renk). skin_gen de ayni hucreleri cizer.
pub fn meat_cells(meat: Color, light: Color, bone: Color) -> [(f32, f32, f32, f32, Color); 6] {
    [
        (1.0, 2.0, 5.0, 4.0, meat),
        (2.0, 1.0, 3.0, 6.0, meat),
        (2.0, 2.0, 2.0, 1.0, light),
        (6.0, 4.0, 1.0, 1.0, bone),
        (7.0, 5.0, 1.0, 2.0, bone),
        (5.0, 5.0, 1.0, 1.0, bone),
    ]
}

/// Tokluk simgesi (pismis et), `size` x `size` kutuya, koyu cerceveyle.
/// `fill`: 0 bos, 1 yarim (sol yari dolu), 2 dolu.
pub fn draw_hunger_icon(x: f32, y: f32, size: f32, fill: u8) {
    let k = size / 8.0;
    let rect = |cx: f32, cy: f32, w: f32, h: f32, c: Color| {
        if w > 0.0 {
            draw_rectangle(x + cx * k, y + cy * k, w * k, h * k, c);
        }
    };
    let outline = Color::new(0.08, 0.03, 0.02, 1.0);
    let o = 0.6; // cerceve kalinligi (izgara hucresi)
    let dark = Color::new(0.20, 0.10, 0.07, 1.0);
    let shape = meat_cells(dark, dark, Color::new(0.30, 0.27, 0.24, 1.0));
    for &(cx, cy, w, h, _) in &shape {
        rect(cx - o, cy - o, w + 2.0 * o, h + 2.0 * o, outline);
    }
    for &(cx, cy, w, h, c) in &shape {
        rect(cx, cy, w, h, c);
    }
    if fill == 0 {
        return;
    }
    let (meat, light) = meat_colors(COOKED_BEEF);
    let full = meat_cells(meat, light, Color::new(0.93, 0.90, 0.82, 1.0));
    // Yarim: sadece izgaranin sol yarisi (x < 4)
    let max_x = if fill >= 2 { 8.0 } else { 4.0 };
    for (cx, cy, w, h, c) in full {
        rect(cx, cy, w.min(max_x - cx), h, c);
    }
}

/// Yuvadaki blok simgesi ve adedi
pub fn draw_stack_icon(stack: Option<Stack>, x: f32, y: f32, size: f32) {
    let Some(s) = stack else {
        return;
    };
    draw_item_glyph(s.id, x, y, size);
    draw_stack_count(stack, x, y, size);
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
/// (blok, sol ust kose), `size`: kutunun boyu
pub fn draw_cube_icons(atlas: &BlockAtlas, size: f32, blocks: impl Iterator<Item = (u8, f32, f32)>) {
    let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: Some(atlas.texture.clone()) };
    for (id, x, y) in blocks {
        let at = |u: f32, v: f32| vec3(x + size * u, y + size * v, 0.0);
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
                mesh.vertices.push(Vertex::new2(p, vec2(u, v), Color::new(light, light, light, 1.0)));
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }
    if !mesh.indices.is_empty() {
        draw_mesh(&mesh);
    }
}

/// Yuvadaki yiginin adedi (1'den fazlaysa; simgenin sag altinda)
pub fn draw_stack_count(stack: Option<Stack>, x: f32, y: f32, size: f32) {
    let Some(s) = stack else {
        return;
    };
    draw_durability(s, x + size * 0.16, y + size - size * 0.16, size * 0.68, (size * 0.07).max(2.0));
    if s.count > 1 {
        let count = s.count.to_string();
        let fs = (size * 0.42).max(14.0);
        let tx = x + size - theme::text_width(&count, fs) - 3.0;
        let ty = y + size - 4.0;
        theme::text(&count, tx + 1.5, ty + 1.5, fs, BLACK);
        theme::text(&count, tx, ty, fs, WHITE);
    }
}
