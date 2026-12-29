//! Uretim: tarifler ve tarif kartindan uretim (envanterde basit tarifler,
//! calisma masasinda hepsi).
//!
//! Sekilli tarif (`shape`) malzemeleri dizilisle anlatir; dizilisin boyu
//! calisma masasi gerekip gerekmedigini belirler. Sekilsiz tarif (`shape`
//! None): `input.1` tane `input.0` (modlarin tarifleri boyle).
use super::Inventory;
use crate::blocks::*;

/// Dizilisin en buyuk kenari (calisma masasi)
const GRID: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    /// Sekilsiz tarifin malzemesi ve hucre sayisi (sekillide bilgi amacli:
    /// en cok kullanilan malzeme)
    pub input: (u8, u32),
    /// Sekilli tarif: satir satir esya (0 bos), `w` x `h` kismi gecerli
    pub shape: Option<Shape>,
    pub output: (u8, u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub cells: [[u8; GRID]; GRID],
    pub w: u8,
    pub h: u8,
}

impl Recipe {
    /// Sekilsiz tarif: `count` hucrede birer `id`
    pub const fn simple(id: u8, count: u32, output: (u8, u32)) -> Recipe {
        Recipe { input: (id, count), shape: None, output }
    }

    /// Sekilli tarif: `rows` satirlar, harfler `key` ile esyaya cevrilir
    /// (bosluk bos hucre)
    pub fn shaped(rows: &[&str], key: &[(char, u8)], output: (u8, u32)) -> Recipe {
        let mut cells = [[0u8; GRID]; GRID];
        let h = rows.len().min(GRID);
        let mut w = 0;
        for (y, row) in rows.iter().take(GRID).enumerate() {
            for (x, c) in row.chars().take(GRID).enumerate() {
                if let Some(&(_, id)) = key.iter().find(|(k, _)| *k == c) {
                    cells[y][x] = id;
                }
                w = w.max(x + 1);
            }
        }
        let shape = Shape { cells, w: w as u8, h: h as u8 };
        let main = shape.ingredients().into_iter().max_by_key(|&(_, n)| n).unwrap_or((0, 0));
        Recipe { input: main, shape: Some(shape), output }
    }

    /// Calisma masasi gerekiyor mu (2x2'ye sigmayan dizilis)
    pub fn needs_table(&self) -> bool {
        match &self.shape {
            Some(s) => s.w > 2 || s.h > 2,
            None => self.input.1 > 4,
        }
    }

    /// Malzemeler ve adetleri
    pub fn ingredients(&self) -> Vec<(u8, u32)> {
        match &self.shape {
            Some(s) => s.ingredients(),
            None => vec![self.input],
        }
    }
}

impl Shape {
    fn ingredients(&self) -> Vec<(u8, u32)> {
        let mut out: Vec<(u8, u32)> = Vec::new();
        for &id in self.cells.iter().flatten().filter(|&&id| id != 0) {
            match out.iter_mut().find(|(i, _)| *i == id) {
                Some(e) => e.1 += 1,
                None => out.push((id, 1)),
            }
        }
        out
    }
}

/// Oyunun kendi tarifleri (mod tarifleri bunlarin ardina eklenir)
pub fn vanilla_recipes() -> Vec<Recipe> {
    let mut v = vec![
        Recipe::simple(WOOD, 1, (PLANKS, 4)),
        Recipe::shaped(&["P", "P"], &[('P', PLANKS)], (STICK, 4)),
        Recipe::shaped(&["PP", "PP"], &[('P', PLANKS)], (CRAFTING_TABLE, 1)),
        Recipe::shaped(&["C", "S"], &[('C', COAL), ('S', STICK)], (TORCH, 4)),
    ];
    // Aletler: iki cubuk ust uste, ustlerine malzeme
    for (m, [pick, axe, shovel, hoe]) in [
        (PLANKS, [WOODEN_PICKAXE, WOODEN_AXE, WOODEN_SHOVEL, WOODEN_HOE]),
        (COBBLESTONE, [STONE_PICKAXE, STONE_AXE, STONE_SHOVEL, STONE_HOE]),
        (IRON_INGOT, [IRON_PICKAXE, IRON_AXE, IRON_SHOVEL, IRON_HOE]),
    ] {
        let key = [('M', m), ('S', STICK)];
        v.push(Recipe::shaped(&["MMM", " S ", " S "], &key, (pick, 1)));
        v.push(Recipe::shaped(&["MM", "MS", " S"], &key, (axe, 1)));
        v.push(Recipe::shaped(&["M", "S", "S"], &key, (shovel, 1)));
        v.push(Recipe::shaped(&["MM", " S", " S"], &key, (hoe, 1)));
    }
    v.extend([
        Recipe::shaped(&["CCC", "C C", "CCC"], &[('C', COBBLESTONE)], (FURNACE, 1)),
        Recipe::shaped(&["PPP", "P P", "PPP"], &[('P', PLANKS)], (CHEST, 1)),
        Recipe::shaped(&["PP", "PP", "PP"], &[('P', PLANKS)], (DOOR, 3)),
        Recipe::shaped(&["S S", "SSS", "S S"], &[('S', STICK)], (LADDER, 3)),
        Recipe::shaped(&["PPP", "PPP"], &[('P', PLANKS)], (BED, 1)),
        Recipe::simple(COAL, 9, (COAL_BLOCK, 1)),
        Recipe::simple(COAL_BLOCK, 1, (COAL, 9)),
    ]);
    v
}

