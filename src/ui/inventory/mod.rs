//! Envanter ekrani: karakter, can / enerji, dugmeler, uretim karti (ya da
//! firin / sandik / ceset / yaratici palet), canta ve hizli erisim seridi.
use super::hud::{draw_stat_bar, KEY_LABELS};
use super::pixel_art::{BarKind, Pen, Sprite, Style};
use super::portrait::{draw_portrait, PortraitCamera};
use super::serif::{self, Weight};
use super::slots::{draw_slots, draw_stacks, SlotView};
use crate::character::{head_yaw_for, Pose};
use crate::render::BlockAtlas;
use crate::survival::{
    recipes, slot_accepts, xp_level, Chest, Corpse, CraftPick, Furnace, Inventory, SortMode, Stack, HOTBAR_SLOTS,
    INVENTORY_SLOTS, MAX_ENERGY, MAX_HEALTH, SMELT_TIME,
};
use crate::world::block_name;
use macroquad::prelude::*;
use std::collections::HashMap;

mod layout;

use layout::{
    palette, scroll_list, visible, Layout, BAG, BUTTONS, CARD, CHARACTER, CORPSE_SLOT, EQUIP_SLOT, LIST_ROWS,
    PALETTE_COLS, PORTRAIT, RECIPE_COLS, SLOT, STRIP, TOP,
};
pub use layout::{inventory_target_at, InventoryPanel, InventoryTarget};

const MUTED: Color = Color::new(0.77, 0.78, 0.80, 1.0);
const ENOUGH: Color = Color::new(0.67, 0.91, 0.63, 1.0);
const MISSING: Color = Color::new(0.96, 0.50, 0.46, 1.0);

/// Envanter ekraninda gosterilen oyuncu bilgileri
#[derive(Clone, Copy)]
pub struct PlayerStats {
    pub hp: i32,
    pub energy: f32,
    /// Toplam tecrube puani
    pub xp: u32,
    /// Hayatta kalma modunda mi (yaratici modda can ve enerji bitmez)
    pub survival: bool,
}

/// Uretim kartinin durumu
#[derive(Clone, Copy)]
pub struct CraftView {
    pub pick: CraftPick,
    /// Calisma masasi acik: buyuk tarifler de yapilir
    pub table: bool,
}

/// Karakterin iki yanindaki yuvalar. Zirh ve takilar henuz yok: yerleri hazir.
const EQUIP: [(Sprite, &str); 8] = [
    (Sprite::Helmet, "Miğfer"),
    (Sprite::Chestplate, "Göğüslük"),
    (Sprite::Leggings, "Pantolon"),
    (Sprite::Boots, "Bot"),
    (Sprite::Necklace, "Kolye"),
    (Sprite::Ring, "Yüzük"),
    (Sprite::Bracelet, "Bileklik"),
    (Sprite::Cape, "Pelerin"),
];

/// Altigen dugmeler; ekranlari henuz yok
const PAGES: [(Sprite, &str); 3] =
    [(Sprite::Skills, "Yetenek ağacı"), (Sprite::Journal, "Günlük"), (Sprite::Character, "Karakter özelleştirme")];

// ---- Karakter onizlemesi (3B model, kendi render hedefine cizilir) ----
/// Kamera: modelin onunde, gogus hizasinda, karsidan bakar
const PREVIEW_CAM_DIST: f32 = 5.0;
const PREVIEW_CAM_Y: f32 = 0.98;
const PREVIEW_FOV_DEG: f32 = 26.5;
/// Kafanin ekrandaki merkezi icin model yuksekligi (boyun 1.38 + kafa / 2)
const PREVIEW_HEAD_Y: f32 = 1.6;
/// Fare uzakligini (piksel) aciya ceviren olcek: atan(d / olcek)
const PREVIEW_LOOK_SCALE: f32 = 110.0;
const PREVIEW_MAX_YAW: f32 = 1.0;
const PREVIEW_MAX_PITCH: f32 = 0.6;
/// Fareye donuste govdenin payi (gerisini kafa yapar)
const PREVIEW_BODY_SHARE: f32 = 0.35;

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

