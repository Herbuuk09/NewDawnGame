// ======================= HAYATTA KALMA =======================
// Can, dusme hasari, blok kirma sureleri, yere dusen esyalar ve envanter.
use crate::blocks::*;
use serde::{Deserialize, Serialize};

mod breath;
pub mod corpse;
pub mod crafting;
pub mod energy;
pub mod hunger;
mod inventory;
mod items;

pub use breath::{Breath, AIR_BUBBLES};
pub use corpse::{push_corpse, Corpse};
pub use energy::{Energy, MAX_ENERGY};
pub use hunger::{Activity as HungerActivity, Hunger, MAX_FOOD, REGEN_EXHAUST};

pub use inventory::{click_slot, take_output, Inventory, SortMode, Stack};
pub use items::DroppedItems;

/// Can puani; can barinda "10/10" yazar
pub const MAX_HEALTH: i32 = 10;
/// Bir hasar / yenilenme adimi (puan): aclik, bogulma, dusmede her fazla blok,
/// oyuncu vurusu ve her can yenilenmesi bu kadardir
pub const HEALTH_STEP: i32 = 2;
pub const STACK_SIZE: u32 = 64;
/// Hizli erisim cubugu: 0..3 alet, 3..8 blok, 8..11 yemek / mesale vb.
pub const HOTBAR_SLOTS: usize = 13;
pub const INVENTORY_SLOTS: usize = 34; // 0..13 hizli erisim, 13..34 canta (21 yuva)
/// Cantanin sutun ve satir sayisi
pub const BAG_COLS: usize = 7;
pub const BAG_ROWS: usize = 3;
/// Cubuk gruplari: (baslangic, bitis) yuva araliklari
pub const HOTBAR_GROUPS: [(usize, usize); 3] = [(0, 3), (3, 10), (10, 13)];
/// Kayittaki envanter yuva duzeni. 1 (eski): 0..9 cubuk, 9..36 ana envanter.
pub const INVENTORY_LAYOUT: u32 = 3;

/// Esyanin hangi cubuk grubuna ait oldugu: 0 alet, 1 blok, 2 diger
pub fn item_group(id: u8) -> usize {
    if is_tool(id) {
        0
    } else if is_placeable(id) {
        1
    } else {
        2
    }
}

/// Bu yuvaya bu esya konabilir mi? Cubuk yuvalari sadece kendi grubunu kabul eder.
pub fn slot_accepts(slot: usize, id: u8) -> bool {
    match HOTBAR_GROUPS.iter().position(|&(a, b)| slot >= a && slot < b) {
        Some(g) => item_group(id) == g,
        None => slot < INVENTORY_SLOTS,
    }
}

// ---------------------------------------------------------------- tecrube
/// Tecrube kaynaklari
pub const XP_COAL_ORE: u32 = 3;
pub const XP_SMELT: u32 = 1;

/// `level` seviyesinden bir sonrakine gecmek icin gereken puan
pub fn xp_for_level(level: u32) -> u32 {
    20 + level * 10
}

/// Toplam puandan (seviye, sonraki seviyeye ilerleme 0..1)
pub fn xp_level(points: u32) -> (u32, f32) {
    let mut level = 0;
    let mut rest = points;
    while rest >= xp_for_level(level) {
        rest -= xp_for_level(level);
        level += 1;
    }
    (level, rest as f32 / xp_for_level(level) as f32)
}

/// Oyunda var olan bir blok ya da esya mi? (kayitlardan bozuk veri gelmesin)
pub fn known_item(id: u8) -> bool {
    // Hava ve su envantere girmez; diger oyun bloklari protocol.rs'teki tek listeden
    (id != crate::AIR && id != WATER && crate::protocol::is_vanilla_block(id) && !crate::protocol::is_world_only_block(id))
        || is_tool_or_item(id)
        || crate::mods::is_mod_block(id)
}

/// Yere konamayan esya mi (komur, aletler, mod esyalari)?
pub fn is_tool_or_item(id: u8) -> bool {
    matches!(id, COAL | RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON | STICK | IRON_INGOT | SEEDS | WHEAT) || is_tool(id) || crate::mods::is_mod_item(id)
}

/// Alet turu
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
}

/// Aletin turu ve seviyesi (0 tahta, 1 tas, 2 demir)
pub fn tool_info(id: u8) -> Option<(ToolKind, u8)> {
    use ToolKind::*;
    Some(match id {
        WOODEN_PICKAXE => (Pickaxe, 0),
        WOODEN_AXE => (Axe, 0),
        WOODEN_SHOVEL => (Shovel, 0),
        STONE_PICKAXE => (Pickaxe, 1),
        STONE_AXE => (Axe, 1),
        STONE_SHOVEL => (Shovel, 1),
        IRON_PICKAXE => (Pickaxe, 2),
        IRON_AXE => (Axe, 2),
        IRON_SHOVEL => (Shovel, 2),
        WOODEN_HOE => (Hoe, 0),
        STONE_HOE => (Hoe, 1),
        IRON_HOE => (Hoe, 2),
        _ => return None,
    })
}

