//! Aclik (tokluk). Tokluk 0..MAX_FOOD; gostergede 5 simge (her simge 2 puan,
//! yarim simge olur).
//!
//! Yorgunluk (exhaustion) zamanla ve hareketle birikir; her 1.0 yorgunluk 1
//! tokluk puani yer. Tokluk REGEN_MIN_FOOD ve ustundeyse can dolar (her
//! HEALTH_STEP puan REGEN_EXHAUST yorgunluk), 0'da STARVE_SECS'de HEALTH_STEP puan gider.
use super::{food_value, Inventory, HEALTH_STEP};

/// Tam tokluk (5 simge x 2 puan)
pub const MAX_FOOD: i32 = 10;
/// Can bu toklukta ve ustunde yenilenir
pub const REGEN_MIN_FOOD: i32 = 6;
/// Durgunken yorgunluk / sn (~50 sn'de 1 puan)
pub const BASE_EXHAUST_PER_SEC: f32 = 1.0 / 50.0;
/// Kosarken EK yorgunluk / sn (toplam temelin 3 kati)
pub const SPRINT_EXHAUST_PER_SEC: f32 = 2.0 / 50.0;
/// Blok kirarken EK yorgunluk / sn (temelin yarisi kadar)
pub const MINING_EXHAUST_PER_SEC: f32 = 0.5 / 50.0;
/// Her ziplama
pub const JUMP_EXHAUST: f32 = 0.05;
/// Her can yenilenmesi (~1 tokluk puani)
pub const REGEN_EXHAUST: f32 = 1.0;
/// Tokluk 0'ken bu kadar sn'de HEALTH_STEP can gider
pub const STARVE_SECS: f32 = 8.0;
/// Bir yemegi yeme suresi (sag tus basili)
pub const EAT_SECS: f32 = 1.2;

/// Bu karedeki hareket (yorgunluk icin)
#[derive(Clone, Copy, Default, Debug)]
pub struct Activity {
    pub sprinting: bool,
    pub jumped: bool,
    pub mining: bool,
}

/// Suren yeme: hangi yuvadan, hangi esya, gecen sure
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Eating {
    pub slot: usize,
    pub id: u8,
    pub secs: f32,
}

pub struct Hunger {
    pub food: i32,
    pub exhaustion: f32,
    pub starve_timer: f32,
    pub eating: Option<Eating>,
    /// Bir onceki karede yerde miydi (ziplamayi anlamak icin)
    pub prev_on_ground: bool,
}

impl Hunger {
    pub fn new() -> Hunger {
        Hunger {
            food: MAX_FOOD,
            exhaustion: 0.0,
            starve_timer: 0.0,
            eating: None,
            prev_on_ground: true,
        }
    }

    pub fn reset(&mut self) {
        *self = Hunger::new();
    }

    /// Kayittan gelen tokluk (kirpilir); zamanlayicilar sifirlanir
    pub fn set_food(&mut self, food: i32) {
        self.reset();
        self.food = food.clamp(0, MAX_FOOD);
    }

    /// Can yenilenebilir mi?
    pub fn can_regen(&self) -> bool {
        self.food >= REGEN_MIN_FOOD
    }

    /// Yorgunluk ekler; her tam 1.0 bir tokluk puani yer. Tokluk 0'da
    /// yorgunluk birikmez (aclik hasari ayrica STARVE_SECS ile gelir).
    pub fn add_exhaustion(&mut self, amount: f32) {
        if amount.is_nan() || amount <= 0.0 {
            return;
        }
        self.exhaustion += amount;
        while self.exhaustion >= 1.0 && self.food > 0 {
            self.exhaustion -= 1.0;
            self.food -= 1;
        }
        if self.food == 0 {
            self.exhaustion = 0.0;
        }
    }

    /// Bu karedeki yorgunluk / sn
    pub fn exhaust_rate(act: Activity) -> f32 {
        let mut r = BASE_EXHAUST_PER_SEC;
        if act.sprinting {
            r += SPRINT_EXHAUST_PER_SEC;
        }
        if act.mining {
            r += MINING_EXHAUST_PER_SEC;
        }
        r * crate::tuning::get().hunger_rate
    }

