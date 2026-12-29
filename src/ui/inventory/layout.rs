//! Envanter ekraninin yerlesimi: olculer, yuva / kutu konumlari, uretim
//! kutusu kaydirmasi ve farenin ustundeki hedefin bulunmasi.
use crate::survival::{recipes, HOTBAR_SLOTS, INVENTORY_SLOTS};
use crate::ui::hud::group_of;
use crate::ui::widgets::{hit, UI_MUTED};
use macroquad::prelude::*;
/// Envanter ekraninin yerlesimi
// Ana cerceve: solda karakter sutunu, sagda uretim kutusu + 24 yuvali canta.
// Cercevenin altinda ayrica hizli erisim cubugu seridi var.
pub(super) const INV_W: f32 = 880.0;
pub(super) const INV_H: f32 = 520.0;
/// Hizli erisim seridinin yuksekligi (cercevenin altinda)
pub(super) const INV_STRIP_H: f32 = 92.0;
pub(super) const INV_SLOT: f32 = 52.0;
const INV_STEP: f32 = 57.0;
/// Sol sutunun genisligi (ayirici cizgi)
pub(super) const INV_LEFT_W: f32 = 270.0;
/// Uretim kutusu (cerceveye gore x, y, genislik, yukseklik)
pub(super) const CRAFT_BOX: (f32, f32, f32, f32) = (290.0, 20.0, 370.0, 250.0);
/// Canta kutusu
pub(super) const BAG_BOX: (f32, f32, f32, f32) = (290.0, 286.0, 570.0, 214.0);
/// Sandik kutusu (uretim kutusu ve baslik alani yerine, canta genisliginde)
pub(super) const CHEST_BOX: (f32, f32, f32, f32) = (290.0, 20.0, 570.0, 250.0);
const CHEST_COLS: usize = 9;
const BAG_COLS: usize = 8;
/// Uretim tarifi dugmeleri
pub(super) const RECIPE_W: f32 = 168.0;
pub(super) const RECIPE_H: f32 = 46.0;

pub(super) fn inventory_origin() -> (f32, f32) {
    (
        (screen_width() - INV_W) * 0.5,
        ((screen_height() - INV_H - INV_STRIP_H) * 0.5).max(4.0),
    )
}

/// Kutunun ekrandaki sol ust kosesi
pub(super) fn box_origin(b: (f32, f32, f32, f32)) -> (f32, f32) {
    let (x, y) = inventory_origin();
    (x + b.0, y + b.1)
}

/// Gruplar (alet / blok / diger) arasindaki bosluk
const HOTBAR_GROUP_GAP: f32 = 16.0;

/// Envanterdeki hizli erisim satirinin x'i: oyun ici cubukla ayni gruplar
pub(super) fn inventory_hotbar_x(slot: usize) -> f32 {
    let (x, _) = inventory_origin();
    let total = HOTBAR_SLOTS as f32 * INV_SLOT
        + (HOTBAR_SLOTS - 3) as f32 * (INV_STEP - INV_SLOT)
        + 2.0 * HOTBAR_GROUP_GAP;
    let g = group_of(slot);
    x + (INV_W - total) / 2.0
        + slot as f32 * INV_SLOT
        + (slot - g) as f32 * (INV_STEP - INV_SLOT)
        + g as f32 * HOTBAR_GROUP_GAP
}

/// Envanter yuvasinin ekrandaki sol ust kosesi (0..13 hizli erisim, 13..37 canta)
pub(super) fn inventory_slot_pos(slot: usize) -> (f32, f32) {
    let (_, y) = inventory_origin();
    if slot < HOTBAR_SLOTS {
        (inventory_hotbar_x(slot), y + INV_H + 34.0)
    } else {
        let (bx, by) = box_origin(BAG_BOX);
        let rows = (INVENTORY_SLOTS - HOTBAR_SLOTS).div_ceil(BAG_COLS);
        let gw = BAG_COLS as f32 * INV_STEP - 5.0;
        let gh = rows as f32 * INV_STEP - 5.0;
        let gx = bx + (BAG_BOX.2 - gw) / 2.0;
        let gy = by + 14.0 + (BAG_BOX.3 - gh) / 2.0;
        let i = slot - HOTBAR_SLOTS;
        (
            gx + (i % BAG_COLS) as f32 * INV_STEP,
            gy + (i / BAG_COLS) as f32 * INV_STEP,
        )
    }
}

