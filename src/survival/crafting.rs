//! Uretim: sekilli tarifler ve uretim izgarasi (envanterde 2x2, calisma
//! masasinda 3x3).
//!
//! Sekilli tarif (`shape`): esyalar izgarada bu dizilisle durmali; dizilis
//! izgaranin herhangi bir yerinde olabilir, yatay aynasi da gecer (balta).
//! Sekilsiz tarif (`shape` None): izgarada sadece `input.0` vardir, `input.1`
//! hucrede birer tane (modlarin tarifleri boyle: "4 parca -> 1 blok").
use super::{Inventory, Stack};
use crate::blocks::*;

/// En buyuk izgara (calisma masasi)
pub const GRID: usize = 3;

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

    /// 3x3 izgara (calisma masasi) gerekiyor mu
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

    /// Aynasi (yatay)
    fn mirrored(&self) -> Shape {
        let mut m = *self;
        for y in 0..self.h as usize {
            for x in 0..self.w as usize {
                m.cells[y][x] = self.cells[y][self.w as usize - 1 - x];
            }
        }
        m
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

/// Uretim izgarasi: `size` 2 (envanter) ya da 3 (calisma masasi); hucreler
/// satir satir 3x3 dizide (2x2'de sol ust kosedeki 4 hucre).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CraftGrid {
    pub cells: [Option<Stack>; GRID * GRID],
    pub size: usize,
}

impl CraftGrid {
    pub fn new(size: usize) -> CraftGrid {
        CraftGrid { cells: [None; GRID * GRID], size: size.clamp(2, GRID) }
    }

    /// Hucre bu izgarada kullanilir mi (2x2'de ust sol kose)
    pub fn usable(&self, i: usize) -> bool {
        i < GRID * GRID && i % GRID < self.size && i / GRID < self.size
    }

    fn ids(&self) -> [[u8; GRID]; GRID] {
        let mut g = [[0u8; GRID]; GRID];
        for (i, c) in self.cells.iter().enumerate() {
            if self.usable(i) {
                g[i / GRID][i % GRID] = c.map_or(0, |s| s.id);
            }
        }
        g
    }

