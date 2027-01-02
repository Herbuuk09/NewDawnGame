// Envanter: yiginlar (Stack), oyuncu envanteri ve yuva tiklama mantigi.
use super::{
    food_value, item_group, known_item, max_stack, slot_accepts, tool_durability, BAG_COLS, BAG_ROWS, HOTBAR_GROUPS,
    HOTBAR_SLOTS, INVENTORY_SLOTS,
};
use serde::{Deserialize, Serialize};

/// Envanter ve firin yuvalari icin ortak tiklama mantigi.
/// Sol tik: al / birak / yer degistir / birlestir.
/// Sag tik: elde yigin varken bir tane birak, yoksa yarisini al.
pub fn click_slot(cursor: &mut Option<Stack>, target: &mut Option<Stack>, right: bool) {
    match (cursor.as_mut(), target.as_mut()) {
        (None, None) => {}
        (None, Some(s)) => {
            if right {
                let take = s.count.div_ceil(2);
                s.count -= take;
                *cursor = Some(s.with_count(take));
                if s.count == 0 {
                    *target = None;
                }
            } else {
                *cursor = target.take();
            }
        }
        (Some(c), None) => {
            if right {
                *target = Some(c.with_count(1));
                c.count -= 1;
                if c.count == 0 {
                    *cursor = None;
                }
            } else {
                *target = cursor.take();
            }
        }
        (Some(c), Some(s)) => {
            if c.id == s.id {
                let room = max_stack(s.id).saturating_sub(s.count);
                let n = if right { 1 } else { c.count }.min(room);
                s.count += n;
                c.count -= n;
                if c.count == 0 {
                    *cursor = None;
                }
            } else if !right {
                std::mem::swap(c, s);
            }
        }
    }
}

