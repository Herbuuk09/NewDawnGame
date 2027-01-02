//! Envanter ekraninin yerlesimi: panellerin ve yuvalarin yeri, tarif / palet
//! kaydirmasi ve farenin ustundeki hedefin bulunmasi. Olculer 900 piksel
//! yuksek ekrana gore verilir, ekranla birlikte buyuyup kuculur.
use crate::survival::{recipes, SortMode, BAG_COLS, HOTBAR_SLOTS, INVENTORY_SLOTS};
use crate::touch::mouse_wheel;
use crate::ui::hud::group_of;
use crate::ui::pixel_art::Pen;
use macroquad::prelude::*;

const WINDOW: (f32, f32) = (1312.0, 812.0);
/// Paneller (pencereye gore x, y, genislik, yukseklik)
pub(super) const CHARACTER: Rect = Rect::new(0.0, 0.0, 440.0, 812.0);
/// Uretim; firin, sandik, ceset ve yaratici paleti de burada acilir
pub(super) const TOP: Rect = Rect::new(456.0, 0.0, 856.0, 368.0);
pub(super) const BAG: Rect = Rect::new(456.0, 384.0, 856.0, 344.0);
pub(super) const STRIP: Rect = Rect::new(456.0, 740.0, 856.0, 72.0);
/// Karakterin durdugu alan
pub(super) const PORTRAIT: Rect = Rect::new(92.0, 20.0, 256.0, 444.0);
/// Altigen dugmelerin alani
pub(super) const BUTTONS: Rect = Rect::new(24.0, 572.0, 392.0, 176.0);
/// Tarif karti
pub(super) const CARD: Rect = Rect::new(852.0, 28.0, 432.0, 312.0);

pub(super) const SLOT: f32 = 80.0;
const STEP: f32 = 88.0;
pub(super) const EQUIP_SLOT: f32 = 64.0;
pub(super) const STRIP_SLOT: f32 = 56.0;
pub(super) const CORPSE_SLOT: f32 = 64.0;

pub(super) const RECIPE_COLS: usize = 4;
pub(super) const PALETTE_COLS: usize = 9;
/// Tarif ve palet listesinin gorunen satirlari
pub(super) const LIST_ROWS: usize = 3;

thread_local! {
    /// Tarif / palet listesi kac satir asagi kaydirildi
    static SCROLL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn palette() -> &'static [u8] {
    crate::mods::registry().palette()
}

/// Ekrandaki yerlesim
#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub k: f32,
    pub pen: Pen,
    origin: Vec2,
}

impl Layout {
    pub fn new(w: f32, h: f32) -> Self {
        let k = (h / 900.0).min(w / 1360.0).max(0.4);
        let origin = (vec2(w - WINDOW.0 * k, h - WINDOW.1 * k) / 2.0).round().max(Vec2::ZERO);
        Layout { k, pen: Pen::new(k), origin }
    }

    pub fn screen() -> Self {
        Self::new(screen_width(), screen_height())
    }

    /// Penceredeki noktanin ekrandaki yeri
    pub fn at(&self, x: f32, y: f32) -> Vec2 {
        self.origin + (vec2(x, y) * self.k).round()
    }

    pub fn rect(&self, r: Rect) -> Rect {
        let p = self.at(r.x, r.y);
        Rect::new(p.x, p.y, self.pen.snap(r.w * self.k), self.pen.snap(r.h * self.k))
    }

    /// Yuvanin ekrandaki boyu
    pub fn size(&self, slot: f32) -> f32 {
        self.pen.snap(slot * self.k)
    }

    fn cell(&self, i: usize, cols: usize, x: f32, y: f32, step: f32) -> Vec2 {
        self.at(x + (i % cols) as f32 * step, y + (i / cols) as f32 * step)
    }

    /// Envanter yuvasi: 0..13 hizli erisim, sonrasi canta
    pub fn slot(&self, slot: usize) -> (Vec2, f32) {
        if slot < HOTBAR_SLOTS {
            let x = STRIP.x + 24.0 + slot as f32 * 60.0 + group_of(slot) as f32 * 16.0;
            (self.at(x, STRIP.y + 8.0), self.size(STRIP_SLOT))
        } else {
            (self.cell(slot - HOTBAR_SLOTS, BAG_COLS, BAG.x + 124.0, BAG.y + 64.0, STEP), self.size(SLOT))
        }
    }

    /// Tarif listesinin `i`. gorunen kutusu
    pub fn recipe(&self, i: usize) -> Vec2 {
        self.cell(i, RECIPE_COLS, TOP.x + 28.0, TOP.y + 62.0, STEP)
    }