/// Olcum ekran goruntusu icin sahte fare: karakterin sag ustu (model saga ve
/// yukari bakar)
pub fn bench_preview_mouse() -> Vec2 {
    Layout::screen().at(PORTRAIT.right() + 6.0, 30.0)
}

/// Oyundaki 3B oyuncu modelini (eldeki esyayla) `area` alanina cizer.
fn draw_character_preview(pen: Pen, area: Rect, held: Option<u8>, textures: &HashMap<(u8, u8), Texture2D>, mouse: Vec2) {
    let view = PortraitCamera { distance: PREVIEW_CAM_DIST, center_y: PREVIEW_CAM_Y, fov_deg: PREVIEW_FOV_DEG };
    // Ayaklarin altinda basamakli golge
    let feet = view.project(area, 0.0);
    for (row, half) in [0.24f32, 0.32, 0.36, 0.36, 0.32, 0.24].into_iter().enumerate() {
        let (w, h) = (pen.snap(area.w * half), 2.0 * pen.p);
        pen.fill((feet.x - w).round(), (feet.y - 3.0 * h).round() + row as f32 * h, w * 2.0, h, Color::new(0.03, 0.03, 0.04, 0.8));
    }
    // Kafanin ekrandaki yeri: fare ona gore yorumlanir
    let head = view.project(area, PREVIEW_HEAD_Y);
    let (body_yaw, head_yaw, head_pitch) = preview_look(mouse.x - head.x, mouse.y - head.y);
    let pose = Pose { body_yaw, head_yaw, head_pitch, time: get_time() as f32, held, ..Default::default() };
    draw_portrait(area, view, &pose, textures);
}

/// Pencerenin icindeki yazi; `x`, `cy` ve `px` tasarim olcusunde
fn label(l: &Layout, s: &str, x: f32, cy: f32, px: f32, color: Color) {
    let at = l.at(x, cy);
    serif::draw(s, at.x, at.y, (px * l.k).max(11.0), Weight::Regular, color, 0.9);
}

/// Kutunun ortasina yazi
fn centered(s: &str, r: Rect, px: f32) {
    let x = r.x + (r.w - serif::width(s, px, Weight::Regular)) / 2.0;
    serif::draw(s, x, r.y + r.h / 2.0 - 1.0, px, Weight::Regular, WHITE, 0.9);
}

/// Imlecin yaninda kucuk aciklama kutusu; ekrandan tasmaz
fn draw_tip(l: &Layout, text: &str, mouse: Vec2) {
    let px = (20.0 * l.k).max(13.0);
    let (w, h) = (l.pen.snap(serif::width(text, px, Weight::Regular) + 26.0 * l.k), l.pen.snap(38.0 * l.k));
    let x = (mouse.x + 14.0).min(screen_width() - w - 4.0).max(4.0);
    let y = (mouse.y - h - 6.0).max(4.0);
    let r = Rect::new(x.round(), y.round(), w, h);
    l.pen.draw_box(Style::Tip, r);
    centered(text, r, px);
}