/// Tum uretim tarifleri: oyunun kendileri + modlarin ekledikleri
pub fn recipes() -> &'static [Recipe] {
    crate::mods::registry().recipes()
}

/// Tarif kartinda secili tarif ve kac kez yapilacagi
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CraftPick {
    pub recipe: usize,
    pub times: u32,
}

impl Default for CraftPick {
    fn default() -> Self {
        CraftPick { recipe: 0, times: 1 }
    }
}

impl CraftPick {
    /// Malzemenin yettigi kez sayisi (en az 1: kartta hep bir adet yazar)
    pub fn clamped(self, inv: &Inventory, list: &[Recipe]) -> CraftPick {
        let recipe = self.recipe.min(list.len().saturating_sub(1));
        let most = list.get(recipe).map_or(0, |r| r.times(inv)).max(1);
        CraftPick { recipe, times: self.times.clamp(1, most) }
    }
}

impl Recipe {
    /// Envanterdeki malzeme kac kez yeter
    pub fn times(&self, inv: &Inventory) -> u32 {
        self.ingredients().iter().map(|&(id, n)| inv.count_of(id) / n.max(1)).min().unwrap_or(0)
    }

    /// Simdi yapilabilir mi. `table`: calisma masasi acik
    pub fn can_make(&self, inv: &Inventory, table: bool) -> bool {
        (table || !self.needs_table()) && self.times(inv) > 0
    }

    /// En fazla `times` kez uretir, sonuc envantere girer. Malzeme bitince ya
    /// da sonuca yer kalmayinca durur. Kac kez uretildigini dondurur.
    pub fn craft(&self, inv: &mut Inventory, times: u32, table: bool) -> u32 {
        let mut made = 0;
        while made < times && self.can_make(inv, table) {
            let mut after = inv.clone();
            for (id, n) in self.ingredients() {
                after.remove(id, n);
            }
            if after.add(self.output.0, self.output.1) > 0 {
                break;
            }
            *inv = after;
            made += 1;
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::Stack;

    fn recipe(id: u8) -> Recipe {
        vanilla_recipes().into_iter().find(|r| r.output.0 == id).unwrap()
    }

    #[test]
    fn table_is_needed_only_for_big_recipes() {
        for id in [PLANKS, STICK, CRAFTING_TABLE, TORCH, COAL] {
            assert!(!recipe(id).needs_table(), "{id}");
        }
        for id in [WOODEN_PICKAXE, STONE_AXE, IRON_SHOVEL, FURNACE, CHEST, BED, COAL_BLOCK] {
            assert!(recipe(id).needs_table(), "{id}");
        }
        assert_eq!(recipe(STONE_PICKAXE).ingredients(), vec![(COBBLESTONE, 3), (STICK, 2)]);
    }

    #[test]
    fn crafting_takes_materials_and_stops_when_they_run_out() {
        let mut inv = Inventory::new();
        inv.add(COBBLESTONE, 10);
        inv.add(STICK, 5);
        let pick = recipe(STONE_PICKAXE);
        assert_eq!(pick.times(&inv), 2);
        assert_eq!(pick.craft(&mut inv, 1, false), 0, "masa yok");
        assert_eq!(pick.craft(&mut inv, 9, true), 2);
        assert_eq!((inv.count_of(COBBLESTONE), inv.count_of(STICK), inv.count_of(STONE_PICKAXE)), (4, 1, 2));
        // Dort tahta bir odundan
        inv.add(WOOD, 3);
        assert_eq!(recipe(PLANKS).craft(&mut inv, 2, false), 2);
        assert_eq!((inv.count_of(WOOD), inv.count_of(PLANKS)), (1, 8));
    }

    #[test]
    fn full_inventory_keeps_materials() {
        let mut inv = Inventory::new();
        inv.slots = [Some(Stack::new(DIRT, 64)); crate::survival::INVENTORY_SLOTS];
        inv.slots[3] = Some(Stack::new(WOOD, 5));
        assert_eq!(recipe(PLANKS).craft(&mut inv, 1, false), 0);
        assert_eq!(inv.count_of(WOOD), 5);
    }

    #[test]
    fn pick_is_clamped_to_materials() {
        let list = vanilla_recipes();
        let mut inv = Inventory::new();
        let pick = CraftPick { recipe: 0, times: 50 };
        assert_eq!(pick.clamped(&inv, &list).times, 1);
        inv.add(WOOD, 7);
        assert_eq!(pick.clamped(&inv, &list).times, 7);
        assert_eq!(CraftPick { recipe: 999, times: 1 }.clamped(&inv, &list).recipe, list.len() - 1);
    }
}