/// Alet mi (kazma, balta, kurek, capa)? Aletler yigilmaz ve asinir.
pub fn is_tool(id: u8) -> bool {
    tool_info(id).is_some()
}

/// Aletin kac kullanimda kirildigi (blok kirma ya da vurus basina bir)
pub fn tool_durability(id: u8) -> Option<u16> {
    tool_info(id).map(|(_, tier)| [60, 132, 251][tier as usize])
}

/// Dogru aletle kirma hizi carpani (seviyeye gore)
const TOOL_SPEED: [f32; 3] = [2.0, 3.5, 5.0];

/// Bu blogu hizli kiran alet turu
pub fn tool_kind_for(block: u8) -> Option<ToolKind> {
    use ToolKind::*;
    match block {
        STONE | COBBLESTONE | COAL_ORE | COAL_BLOCK | FURNACE | IRON_ORE => Some(Pickaxe),
        WOOD | PLANKS | BED | CRAFTING_TABLE | CHEST | DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN | LADDER => Some(Axe),
        _ if is_branch(block) => Some(Axe),
        GRASS | DIRT | SAND | SNOW | FARMLAND => Some(Shovel),
        _ => crate::mods::block_def(block).is_some_and(|b| b.needs_pickaxe).then_some(Pickaxe),
    }
}

/// Bu blogu kirmak icin gereken en dusuk kazma seviyesi (None: elle de kirilir)
pub fn required_pickaxe(block: u8) -> Option<u8> {
    match block {
        STONE | COBBLESTONE | COAL_ORE | COAL_BLOCK | FURNACE => Some(0),
        IRON_ORE => Some(1),
        _ => crate::mods::block_def(block).is_some_and(|b| b.needs_pickaxe).then_some(0),
    }
}

/// Elle kirilamayan (kazma isteyen) blok mu?
pub fn needs_pickaxe(block: u8) -> bool {
    required_pickaxe(block).is_some()
}

/// Bu blok eldekiyle kirilabilir mi? (kazma isteyen blok yeterli seviyede kazmayla)
pub fn can_break(block: u8, held: Option<u8>) -> bool {
    match required_pickaxe(block) {
        None => true,
        Some(min) => held.and_then(tool_info).is_some_and(|(k, tier)| k == ToolKind::Pickaxe && tier >= min),
    }
}

/// Yere konabilir blok mu?
pub fn is_placeable(id: u8) -> bool {
    id != 0 && id != WATER && !is_tool_or_item(id) && known_item(id)
}

/// Yenebilen esyanin doyurdugu tokluk puani (bkz. Hunger). Yenmezse None.
pub fn food_value(id: u8) -> Option<i32> {
    match id {
        RAW_BEEF | RAW_MUTTON => Some(2),
        COOKED_MUTTON => Some(5),
        COOKED_BEEF => Some(7),
        _ => None,
    }
}

/// Bir yuvaya en fazla kac tane sigar (aletler yigilmaz)
pub fn max_stack(id: u8) -> u32 {
    match id {
        _ if is_tool(id) => 1,
        DOOR => 16,
        _ => crate::mods::item_def(id).map_or(STACK_SIZE, |i| i.stack),
    }
}

/// Elle kirma suresi (sn); kazma isteyen bloklarda tahta kazmanin 2 kati
fn hand_time(id: u8) -> f32 {
    match id {
        LEAVES => 0.35,
        _ if is_branch(id) => 0.5,
        SNOW | GLASS => 0.5,
        TORCH => 0.05,
        LADDER => 0.6,
        _ if is_plant(id) => 0.05,
        GRASS | DIRT | SAND | FARMLAND => 0.75,
        BED => 0.8,
        PLANKS | WOOD | CRAFTING_TABLE | CHEST => 2.0,
        DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN => 1.6,
        STONE => 1.8,
        COBBLESTONE => 2.0,
        COAL_ORE => 2.6,
        IRON_ORE => 3.0,
        FURNACE => 3.2,
        COAL_BLOCK => 4.0,
        _ => match crate::mods::block_def(id) {
            // Mod bloklari: kazmayla 3 kat hizli (eski kural korunur)
            Some(b) if b.needs_pickaxe => b.hardness / 3.0 * TOOL_SPEED[0],
            Some(b) => b.hardness,
            None => 1.0,
        },
    }
}

/// Kirma suresi (sn). Blogun aleti eldeyse seviyesine gore hizli kirilir;
/// kazma isteyen blok elle (ya da dusuk seviye kazmayla) hic kirilmaz.
pub fn break_time(id: u8, held: Option<u8>) -> f32 {
    if !can_break(id, held) {
        return f32::INFINITY;
    }
    let hand = hand_time(id);
    match (held.and_then(tool_info), tool_kind_for(id)) {
        (Some((kind, tier)), Some(want)) if kind == want => hand / TOOL_SPEED[tier as usize],
        _ => hand,
    }
}

