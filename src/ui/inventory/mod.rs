//! Envanter ekrani: karakter, tecrube, can / zirh, yetenek agaci, uretim
//! (ya da firin / yaratici palet), canta ve hizli erisim seridi.
use super::hud::{draw_health_box, draw_slot_group, draw_slot_hover, draw_slots_layered};
use super::icons::{draw_globe_icon, draw_item_glyph, draw_stack_count, draw_stack_icon};
use super::widgets::UI_MUTED;
use crate::survival::{
    slot_accepts, xp_level, Chest, Corpse, CraftGrid, Furnace, Inventory, Recipe, Stack, HOTBAR_SLOTS, INVENTORY_SLOTS,
    MAX_HEALTH, recipes, SMELT_TIME,
};
use crate::character::{draw_character, draw_held_item, head_yaw_for, Look, Pose};
use crate::theme;
use crate::world::block_name;
use crate::{PLANKS, WOODEN_PICKAXE};
use macroquad::prelude::*;
use std::collections::HashMap;

mod layout;

use layout::{
    book_button_rect, chest_slot_pos, corpse_slot_pos, CORPSE_SLOT, grid_output_pos, grid_slot_pos, CHEST_BOX,
    box_origin, furnace_slot_pos, inventory_hotbar_x, inventory_origin, inventory_slot_pos,
    palette, palette_slot_pos, recipe_pos, scroll_panel, sort_button_rect, visible, BAG_BOX,
    CRAFT_BOX, INV_H, INV_LEFT_W, INV_SLOT, INV_STRIP_H, INV_W, PALETTE_COLS, PALETTE_ROWS,
    RECIPE_COLS, RECIPE_H, RECIPE_ROWS, RECIPE_W,
};
#[allow(unused_imports)]
pub use layout::{book_open, inventory_target_at, inventory_window_contains, set_book_open, InventoryPanel, InventoryTarget};
/// Cerceveli ic kutu (cizimdeki siyah cerceveli alanlar)
fn draw_inner_box(x: f32, y: f32, w: f32, h: f32) {
    if theme::draw_skin("inner_box", x, y, w, h) {
        return;
    }
    draw_rectangle(x, y, w, h, theme::MAROON);
    draw_rectangle(
        x + 3.0,
        y + 3.0,
        w - 6.0,
        h - 6.0,
        Color::new(0.11, 0.07, 0.08, 0.92),
    );
}

/// Canta / palet / firin yuvasi (2 px cerceve yuvanin disinda)
fn draw_slot_box(sx: f32, sy: f32, hovered: bool) {
    draw_slot_box_sized(sx, sy, INV_SLOT, hovered);
}

fn draw_slot_box_sized(sx: f32, sy: f32, size: f32, hovered: bool) {
    if !theme::draw_skin("slot", sx - 2.0, sy - 2.0, size + 4.0, size + 4.0) {
        draw_rectangle(
            sx - 2.0,
            sy - 2.0,
            size + 4.0,
            size + 4.0,
            theme::MAROON,
        );
        draw_rectangle(
            sx,
            sy,
            size,
            size,
            Color::new(0.30, 0.20, 0.18, 0.9),
        );
        draw_rectangle_lines(
            sx,
            sy,
            size,
            size,
            1.0,
            Color::new(0.75, 0.50, 0.32, 0.6),
        );
    }
    if hovered {
        draw_slot_hover(sx, sy, size);
    }
}

/// Kucuk koyu kutulu yazi (esya adi / yetenek ipucu)
fn draw_small_tooltip(text: &str, mouse: Vec2, size: f32, text_dy: f32) {
    let w = theme::text_width(text, size);
    let (x, y) = (mouse.x + 10.0, mouse.y - 28.0);
    if !theme::draw_skin("tooltip_small", x, y, w + 18.0, 30.0) {
        draw_rectangle(x, y, w + 18.0, 30.0, theme::MAROON);
        draw_rectangle(
            x + 2.0,
            y + 2.0,
            w + 14.0,
            26.0,
            Color::new(0.17, 0.11, 0.12, 0.97),
        );
    }
    theme::shadow_text(text, mouse.x + 19.0, mouse.y + text_dy, size, WHITE);
}

/// Envanter ekraninin sol sutununda gosterilen oyuncu bilgileri
#[derive(Clone, Copy)]
pub struct PlayerStats {
    pub hp: i32,
    /// Toplam tecrube puani
    pub xp: u32,
    pub armor: i32,
    /// Hayatta kalma modunda mi (yaratici modda can gosterilmez)
    pub survival: bool,
}

/// Yetenek agaci: simdilik kilitli altigen dugumler
const SKILLS: [&str; 3] = ["Madencilik", "İnşaat", "Keşif"];