/// Karakter paneli. Fare bir seyin ustundeyse aciklamasini dondurur.
fn draw_left_panel(l: &Layout, held: Option<u8>, textures: &HashMap<(u8, u8), Texture2D>, stats: PlayerStats, mouse: Vec2) -> Option<String> {
    let mut tip = None;
    l.pen.draw_box(Style::Panel, l.rect(CHARACTER));
    let area = l.rect(PORTRAIT);
    l.pen.draw_box(Style::Well, area);
    l.pen.draw_box(Style::Well, l.rect(BUTTONS));
    let size = l.size(EQUIP_SLOT);
    for (i, (sprite, name)) in EQUIP.into_iter().enumerate() {
        let at = l.equip(i);
        let r = Rect::new(at.x, at.y, size, size);
        let hovered = r.contains(mouse);
        l.pen.draw_box(if hovered { Style::SlotHover } else { Style::Slot }, r);
        l.pen.sprite(sprite, r.center().x, r.center().y, WHITE);
        if hovered {
            tip = Some(name.to_string());
        }
    }
    let width = 108.0 * l.k;
    for (i, (sprite, name)) in PAGES.into_iter().enumerate() {
        let c = l.hexagon(i);
        let hovered = c.distance(mouse) < width / 2.0;
        l.pen.hexagon(c.x, c.y, width, hovered);
        l.pen.sprite(sprite, c.x, c.y, WHITE);
        if hovered {
            // Tecrube yetenek agacinin parcasi olacak: seviye burada gorunur
            let level = if i == 0 { format!("  (Seviye {})", xp_level(stats.xp).0) } else { String::new() };
            tip = Some(format!("{name}{level}: yakında"));
        }
    }
    let endless = (!stats.survival).then_some("Sonsuz");
    let (hp, energy) = if stats.survival { (stats.hp, stats.energy) } else { (MAX_HEALTH, MAX_ENERGY as f32) };
    let (heart, bolt) = (l.at(38.0, 510.0), l.at(402.0, 510.0));
    draw_stat_bar(l.pen, BarKind::Health, l.rect(Rect::new(38.0, 496.0, 174.0, 28.0)), hp as f32, MAX_HEALTH, endless, false);
    draw_stat_bar(l.pen, BarKind::Energy, l.rect(Rect::new(228.0, 496.0, 174.0, 28.0)), energy, MAX_ENERGY, endless, false);
    l.pen.sprite(Sprite::Heart, heart.x, heart.y, WHITE);
    l.pen.sprite(Sprite::Bolt, bolt.x, bolt.y, WHITE);
    // Kendi render hedefine cizilir: 2B cizimler bir kez bosaltilir, en sonda
    let inset = 2.0 * l.pen.p;
    draw_character_preview(l.pen, Rect::new(area.x + inset, area.y + inset, area.w - 2.0 * inset, area.h - 2.0 * inset), held, textures, mouse);
    tip
}

/// Listenin sagindaki ince kaydirma cubugu
fn draw_scroll_bar(l: &Layout, x: f32, scroll: Option<(usize, usize, usize)>) {
    let Some((first, shown, total)) = scroll else { return };
    let (top, height) = (62.0, LIST_ROWS as f32 * 88.0 - 8.0);
    let part = height / total as f32;
    let (a, b) = (l.at(TOP.x + x, TOP.y + top), l.at(TOP.x + x, TOP.y + top + part * first as f32));
    let w = 2.0 * l.pen.p;
    l.pen.fill(a.x, a.y, w, (height * l.k).round(), Color::new(0.05, 0.05, 0.06, 0.8));
    l.pen.fill(b.x, b.y, w, (part * shown as f32 * l.k).round(), Color::new(0.62, 0.63, 0.67, 1.0));
}