/// Kirilinca yere dusen blok
pub fn drop_for(id: u8) -> Option<u8> {
    match id {
        GRASS | FARMLAND => Some(DIRT),
        // Bitkiler: `plant_drops`
        _ if is_plant(id) => None,
        STONE => Some(COBBLESTONE),
        COAL_ORE => Some(COAL),
        // Simdilik yapraktan bir sey dusmez (fidan sonra)
        LEAVES => None,
        // Dal: `branch_sticks`
        _ if is_branch(id) => None,
        DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN => Some(DOOR),
        WATER | 0 => None,
        other => match crate::mods::block_def(other) {
            Some(b) => b.drop,
            None => Some(other),
        },
    }
}

/// Kirilan bitkiden dusenler (esya, adet). `roll`: 0..1 rastgele sayi.
/// Otlar bazen tohum verir; olgun bugday basak ve 1-3 tohum, olmamisi tohumunu.
pub fn plant_drops(id: u8, roll: f32) -> Vec<(u8, u32)> {
    match id {
        SHORT_GRASS if roll < 0.12 => vec![(SEEDS, 1)],
        TALL_GRASS if roll < 0.25 => vec![(SEEDS, 1)],
        WHEAT_RIPE => vec![(WHEAT, 1), (SEEDS, 1 + (roll * 3.0).min(2.0) as u32)],
        _ if is_wheat_crop(id) => vec![(SEEDS, 1)],
        _ => Vec::new(),
    }
}

/// Eldeki balta mi (yalniz balta agac devirir ve daldan cubuk cikarir)
pub fn is_axe(held: Option<u8>) -> bool {
    matches!(held.and_then(tool_info), Some((ToolKind::Axe, _)))
}

/// Bir daldan cikan cubuk
pub fn branch_sticks(held: Option<u8>) -> u32 {
    if is_axe(held) { 2 } else { 0 }
}

/// Hayatta kalmada kirilan blogun dusurdugu esya (kirilamiyorsa None)
pub fn mined_drop(id: u8, held: Option<u8>) -> Option<u8> {
    if !can_break(id, held) {
        return None;
    }
    drop_for(id)
}

/// Oyuncunun vurus hasari: elle 1; balta 3 / 4 / 5, kazma 2 / 3 / 4, kurek 2 / 2 / 3, capa 1
pub fn tool_damage(held: Option<u8>) -> i32 {
    match held.and_then(tool_info) {
        Some((ToolKind::Axe, t)) => 3 + t as i32,
        Some((ToolKind::Pickaxe, t)) => 2 + t as i32,
        Some((ToolKind::Shovel, t)) => 2 + (t / 2) as i32,
        Some((ToolKind::Hoe, _)) | None => 1,
    }
}

// ---------------------------------------------------------------- uretim (crafting)
pub use crafting::{recipes, CraftPick, Recipe};

// ---------------------------------------------------------------- firin
/// Bir esyanin pisme suresi (sn)
pub const SMELT_TIME: f32 = 5.0;

/// Firinda pisirilince ne olur?
pub fn smelt_result(id: u8) -> Option<u8> {
    match id {
        WOOD | COAL_ORE => Some(COAL),
        IRON_ORE => Some(IRON_INGOT),
        COBBLESTONE => Some(STONE),
        SAND => Some(GLASS),
        RAW_BEEF => Some(COOKED_BEEF),
        RAW_MUTTON => Some(COOKED_MUTTON),
        _ => crate::mods::registry().smelt(id),
    }
}

/// Yakit olarak kac saniye yanar? (komur = 8 esya pisirir)
pub fn fuel_time(id: u8) -> Option<f32> {
    match id {
        COAL => Some(40.0),
        COAL_BLOCK => Some(400.0),
        WOOD | PLANKS => Some(7.5),
        WOODEN_PICKAXE | WOODEN_AXE | WOODEN_SHOVEL | WOODEN_HOE | DOOR | LADDER => Some(5.0),
        CRAFTING_TABLE | CHEST => Some(7.5),
        STICK => Some(2.5),
        _ => crate::mods::block_def(id)
            .and_then(|b| b.fuel)
            .or_else(|| crate::mods::item_def(id).and_then(|i| i.fuel)),
    }
}

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Furnace {
    pub input: Option<Stack>,
    pub fuel: Option<Stack>,
    pub output: Option<Stack>,
    /// Kalan yanma suresi ve son yakitin toplam suresi (sn)
    pub burn: f32,
    pub burn_max: f32,
    /// Icteki esyanin pisme ilerlemesi (sn)
    pub progress: f32,
}

impl Furnace {
    fn result(&self) -> Option<u8> {
        let out = smelt_result(self.input?.id)?;
        match self.output {
            None => Some(out),
            Some(o) if o.id == out && o.count < max_stack(out) => Some(out),
            _ => None,
        }
    }