    /// Tokluk azalir; aclik hasarini (can puani) dondurur
    pub fn tick(&mut self, dt: f32, act: Activity) -> i32 {
        let mut amount = Hunger::exhaust_rate(act) * dt.max(0.0);
        if act.jumped {
            amount += JUMP_EXHAUST * crate::tuning::get().hunger_rate;
        }
        self.add_exhaustion(amount);
        if self.food > 0 {
            self.starve_timer = 0.0;
            return 0;
        }
        self.starve_timer += dt.max(0.0);
        if self.starve_timer >= STARVE_SECS {
            self.starve_timer -= STARVE_SECS;
            return HEALTH_STEP;
        }
        0
    }

    /// Yeme: `want` (sag tus basili, girdi serbest) iken secili yuvadaki
    /// yemek EAT_SECS'te yenir; bitince yuvadan bir tane harcanir ve tokluk
    /// artar. Tus birakilinca, yuva degisince ya da esya kaybolunca iptal.
    /// Bir yemek bittiyse true.
    pub fn tick_eating(&mut self, inv: &mut Inventory, slot: usize, want: bool, dt: f32) -> bool {
        let id = inv.selected_block(slot);
        let value = id.and_then(food_value);
        let (Some(id), Some(value), true) = (id, value, want && self.food < MAX_FOOD) else {
            self.eating = None;
            return false;
        };
        let secs = match self.eating {
            Some(e) if e.slot == slot && e.id == id => e.secs + dt.max(0.0),
            _ => 0.0,
        };
        if secs >= EAT_SECS {
            self.eating = None;
            inv.consume(slot);
            self.food = (self.food + value).min(MAX_FOOD);
            return true;
        }
        self.eating = Some(Eating { slot, id, secs });
        false
    }