/// Tarifler ve secili tarifin karti
fn draw_crafting(l: &Layout, inventory: &Inventory, craft: CraftView, hover: Option<InventoryTarget>, atlas: &BlockAtlas, mouse: Vec2) {
    label(l, if craft.table { "Çalışma Masası" } else { "Üretim" }, TOP.x + 28.0, TOP.y + 34.0, 23.0, WHITE);
    let scroll = scroll_list(l, mouse, recipes().len(), RECIPE_COLS);
    let pick = craft.pick.clamped(inventory, recipes());
    let slots: Vec<SlotView> = visible(recipes(), RECIPE_COLS)
        .enumerate()
        .map(|(at, (i, r))| SlotView {
            style: match hover {
                _ if i == pick.recipe => Style::SlotSelected,
                Some(InventoryTarget::Recipe(h)) if h == i => Style::SlotHover,
                _ => Style::Slot,
            },
            dim: !r.can_make(inventory, craft.table),
            ..SlotView::new(l.recipe(at), Some(Stack::new(r.output.0, 1)))
        })
        .collect();
    draw_slots(l.pen, atlas, l.size(SLOT), &slots);
    draw_scroll_bar(l, 383.0, scroll);

    l.pen.draw_box(Style::Well, l.rect(CARD));
    let Some(r) = recipes().get(pick.recipe) else { return };
    let ready = r.can_make(inventory, craft.table);
    let output = SlotView::new(l.at(CARD.x + 24.0, CARD.y + 22.0), Some(Stack::new(r.output.0, r.output.1)));
    draw_slots(l.pen, atlas, l.size(104.0), &[output]);
    let name = block_name(r.output.0);
    // Uzun ad karta sigacak kadar kuculur
    let wide = serif::width(name, 32.0 * l.k, Weight::Regular) / l.k;
    label(l, name, CARD.x + 150.0, CARD.y + 74.0, 32.0 * (258.0 / wide.max(1.0)).min(1.0), WHITE);

    // Malzemeler; masa isteyen tarifte sonda calisma masasi
    let mut needs: Vec<(u8, Option<u32>)> = r.ingredients().into_iter().map(|(id, n)| (id, Some(n * pick.times))).collect();
    if r.needs_table() {
        needs.push((crate::CRAFTING_TABLE, None));
    }
    let place = |i: usize| (CARD.x + 24.0 + i as f32 * 134.0, CARD.y + 148.0);
    let slots: Vec<SlotView> = needs
        .iter()
        .enumerate()
        .map(|(i, &(id, n))| {
            let (x, y) = place(i);
            let enough = n.map_or(craft.table, |n| inventory.count_of(id) >= n);
            SlotView { dim: !enough, ..SlotView::new(l.at(x, y), Some(Stack::new(id, 1))) }
        })
        .collect();
    draw_slots(l.pen, atlas, l.size(EQUIP_SLOT), &slots);
    for (i, &(id, n)) in needs.iter().enumerate() {
        let Some(n) = n else { continue };
        let ((x, y), have) = (place(i), inventory.count_of(id));
        label(l, &format!("{have}/{n}"), x + 71.0, y + 32.0, 20.0, if have >= n { ENOUGH } else { MISSING });
    }

    let [less, more, make] = l.craft_buttons();
    let style = |target| if hover == Some(target) { Style::ButtonHover } else { Style::Button };
    l.pen.draw_box(style(InventoryTarget::CraftLess), less);
    l.pen.draw_box(style(InventoryTarget::CraftMore), more);
    let (long, thin) = (5.0 * l.pen.p, l.pen.p);
    for (r, plus) in [(less, false), (more, true)] {
        let c = r.center().round();
        l.pen.fill(c.x - long, c.y - thin, long * 2.0, thin * 2.0, WHITE);
        if plus {
            l.pen.fill(c.x - thin, c.y - long, thin * 2.0, long * 2.0, WHITE);
        }
    }
    let between = Rect::new(less.right(), less.y, more.x - less.right(), less.h);
    centered(&(r.output.1 * pick.times).to_string(), between, 24.0 * l.k);
    let make_style = match (ready, hover == Some(InventoryTarget::Craft)) {
        (false, _) => Style::Button,
        (true, false) => Style::ButtonOn,
        (true, true) => Style::ButtonOnHover,
    };
    l.pen.draw_box(make_style, make);
    let px = 25.0 * l.k;
    let x = make.x + (make.w - serif::width("Üret", px, Weight::Regular)) / 2.0;
    serif::draw("Üret", x, make.y + make.h / 2.0 - 1.0, px, Weight::Regular, if ready { WHITE } else { Color::new(1.0, 1.0, 1.0, 0.45) }, 0.9);
}