    pub fn is_lit(&self) -> bool {
        self.burn > 0.0
    }

    pub fn tick(&mut self, dt: f32) {
        let can_smelt = self.result().is_some();
        if self.burn <= 0.0 && can_smelt {
            if let Some(f) = self.fuel.as_mut() {
                if let Some(t) = fuel_time(f.id) {
                    f.count -= 1;
                    if f.count == 0 {
                        self.fuel = None;
                    }
                    self.burn = t;
                    self.burn_max = t;
                }
            }
        }
        if self.burn > 0.0 {
            self.burn = (self.burn - dt).max(0.0);
            if can_smelt {
                self.progress += dt;
                if self.progress >= SMELT_TIME {
                    self.progress = 0.0;
                    if let Some(out) = self.result() {
                        if let Some(i) = self.input.as_mut() {
                            i.count -= 1;
                            if i.count == 0 {
                                self.input = None;
                            }
                        }
                        match self.output.as_mut() {
                            Some(o) => o.count += 1,
                            None => self.output = Some(Stack::new(out, 1)),
                        }
                    }
                }
            } else {
                self.progress = 0.0;
            }
        } else {
            self.progress = (self.progress - dt * 2.0).max(0.0);
        }
    }

    /// Firin kirilinca icindekiler
    pub fn drain(&mut self) -> Vec<Stack> {
        [self.input.take(), self.fuel.take(), self.output.take()]
            .into_iter()
            .flatten()
            .collect()
    }

    /// Kayittan gelen veriyi temizler
    pub fn sanitized(mut self) -> Furnace {
        for s in [&mut self.input, &mut self.fuel, &mut self.output] {
            if let Some(st) = s {
                if !known_item(st.id) || st.count == 0 {
                    *s = None;
                } else {
                    st.count = st.count.min(max_stack(st.id));
                }
            }
        }
        let fin = |v: f32, max: f32| if v.is_finite() { v.clamp(0.0, max) } else { 0.0 };
        self.burn_max = fin(self.burn_max, 400.0);
        self.burn = fin(self.burn, self.burn_max);
        self.progress = fin(self.progress, SMELT_TIME);
        self
    }
}

// ---------------------------------------------------------------- sandik
/// Sandigin yuva sayisi (9 x 3)
pub const CHEST_SLOTS: usize = 27;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Chest {
    pub slots: Vec<Option<Stack>>,
}

impl Default for Chest {
    fn default() -> Self {
        Chest { slots: vec![None; CHEST_SLOTS] }
    }
}

impl Chest {
    /// `len` yuvali bos kutu (ceset gibi sandiktan buyuk olabilir)
    pub fn sized(len: usize) -> Chest {
        Chest { slots: vec![None; len] }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_none())
    }

    /// Kayittan / agdan gelen veriyi temizler (bilinmeyen esya, fazla adet)
    pub fn sanitized(self) -> Chest {
        self.sanitized_to(CHEST_SLOTS)
    }

    fn sanitized_to(mut self, len: usize) -> Chest {
        self.slots.resize(len, None);
        for s in self.slots.iter_mut() {
            if let Some(st) = s {
                if !known_item(st.id) || st.count == 0 {
                    *s = None;
                } else {
                    st.count = st.count.min(max_stack(st.id));
                    if !is_tool(st.id) {
                        st.wear = 0;
                    }
                }
            }
        }
        self
    }

    /// Icindekilerin hepsi (kirilinca yere sacilir)
    pub fn drain(&mut self) -> Vec<Stack> {
        self.slots.iter_mut().filter_map(|s| s.take()).collect()
    }

    /// Ag bicimi: dolu yuvalar (yuva, esya, adet, asinma)
    pub fn to_net(&self) -> Vec<crate::protocol::ChestSlot> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (i as u8, s.id, s.count, s.wear)))
            .collect()
    }

    /// Ag bicimindan (dogrulanmis yuvalar)
    pub fn from_net(slots: &[crate::protocol::ChestSlot]) -> Chest {
        Self::from_net_sized(slots, CHEST_SLOTS)
    }

    pub fn from_net_sized(slots: &[crate::protocol::ChestSlot], len: usize) -> Chest {
        let mut c = Chest::sized(len);
        for &(i, id, count, wear) in slots {
            if let Some(s) = c.slots.get_mut(i as usize) {
                *s = Some(Stack { id, count, wear });
            }
        }
        c.sanitized_to(len)
    }

    /// Yigini sandiga koyar (once ayni esyali yiginlar, sonra bos yuvalar);
    /// sigmayan kismi doner
    pub fn insert(&mut self, stack: Stack) -> Option<Stack> {
        let max = max_stack(stack.id);
        let mut left = stack.count;
        if stack.wear == 0 {
            for s in self.slots.iter_mut().flatten().filter(|s| s.id == stack.id && s.wear == 0) {
                let n = max.saturating_sub(s.count).min(left);
                s.count += n;
                left -= n;
            }
        }
        for s in self.slots.iter_mut().filter(|s| s.is_none()) {
            if left == 0 {
                break;
            }
            let n = left.min(max);
            *s = Some(stack.with_count(n));
            left -= n;
        }
        (left > 0).then_some(stack.with_count(left))
    }
}