    /// Yeme ilerlemesi 0..1 (yemiyorsa None)
    pub fn eat_progress(&self) -> Option<f32> {
        self.eating.map(|e| (e.secs / EAT_SECS).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{COOKED_MUTTON, RAW_BEEF, STONE};

    fn run(h: &mut Hunger, secs: f32, act: Activity) -> i32 {
        let mut dmg = 0;
        let steps = (secs * 20.0).round() as i32;
        for _ in 0..steps {
            dmg += h.tick(0.05, act);
        }
        dmg
    }

    #[test]
    fn depletion_rates() {
        // Durgun: ~50 sn'de 1 puan
        let mut h = Hunger::new();
        run(&mut h, 49.0, Activity::default());
        assert_eq!(h.food, MAX_FOOD);
        run(&mut h, 1.5, Activity::default());
        assert_eq!(h.food, MAX_FOOD - 1);
        // Kosarken 3 kat: 50 sn'de 3 puan
        let mut h = Hunger::new();
        run(&mut h, 50.5, Activity { sprinting: true, ..Default::default() });
        assert_eq!(h.food, MAX_FOOD - 3);
        // Ziplama ve kirma ek yorgunluk
        let mut h = Hunger::new();
        for _ in 0..21 {
            h.tick(0.0, Activity { jumped: true, ..Default::default() });
        }
        assert_eq!(h.food, MAX_FOOD - 1, "~20 ziplama = 1 puan");
        assert!(Hunger::exhaust_rate(Activity { mining: true, ..Default::default() }) > BASE_EXHAUST_PER_SEC);
        // Bostan doluya: tokluk 0'in altina inmez
        let mut h = Hunger::new();
        h.add_exhaustion(100.0);
        assert_eq!((h.food, h.exhaustion), (0, 0.0));
    }

    #[test]
    fn starvation_damage_interval() {
        let mut h = Hunger::new();
        h.food = 0;
        assert_eq!(run(&mut h, STARVE_SECS - 0.5, Activity::default()), 0);
        assert_eq!(run(&mut h, 1.0, Activity::default()), HEALTH_STEP);
        assert_eq!(run(&mut h, STARVE_SECS * 3.0, Activity::default()), 3 * HEALTH_STEP);
        // Yiyince aclik hasari durur ve sayac sifirlanir
        h.food = 2;
        assert_eq!(run(&mut h, STARVE_SECS * 2.0, Activity::default()), 0);
        assert_eq!(h.starve_timer, 0.0);
    }

    #[test]
    fn eating_adds_food_consumes_one_and_clamps() {
        let mut inv = Inventory::new();
        inv.slots[10] = Some(crate::survival::Stack::new(COOKED_MUTTON, 3));
        let mut h = Hunger::new();
        h.food = 2;
        // EAT_SECS dolmadan bitmez (ilk kare yemeyi baslatir)
        assert!(!h.tick_eating(&mut inv, 10, true, 0.016));
        assert!(!h.tick_eating(&mut inv, 10, true, EAT_SECS - 0.1));
        assert!(h.eat_progress().unwrap() > 0.8);
        assert!(h.tick_eating(&mut inv, 10, true, 0.2));
        assert_eq!(h.food, 7);
        assert_eq!(inv.slots[10].unwrap().count, 2, "bir tane harcandi");
        // Kirpilir
        assert!(!h.tick_eating(&mut inv, 10, true, 0.0));
        assert!(h.tick_eating(&mut inv, 10, true, EAT_SECS));
        assert_eq!(h.food, MAX_FOOD);
        assert_eq!(inv.slots[10].unwrap().count, 1);
        // Tokken yenmez
        assert!(!h.tick_eating(&mut inv, 10, true, EAT_SECS * 2.0));
        assert_eq!(inv.slots[10].unwrap().count, 1);
        assert_eq!(h.eating, None);
    }

    #[test]
    fn eating_cancels_on_release_slot_change_or_non_food() {
        let mut inv = Inventory::new();
        inv.slots[10] = Some(crate::survival::Stack::new(RAW_BEEF, 1));
        inv.slots[11] = Some(crate::survival::Stack::new(RAW_BEEF, 1));
        inv.slots[4] = Some(crate::survival::Stack::new(STONE, 5));
        let mut h = Hunger::new();
        h.food = 1;
        h.tick_eating(&mut inv, 10, true, 1.0);
        // Birakinca iptal: bastan baslar
        h.tick_eating(&mut inv, 10, false, 0.1);
        assert_eq!(h.eating, None);
        assert!(!h.tick_eating(&mut inv, 10, true, 1.0));
        // Yuva degisince bastan
        assert!(!h.tick_eating(&mut inv, 11, true, 0.5));
        assert!((h.eat_progress().unwrap() - 0.0).abs() < 1e-6);
        // Yemek olmayan esya
        assert!(!h.tick_eating(&mut inv, 4, true, 5.0));
        assert_eq!(inv.slots[4].unwrap().count, 5);
        // Bos yuva
        assert!(!h.tick_eating(&mut inv, 2, true, 5.0));
        assert_eq!(h.food, 1);
        // Cig et: +2
        assert!(!h.tick_eating(&mut inv, 11, true, 0.0));
        assert!(h.tick_eating(&mut inv, 11, true, EAT_SECS));
        assert_eq!(h.food, 3);
        assert_eq!(inv.slots[11], None);
    }

    #[test]
    fn meat_fits_food_group_and_bag() {
        use crate::survival::{item_group, slot_accepts, HOTBAR_GROUPS};
        for id in [RAW_BEEF, crate::COOKED_BEEF, crate::RAW_MUTTON, COOKED_MUTTON] {
            assert_eq!(item_group(id), 2);
            let (a, b) = HOTBAR_GROUPS[2];
            assert!((a..b).all(|s| slot_accepts(s, id)));
            assert!(slot_accepts(20, id), "cantaya da girer");
            assert!(!slot_accepts(4, id), "blok grubuna girmez");
        }
        let mut inv = Inventory::new();
        assert_eq!(inv.add(RAW_BEEF, 5), 0);
        let slot = (0..crate::survival::INVENTORY_SLOTS).find(|&s| inv.selected_block(s) == Some(RAW_BEEF));
        assert!(slot.is_some());
    }
}