// ---- Palet / tarif listesi kaydirma (modlar eklendikce kutuya sigmayabilir)
pub(super) const PALETTE_COLS: usize = 6;
pub(super) const PALETTE_ROWS: usize = 3;
pub(super) const RECIPE_COLS: usize = 2;
pub(super) const RECIPE_ROWS: usize = 3;

thread_local! {
    /// Uretim kutusunda kac satir asagi kaydirildi
    static PANEL_SCROLL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Uretim kutusunda tarif kitabi acik mi (degilse izgara)
    static BOOK_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tarif kitabi acik mi
pub fn book_open() -> bool {
    BOOK_OPEN.with(|b| b.get())
}

pub fn set_book_open(open: bool) {
    BOOK_OPEN.with(|b| b.set(open));
}

fn panel_scroll() -> usize {
    PANEL_SCROLL.with(|s| s.get())
}

pub(super) fn palette() -> &'static [u8] {
    crate::mods::registry().palette()
}

/// Su an gorunen ogeler: (genel sira, oge)
pub(super) fn visible<T>(
    list: &[T],
    cols: usize,
    rows: usize,
) -> impl Iterator<Item = (usize, &T)> {
    let start = panel_scroll() * cols;
    list.iter().enumerate().skip(start).take(cols * rows)
}

/// Fare uretim kutusunun ustundeyken tekerlek satir kaydirir
pub(super) fn scroll_panel(mouse: Vec2, len: usize, cols: usize, rows: usize) {
    let max = len.div_ceil(cols).saturating_sub(rows);
    let (bx, by) = box_origin(CRAFT_BOX);
    let mut s = panel_scroll().min(max);
    if hit(mouse, bx, by, CRAFT_BOX.2, CRAFT_BOX.3) {
        let wheel = mouse_wheel().1;
        if wheel < 0.0 {
            s = (s + 1).min(max);
        } else if wheel > 0.0 {
            s = s.saturating_sub(1);
        }
    }
    PANEL_SCROLL.with(|c| c.set(s));
    if max > 0 {
        // Sayfa gostergesi (sag alt koseye yasli)
        let label = format!("{}/{}", s + 1, max + 1);
        let lw = crate::theme::text_width(&label, 16.0);
        crate::theme::text(
            &label,
            bx + CRAFT_BOX.2 - 12.0 - lw,
            by + CRAFT_BOX.3 - 8.0,
            16.0,
            UI_MUTED,
        );
    }
}

pub(super) fn palette_slot_pos(i: usize) -> (f32, f32) {
    let i = i.saturating_sub(panel_scroll() * PALETTE_COLS);
    let (bx, by) = box_origin(CRAFT_BOX);
    (
        bx + 14.0 + (i % 6) as f32 * INV_STEP,
        by + 48.0 + (i / 6) as f32 * INV_STEP,
    )
}

pub(super) fn recipe_pos(i: usize) -> (f32, f32) {
    let i = i.saturating_sub(panel_scroll() * RECIPE_COLS);
    let (bx, by) = box_origin(CRAFT_BOX);
    (
        bx + 10.0 + (i % 2) as f32 * (RECIPE_W + 8.0),
        by + 50.0 + (i / 2) as f32 * (RECIPE_H + 8.0),
    )
}