/// Dusme yuksekligine gore hasar (puan): 4 blok ve fazlasinda (floor(mesafe) - 3) x HEALTH_STEP
pub fn fall_damage(distance: f32) -> i32 {
    let safe = crate::tuning::get().safe_fall.floor();
    if distance.is_finite() && distance >= safe + 1.0 {
        (distance.floor() - safe) as i32 * HEALTH_STEP
    } else {
        0
    }
}

// ---------------------------------------------------------------- can
/// Olum nedeni: oyundaki TEK tip. Aga `wire()` koduyla gider
/// (protocol.rs'te sadece u8 sabitleri var, ikinci bir enum yok).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeathCause {
    /// Yuksekten dusme
    Fall,
    /// Dunyanin altindaki bosluga dusme
    Void,
    /// Diger (mod betigi hasari vb.)
    Other,
    /// Aclik (tokluk 0'da)
    Starve,
    /// Su altinda nefes bitti
    Drown,
    Zombie,
    /// Baska bir oyuncu oldurdu (ag numarasi; satirdaki ismi host dogrular)
    Player { killer: u64 },
}

impl DeathCause {
    /// Died mesajindaki kod (protocol::DEATH_*)
    pub fn wire(self) -> u8 {
        use crate::protocol::{DEATH_DROWN, DEATH_FALL, DEATH_OTHER, DEATH_PVP, DEATH_STARVE, DEATH_VOID, DEATH_ZOMBIE};
        match self {
            DeathCause::Fall => DEATH_FALL,
            DeathCause::Void => DEATH_VOID,
            DeathCause::Other => DEATH_OTHER,
            DeathCause::Starve => DEATH_STARVE,
            DeathCause::Drown => DEATH_DROWN,
            DeathCause::Zombie => DEATH_ZOMBIE,
            DeathCause::Player { .. } => DEATH_PVP,
        }
    }

    /// Died mesajindaki olduren (sadece Player)
    pub fn killer(self) -> Option<u64> {
        match self {
            DeathCause::Player { killer } => Some(killer),
            _ => None,
        }
    }
}

pub struct Health {
    pub hp: i32,
    pub regen_timer: f32,
    /// Hasar alinca ekranin kizarmasi (sn)
    pub hurt_flash: f32,
    pub dead: bool,
    /// Bu olum oyuna bildirildi mi (on_death tam bir kez calissin)
    death_reported: bool,
}

impl Health {
    pub fn new() -> Health {
        Health {
            hp: MAX_HEALTH,
            regen_timer: 0.0,
            hurt_flash: 0.0,
            dead: false,
            death_reported: false,
        }
    }

    pub fn reset(&mut self) {
        *self = Health::new();
    }

    /// Olum anini tam bir kez verir: oyuncu olu ve bu olum henuz
    /// bildirilmediyse true doner, sonraki cagrilarda (yeniden dogana kadar) false.
    pub fn take_death(&mut self) -> bool {
        if self.dead && !self.death_reported {
            self.death_reported = true;
            return true;
        }
        false
    }

    /// Hasar verir; oyuncu oldu ise true doner
    pub fn damage(&mut self, amount: i32) -> bool {
        if amount <= 0 || self.dead {
            return false;
        }
        self.hp = (self.hp - amount).max(0);
        self.hurt_flash = 0.45;
        self.regen_timer = 0.0;
        if self.hp == 0 {
            self.dead = true;
            return true;
        }
        false
    }

    /// Can ekler (mod betigi); olu oyuncuyu diriltmez. MAX_HEALTH'e kirpilir.
    pub fn heal(&mut self, amount: i32) {
        if amount > 0 && !self.dead {
            self.hp = (self.hp.saturating_add(amount)).min(MAX_HEALTH);
        }
    }