/// Zirh simgesi (16x18): paket dokusu, yoksa kodla kalkan
fn draw_armor_icon(x: f32, y: f32, full: bool) {
    let key = if full { "armor_full" } else { "armor_empty" };
    if theme::draw_skin(key, x, y, 16.0, 18.0) {
        return;
    }
    let color = if full {
        Color::new(0.80, 0.82, 0.86, 1.0)
    } else {
        Color::new(0.20, 0.17, 0.18, 1.0)
    };
    draw_shield(x, y, color, Color::new(0.05, 0.03, 0.03, 1.0));
}

fn draw_shield(x: f32, y: f32, color: Color, outline: Color) {
    let pts = |dx: f32| {
        [
            vec2(x + dx, y + dx),
            vec2(x + 16.0 - dx, y + dx),
            vec2(x + 16.0 - dx, y + 9.0),
            vec2(x + 8.0, y + 18.0 - dx * 1.4),
            vec2(x + dx, y + 9.0),
        ]
    };
    for (d, c) in [(0.0f32, outline), (2.0, color)] {
        let p = pts(d);
        draw_rectangle(p[0].x, p[0].y, p[1].x - p[0].x, p[2].y - p[0].y, c);
        draw_triangle(p[4], p[2], p[3], c);
    }
}

// ---- Karakter onizlemesi (3B model, kendi render hedefine cizilir) ----
/// Onizleme alaninin yuksekligi (altinda oyuncu adi icin yer kalir)
const PREVIEW_H: f32 = 190.0;
/// Netlik icin render hedefi ekrandaki alanin bu kati cozunurlukte
const PREVIEW_SUPERSAMPLE: f32 = 2.0;
/// Kamera: modelin onunde, yuz hizasinin biraz altinda, karsidan bakar
const PREVIEW_CAM_DIST: f32 = 5.0;
const PREVIEW_CAM_Y: f32 = 0.95;
const PREVIEW_FOV_DEG: f32 = 23.5;
/// Kafanin ekrandaki merkezi icin model yuksekligi (boyun 1.38 + kafa / 2)
const PREVIEW_HEAD_Y: f32 = 1.6;
/// Fare uzakligini (piksel) aciya ceviren olcek: atan(d / olcek)
const PREVIEW_LOOK_SCALE: f32 = 110.0;
const PREVIEW_MAX_YAW: f32 = 1.0;
const PREVIEW_MAX_PITCH: f32 = 0.6;
/// Fareye donuste govdenin payi (gerisini kafa yapar)
const PREVIEW_BODY_SHARE: f32 = 0.35;

thread_local! {
    /// Onizleme render hedefi: bir kez olusur, her karede yeniden kullanilir.
    /// Bilerek birakilir (leak): program kapanirken macroquad baglami yokken
    /// Drop calisip cokmesin.
    static PREVIEW_TARGET: std::cell::RefCell<Option<(&'static RenderTarget, (u32, u32))>> =
        const { std::cell::RefCell::new(None) };
}

/// Onizleme render hedefi (boyut degisirse yenisi olusur; boyut sabit)
fn preview_target(w: u32, h: u32) -> &'static RenderTarget {
    PREVIEW_TARGET.with(|cell| {
        let mut slot = cell.borrow_mut();
        match *slot {
            Some((rt, size)) if size == (w, h) => rt,
            _ => {
                let rt = render_target_ex(
                    w,
                    h,
                    RenderTargetParams {
                        sample_count: 1,
                        depth: true,
                    },
                );
                rt.texture.set_filter(FilterMode::Linear);
                let rt: &'static RenderTarget = Box::leak(Box::new(rt));
                *slot = Some((rt, (w, h)));
                rt
            }
        }
    })
}

/// Fare imlecinin kafaya gore konumundan (piksel; sag ve asagi pozitif)
/// modelin pozu: (govde yaw, kafa yaw, kafa pitch). Model karsiya (+Z, bize)
/// bakar; imlec saga gidince model de ekranin sagina doner.
fn preview_look(dx: f32, dy: f32) -> (f32, f32, f32) {
    let facing = std::f32::consts::FRAC_PI_2; // model +Z = kameraya dogru
    let turn = (dx / PREVIEW_LOOK_SCALE)
        .atan()
        .clamp(-PREVIEW_MAX_YAW, PREVIEW_MAX_YAW);
    let pitch = (-dy / PREVIEW_LOOK_SCALE)
        .atan()
        .clamp(-PREVIEW_MAX_PITCH, PREVIEW_MAX_PITCH);
    let body_yaw = facing - turn * PREVIEW_BODY_SHARE;
    let head_yaw = head_yaw_for(body_yaw, facing - turn);
    (body_yaw, head_yaw, pitch)
}

/// Olcum ekran goruntusu icin sahte fare: karakter onizlemesinin sag ust
/// kosesinin biraz disi (model saga ve yukari bakar)
pub fn bench_preview_mouse() -> Vec2 {
    let (x, y) = inventory_origin();
    vec2(x + INV_LEFT_W - 20.0, y + 30.0)
}