    /// Izgaradaki dizilise uyan tarif
    pub fn matching<'a>(&self, list: &'a [Recipe]) -> Option<&'a Recipe> {
        let g = self.ids();
        let filled: Vec<(usize, usize)> =
            (0..GRID).flat_map(|y| (0..GRID).map(move |x| (x, y))).filter(|&(x, y)| g[y][x] != 0).collect();
        if filled.is_empty() {
            return None;
        }
        let (x0, x1) = (filled.iter().map(|p| p.0).min()?, filled.iter().map(|p| p.0).max()?);
        let (y0, y1) = (filled.iter().map(|p| p.1).min()?, filled.iter().map(|p| p.1).max()?);
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        let fits = |s: &Shape| {
            s.w as usize == w
                && s.h as usize == h
                && (0..h).all(|y| (0..w).all(|x| s.cells[y][x] == g[y0 + y][x0 + x]))
        };
        list.iter().find(|r| {
            if r.needs_table() && self.size < GRID {
                return false;
            }
            match &r.shape {
                Some(s) => fits(s) || fits(&s.mirrored()),
                None => filled.len() as u32 == r.input.1 && filled.iter().all(|&(x, y)| g[y][x] == r.input.0),
            }
        })
    }

    /// Uretilen sonuc (cikti yuvasinda gorunen)
    pub fn output(&self, list: &[Recipe]) -> Option<Stack> {
        self.matching(list).map(|r| Stack::new(r.output.0, r.output.1))
    }

    /// Bir kez uretir: her dolu hucreden bir tane gider, sonuc doner
    pub fn take_output(&mut self, list: &[Recipe]) -> Option<Stack> {
        let out = self.output(list)?;
        for (i, c) in self.cells.iter_mut().enumerate() {
            if !(i % GRID < self.size && i / GRID < self.size) {
                continue;
            }
            if let Some(s) = c {
                s.count -= 1;
                if s.count == 0 {
                    *c = None;
                }
            }
        }
        Some(out)
    }

    /// Izgaradaki her sey (kapaninca envantere doner)
    pub fn drain(&mut self) -> Vec<Stack> {
        self.cells.iter_mut().filter_map(|c| c.take()).collect()
    }

    /// Tarifin malzemelerini envanterden izgaraya dizer (once izgaradakiler
    /// envantere doner). Malzeme yetmiyorsa hicbir sey degismez: false.
    pub fn fill_from(&mut self, inv: &mut Inventory, r: &Recipe) -> bool {
        if r.needs_table() && self.size < GRID {
            return false;
        }
        for s in self.drain() {
            if let Some(rest) = inv.add_stack(s) {
                // Sigmadi: geri koy, dokunma
                self.cells[0] = Some(rest);
                return false;
            }
        }
        if r.ingredients().iter().any(|&(id, n)| inv.count_of(id) < n) {
            return false;
        }
        match &r.shape {
            Some(s) => {
                for y in 0..s.h as usize {
                    for x in 0..s.w as usize {
                        let id = s.cells[y][x];
                        if id != 0 {
                            inv.remove(id, 1);
                            self.cells[y * GRID + x] = Some(Stack::new(id, 1));
                        }
                    }
                }
            }
            None => {
                let cells: Vec<usize> = (0..GRID * GRID).filter(|&i| self.usable(i)).take(r.input.1 as usize).collect();
                for i in cells {
                    inv.remove(r.input.0, 1);
                    self.cells[i] = Some(Stack::new(r.input.0, 1));
                }
            }
        }
        true
    }

    /// Envanterdeki malzemelerle bu tarif yapilabilir mi (izgara boyu dahil)
    pub fn can_make(&self, inv: &Inventory, r: &Recipe) -> bool {
        let in_grid = |id: u8| self.cells.iter().flatten().filter(|s| s.id == id).map(|s| s.count).sum::<u32>();
        (!r.needs_table() || self.size >= GRID)
            && (r.shape.is_some() || r.input.1 as usize <= self.size * self.size)
            && r.ingredients().iter().all(|&(id, n)| inv.count_of(id) + in_grid(id) >= n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(size: usize, cells: &[(usize, u8)]) -> CraftGrid {
        let mut g = CraftGrid::new(size);
        for &(i, id) in cells {
            g.cells[i] = Some(Stack::new(id, 1));
        }
        g
    }

    #[test]
    fn tools_need_two_sticks_and_material_on_top() {
        let list = vanilla_recipes();
        // Kazma: ust sira 3 malzeme, ortada iki cubuk alt alta (3x3)
        let pick = grid(3, &[(0, COBBLESTONE), (1, COBBLESTONE), (2, COBBLESTONE), (4, STICK), (7, STICK)]);
        assert_eq!(pick.output(&list), Some(Stack::new(STONE_PICKAXE, 1)));
        // Kurek: sutun, izgaranin herhangi bir yerinde
        let shovel = grid(3, &[(2, IRON_INGOT), (5, STICK), (8, STICK)]);
        assert_eq!(shovel.output(&list), Some(Stack::new(IRON_SHOVEL, 1)));
        // Balta ve aynasi
        let axe = grid(3, &[(0, PLANKS), (1, PLANKS), (3, PLANKS), (4, STICK), (7, STICK)]);
        assert_eq!(axe.output(&list), Some(Stack::new(WOODEN_AXE, 1)));
        let mirrored = grid(3, &[(1, PLANKS), (2, PLANKS), (5, PLANKS), (4, STICK), (7, STICK)]);
        assert_eq!(mirrored.output(&list), Some(Stack::new(WOODEN_AXE, 1)));
        // Cubuklar alt alta degilse alet yok
        let wrong = grid(3, &[(0, PLANKS), (1, PLANKS), (2, PLANKS), (3, STICK), (8, STICK)]);
        assert_eq!(wrong.output(&list), None);
        // Uc sira isteyen tarif 2x2'de yapilamaz; 2x2 tarifler envanterde olur
        let small = grid(2, &[(0, PLANKS), (3, PLANKS)]);
        assert_eq!(small.output(&list), Some(Stack::new(STICK, 4)));
        let table = grid(2, &[(0, PLANKS), (1, PLANKS), (3, PLANKS), (4, PLANKS)]);
        assert_eq!(table.output(&list), Some(Stack::new(CRAFTING_TABLE, 1)));
        assert!(list.iter().find(|r| r.output.0 == FURNACE).unwrap().needs_table());
        assert!(!list.iter().find(|r| r.output.0 == TORCH).unwrap().needs_table());
        // 2x2 izgarada kose disindaki hucreler sayilmaz
        let mut outside = grid(2, &[(0, PLANKS), (3, PLANKS)]);
        outside.cells[8] = Some(Stack::new(COAL, 1));
        assert_eq!(outside.output(&list), Some(Stack::new(STICK, 4)));
    }

    #[test]
    fn taking_output_uses_one_of_each_and_fill_from_inventory() {
        let list = vanilla_recipes();
        let mut g = CraftGrid::new(3);
        g.cells[0] = Some(Stack::new(WOOD, 3));
        assert_eq!(g.take_output(&list), Some(Stack::new(PLANKS, 4)));
        assert_eq!(g.cells[0], Some(Stack::new(WOOD, 2)));
        // Tarif kitabi: malzemeler envanterden dizilir
        let mut inv = Inventory::new();
        inv.add(COBBLESTONE, 10);
        inv.add(STICK, 4);
        let pick = list.iter().find(|r| r.output.0 == STONE_PICKAXE).unwrap();
        assert!(g.can_make(&inv, pick));
        assert!(g.fill_from(&mut inv, pick));
        assert_eq!(inv.count_of(WOOD), 2, "izgaradaki odun envantere dondu");
        assert_eq!((inv.count_of(COBBLESTONE), inv.count_of(STICK)), (7, 2));
        assert_eq!(g.take_output(&list), Some(Stack::new(STONE_PICKAXE, 1)));
        assert!(g.cells.iter().all(|c| c.is_none()));
        // Malzeme yetmezse hicbir sey degismez
        let furnace = list.iter().find(|r| r.output.0 == FURNACE).unwrap();
        assert!(!g.fill_from(&mut inv, furnace));
        assert_eq!(inv.count_of(COBBLESTONE), 7);
        // Envanterde (2x2) masa tarifi dizilmez
        let mut small = CraftGrid::new(2);
        inv.add(COBBLESTONE, 10);
        assert!(!small.can_make(&inv, furnace) && !small.fill_from(&mut inv, furnace));
        // Sekilsiz: 9 komur 3x3, komur blogu tek hucre
        let mut nine = CraftGrid::new(3);
        for i in 0..9 {
            nine.cells[i] = Some(Stack::new(COAL, 1));
        }
        assert_eq!(nine.output(&list), Some(Stack::new(COAL_BLOCK, 1)));
    }
}