    /// Can yavasca dolar (tuning.rs `regen_secs`de HEALTH_STEP), ama sadece `can_regen`
    /// iken (tokluk yeterli, bkz. Hunger::can_regen). Can dolduysa true
    /// doner: cagiran tokluktan REGEN_EXHAUST duser.
    pub fn tick(&mut self, dt: f32, can_regen: bool) -> bool {
        self.hurt_flash = (self.hurt_flash - dt).max(0.0);
        if self.dead || self.hp >= MAX_HEALTH || !can_regen {
            self.regen_timer = 0.0;
            return false;
        }
        self.regen_timer += dt;
        if self.regen_timer >= crate::tuning::get().regen_secs {
            self.regen_timer = 0.0;
            self.hp = (self.hp + HEALTH_STEP).min(MAX_HEALTH);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// known_item, protocol::is_vanilla_block'tan turetilince sonucu degismemeli
    #[test]
    fn known_item_matches_old_definition() {
        let old = |id: u8| {
            matches!(id, 1..=8 | 11..=21 | LADDER) || is_tool_or_item(id) || crate::mods::is_mod_block(id)
        };
        for id in 0..=255u8 {
            assert_eq!(known_item(id), old(id), "id {id}");
        }
    }

    #[test]
    fn fall_damage_starts_after_three_blocks() {
        assert_eq!(fall_damage(1.3), 0);
        assert_eq!(fall_damage(3.0), 0);
        assert_eq!(fall_damage(3.9), 0);
        assert_eq!(fall_damage(4.0), 2);
        assert_eq!(fall_damage(4.9), 2);
        assert_eq!(fall_damage(5.0), 4);
        assert_eq!(fall_damage(8.0), MAX_HEALTH, "8 blok tam can");
        assert_eq!(fall_damage(f32::NAN), 0);
    }

    #[test]
    fn xp_levels() {
        assert_eq!(xp_level(0), (0, 0.0));
        assert_eq!(xp_level(10), (0, 0.5));
        assert_eq!(xp_level(20), (1, 0.0));
        assert_eq!(xp_level(20 + 30), (2, 0.0));
    }

    #[test]
    fn pickaxe_rules() {
        assert!(break_time(STONE, Some(WOODEN_PICKAXE)) < break_time(STONE, None));
        assert_eq!(mined_drop(COAL_ORE, None), None);
        assert_eq!(mined_drop(COAL_ORE, Some(WOODEN_PICKAXE)), Some(COAL));
        assert_eq!(mined_drop(STONE, Some(WOODEN_PICKAXE)), Some(COBBLESTONE));
        // Demir cevheri tas kazma ister; tahta kazmayla hic kirilmaz
        assert!(!can_break(IRON_ORE, Some(WOODEN_PICKAXE)) && can_break(IRON_ORE, Some(STONE_PICKAXE)));
        assert_eq!(mined_drop(IRON_ORE, Some(IRON_PICKAXE)), Some(IRON_ORE));
        assert_eq!(smelt_result(IRON_ORE), Some(IRON_INGOT));
        assert_eq!(smelt_result(SAND), Some(GLASS));
        // Seviye arttikca hizlanir; dayaniklilik artar
        assert!(break_time(STONE, Some(IRON_PICKAXE)) < break_time(STONE, Some(STONE_PICKAXE)));
        assert!(break_time(STONE, Some(STONE_PICKAXE)) < break_time(STONE, Some(WOODEN_PICKAXE)));
        assert!(tool_durability(IRON_AXE) > tool_durability(STONE_AXE));
        assert!(tool_damage(Some(IRON_AXE)) > tool_damage(Some(WOODEN_AXE)) && tool_damage(None) == 1);
        // Kapi tek esya dusurur (hangi yarisi kirilirsa)
        assert_eq!(drop_for(DOOR_TOP_OPEN), Some(DOOR));
        assert!(!is_placeable(DOOR_TOP) && is_placeable(DOOR) && is_placeable(TORCH));
        assert!(!is_placeable(COAL) && !is_placeable(WOODEN_PICKAXE) && is_placeable(FURNACE));
    }

    #[test]
    fn plants_drop_seeds_and_ripe_wheat() {
        // Ot bazen tohum verir, uzun ot daha sik; ot ve tarla envantere girmez
        assert_eq!(plant_drops(SHORT_GRASS, 0.05), vec![(SEEDS, 1)]);
        assert!(plant_drops(SHORT_GRASS, 0.2).is_empty() && !plant_drops(TALL_GRASS, 0.2).is_empty());
        assert!(plant_drops(TALL_GRASS, 0.9).is_empty() && plant_drops(STONE, 0.0).is_empty());
        for id in WHEAT_YOUNG..WHEAT_RIPE {
            assert_eq!(plant_drops(id, 0.5), vec![(SEEDS, 1)]);
        }
        assert_eq!(plant_drops(WHEAT_RIPE, 0.0), vec![(WHEAT, 1), (SEEDS, 1)]);
        assert_eq!(plant_drops(WHEAT_RIPE, 1.0), vec![(WHEAT, 1), (SEEDS, 3)]);
        for id in SHORT_GRASS..=WHEAT_RIPE {
            assert!(!known_item(id) && !is_placeable(id));
            assert_eq!(mined_drop(id, None), (id == FARMLAND).then_some(DIRT));
        }
        assert!(known_item(SEEDS) && known_item(WHEAT) && !is_placeable(SEEDS) && item_group(SEEDS) == 2);
        for t in [WOODEN_HOE, STONE_HOE, IRON_HOE] {
            assert!(is_tool(t) && max_stack(t) == 1 && item_group(t) == 0);
        }
    }

    #[test]
    fn stone_needs_pickaxe_and_tools_speed_up_their_blocks() {
        // Tas (ve kazma isteyen bloklar) elle ve baska aletle hic kirilmaz
        for b in [STONE, COAL_ORE, COAL_BLOCK, FURNACE] {
            assert!(!can_break(b, None) && break_time(b, None).is_infinite(), "{b}");
            assert!(break_time(b, Some(WOODEN_AXE)).is_infinite(), "{b}");
            assert!(break_time(b, Some(WOODEN_PICKAXE)).is_finite(), "{b}");
            assert_eq!(mined_drop(b, None), None);
        }
        // Balta odunu, kurek topragi hizli kirar; yanlis alet elle ayni
        assert!(break_time(WOOD, Some(WOODEN_AXE)) < break_time(WOOD, None));
        assert!(break_time(DIRT, Some(WOODEN_SHOVEL)) < break_time(DIRT, None));
        assert_eq!(break_time(DIRT, Some(WOODEN_AXE)), break_time(DIRT, None));
        assert_eq!(break_time(WOOD, Some(WOODEN_PICKAXE)), break_time(WOOD, None));
        // Yapraktan simdilik bir sey dusmez; yatak kendini dusurur
        assert_eq!(mined_drop(LEAVES, None), None);
        // Dal yalniz baltayla cubuk verir
        assert_eq!(mined_drop(BRANCH, Some(WOODEN_AXE)), None);
        assert_eq!([None, Some(WOODEN_PICKAXE), Some(WOODEN_AXE)].map(branch_sticks), [0, 0, 2]);
        assert_eq!(mined_drop(BED, None), Some(BED));
        for t in [WOODEN_PICKAXE, WOODEN_AXE, WOODEN_SHOVEL] {
            assert!(is_tool(t) && max_stack(t) == 1 && item_group(t) == 0 && !is_placeable(t));
        }
        assert!(is_placeable(BED) && known_item(BED));
    }

    #[test]
    fn chest_insert_net_roundtrip_and_sanitize() {
        let mut c = Chest::default();
        assert_eq!(c.slots.len(), CHEST_SLOTS);
        assert_eq!(c.insert(Stack::new(COBBLESTONE, 100)), None);
        assert_eq!(c.slots[0], Some(Stack::new(COBBLESTONE, 64)));
        assert_eq!(c.slots[1], Some(Stack::new(COBBLESTONE, 36)));
        // Asinmis alet ayri yuvaya, asinmasi korunur
        let worn = Stack { id: IRON_AXE, count: 1, wear: 30 };
        assert_eq!(c.insert(worn), None);
        let back = Chest::from_net(&c.to_net());
        assert_eq!(back, c);
        // Dolu sandik: sigmayan doner
        let mut full = Chest::default();
        for s in full.slots.iter_mut() {
            *s = Some(Stack::new(DIRT, 64));
        }
        assert_eq!(full.insert(Stack::new(DIRT, 5)), Some(Stack::new(DIRT, 5)));
        // Bozuk veri: bilinmeyen esya ve sinir disi adet
        let mut bad = Chest::from_net(&[(0, 9, 5, 0), (1, DIRT, 500, 7)]);
        assert_eq!(bad.slots[0], None);
        assert_eq!(bad.slots[1], Some(Stack::new(DIRT, 64)));
        assert_eq!(bad.drain().len(), 1);
    }

    #[test]
    fn tools_wear_out_and_keep_wear_when_saved() {
        let mut inv = Inventory::new();
        inv.add(WOODEN_AXE, 1);
        let max = tool_durability(WOODEN_AXE).unwrap();
        for _ in 0..max - 1 {
            assert!(!inv.wear_tool(0));
        }
        assert_eq!(inv.slots[0].unwrap().wear, max - 1);
        assert!(inv.slots[0].unwrap().durability_left().unwrap() > 0.0);
        // Kayit ve geri yukleme asinmayi korur
        let (back, overflow) = Inventory::from_saved(&inv.to_saved(), INVENTORY_LAYOUT);
        assert!(overflow.is_empty());
        assert_eq!(back.slots[0], inv.slots[0]);
        // Son kullanim aleti kirar
        assert!(inv.wear_tool(0));
        assert_eq!(inv.slots[0], None);
        // Alet olmayan esya asinmaz
        inv.add(DIRT, 3);
        assert!(!inv.wear_tool(3));
        assert_eq!(inv.slots[3], Some(Stack::new(DIRT, 3)));
        // Eski kayit (ust bitler 0): yeni alet
        assert_eq!(Stack::from_saved_count(WOODEN_PICKAXE, 1), Stack::new(WOODEN_PICKAXE, 1));
    }

    #[test]
    fn furnace_smelts_wood_into_coal() {
        let mut f = Furnace {
            input: Some(Stack::new(WOOD, 3)),
            fuel: Some(Stack::new(COAL, 1)),
            ..Default::default()
        };
        for _ in 0..(SMELT_TIME as i32 * 3 * 10 + 5) {
            f.tick(0.1);
        }
        assert_eq!(f.input, None);
        assert_eq!(f.output, Some(Stack::new(COAL, 3)));
        assert_eq!(f.fuel, None);
        assert!(f.is_lit());
        // Yakit yoksa pisirmez
        let mut g = Furnace {
            input: Some(Stack::new(WOOD, 1)),
            ..Default::default()
        };
        g.tick(10.0);
        assert_eq!(g.output, None);
    }

    #[test]
    fn health_dies_and_regenerates() {
        let mut h = Health::new();
        assert_eq!(h.hp, 10);
        assert!(!h.damage(6));
        assert_eq!(h.hp, 4);
        h.tick(crate::tuning::get().regen_secs - 0.5, true);
        assert_eq!(h.hp, 4);
        h.tick(0.6, true);
        assert_eq!(h.hp, 6);
        // Bostan doluya ~40 sn (eski 10 puanli sistemle ayni)
        assert!((crate::tuning::get().regen_secs * (MAX_HEALTH / HEALTH_STEP) as f32 - 40.0).abs() < 0.01);
        h.heal(100);
        assert_eq!(h.hp, MAX_HEALTH);
        assert!(h.damage(100));
        assert!(h.dead);
        h.tick(10.0, true);
        h.heal(3);
        assert_eq!(h.hp, 0, "olu iyilesmez");
    }

    /// Can sadece tokluk REGEN_MIN_FOOD ve ustundeyken dolar; her dolus ~1 puan yer
    #[test]
    fn regen_needs_food_and_costs_food() {
        let mut h = Health::new();
        let mut food = Hunger::new();
        assert!(!h.damage(6));
        food.food = hunger::REGEN_MIN_FOOD - 1;
        for _ in 0..100 {
            assert!(!h.tick(1.0, food.can_regen()), "tokluk azken can dolmaz");
        }
        assert_eq!(h.hp, 4);
        food.food = MAX_FOOD;
        let mut regenerated = 0;
        for _ in 0..(crate::tuning::get().regen_secs as i32 * 10) {
            if h.tick(1.0, food.can_regen()) {
                food.add_exhaustion(REGEN_EXHAUST);
                regenerated += 1;
            }
        }
        assert_eq!((h.hp, regenerated), (MAX_HEALTH, 3));
        assert_eq!(food.food, MAX_FOOD - 3, "her dolusta bir tokluk puani");
        // Tokluk esige inince yenilenme durur
        assert!(!h.damage(8));
        let mut n = 0;
        for _ in 0..(crate::tuning::get().regen_secs as i32 * 10) {
            if h.tick(1.0, food.can_regen()) {
                food.add_exhaustion(REGEN_EXHAUST);
                n += 1;
            }
        }
        // 7 -> 6 -> 5: esigin altina inince durur
        assert_eq!(food.food, hunger::REGEN_MIN_FOOD - 1);
        assert_eq!((n, h.hp), (2, 6));
    }

    #[test]
    fn death_is_reported_exactly_once() {
        let mut h = Health::new();
        assert!(!h.take_death(), "canliyken olum yok");
        assert!(!h.damage(3));
        assert!(!h.take_death());
        // Olduren hasar bir kez true doner, sonraki hasar olumu tekrarlamaz
        assert!(h.damage(MAX_HEALTH));
        assert!(!h.damage(MAX_HEALTH));
        assert!(!h.damage(1));
        assert!(h.take_death(), "olum ani bir kez bildirilir");
        assert!(!h.take_death(), "ikinci kez bildirilmez");
        h.tick(1.0, true);
        assert!(!h.take_death());
        // Yeniden dogunca yeni olum yeniden bildirilir
        h.reset();
        assert!(!h.take_death());
        assert!(h.damage(MAX_HEALTH));
        assert!(h.take_death());
    }

    #[test]
    fn death_cause_wire_codes_are_distinct() {
        let codes = [DeathCause::Fall.wire(), DeathCause::Void.wire(), DeathCause::Other.wire()];
        assert_eq!(DeathCause::Player { killer: 7 }.wire(), crate::protocol::DEATH_PVP);
        assert_eq!(DeathCause::Player { killer: 7 }.killer(), Some(7));
        assert_eq!(DeathCause::Fall.killer(), None);
        assert_eq!(crate::protocol::death_text("A", codes[0]), "[Ölüm] A düştü");
        assert_eq!(crate::protocol::death_text("A", codes[1]), "[Ölüm] A boşluğa düştü");
        assert_eq!(crate::protocol::death_text("A", codes[2]), "[Ölüm] A öldü");
        assert_eq!(crate::protocol::death_text("A", DeathCause::Starve.wire()), "[Ölüm] A açlıktan öldü");
    }
}