/// Oyundaki 3B oyuncu modelini (eldeki esyayla) (x, y, w, h) alanina cizer.
/// Kendi derinlikli render hedefini kullanir; sonra 2B arayuz kamerasina doner.
fn draw_character_preview(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    held: Option<u8>,
    textures: &HashMap<(u8, u8), Texture2D>,
    mouse: Vec2,
) {
    let tw = (w * PREVIEW_SUPERSAMPLE).round().max(1.0) as u32;
    let th = (h * PREVIEW_SUPERSAMPLE).round().max(1.0) as u32;
    let target = preview_target(tw, th);
    let camera = Camera3D {
        position: vec3(0.0, PREVIEW_CAM_Y, PREVIEW_CAM_DIST),
        target: vec3(0.0, PREVIEW_CAM_Y, 0.0),
        up: Vec3::Y,
        fovy: PREVIEW_FOV_DEG.to_radians(),
        aspect: Some(tw as f32 / th as f32),
        render_target: Some(target.clone()),
        z_near: 0.5,
        z_far: 20.0,
        ..Default::default()
    };
    // Kafanin ekrandaki yeri: fare ona gore yorumlanir
    let clip = camera.matrix() * vec4(0.0, PREVIEW_HEAD_Y, 0.0, 1.0);
    let ndc = clip.truncate() / clip.w.max(1e-4);
    let head = vec2(x + (ndc.x * 0.5 + 0.5) * w, y + (0.5 - ndc.y * 0.5) * h);
    let (body_yaw, head_yaw, head_pitch) = preview_look(mouse.x - head.x, mouse.y - head.y);
    let pose = Pose {
        body_yaw,
        head_yaw,
        head_pitch,
        time: get_time() as f32,
        held,
        ..Default::default()
    };

    // set_camera onceki 2B cizimleri hedefe (ekrana) bosaltir; sonra temizlik
    // sadece onizleme hedefinin renk + derinligini siler.
    set_camera(&camera);
    clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
    let hand = draw_character(Vec3::ZERO, &pose, &Look::local(), 1.0);
    if let Some(id) = held {
        draw_held_item(hand, id, textures);
    }
    // 2B arayuze geri don (derinlik testi ve hedef burada kapanir)
    set_default_camera();
    draw_texture_ex(
        &target.texture,
        x,
        y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(w, h)),
            flip_y: true,
            ..Default::default()
        },
    );
}