/// Uretim izgarasi hucresi (3x3 dizide sira; `size` 2 ya da 3)
pub(super) fn grid_slot_pos(i: usize, size: usize) -> (f32, f32) {
    let (bx, by) = box_origin(CRAFT_BOX);
    let top = by + 48.0 + (3 - size) as f32 * INV_STEP / 2.0;
    (bx + 24.0 + (i % 3) as f32 * INV_STEP, top + (i / 3) as f32 * INV_STEP)
}

/// Uretim sonucu yuvasi
pub(super) fn grid_output_pos() -> (f32, f32) {
    let (bx, by) = box_origin(CRAFT_BOX);
    (bx + 24.0 + 3.0 * INV_STEP + 76.0, by + 48.0 + INV_STEP)
}

/// Tarif kitabi / izgara dugmesi (uretim kutusunun sag ustu)
pub(super) fn book_button_rect() -> (f32, f32, f32, f32) {
    let (bx, by) = box_origin(CRAFT_BOX);
    (bx + CRAFT_BOX.2 - 112.0, by + 8.0, 98.0, 26.0)
}

/// Sandik yuvasi
pub(super) fn chest_slot_pos(i: usize) -> (f32, f32) {
    let (bx, by) = box_origin(CHEST_BOX);
    let gw = CHEST_COLS as f32 * INV_STEP - 5.0;
    let gx = bx + (CHEST_BOX.2 - gw) / 2.0;
    (gx + (i % CHEST_COLS) as f32 * INV_STEP, by + 48.0 + (i / CHEST_COLS) as f32 * INV_STEP)
}

const CORPSE_COLS: usize = 10;
/// Ceset yuvalari 40 tane: sandiginkinden kucuk
pub(super) const CORPSE_SLOT: f32 = 44.0;

/// Ceset yuvasi (sandik kutusunda, 10 x 4)
pub(super) fn corpse_slot_pos(i: usize) -> (f32, f32) {
    const STEP: f32 = CORPSE_SLOT + 5.0;
    let (bx, by) = box_origin(CHEST_BOX);
    let gx = bx + (CHEST_BOX.2 - (CORPSE_COLS as f32 * STEP - 5.0)) / 2.0;
    (gx + (i % CORPSE_COLS) as f32 * STEP, by + 44.0 + (i / CORPSE_COLS) as f32 * STEP)
}