/// Firin: pisecek, yakit, ates, ilerleme oku ve cikti
fn draw_furnace(l: &Layout, furnace: Option<&Furnace>, hover: Option<InventoryTarget>, atlas: &BlockAtlas) {
    label(l, "Fırın", TOP.x + 28.0, TOP.y + 34.0, 23.0, WHITE);
    let f = furnace.cloned().unwrap_or_default();
    let slots: Vec<SlotView> = [f.input, f.fuel, f.output]
        .into_iter()
        .enumerate()
        .map(|(k, stack)| hovered_slot(l.furnace(k as u8), stack, hover == Some(InventoryTarget::Furnace(k as u8))))
        .collect();
    draw_slots(l.pen, atlas, l.size(SLOT), &slots);
    label(l, "Pişecek", TOP.x + 180.0, TOP.y + 102.0, 21.0, MUTED);
    label(l, "Yakıt", TOP.x + 180.0, TOP.y + 278.0, 21.0, MUTED);
    let empty = Color::new(0.16, 0.16, 0.18, 1.0);
    // Ates kalan yanma suresi kadar alttan yukari dolu
    let burn = if f.burn_max > 0.0 { (f.burn / f.burn_max).clamp(0.0, 1.0) } else { 0.0 };
    let c = l.at(TOP.x + 310.0, TOP.y + 190.0);
    l.pen.sprite(Sprite::Flame, c.x, c.y, empty);
    l.pen.sprite_part(Sprite::Flame, c.x, c.y, Rect::new(0.0, 1.0 - burn, 1.0, burn), WHITE);
    // Ok pisme kadar soldan dolu
    let cook = (f.progress / SMELT_TIME).clamp(0.0, 1.0);
    let c = l.at(TOP.x + 445.0, TOP.y + 190.0);
    l.pen.sprite(Sprite::Arrow, c.x, c.y, empty);
    l.pen.sprite_part(Sprite::Arrow, c.x, c.y, Rect::new(0.0, 0.0, cook, 1.0), WHITE);
}