fn draw_left_column(
    x: f32,
    y: f32,
    player_name: &str,
    held: Option<u8>,
    textures: &HashMap<(u8, u8), Texture2D>,
    stats: PlayerStats,
    mouse: Vec2,
) {
    let lx = x + 20.0;
    let lw = INV_LEFT_W - 40.0;

    // ---- Karakter: oyundaki 3B model (eldeki esyayla), fareye bakar ----
    draw_inner_box(lx, y + 20.0, lw, 222.0);
    let cx = lx + lw / 2.0;
    draw_character_preview(
        lx + 3.0,
        y + 23.0,
        lw - 6.0,
        PREVIEW_H,
        held,
        textures,
        mouse,
    );
    let nw = theme::text_width(player_name, 18.0);
    theme::shadow_text(player_name, cx - nw / 2.0, y + 232.0, 18.0, UI_MUTED);

    // ---- Tecrube ----
    let (level, progress) = xp_level(stats.xp);
    let bar_y = y + 252.0;
    if !theme::draw_skin("xp_bar", lx, bar_y, lw, 24.0) {
        draw_rectangle(lx, bar_y, lw, 24.0, theme::MAROON);
        draw_rectangle(
            lx + 3.0,
            bar_y + 3.0,
            lw - 6.0,
            18.0,
            Color::new(0.08, 0.10, 0.05, 1.0),
        );
    }
    let fill_w = (lw - 6.0) * progress;
    if fill_w > 0.0 && !theme::draw_skin("xp_fill", lx + 3.0, bar_y + 3.0, fill_w, 18.0) {
        draw_rectangle(
            lx + 3.0,
            bar_y + 3.0,
            fill_w,
            18.0,
            Color::new(0.45, 0.85, 0.25, 1.0),
        );
        draw_rectangle(
            lx + 3.0,
            bar_y + 3.0,
            fill_w,
            6.0,
            Color::new(0.75, 1.0, 0.5, 0.5),
        );
    }
    let label = format!("Tecrübe - Seviye {}", level);
    let lw2 = theme::text_width(&label, 16.0);
    theme::shadow_text(&label, lx + (lw - lw2) / 2.0, bar_y + 17.0, 16.0, WHITE);

    // ---- Can ve zirh ----
    let hy = y + 288.0;
    draw_inner_box(lx, hy, lw, 76.0);
    let (hp, text) = if stats.survival { (stats.hp, None) } else { (MAX_HEALTH, Some("Sonsuz")) };
    draw_health_box(lx + 10.0, hy + 10.0, lw - 20.0, 24.0, hp, false, text);
    for i in 0..5 {
        let full = stats.armor >= (i + 1) * 2;
        draw_armor_icon(lx + 13.0 + i as f32 * 21.0, hy + 44.0, full);
    }
    theme::shadow_text(
        &format!("Zırh {}", stats.armor),
        lx + 124.0,
        hy + 59.0,
        18.0,
        WHITE,
    );

    // ---- Yetenek agaci: birbirinden ayri 3 altigen ----
    let sy = y + 376.0;
    draw_inner_box(lx, sy, lw, 104.0);
    for (i, name) in SKILLS.iter().enumerate() {
        let hx = lx + lw * (1.0 + 2.0 * i as f32) / 6.0;
        let hcy = sy + 40.0;
        let rad = 26.0;
        let hovered = mouse.distance(vec2(hx, hcy)) < rad;
        draw_poly(hx, hcy, 6, rad + 3.0, 30.0, theme::MAROON);
        draw_poly(
            hx,
            hcy,
            6,
            rad,
            30.0,
            if hovered {
                Color::new(0.45, 0.28, 0.18, 1.0)
            } else {
                Color::new(0.28, 0.18, 0.15, 1.0)
            },
        );
        draw_poly_lines(
            hx,
            hcy,
            6,
            rad - 4.0,
            30.0,
            1.0,
            Color::new(0.85, 0.60, 0.36, 0.5),
        );
        match i {
            0 => draw_item_glyph(WOODEN_PICKAXE, hx - 18.0, hcy - 18.0, 36.0),
            1 => draw_item_glyph(PLANKS, hx - 16.0, hcy - 16.0, 32.0),
            _ => draw_globe_icon(hx - 11.0, hcy - 11.0, 22.0),
        }
        // Kilitli: soluk
        draw_poly(hx, hcy, 6, rad, 30.0, Color::new(0.0, 0.0, 0.0, 0.35));
        let nw = theme::text_width(name, 15.0);
        theme::shadow_text(name, hx - nw / 2.0, sy + 90.0, 15.0, UI_MUTED);
        if hovered {
            draw_small_tooltip("Yetenek ağacı: yakında", mouse, 18.0, -8.0);
        }
    }
}

/// Uretim izgarasi, ok ve sonuc yuvasi
fn draw_craft_grid(grid: Option<&CraftGrid>, size: usize, hover: Option<InventoryTarget>) {
    let mut slots: Vec<(f32, f32, Option<Stack>)> = (0..9)
        .filter(|i| i % 3 < size && i / 3 < size)
        .map(|i| {
            let (sx, sy) = grid_slot_pos(i, size);
            (sx, sy, grid.and_then(|g| g.cells[i]))
        })
        .collect();
    let (ox, oy) = grid_output_pos();
    slots.push((ox, oy, grid.and_then(|g| g.output(recipes()))));
    let cells: Vec<usize> = (0..9).filter(|i| i % 3 < size && i / 3 < size).collect();
    draw_slots_layered(
        &slots,
        INV_SLOT,
        |k, sx, sy| {
            let hovered = match hover {
                Some(InventoryTarget::Grid(h)) => cells.get(k) == Some(&(h as usize)),
                Some(InventoryTarget::GridOutput) => k == cells.len(),
                _ => false,
            };
            draw_slot_box(sx, sy, hovered)
        },
        |_, _, _| {},
    );
    // Ok: izgaradan sonuca
    let (lx, _) = grid_slot_pos(size - 1, size);
    let ax = lx + INV_SLOT + 14.0;
    let ay = oy + INV_SLOT / 2.0 - 6.0;
    let aw = ox - ax - 26.0;
    draw_rectangle(ax, ay, aw, 12.0, Color::new(0.85, 0.80, 0.70, 0.9));
    draw_triangle(
        vec2(ax + aw, ay - 9.0),
        vec2(ax + aw, ay + 21.0),
        vec2(ax + aw + 18.0, ay + 6.0),
        Color::new(0.85, 0.80, 0.70, 0.9),
    );
}