/// Firinin cikti yuvasi: sadece alinir, icine bir sey konamaz
pub fn take_output(cursor: &mut Option<Stack>, output: &mut Option<Stack>) {
    let Some(o) = output.as_mut() else {
        return;
    };
    match cursor.as_mut() {
        None => *cursor = output.take(),
        Some(c) if c.id == o.id => {
            let n = o.count.min(max_stack(c.id).saturating_sub(c.count));
            c.count += n;
            o.count -= n;
            if o.count == 0 {
                *output = None;
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- envanter
#[derive(Clone, Copy, PartialEq, Hash, Debug, Serialize, Deserialize)]
pub struct Stack {
    pub id: u8,
    pub count: u32,
    /// Aletin asinmasi: kac kez kullanildi (bkz. tool_durability). Alet
    /// olmayan esyada 0.
    #[serde(default)]
    pub wear: u16,
}

/// Kayittaki adet sayisinin ust 16 biti aletin asinmasi (adet en fazla 64:
/// alt bitler yeter). Eski kayitlarda ust bitler 0 = yeni alet.
const WEAR_SHIFT: u32 = 16;

impl Stack {
    pub fn new(id: u8, count: u32) -> Stack {
        Stack { id, count, wear: 0 }
    }

    /// Ayni esya (asinmasi korunur), baska adet
    pub fn with_count(self, count: u32) -> Stack {
        Stack { count, ..self }
    }

    /// Kayit / yerdeki esya icin tek sayi: adet + asinma
    pub fn saved_count(&self) -> u32 {
        self.count.min(0xFFFF) | (self.wear as u32) << WEAR_SHIFT
    }

    /// `saved_count`in tersi
    pub fn from_saved_count(id: u8, saved: u32) -> Stack {
        Stack { id, count: saved & 0xFFFF, wear: (saved >> WEAR_SHIFT) as u16 }
    }

    /// Kalan dayaniklilik 0..1 (alet degilse ya da yeniyse None: cubuk cizilmez)
    pub fn durability_left(&self) -> Option<f32> {
        let max = tool_durability(self.id)?;
        (self.wear > 0).then(|| 1.0 - self.wear as f32 / max as f32)
    }
}

/// Cantayi duzenleme bicimi
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortMode {
    /// Soldan saga
    Rows,
    /// Yukaridan asagi
    Columns,
    /// Her tur kendi karesinde, aralarinda bos sutun
    Groups,
}

/// Duzenlemede esyanin turu: alet, blok, yiyecek, diger
fn category(id: u8) -> usize {
    match item_group(id) {
        2 if food_value(id).is_none() => 3,
        group => group,
    }
}

/// Sirali yiginlarin cantadaki hucreleri (satir satir numara). `categories`:
/// yiginlarin turleri, sirali.
fn bag_places(mode: SortMode, categories: &[usize]) -> Vec<usize> {
    let cells = BAG_COLS * BAG_ROWS;
    let by_column = |i: usize| i % BAG_ROWS * BAG_COLS + i / BAG_ROWS;
    let count = categories.len().min(cells);
    match mode {
        SortMode::Rows => return (0..count).collect(),
        SortMode::Columns => return (0..count).map(by_column).collect(),
        SortMode::Groups => {}
    }
    let sizes: Vec<usize> = categories.chunk_by(|a, b| a == b).map(|g| g.len()).collect();
    let gaps = sizes.len().saturating_sub(1);
    // Once kareye yakin, sigmazsa en dar bicim; o da sigmazsa bosluk azalir
    let narrow = |n: usize| n.div_ceil(BAG_ROWS);
    let square = |n: usize| ((n as f32).sqrt().ceil() as usize).max(narrow(n));
    let mut widths: Vec<usize> = sizes.iter().map(|&n| square(n)).collect();
    if widths.iter().sum::<usize>() + gaps > BAG_COLS {
        widths = sizes.iter().map(|&n| narrow(n)).collect();
    }
    let used: usize = widths.iter().sum();
    if used > BAG_COLS {
        return (0..count).map(by_column).collect();
    }
    let mut spare = (BAG_COLS - used).min(gaps);
    let mut left = 0;
    let mut places = Vec::with_capacity(count);
    for (n, w) in sizes.into_iter().zip(widths) {
        places.extend((0..n).map(|i| i / w * BAG_COLS + left + i % w));
        left += w;
        if spare > 0 {
            left += 1;
            spare -= 1;
        }
    }
    places
}

#[derive(Clone)]
pub struct Inventory {
    pub slots: [Option<Stack>; INVENTORY_SLOTS],
    /// Envanter ekraninda farenin tuttugu yigin
    pub cursor: Option<Stack>,
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory {
            slots: [None; INVENTORY_SLOTS],
            cursor: None,
        }
    }

    pub fn clear(&mut self) {
        *self = Inventory::new();
    }

    /// Esya ekler, sigmayan miktari doner. Once ayni bloklu yiginlar
    /// doldurulur, sonra bos yuvalar (hizli erisim cubugu once).
    pub fn add(&mut self, id: u8, mut count: u32) -> u32 {
        let max = max_stack(id);
        for slot in self.slots.iter_mut().flatten() {
            if count == 0 {
                break;
            }
            if slot.id == id && slot.count < max {
                let n = (max - slot.count).min(count);
                slot.count += n;
                count -= n;
            }
        }
        // Bos yuvalar: once esyanin kendi cubuk grubu, sonra ana envanter
        let (ga, gb) = HOTBAR_GROUPS[item_group(id)];
        for i in (ga..gb).chain(HOTBAR_SLOTS..INVENTORY_SLOTS) {
            if count == 0 {
                break;
            }
            if self.slots[i].is_none() {
                let n = count.min(max);
                self.slots[i] = Some(Stack::new(id, n));
                count -= n;
            }
        }
        count
    }

    /// Yigini ekler, asinmasini koruyarak (aletler). Sigmayan kisim doner.
    pub fn add_stack(&mut self, stack: Stack) -> Option<Stack> {
        if stack.wear == 0 || max_stack(stack.id) > 1 {
            let left = self.add(stack.id, stack.count);
            return (left > 0).then_some(stack.with_count(left));
        }
        let (ga, gb) = HOTBAR_GROUPS[item_group(stack.id)];
        match (ga..gb).chain(HOTBAR_SLOTS..INVENTORY_SLOTS).find(|&i| self.slots[i].is_none()) {
            Some(i) => {
                self.slots[i] = Some(stack);
                None
            }
            None => Some(stack),
        }
    }

    /// Secili yuvadaki alet bir kez kullanildi. Dayanikliligi bittiyse kirilir
    /// (yuva bosalir) ve true doner.
    pub fn wear_tool(&mut self, slot: usize) -> bool {
        let Some(Some(s)) = self.slots.get_mut(slot) else {
            return false;
        };
        let Some(max) = tool_durability(s.id) else {
            return false;
        };
        s.wear = s.wear.saturating_add(1);
        if s.wear >= max {
            self.slots[slot] = None;
            return true;
        }
        false
    }

    pub fn can_accept(&self, id: u8) -> bool {
        self.slots.iter().enumerate().any(|(i, s)| match s {
            None => slot_accepts(i, id),
            Some(s) => s.id == id && s.count < max_stack(id),
        })
    }

    /// Envanterde bu esyadan toplam kac tane var?
    pub fn count_of(&self, id: u8) -> u32 {
        self.slots.iter().flatten().filter(|s| s.id == id).map(|s| s.count).sum()
    }

    /// Envanterden bu esyadan `count` tane siler (en sondaki yuvalardan baslar)
    pub fn remove(&mut self, id: u8, mut count: u32) {
        for slot in self.slots.iter_mut().rev() {
            if count == 0 {
                break;
            }
            if let Some(s) = slot {
                if s.id == id {
                    let n = s.count.min(count);
                    s.count -= n;
                    count -= n;
                    if s.count == 0 {
                        *slot = None;
                    }
                }
            }
        }
    }

    pub fn selected_block(&self, slot: usize) -> Option<u8> {
        self.slots.get(slot).copied().flatten().map(|s| s.id)
    }

    /// Secili yuvadan bir blok harcar
    pub fn consume(&mut self, slot: usize) {
        if let Some(Some(s)) = self.slots.get_mut(slot) {
            s.count -= 1;
            if s.count == 0 {
                self.slots[slot] = None;
            }
        }
    }

    /// Sol tik: al / birak / yer degistir / birlestir.
    /// Sag tik: elde yigin varken bir tane birak, yoksa yarisini al.
    pub fn click(&mut self, slot: usize, right: bool) {
        // Cubuk yuvalarina sadece kendi grubundaki esyalar konabilir
        if let Some(c) = self.cursor {
            if !slot_accepts(slot, c.id) {
                return;
            }
        }
        let Some(target) = self.slots.get_mut(slot) else {
            return;
        };
        click_slot(&mut self.cursor, target, right);
    }

    /// Yigini verilen yuvalara yerlestirir: once ayni esyali yiginlar dolar,
    /// sonra bos (ve esyayi kabul eden) yuvalar. Sigmayan miktari doner.
    fn insert_into(&mut self, stack: Stack, targets: impl Iterator<Item = usize> + Clone) -> u32 {
        let max = max_stack(stack.id);
        let mut count = stack.count;
        for i in targets.clone() {
            if let Some(s) = self.slots[i].as_mut().filter(|s| s.id == stack.id) {
                let n = max.saturating_sub(s.count).min(count);
                s.count += n;
                count -= n;
            }
        }
        for i in targets {
            if count == 0 {
                break;
            }
            if self.slots[i].is_none() && slot_accepts(i, stack.id) {
                let n = count.min(max);
                self.slots[i] = Some(stack.with_count(n));
                count -= n;
            }
        }
        count
    }

    /// Shift + tik: yigini karsi bolume tasir (hizli erisim <-> canta).
    /// Cantadan hizli erisime giden esya kendi grubuna gider. Sigmayan kalir.
    pub fn quick_move(&mut self, slot: usize) {
        let Some(stack) = self.slots.get(slot).copied().flatten() else {
            return;
        };
        self.slots[slot] = None;
        let left = if slot < HOTBAR_SLOTS {
            self.insert_into(stack, HOTBAR_SLOTS..INVENTORY_SLOTS)
        } else {
            let (a, b) = HOTBAR_GROUPS[item_group(stack.id)];
            self.insert_into(stack, a..b)
        };
        if left > 0 {
            self.slots[slot] = Some(stack.with_count(left));
        }
    }

    /// Fare bir yuvanin ustundeyken sayi tusu: o yuvayla hizli erisim yuvasi
    /// `hot` yer degistirir. Iki esya da gidecegi yuvaya uygun olmali.
    pub fn swap_with_hotbar(&mut self, slot: usize, hot: usize) -> bool {
        if slot == hot || slot >= INVENTORY_SLOTS || hot >= HOTBAR_SLOTS {
            return false;
        }
        let (a, b) = (self.slots[slot], self.slots[hot]);
        let fits = |s: Option<Stack>, to: usize| s.is_none_or(|s| slot_accepts(to, s.id));
        if !fits(a, hot) || !fits(b, slot) {
            return false;
        }
        self.slots.swap(slot, hot);
        true
    }

    /// Orta tik: `id` blogu cubuktaysa yalnizca o yuva secilir, esya yerinde
    /// kalir. Yalnizca cantadaysa secili yuvaya gelir, oradaki esya onun
    /// yerine gecer (secili yuva blok almiyorsa blok grubuna gelir). Yeni
    /// secili yuvayi dondurur; envanterde yoksa None.
    pub fn pick_block(&mut self, id: u8, selected: usize) -> Option<usize> {
        if self.selected_block(selected) == Some(id) {
            return Some(selected);
        }
        let from = (0..INVENTORY_SLOTS).find(|&i| self.selected_block(i) == Some(id))?;
        if from < HOTBAR_SLOTS {
            return Some(from);
        }
        let (a, b) = HOTBAR_GROUPS[item_group(id)];
        let to = if slot_accepts(selected, id) {
            selected
        } else {
            (a..b).find(|&i| self.slots[i].is_none()).unwrap_or(a)
        };
        self.swap_with_hotbar(from, to).then_some(to)
    }

    /// Cift tik: eldeki esyadan envanterdeki butun yiginlari ele toplar
    pub fn gather_to_cursor(&mut self) {
        let Some(c) = self.cursor.as_mut() else {
            return;
        };
        let max = max_stack(c.id);
        for slot in self.slots.iter_mut() {
            if c.count >= max {
                break;
            }
            if let Some(s) = slot.as_mut().filter(|s| s.id == c.id) {
                let n = (max - c.count).min(s.count);
                c.count += n;
                s.count -= n;
                if s.count == 0 {
                    *slot = None;
                }
            }
        }
    }

    /// Surukleyerek dagitma (fare birakilinca): sol tus eldeki yigini
    /// yuvalara esit boler, sag tus her yuvaya bir tane birakir.
    pub fn distribute(&mut self, slots: &[usize], one_each: bool) {
        let Some(c) = self.cursor else {
            return;
        };
        let max = max_stack(c.id);
        let valid: Vec<usize> = slots
            .iter()
            .copied()
            .filter(|&i| {
                i < INVENTORY_SLOTS
                    && slot_accepts(i, c.id)
                    && self.slots[i].is_none_or(|s| s.id == c.id && s.count < max)
            })
            .collect();
        if valid.is_empty() {
            return;
        }
        let per = if one_each { 1 } else { (c.count / valid.len() as u32).max(1) };
        let mut left = c.count;
        for i in valid {
            if left == 0 {
                break;
            }
            let have = self.slots[i].map_or(0, |s| s.count);
            let n = per.min(max - have).min(left);
            self.slots[i] = Some(c.with_count(have + n));
            left -= n;
        }
        self.cursor = (left > 0).then_some(c.with_count(left));
    }

    /// Cantadaki ayni esyalari birlestirir, ture gore siralar (aletler,
    /// bloklar, yiyecek, diger) ve `mode` ile dizer. Hizli erisim cubuguna
    /// dokunulmaz.
    pub fn sort_bag(&mut self, mode: SortMode) {
        let mut totals: Vec<(u8, u32)> = Vec::new();
        // Asinmis aletler birlesmez: kendi yiginlariyla siraya girer
        let mut worn: Vec<Stack> = Vec::new();
        for slot in &mut self.slots[HOTBAR_SLOTS..] {
            if let Some(s) = slot.take() {
                if s.wear > 0 {
                    worn.push(s);
                    continue;
                }
                match totals.iter_mut().find(|(id, _)| *id == s.id) {
                    Some(t) => t.1 += s.count,
                    None => totals.push((s.id, s.count)),
                }
            }
        }
        let mut stacks: Vec<Stack> = Vec::new();
        for (id, mut count) in totals {
            let max = max_stack(id);
            while count > 0 {
                let n = count.min(max);
                stacks.push(Stack::new(id, n));
                count -= n;
            }
        }
        stacks.extend(worn);
        stacks.sort_by_key(|s| (category(s.id), s.id, s.wear));
        let categories: Vec<usize> = stacks.iter().map(|s| category(s.id)).collect();
        let places = bag_places(mode, &categories);
        // Cantada yer yoksa (olmamali: ayni esyalar ancak azalir) envantere eklenir
        let mut rest = Vec::new();
        for (k, s) in stacks.into_iter().enumerate() {
            match places.get(k) {
                Some(cell) => self.slots[HOTBAR_SLOTS + cell] = Some(s),
                None => rest.push(s),
            }
        }
        for s in rest {
            self.add_stack(s);
        }
    }

    /// Yaratici paletinden blok al
    pub fn take_from_palette(&mut self, id: u8, right: bool) {
        let max = max_stack(id);
        let n = if right { 1 } else { max };
        match self.cursor.as_mut() {
            Some(c) if c.id == id => c.count = (c.count + n).min(max),
            _ => self.cursor = Some(Stack::new(id, n)),
        }
    }

    /// Envanter kapaninca eldeki yigini geri koyar; sigmayan miktari doner
    pub fn return_cursor(&mut self) -> Option<Stack> {
        let c = self.cursor.take()?;
        self.add_stack(c)
    }

    /// Olunce tum esyalari bosaltir
    pub fn drain_all(&mut self) -> Vec<Stack> {
        let mut out: Vec<Stack> = self.slots.iter_mut().filter_map(|s| s.take()).collect();
        out.extend(self.cursor.take());
        out
    }

    /// Kayit bicimi: (yuva, id, adet). Eldeki yigin da kaybolmasin diye yuva
    /// numarasi INVENTORY_SLOTS olarak yazilir; yuklenirken (from_saved)
    /// bos yere eklenir, sigmazsa oyuncunun yanina duser.
    pub fn to_saved(&self) -> Vec<(usize, u8, u32)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (i, s.id, s.saved_count())))
            .chain(self.cursor.map(|c| (INVENTORY_SLOTS, c.id, c.saved_count())))
            .collect()
    }

    /// Kayittan yukler. Eski duzendeki (layout < 2) ya da yanlis gruptaki
    /// esyalar uygun yuvalara yeniden yerlestirilir; sigmayanlar doner.
    pub fn from_saved(saved: &[(usize, u8, u32)], layout: u32) -> (Inventory, Vec<Stack>) {
        let mut inv = Inventory::new();
        let mut later = Vec::new();
        for &(i, id, saved_count) in saved {
            // Duzen 2: blok grubu 5 yuvaydi; sonrakiler iki yuva kayar
            let i = if layout == 2 && i >= 8 { i + 2 } else { i };
            let stack = Stack::from_saved_count(id, saved_count);
            if stack.count == 0 || !known_item(id) {
                continue;
            }
            let count = stack.count.min(max_stack(id));
            let wear = if tool_durability(id).is_some() { stack.wear } else { 0 };
            let stack = Stack { id, count, wear };
            if layout >= 2
                && i < INVENTORY_SLOTS
                && slot_accepts(i, id)
                && inv.slots[i].is_none()
            {
                inv.slots[i] = Some(stack);
            } else {
                later.push(stack);
            }
        }
        let mut overflow = Vec::new();
        for s in later {
            overflow.extend(inv.add_stack(s));
        }
        (inv, overflow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::INVENTORY_LAYOUT;
    use crate::{COAL, DIRT, STONE, WOOD, WOODEN_PICKAXE};

    fn st(id: u8, count: u32) -> Option<Stack> {
        Some(Stack::new(id, count))
    }

    #[test]
    fn quick_move_and_number_keys_respect_hotbar_groups() {
        let mut inv = Inventory::new();
        inv.slots[20] = st(STONE, 10);
        inv.slots[4] = st(STONE, 60); // cubukta yari dolu tas
        // Shift + tik: cantadan cubuga, once mevcut yigin dolar
        inv.quick_move(20);
        assert_eq!(inv.slots[4], st(STONE, 64));
        assert_eq!(inv.slots[3], st(STONE, 6), "kalan, blok grubundaki bos yuvaya");
        assert_eq!(inv.slots[20], None);
        // Cubuktan cantaya
        inv.quick_move(3);
        assert_eq!(inv.slots[HOTBAR_SLOTS], st(STONE, 6));
        // Sayi tusu: tas alet yuvasina (0) gidemez, blok yuvasina (5) gider
        assert!(!inv.swap_with_hotbar(HOTBAR_SLOTS, 0));
        assert!(inv.swap_with_hotbar(HOTBAR_SLOTS, 5));
        assert_eq!(inv.slots[5], st(STONE, 6));
        // Kazma alet yuvasina gider; karsilikli yer degistirme kurallara uymali
        inv.slots[14] = st(WOODEN_PICKAXE, 1);
        assert!(inv.swap_with_hotbar(14, 0));
        assert!(!inv.swap_with_hotbar(4, 0), "tas, kazmanin yerine gecemez");
    }

    #[test]
    fn drag_distribute_double_click_gather_and_sort() {
        let mut inv = Inventory::new();
        // Sol surukleme: 10 tasi 3 yuvaya esit bol (3+3+3, 1 elde kalir)
        inv.cursor = st(STONE, 10);
        inv.distribute(&[13, 14, 15], false);
        assert_eq!((inv.slots[13], inv.slots[14], inv.slots[15]), (st(STONE, 3), st(STONE, 3), st(STONE, 3)));
        assert_eq!(inv.cursor, st(STONE, 1));
        // Sag surukleme: her yuvaya bir tane
        inv.cursor = st(DIRT, 5);
        inv.distribute(&[16, 17, 13], true);
        assert_eq!((inv.slots[16], inv.slots[17]), (st(DIRT, 1), st(DIRT, 1)));
        assert_eq!(inv.slots[13], st(STONE, 3), "baska esyali yuvaya konmaz");
        assert_eq!(inv.cursor, st(DIRT, 3));
        // Cift tik: ayni esyalari ele topla
        inv.gather_to_cursor();
        assert_eq!(inv.cursor, st(DIRT, 5));
        assert_eq!(inv.slots[16], None);
        // Duzenle: dagilmis tas birlesir, ture gore sirali
        inv.cursor = None;
        inv.slots[30] = st(WOODEN_PICKAXE, 1);
        inv.slots[25] = st(COAL, 4);
        inv.sort_bag(SortMode::Rows);
        assert_eq!(inv.slots[13], st(WOODEN_PICKAXE, 1), "once aletler");
        assert_eq!(inv.slots[14], st(STONE, 9), "tas yiginlari birlesti");
        assert_eq!(inv.slots[15], st(COAL, 4));
        assert!(inv.slots[16..].iter().all(|s| s.is_none()));
    }

    #[test]
    fn inventory_stacks_and_overflows() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(DIRT, 100), 0);
        // Bloklar once blok cubuguna (4..10. yuvalar) gider
        assert_eq!(inv.slots[3], Some(Stack::new(DIRT, 64)));
        assert_eq!(inv.slots[4], Some(Stack::new(DIRT, 36)));
        // Blok icin yer: 7 blok yuvasi + 21 canta yuvasi
        assert_eq!(inv.add(DIRT, 64 * 40), 64 * 40 - (64 * 28 - 100));
        assert!(!inv.can_accept(STONE));
        // Alet ve diger yuvalari bos kaldi; kazma ve komur hala sigar
        assert!(inv.can_accept(WOODEN_PICKAXE) && inv.can_accept(COAL));
    }

    #[test]
    fn old_bigger_bag_fits_into_21_slots() {
        // 0.4.0 ilk surumu: 38 yuva. 35+ yuvalardaki esyalar bos yere tasinir.
        let (inv, overflow) =
            Inventory::from_saved(&[(36, STONE, 5), (37, COAL, 2), (11, DIRT, 1), (8, COAL, 4), (5, WOOD, 6)], 2);
        assert!(overflow.is_empty());
        assert_eq!(inv.count_of(STONE), 5);
        assert_eq!(inv.count_of(COAL), 6);
        // Duzen 2 -> 3: canta ve sag grup iki yuva kayar, dizilis korunur
        assert_eq!(inv.slots[13], Some(Stack::new(DIRT, 1)));
        assert_eq!(inv.slots[10].map(|s| s.id), Some(COAL));
        assert_eq!(inv.slots[5], Some(Stack::new(WOOD, 6)));
        // 24 yuvali tam dolu canta: son uc yigin kaybolmaz, disari doner
        let full: Vec<(usize, u8, u32)> = (0..37).map(|i| (i, [WOODEN_PICKAXE, STONE, COAL][if i < 13 { super::HOTBAR_GROUPS.iter().position(|g| i < g.1).unwrap() } else { 1 }], 1)).collect();
        let (inv, overflow) = Inventory::from_saved(&full[..13], 3);
        assert!(overflow.is_empty() && inv.slots[..13].iter().all(|s| s.is_some()));
        let stuffed: Vec<(usize, u8, u32)> = full.iter().map(|&(i, id, n)| (i, id, if id == STONE { 64 } else { n })).collect();
        let (inv, overflow) = Inventory::from_saved(&stuffed, 3);
        assert!(inv.slots.iter().all(|s| s.is_some()));
        assert_eq!(overflow, vec![Stack::new(STONE, 64); 3]);
    }

    #[test]
    fn sort_modes_place_stacks() {
        assert_eq!(bag_places(SortMode::Rows, &[1; 9]), (0..9).collect::<Vec<_>>());
        assert_eq!(bag_places(SortMode::Columns, &[1; 5]), vec![0, 7, 14, 1, 8]);
        // Dort blok 2x2, bir bos sutun, uc yiyecek 2x2, bos sutun, diger
        assert_eq!(bag_places(SortMode::Groups, &[1, 1, 1, 1, 2, 2, 2, 3]), vec![0, 1, 7, 8, 3, 4, 10, 6]);
        // Her dolulukta herkes ayri bir hucreye gider
        for n in 0..=21usize {
            for split in 0..=n {
                let categories: Vec<usize> = (0..n).map(|i| if i < split { i * 2 / split.max(1) } else { 2 + (i - split) % 3 / 2 }).collect();
                let mut sorted = categories.clone();
                sorted.sort();
                let mut cells = bag_places(SortMode::Groups, &sorted);
                cells.sort();
                cells.dedup();
                assert!(cells.len() == n && cells.iter().all(|c| *c < 21), "{sorted:?}");
            }
        }
    }

    #[test]
    fn hotbar_groups_only_take_their_items() {
        let mut inv = Inventory::new();
        inv.add(WOODEN_PICKAXE, 1);
        inv.add(COAL, 5);
        assert_eq!(inv.slots[0].map(|s| s.id), Some(WOODEN_PICKAXE));
        assert_eq!(inv.slots[10].map(|s| s.id), Some(COAL));
        // Komur alet yuvasina konamaz
        inv.click(10, false);
        inv.click(1, false);
        assert_eq!(inv.slots[1], None);
        assert_eq!(inv.cursor.map(|s| s.id), Some(COAL));
        inv.click(20, false); // ana envantere birakilabilir
        assert_eq!(inv.slots[20].map(|s| s.id), Some(COAL));
        // Eski kayit duzeni: esyalar gruplarina yeniden yerlesir
        let (old, overflow) = Inventory::from_saved(&[(0, COAL, 3), (1, STONE, 7)], 1);
        assert!(overflow.is_empty());
        assert_eq!(old.slots[10], Some(Stack::new(COAL, 3)));
        assert_eq!(old.slots[3], Some(Stack::new(STONE, 7)));
    }

    #[test]
    fn inventory_click_split_and_merge() {
        let mut inv = Inventory::new();
        inv.add(STONE, 10);
        inv.click(3, true); // yarisini al
        assert_eq!(inv.cursor, Some(Stack::new(STONE, 5)));
        assert_eq!(inv.slots[3].unwrap().count, 5);
        inv.click(13, true); // tek birak
        assert_eq!(inv.slots[13], Some(Stack::new(STONE, 1)));
        inv.click(3, false); // birlestir
        assert_eq!(inv.slots[3].unwrap().count, 9);
        assert_eq!(inv.cursor, None);
        inv.consume(13);
        assert_eq!(inv.slots[13], None);
    }

    #[test]
    fn middle_click_brings_block_to_selected_slot() {
        let mut inv = Inventory::new();
        inv.slots[4] = st(DIRT, 2);
        inv.slots[20] = st(STONE, 9);
        assert_eq!(inv.pick_block(WOOD, 4), None, "envanterde yok");
        // Cantadan secili yuvaya; oradaki toprak onun yerine
        assert_eq!(inv.pick_block(STONE, 4), Some(4));
        assert_eq!((inv.slots[4], inv.slots[20]), (st(STONE, 9), st(DIRT, 2)));
        assert_eq!(inv.pick_block(STONE, 4), Some(4), "zaten secili");
        // Alet yuvasi seciliyken: bos blok yuvasina gelir ve o secilir
        inv.slots[0] = st(WOODEN_PICKAXE, 1);
        assert_eq!(inv.pick_block(DIRT, 0), Some(3));
        assert_eq!((inv.slots[3], inv.slots[20]), (st(DIRT, 2), None));
        // Cubuktaysa sadece secilir
        assert_eq!(inv.pick_block(STONE, 0), Some(4));
        assert_eq!(inv.slots[0], st(WOODEN_PICKAXE, 1));
        // Baska bir blok yuvasi seciliyken de esyalar yer degistirmez
        assert_eq!(inv.pick_block(STONE, 3), Some(4));
        assert_eq!((inv.slots[3], inv.slots[4]), (st(DIRT, 2), st(STONE, 9)));
    }

    #[test]
    fn cursor_stack_survives_save_and_load() {
        let mut small = Inventory::new();
        small.cursor = Some(Stack::new(DIRT, 3));
        assert!(small.to_saved().contains(&(INVENTORY_SLOTS, DIRT, 3)));
        let (loaded, overflow) = Inventory::from_saved(&small.to_saved(), INVENTORY_LAYOUT);
        assert_eq!(loaded.count_of(DIRT), 3);
        assert!(overflow.is_empty() && loaded.cursor.is_none());
    }

    #[test]
    fn drain_all_empties_inventory_and_cursor() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(STONE, 10), 0);
        assert_eq!(inv.add(WOOD, 3), 0);
        inv.cursor = Some(Stack::new(DIRT, 2));
        let stacks = inv.drain_all();
        assert!(inv.slots.iter().all(|s| s.is_none()), "envanter bosalmali");
        assert!(inv.cursor.is_none(), "eldeki yigin da duser");
        let total = |id: u8| stacks.iter().filter(|s| s.id == id).map(|s| s.count).sum::<u32>();
        assert_eq!((total(STONE), total(WOOD), total(DIRT)), (10, 3, 2));
    }
}