    /// Palet kutusu ve sandik yuvasi (9 x 3)
    pub fn wide(&self, i: usize) -> Vec2 {
        self.cell(i, PALETTE_COLS, TOP.x + 36.0, TOP.y + 62.0, STEP)
    }

    /// Ceset yuvasi (10 x 4)
    pub fn corpse(&self, i: usize) -> Vec2 {
        self.cell(i, 10, TOP.x + 81.0, TOP.y + 64.0, 70.0)
    }

    /// Firin yuvasi: 0 pisecek esya, 1 yakit, 2 cikti
    pub fn furnace(&self, k: u8) -> Vec2 {
        let (x, y) = [(270.0, 62.0), (270.0, 238.0), (540.0, 150.0)][k.min(2) as usize];
        self.at(TOP.x + x, TOP.y + y)
    }

    /// Eksi, arti ve Uret dugmeleri
    pub fn craft_buttons(&self) -> [Rect; 3] {
        let y = CARD.y + 244.0;
        [(24.0, 44.0), (120.0, 44.0), (180.0, 228.0)].map(|(x, w)| self.rect(Rect::new(CARD.x + x, y, w, 44.0)))
    }

    pub fn sort_buttons(&self) -> [(SortMode, Rect); 3] {
        let at = |i: f32| self.rect(Rect::new(BAG.x + 24.0 + i * 52.0, BAG.y + 16.0, 44.0, 36.0));
        [(SortMode::Rows, at(0.0)), (SortMode::Columns, at(1.0)), (SortMode::Groups, at(2.0))]
    }

    /// Altigen dugmenin ortasi
    pub fn hexagon(&self, i: usize) -> Vec2 {
        self.at(100.0 + 120.0 * i as f32, 656.0)
    }

    /// Takilan esya yuvasi: 0..4 zirh (solda), 4..8 taki (sagda)
    pub fn equip(&self, i: usize) -> Vec2 {
        self.at(if i < 4 { 16.0 } else { 360.0 }, 36.0 + (i % 4) as f32 * 116.0)
    }
}

/// Su an gorunen ogeler: (genel sira, oge)
pub(super) fn visible<T>(list: &[T], cols: usize) -> impl Iterator<Item = (usize, &T)> {
    let max = list.len().div_ceil(cols).saturating_sub(LIST_ROWS);
    let start = SCROLL.with(|s| s.get()).min(max) * cols;
    list.iter().enumerate().skip(start).take(cols * LIST_ROWS)
}