/// Tarif kitabi: tiklanan tarifin malzemeleri izgaraya dizilir. Malzemesi
/// yetmeyen ya da calisma masasi isteyen (envanterde) tarif soluk.
fn draw_recipe_book(
    inventory: &Inventory,
    grid: Option<&CraftGrid>,
    size: usize,
    hover: Option<InventoryTarget>,
    mouse: Vec2,
) {
    scroll_panel(mouse, recipes().len(), RECIPE_COLS, RECIPE_ROWS);
    let empty = CraftGrid::new(size);
    let g = grid.unwrap_or(&empty);
    // Katman katman (zeminler, simgeler, yazilar, soluk ortu): cizim cagrisi
    // tarif basina degil katman basina (bkz. draw_slots_layered)
    let shown: Vec<(f32, f32, bool, bool, &Recipe)> = visible(recipes(), RECIPE_COLS, RECIPE_ROWS)
        .map(|(i, r)| {
            let (rx, ry) = recipe_pos(i);
            let hovered = matches!(hover, Some(InventoryTarget::Recipe(h)) if h == i);
            (rx, ry, g.can_make(inventory, r), hovered, r)
        })
        .collect();
    let icon = RECIPE_H;
    for &(rx, ry, ok, hovered, _) in &shown {
        let key = match (ok, hovered) {
            (false, _) => "recipe_disabled",
            (true, true) => "recipe_hover",
            (true, false) => "recipe",
        };
        if !theme::draw_skin(key, rx, ry, RECIPE_W, RECIPE_H) {
            let bg = if hovered && ok { Color::new(0.55, 0.32, 0.18, 1.0) } else { Color::new(0.30, 0.20, 0.18, 0.9) };
            draw_rectangle(rx, ry, RECIPE_W, RECIPE_H, bg);
            draw_rectangle_lines(
                rx,
                ry,
                RECIPE_W,
                RECIPE_H,
                if hovered { 2.0 } else { 1.0 },
                if ok { theme::GOLD } else { theme::MAROON },
            );
        }
    }
    for &(rx, ry, ok, _, r) in &shown {
        let ing = r.ingredients();
        // Ilk malzeme buyuk, ikincisi (varsa) sag ustte kucuk
        if let Some(&(id, n)) = ing.first() {
            draw_item_glyph(id, rx + 4.0, ry, icon);
            draw_stack_count(Some(Stack::new(id, n)), rx + 4.0, ry, icon);
        }
        if let Some(&(id, n)) = ing.get(1) {
            draw_item_glyph(id, rx + 44.0, ry - 2.0, 26.0);
            let t = format!("{n}");
            theme::text(&t, rx + 62.0, ry + 20.0, 14.0, WHITE);
        }
        theme::text("->", rx + 72.0, ry + 30.0, 24.0, if ok { WHITE } else { GRAY });
        let (ox, oy) = (rx + RECIPE_W - icon - 30.0, ry);
        draw_item_glyph(r.output.0, ox, oy, icon);
        draw_stack_count(Some(Stack::new(r.output.0, r.output.1)), ox, oy, icon);
        if r.needs_table() {
            // Calisma masasi gerekir: kucuk masa simgesi
            draw_item_glyph(crate::CRAFTING_TABLE, rx + RECIPE_W - 30.0, ry + 2.0, 26.0);
        }
    }
    for &(rx, ry, ok, _, _) in &shown {
        if !ok {
            draw_rectangle(rx, ry, RECIPE_W, RECIPE_H, Color::new(0.0, 0.0, 0.0, 0.45));
        }
    }
}