fn hovered_slot(at: Vec2, stack: Option<Stack>, hovered: bool) -> SlotView {
    SlotView { style: if hovered { Style::SlotHover } else { Style::Slot }, ..SlotView::new(at, stack) }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_inventory(
    inventory: &Inventory,
    selected: usize,
    mouse: Vec2,
    panel: InventoryPanel,
    furnace: Option<&Furnace>,
    craft: CraftView,
    sort_mode: Option<SortMode>,
    chest: Option<&Chest>,
    corpse: Option<&Corpse>,
    stats: PlayerStats,
    dragging: &[usize],
    textures: &HashMap<(u8, u8), Texture2D>,
    atlas: &BlockAtlas,
) {
    let l = Layout::screen();
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.40));
    let mut tip = draw_left_panel(&l, inventory.selected_block(selected), textures, stats, mouse);
    for r in [TOP, BAG, STRIP] {
        l.pen.draw_box(Style::Panel, l.rect(r));
    }
    let hover = inventory_target_at(mouse, panel);
    let title = |s: &str| label(&l, s, TOP.x + 36.0, TOP.y + 34.0, 23.0, WHITE);
    let chest = chest.or(corpse.map(|c| &c.chest));
    let in_chest = |i: usize| chest.and_then(|c| c.slots.get(i).copied().flatten());
    let on_chest = |i: usize| hover == Some(InventoryTarget::Chest(i as u8));

    match panel {
        InventoryPanel::Creative => {
            title("Yaratıcı bloklar");
            let scroll = scroll_list(&l, mouse, palette().len(), PALETTE_COLS);
            let slots: Vec<SlotView> = visible(palette(), PALETTE_COLS)
                .enumerate()
                .map(|(at, (_, &id))| hovered_slot(l.wide(at), Some(Stack::new(id, 1)), hover == Some(InventoryTarget::Palette(id))))
                .collect();
            draw_slots(l.pen, atlas, l.size(SLOT), &slots);
            draw_scroll_bar(&l, 834.0, scroll);
        }
        InventoryPanel::Crafting => draw_crafting(&l, inventory, craft, hover, atlas, mouse),
        InventoryPanel::Chest => {
            title("Sandık");
            let slots: Vec<SlotView> =
                (0..crate::survival::CHEST_SLOTS).map(|i| hovered_slot(l.wide(i), in_chest(i), on_chest(i))).collect();
            draw_slots(l.pen, atlas, l.size(SLOT), &slots);
        }
        InventoryPanel::Corpse => {
            let kind = if corpse.is_some_and(|c| c.is_skeleton()) { "İskelet" } else { "Ceset" };
            title(&corpse.map_or(kind.to_string(), |c| format!("{kind}: {}", c.name)));
            let slots: Vec<SlotView> =
                (0..crate::protocol::CORPSE_SLOT_COUNT).map(|i| hovered_slot(l.corpse(i), in_chest(i), on_chest(i))).collect();
            draw_slots(l.pen, atlas, l.size(CORPSE_SLOT), &slots);
        }
        InventoryPanel::Furnace => draw_furnace(&l, furnace, hover, atlas),
    }

    for (mode, r) in l.sort_buttons() {
        let hovered = hover == Some(InventoryTarget::Sort(mode));
        l.pen.draw_box(
            match (sort_mode == Some(mode), hovered) {
                (true, false) => Style::ButtonOn,
                (true, true) => Style::ButtonOnHover,
                (false, true) => Style::ButtonHover,
                (false, false) => Style::Button,
            },
            r,
        );
        let (sprite, name) = match mode {
            SortMode::Rows => (Sprite::SortRows, "Yatay düzenle"),
            SortMode::Columns => (Sprite::SortColumns, "Dikey düzenle"),
            SortMode::Groups => (Sprite::SortGroups, "Kategorik düzenle"),
        };
        l.pen.sprite(sprite, r.center().x, r.center().y, WHITE);
        if hovered {
            tip = Some(name.to_string());
        }
    }

    // Canta, sonra oyundaki gibi alet / blok / diger gruplu hizli erisim seridi
    for range in [HOTBAR_SLOTS..INVENTORY_SLOTS, 0..HOTBAR_SLOTS] {
        let slots: Vec<SlotView> = range
            .clone()
            .map(|i| SlotView {
                style: if dragging.contains(&i) {
                    Style::SlotMark
                } else if i == selected {
                    Style::SlotSelected
                } else if hover == Some(InventoryTarget::Slot(i)) {
                    Style::SlotHover
                } else {
                    Style::Slot
                },
                // Elde esya varken konamayacagi yuvalar soluk
                dim: inventory.cursor.is_some_and(|c| !slot_accepts(i, c.id)),
                key: KEY_LABELS.get(i).copied(),
                ..SlotView::new(l.slot(i).0, inventory.slots[i])
            })
            .collect();
        draw_slots(l.pen, atlas, l.slot(range.start).1, &slots);
    }

    // Uzerine gelinen esyanin adi
    let hovered_id = match hover {
        Some(InventoryTarget::Slot(i)) => inventory.selected_block(i),
        Some(InventoryTarget::Palette(id)) => Some(id),
        Some(InventoryTarget::Recipe(i)) => recipes().get(i).map(|r| r.output.0),
        Some(InventoryTarget::Chest(i)) => in_chest(i as usize).map(|s| s.id),
        Some(InventoryTarget::Furnace(k)) => {
            furnace.and_then(|f| [f.input, f.fuel, f.output][k.min(2) as usize]).map(|s| s.id)
        }
        _ => None,
    };
    if let Some(c) = inventory.cursor {
        // Farenin tuttugu yigin
        let size = l.size(SLOT);
        draw_stacks(atlas, size, &[SlotView::new((mouse - Vec2::splat(size / 2.0)).round(), Some(c))]);
    } else if let Some(text) = tip.or(hovered_id.map(|id| block_name(id).to_string())) {
        draw_tip(&l, &text, mouse);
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