/// Firin yuvalari: 0 = pisecek esya, 1 = yakit, 2 = cikti
pub(super) fn furnace_slot_pos(k: u8) -> (f32, f32) {
    let (bx, by) = box_origin(CRAFT_BOX);
    match k {
        0 => (bx + 80.0, by + 48.0),
        1 => (bx + 80.0, by + 166.0),
        _ => (bx + 270.0, by + 107.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InventoryTarget {
    Slot(usize),
    /// Cantanin "Duzenle" dugmesi
    Sort,
    Palette(u8),
    Recipe(usize),
    Furnace(u8),
    /// Uretim izgarasi hucresi (3x3 dizide sira)
    Grid(u8),
    /// Uretim sonucu
    GridOutput,
    /// Tarif kitabi / izgara gecisi
    Book,
    /// Sandik / ceset yuvasi
    Chest(u8),
}

/// Envanter ekraninin sag ust bolumunde ne var?
#[derive(Clone, Copy, PartialEq)]
pub enum InventoryPanel {
    /// Yaratici mod: blok paleti
    Creative,
    /// Hayatta kalma: 2x2 uretim izgarasi (envanter)
    Crafting,
    /// Calisma masasi: 3x3 uretim izgarasi
    Table,
    /// Acik firin
    Furnace,
    /// Acik sandik
    Chest,
    /// Acik ceset / iskelet
    Corpse,
}

impl InventoryPanel {
    /// Uretim izgarasinin boyu (izgarasi olmayan panelde None)
    pub fn grid_size(self) -> Option<usize> {
        match self {
            InventoryPanel::Crafting => Some(2),
            InventoryPanel::Table => Some(3),
            _ => None,
        }
    }
}

/// Fare envanter penceresinin (ana cerceve + alttaki hizli erisim seridi)
/// icinde mi? Disarida elde yiginla tiklamak esyayi yere atar (app/gameplay.rs).
pub fn inventory_window_contains(mouse: Vec2) -> bool {
    let (x, y) = inventory_origin();
    mouse.x >= x && mouse.x < x + INV_W && mouse.y >= y && mouse.y < y + INV_H + INV_STRIP_H
}

impl InventoryPanel {
    /// `inventory_window_contains` (layout modulu disariya sadece bu turleri
    /// acar; ui/inventory/mod.rs fonksiyonu da disari acarsa dogrudan o kullanilabilir)
    pub fn window_contains(mouse: Vec2) -> bool {
        inventory_window_contains(mouse)
    }
}

/// Cantanin "Duzenle" dugmesi (x, y, genislik, yukseklik)
pub(super) fn sort_button_rect() -> (f32, f32, f32, f32) {
    let (bx, by) = box_origin(BAG_BOX);
    (bx + BAG_BOX.2 - 112.0, by + 8.0, 98.0, 26.0)
}

/// Farenin ustunde oldugu envanter yuvasi
pub fn inventory_target_at(mouse: Vec2, panel: InventoryPanel) -> Option<InventoryTarget> {
    let inside = |(sx, sy): (f32, f32)| {
        mouse.x >= sx && mouse.x < sx + INV_SLOT && mouse.y >= sy && mouse.y < sy + INV_SLOT
    };
    let (sx, sy, sw, sh) = sort_button_rect();
    if hit(mouse, sx, sy, sw, sh) {
        return Some(InventoryTarget::Sort);
    }
    for slot in 0..INVENTORY_SLOTS {
        if inside(inventory_slot_pos(slot)) {
            return Some(InventoryTarget::Slot(slot));
        }
    }
    match panel {
        InventoryPanel::Creative => {
            for (i, id) in visible(palette(), PALETTE_COLS, PALETTE_ROWS) {
                if inside(palette_slot_pos(i)) {
                    return Some(InventoryTarget::Palette(*id));
                }
            }
        }
        InventoryPanel::Crafting | InventoryPanel::Table => {
            let (bx, byy, bw, bh) = book_button_rect();
            if hit(mouse, bx, byy, bw, bh) {
                return Some(InventoryTarget::Book);
            }
            if book_open() {
                for (i, _) in visible(recipes(), RECIPE_COLS, RECIPE_ROWS) {
                    let (rx, ry) = recipe_pos(i);
                    if hit(mouse, rx, ry, RECIPE_W, RECIPE_H) {
                        return Some(InventoryTarget::Recipe(i));
                    }
                }
            } else {
                let size = panel.grid_size().unwrap_or(2);
                for i in 0..9 {
                    if i % 3 < size && i / 3 < size && inside(grid_slot_pos(i, size)) {
                        return Some(InventoryTarget::Grid(i as u8));
                    }
                }
                if inside(grid_output_pos()) {
                    return Some(InventoryTarget::GridOutput);
                }
            }
        }
        InventoryPanel::Chest => {
            for i in 0..crate::survival::CHEST_SLOTS {
                if inside(chest_slot_pos(i)) {
                    return Some(InventoryTarget::Chest(i as u8));
                }
            }
        }
        InventoryPanel::Corpse => {
            for i in 0..crate::protocol::CORPSE_SLOT_COUNT {
                let (sx, sy) = corpse_slot_pos(i);
                if hit(mouse, sx, sy, CORPSE_SLOT, CORPSE_SLOT) {
                    return Some(InventoryTarget::Chest(i as u8));
                }
            }
        }
        InventoryPanel::Furnace => {
            for k in 0..3u8 {
                if inside(furnace_slot_pos(k)) {
                    return Some(InventoryTarget::Furnace(k));
                }
            }
        }
    }
    None
}