/// Fare ust panelin ustundeyken tekerlek satir kaydirir. Kayacak satir varsa
/// (ilk satir, gorunen, toplam) doner.
pub(super) fn scroll_list(l: &Layout, mouse: Vec2, len: usize, cols: usize) -> Option<(usize, usize, usize)> {
    let rows = len.div_ceil(cols);
    let max = rows.saturating_sub(LIST_ROWS);
    let mut s = SCROLL.with(|c| c.get()).min(max);
    if l.rect(TOP).contains(mouse) {
        let wheel = mouse_wheel().1;
        if wheel < 0.0 {
            s = (s + 1).min(max);
        } else if wheel > 0.0 {
            s = s.saturating_sub(1);
        }
    }
    SCROLL.with(|c| c.set(s));
    (max > 0).then_some((s, LIST_ROWS, rows))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InventoryTarget {
    Slot(usize),
    /// Cantayi duzenleme dugmesi
    Sort(SortMode),
    Palette(u8),
    /// Tarif listesinden secim
    Recipe(usize),
    /// Uretilecek adet: eksi / arti
    CraftLess,
    CraftMore,
    /// "Uret"
    Craft,
    Furnace(u8),
    /// Sandik / ceset yuvasi
    Chest(u8),
}

/// Envanter ekraninin sag ust bolumunde ne var?
#[derive(Clone, Copy, PartialEq)]
pub enum InventoryPanel {
    /// Yaratici mod: blok paleti
    Creative,
    /// Hayatta kalma: tarif karti (calisma masasinda buyuk tarifler de)
    Crafting,
    /// Acik firin
    Furnace,
    /// Acik sandik
    Chest,
    /// Acik ceset / iskelet
    Corpse,
}

impl InventoryPanel {
    /// Fare envanter penceresinin icinde mi? Disarida elde yiginla tiklamak
    /// esyayi yere atar (app/gameplay.rs).
    pub fn window_contains(mouse: Vec2) -> bool {
        Layout::screen().rect(Rect::new(0.0, 0.0, WINDOW.0, WINDOW.1)).contains(mouse)
    }
}

/// Farenin ustunde oldugu envanter ogesi
pub fn inventory_target_at(mouse: Vec2, panel: InventoryPanel) -> Option<InventoryTarget> {
    target_at(&Layout::screen(), mouse, panel)
}

fn target_at(l: &Layout, mouse: Vec2, panel: InventoryPanel) -> Option<InventoryTarget> {
    let inside = |at: Vec2, size: f32| Rect::new(at.x, at.y, size, size).contains(mouse);
    if let Some((mode, _)) = l.sort_buttons().into_iter().find(|(_, r)| r.contains(mouse)) {
        return Some(InventoryTarget::Sort(mode));
    }
    let slot = (0..INVENTORY_SLOTS).find(|&i| {
        let (at, size) = l.slot(i);
        inside(at, size)
    });
    if let Some(i) = slot {
        return Some(InventoryTarget::Slot(i));
    }
    let size = l.size(SLOT);
    match panel {
        InventoryPanel::Creative => visible(palette(), PALETTE_COLS)
            .enumerate()
            .find(|(at, _)| inside(l.wide(*at), size))
            .map(|(_, (_, id))| InventoryTarget::Palette(*id)),
        InventoryPanel::Crafting => {
            let button = l.craft_buttons().iter().position(|r| r.contains(mouse));
            if let Some(i) = button {
                return Some([InventoryTarget::CraftLess, InventoryTarget::CraftMore, InventoryTarget::Craft][i]);
            }
            visible(recipes(), RECIPE_COLS)
                .enumerate()
                .find(|(at, _)| inside(l.recipe(*at), size))
                .map(|(_, (i, _))| InventoryTarget::Recipe(i))
        }
        InventoryPanel::Chest => {
            (0..crate::survival::CHEST_SLOTS).find(|&i| inside(l.wide(i), size)).map(|i| InventoryTarget::Chest(i as u8))
        }
        InventoryPanel::Corpse => {
            let size = l.size(CORPSE_SLOT);
            (0..crate::protocol::CORPSE_SLOT_COUNT).find(|&i| inside(l.corpse(i), size)).map(|i| InventoryTarget::Chest(i as u8))
        }
        InventoryPanel::Furnace => (0..3).find(|&k| inside(l.furnace(k), size)).map(InventoryTarget::Furnace),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENS: [(f32, f32); 6] = [(800.0, 600.0), (1024.0, 768.0), (1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0), (2560.0, 1440.0)];

    #[test]
    fn window_fits_and_slots_stay_in_their_panels() {
        for (w, h) in SCREENS {
            let l = Layout::new(w, h);
            let end = l.at(WINDOW.0, WINDOW.1);
            assert!(end.x <= w + 1.0 && end.y <= h + 1.0, "{w}x{h}");
            let within = |panel: Rect, at: Vec2, size: f32| {
                let r = l.rect(panel);
                at.x >= r.x && at.y >= r.y && at.x + size <= r.right() + 1.0 && at.y + size <= r.bottom() + 1.0
            };
            for i in 0..INVENTORY_SLOTS {
                let (at, size) = l.slot(i);
                assert!(within(if i < HOTBAR_SLOTS { STRIP } else { BAG }, at, size), "{w}x{h} yuva {i}");
            }
            assert!((0..27).all(|i| within(TOP, l.wide(i), l.size(SLOT))));
            assert!((0..40).all(|i| within(TOP, l.corpse(i), l.size(CORPSE_SLOT))));
            assert!((0..3).all(|k| within(TOP, l.furnace(k), l.size(SLOT))));
            assert!(l.craft_buttons().iter().all(|r| within(CARD, r.point(), 0.0) && within(CARD, vec2(r.right(), r.bottom()), 0.0)));
            assert!((0..8).all(|i| within(CHARACTER, l.equip(i), l.size(EQUIP_SLOT))));
        }
    }

    #[test]
    fn every_slot_is_found_under_the_mouse() {
        for (w, h) in SCREENS {
            let l = Layout::new(w, h);
            for i in 0..INVENTORY_SLOTS {
                let (at, size) = l.slot(i);
                let found = target_at(&l, at + Vec2::splat(size / 2.0), InventoryPanel::Crafting);
                assert_eq!(found, Some(InventoryTarget::Slot(i)), "{w}x{h}");
            }
            let craft = l.craft_buttons()[2].center();
            assert_eq!(target_at(&l, craft, InventoryPanel::Crafting), Some(InventoryTarget::Craft));
            assert_eq!(target_at(&l, craft, InventoryPanel::Corpse).map(|t| matches!(t, InventoryTarget::Chest(_))), Some(true));
        }
    }
}