pub fn draw_inventory(
    inventory: &Inventory,
    selected: usize,
    player_name: &str,
    mouse: Vec2,
    panel: InventoryPanel,
    furnace: Option<&Furnace>,
    grid: Option<&CraftGrid>,
    chest: Option<&Chest>,
    corpse: Option<&Corpse>,
    stats: PlayerStats,
    dragging: &[usize],
    textures: &HashMap<(u8, u8), Texture2D>,
) {
    let (x, y) = inventory_origin();
    draw_rectangle(
        0.0,
        0.0,
        screen_width(),
        screen_height(),
        Color::new(0.0, 0.0, 0.0, 0.45),
    );
    theme::draw_panel_keyed("inventory_window", x, y, INV_W, INV_H);
    // Sol sutunla sag tarafi ayiran cizgi
    if !theme::draw_skin("inventory_divider", x + INV_LEFT_W, y + 8.0, 3.0, INV_H - 16.0) {
        draw_rectangle(x + INV_LEFT_W, y + 8.0, 3.0, INV_H - 16.0, theme::MAROON);
    }
    // Hizli erisim seridi (cercevenin altinda)
    theme::draw_panel_keyed("inventory_strip", x, y + INV_H + 6.0, INV_W, INV_STRIP_H - 6.0);

    draw_left_column(
        x,
        y,
        player_name,
        inventory.selected_block(selected),
        textures,
        stats,
        mouse,
    );

    let chest = chest.or(corpse.map(|c| &c.chest));
    if matches!(panel, InventoryPanel::Chest | InventoryPanel::Corpse) {
        // Sandik / ceset: uretim kutusu ve baslik yerine genis kutu
        let (cbx, cby) = box_origin(CHEST_BOX);
        draw_inner_box(cbx, cby, CHEST_BOX.2, CHEST_BOX.3);
    } else {
        // Sag ust bos alan (uretim kutusunun sagi): baslik + oyuncu adi, dikeyde
        // uretim kutusuna gore ortali
        let title_x = x + CRAFT_BOX.0 + CRAFT_BOX.2 + 24.0;
        let mid_y = y + CRAFT_BOX.1 + CRAFT_BOX.3 / 2.0;
        theme::shadow_text("ENVANTER", title_x, mid_y - 2.0, 30.0, theme::GOLD);
        theme::shadow_text(player_name, title_x, mid_y + 26.0, 20.0, UI_MUTED);
        // Uretim kutusu (firin / yaratici palet de burada)
        let (cbx, cby) = box_origin(CRAFT_BOX);
        draw_inner_box(cbx, cby, CRAFT_BOX.2, CRAFT_BOX.3);
    }
    // Canta kutusu
    let (bbx, bby) = box_origin(BAG_BOX);
    draw_inner_box(bbx, bby, BAG_BOX.2, BAG_BOX.3);

    let hover = inventory_target_at(mouse, panel);
    let (px, py) = palette_slot_pos(0);

    match panel {
        InventoryPanel::Creative => {
            theme::shadow_text("Yaratıcı bloklar", px, py - 10.0, 20.0, theme::GOLD);
            scroll_panel(mouse, palette().len(), PALETTE_COLS, PALETTE_ROWS);
            let slots: Vec<(f32, f32, Option<Stack>)> = visible(palette(), PALETTE_COLS, PALETTE_ROWS)
                .map(|(i, id)| {
                    let (sx, sy) = palette_slot_pos(i);
                    (sx, sy, Some(Stack::new(*id, 1)))
                })
                .collect();
            draw_slots_layered(
                &slots,
                INV_SLOT,
                |_, sx, sy| draw_slot_box(sx, sy, false),
                |k, sx, sy| {
                    let id = slots[k].2.map(|s| s.id);
                    if matches!(hover, Some(InventoryTarget::Palette(h)) if Some(h) == id) {
                        draw_slot_hover(sx, sy, INV_SLOT);
                    }
                },
            );
        }
        InventoryPanel::Crafting | InventoryPanel::Table => {
            let title = if panel == InventoryPanel::Table { "Çalışma Masası" } else { "Üretim" };
            theme::shadow_text(title, px, py - 10.0, 20.0, theme::GOLD);
            // Tarif kitabi / izgara gecisi
            let (bx2, by2, bw, bh) = book_button_rect();
            let book_hover = matches!(hover, Some(InventoryTarget::Book));
            let key = if book_hover { "button_small_hover" } else { "button_small" };
            if !theme::draw_skin(key, bx2, by2, bw, bh) {
                draw_rectangle(bx2, by2, bw, bh, theme::MAROON);
                draw_rectangle(
                    bx2 + 2.0,
                    by2 + 2.0,
                    bw - 4.0,
                    bh - 4.0,
                    if book_hover { theme::ORANGE_HOVER } else { theme::ORANGE },
                );
            }
            let label = if book_open() { "Izgara" } else { "Tarifler" };
            theme::centered_shadow_text(label, bx2 + bw / 2.0, by2 + 19.0, 18.0, WHITE);
            let size = panel.grid_size().unwrap_or(2);
            if book_open() {
                draw_recipe_book(inventory, grid, size, hover, mouse);
            } else {
                draw_craft_grid(grid, size, hover);
            }
        }
        InventoryPanel::Chest => {
            let (cx, cy) = box_origin(CHEST_BOX);
            theme::shadow_text("Sandık", cx + 14.0, cy + 30.0, 22.0, theme::GOLD);
            let slots: Vec<(f32, f32, Option<Stack>)> = (0..crate::survival::CHEST_SLOTS)
                .map(|i| {
                    let (sx, sy) = chest_slot_pos(i);
                    (sx, sy, chest.and_then(|c| c.slots.get(i).copied().flatten()))
                })
                .collect();
            draw_slots_layered(
                &slots,
                INV_SLOT,
                |k, sx, sy| draw_slot_box(sx, sy, matches!(hover, Some(InventoryTarget::Chest(h)) if h as usize == k)),
                |_, _, _| {},
            );
        }
        InventoryPanel::Corpse => {
            let (cx, cy) = box_origin(CHEST_BOX);
            let title = if corpse.is_some_and(|c| c.is_skeleton()) { "İskelet" } else { "Ceset" };
            theme::shadow_text(title, cx + 14.0, cy + 29.0, 22.0, theme::GOLD);
            if let Some(c) = corpse {
                theme::shadow_text(&c.name, cx + 26.0 + theme::text_width(title, 22.0), cy + 29.0, 18.0, UI_MUTED);
            }
            let slots: Vec<(f32, f32, Option<Stack>)> = (0..crate::protocol::CORPSE_SLOT_COUNT)
                .map(|i| {
                    let (sx, sy) = corpse_slot_pos(i);
                    (sx, sy, chest.and_then(|c| c.slots.get(i).copied().flatten()))
                })
                .collect();
            draw_slots_layered(
                &slots,
                CORPSE_SLOT,
                |k, sx, sy| {
                    let hovered = matches!(hover, Some(InventoryTarget::Chest(h)) if h as usize == k);
                    draw_slot_box_sized(sx, sy, CORPSE_SLOT, hovered)
                },
                |_, _, _| {},
            );
        }
        InventoryPanel::Furnace => {
            theme::shadow_text("Fırın", px, py - 10.0, 22.0, theme::GOLD);
            let f = furnace.cloned().unwrap_or_default();
            let slots: Vec<(f32, f32, Option<Stack>)> = [f.input, f.fuel, f.output]
                .into_iter()
                .enumerate()
                .map(|(k, stack)| {
                    let (sx, sy) = furnace_slot_pos(k as u8);
                    (sx, sy, stack)
                })
                .collect();
            draw_slots_layered(
                &slots,
                INV_SLOT,
                |_, sx, sy| draw_slot_box(sx, sy, false),
                |k, sx, sy| {
                    if matches!(hover, Some(InventoryTarget::Furnace(h)) if h as usize == k) {
                        draw_slot_hover(sx, sy, INV_SLOT);
                    }
                },
            );
            let (ix, iy) = furnace_slot_pos(0);
            theme::shadow_text("Pişecek", ix - 80.0, iy + 32.0, 18.0, UI_MUTED);
            let (fx, fy) = furnace_slot_pos(1);
            theme::shadow_text("Yakıt", fx - 62.0, fy + 32.0, 18.0, UI_MUTED);
            // Ates: kalan yanma suresi kadar dolu
            let fire_x = ix + 14.0;
            let fire_y = iy + INV_SLOT + 12.0;
            let fire_h = 40.0;
            let burn = if f.burn_max > 0.0 && f.burn > 0.0 {
                (f.burn / f.burn_max).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let skinned = theme::draw_skin("furnace_fire_empty", fire_x, fire_y, 24.0, fire_h);
            if skinned {
                // Dolu ates alttan yukari kirpilir
                theme::draw_skin_cropped("furnace_fire_full", fire_x, fire_y, 24.0, fire_h, 0.0, 1.0 - burn, 1.0, 1.0);
            } else {
                draw_rectangle(
                    fire_x,
                    fire_y,
                    24.0,
                    fire_h,
                    Color::new(0.10, 0.08, 0.06, 1.0),
                );
            }
            if !skinned && burn > 0.0 {
                let t = burn;
                let h = fire_h * t;
                draw_rectangle(
                    fire_x,
                    fire_y + fire_h - h,
                    24.0,
                    h,
                    Color::new(0.95, 0.45, 0.10, 1.0),
                );
                draw_rectangle(
                    fire_x + 6.0,
                    fire_y + fire_h - h * 0.6,
                    12.0,
                    h * 0.6,
                    Color::new(1.0, 0.82, 0.25, 1.0),
                );
            }
            // Ok: pisme ilerlemesi
            let (ox, oy) = furnace_slot_pos(2);
            let ax = ix + INV_SLOT + 24.0;
            let aw = ox - ax - 20.0;
            let ay = oy + INV_SLOT / 2.0 - 7.0;
            let cook = (f.progress / SMELT_TIME).clamp(0.0, 1.0);
            // Ok dokusu: govde + uc (ay - 8 .. ay + 22), dolu hali soldan kirpilir
            if theme::draw_skin("furnace_arrow_empty", ax, ay - 8.0, aw + 16.0, 30.0) {
                theme::draw_skin_cropped("furnace_arrow_full", ax, ay - 8.0, aw + 16.0, 30.0, 0.0, 0.0, cook, 1.0);
            } else {
                draw_rectangle(ax, ay, aw, 14.0, Color::new(0.10, 0.10, 0.12, 1.0));
                draw_rectangle(ax, ay, aw * cook, 14.0, WHITE);
                draw_triangle(
                    vec2(ax + aw, ay - 8.0),
                    vec2(ax + aw, ay + 22.0),
                    vec2(ax + aw + 16.0, ay + 7.0),
                    if f.progress > 0.0 {
                        WHITE
                    } else {
                        Color::new(0.10, 0.10, 0.12, 1.0)
                    },
                );
            }
        }
    }

    theme::shadow_text("Çanta", bbx + 14.0, bby + 26.0, 20.0, theme::GOLD);
    // Duzenle: cantayi birlestir ve sirala
    let (sx, sy, sw, sh) = sort_button_rect();
    let sort_hover = matches!(hover, Some(InventoryTarget::Sort));
    let sort_key = if sort_hover { "button_small_hover" } else { "button_small" };
    if !theme::draw_skin(sort_key, sx, sy, sw, sh) {
        draw_rectangle(sx, sy, sw, sh, theme::MAROON);
        draw_rectangle(
            sx + 2.0,
            sy + 2.0,
            sw - 4.0,
            sh - 4.0,
            if sort_hover { theme::ORANGE_HOVER } else { theme::ORANGE },
        );
    }
    theme::centered_shadow_text("Düzenle", sx + sw / 2.0, sy + 19.0, 18.0, WHITE);
    let hovered_slot = match hover {
        Some(InventoryTarget::Slot(h)) => Some(h),
        _ => None,
    };
    let bag: Vec<(f32, f32, Option<Stack>)> = (HOTBAR_SLOTS..INVENTORY_SLOTS)
        .map(|slot| {
            let (sx, sy) = inventory_slot_pos(slot);
            (sx, sy, inventory.slots[slot])
        })
        .collect();
    draw_slots_layered(
        &bag,
        INV_SLOT,
        |k, sx, sy| draw_slot_box(sx, sy, hovered_slot == Some(HOTBAR_SLOTS + k)),
        |_, _, _| {},
    );
    // Hizli erisim cubugu: oyundaki gibi alet / blok / diger gruplari
    let (_, hy) = inventory_slot_pos(0);
    draw_slot_group(
        inventory,
        Some(selected),
        inventory_hotbar_x,
        hy,
        INV_SLOT,
        hovered_slot,
    );
    // Elde esya varken konamayacagi cubuk yuvalari soluk gorunur
    if let Some(c) = inventory.cursor {
        for slot in 0..HOTBAR_SLOTS {
            if !slot_accepts(slot, c.id) {
                let (sx, sy) = inventory_slot_pos(slot);
                draw_rectangle(sx, sy, INV_SLOT, INV_SLOT, Color::new(0.0, 0.0, 0.0, 0.55));
            }
        }
    }

    // Surukleyerek dagitilacak yuvalar
    for &slot in dragging {
        let (sx, sy) = inventory_slot_pos(slot);
        draw_rectangle(sx, sy, INV_SLOT, INV_SLOT, Color::new(1.0, 0.84, 0.45, 0.30));
    }

    // Uzerine gelinen blogun adi
    let hovered_id = match hover {
        Some(InventoryTarget::Slot(i)) => inventory.selected_block(i),
        Some(InventoryTarget::Palette(id)) => Some(id),
        Some(InventoryTarget::Recipe(i)) => recipes().get(i).map(|r| r.output.0),
        Some(InventoryTarget::Grid(i)) => grid.and_then(|g| g.cells.get(i as usize).copied().flatten()).map(|s| s.id),
        Some(InventoryTarget::GridOutput) => grid.and_then(|g| g.output(recipes())).map(|s| s.id),
        Some(InventoryTarget::Chest(i)) => chest.and_then(|c| c.slots.get(i as usize).copied().flatten()).map(|s| s.id),
        Some(InventoryTarget::Book) => None,
        Some(InventoryTarget::Furnace(k)) => furnace.and_then(|f| match k {
            0 => f.input.map(|s| s.id),
            1 => f.fuel.map(|s| s.id),
            _ => f.output.map(|s| s.id),
        }),
        Some(InventoryTarget::Sort) | None => None,
    };
    // Farenin tuttugu yigin
    if let Some(c) = inventory.cursor {
        draw_stack_icon(
            Some(c),
            mouse.x - INV_SLOT / 2.0,
            mouse.y - INV_SLOT / 2.0,
            INV_SLOT,
        );
    } else if let Some(id) = hovered_id {
        draw_small_tooltip(block_name(id), mouse, 20.0, -7.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn preview_faces_viewer_when_mouse_on_head() {
        let (body, head, pitch) = preview_look(0.0, 0.0);
        assert!((body - FRAC_PI_2).abs() < 1e-6);
        assert!(head.abs() < 1e-6 && pitch.abs() < 1e-6);
    }

    #[test]
    fn preview_turns_toward_mouse_and_clamps() {
        // Imlec sagda: kafa ve govde ayni yone (head_yaw > 0, body_yaw < PI/2)
        let (body, head, _) = preview_look(80.0, 0.0);
        assert!(head > 0.0 && body < FRAC_PI_2);
        // Govde kafadan az doner
        assert!((FRAC_PI_2 - body) < head);
        // Imlec yukarida: yukari bakar (pitch > 0)
        let (_, _, up) = preview_look(0.0, -80.0);
        assert!(up > 0.0);
        // Cok uzak imlec: sinirli
        let (b, h, p) = preview_look(1e6, 1e6);
        assert!((FRAC_PI_2 - b) + h <= PREVIEW_MAX_YAW + 1e-5);
        assert!(p >= -PREVIEW_MAX_PITCH - 1e-6);
    }
}
