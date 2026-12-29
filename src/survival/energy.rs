//! Enerji: kostukca, ziplayinca ve kenara tutununca azalir, durunca kisa bir beklemeden sonra yavasca
//! dolar. Yemekle ilgisi yok (tokluk: hunger.rs).

/// Tam enerji (cubukta "10/10")
pub const MAX_ENERGY: i32 = 10;
/// Tam enerjiyle araliksiz kosma suresi (sn)
const SPRINT_SECS: f32 = 15.0;
/// Kosma bitince dolmaya baslamadan once beklenen sure (sn)
const REST_SECS: f32 = 1.5;
/// Bostan tam dolma suresi (sn)
const REFILL_SECS: f32 = 14.0;
/// Bir ziplama, kenari yakalama ve kenarin ustune cikma
pub const JUMP_COST: f32 = 0.3;
pub const GRAB_COST: f32 = 0.4;
pub const CLIMB_COST: f32 = 1.2;
/// Kenardan kenara atlama
pub const LEAP_COST: f32 = 0.8;
/// Kenarda asili durmanin ve yana kaymanin saniyelik bedeli
pub const HANG_COST: f32 = 0.35;
pub const SLIDE_COST: f32 = 0.8;
/// Enerji bitince yeniden kosmak ve tutunmak icin gereken en az enerji
const RECOVERED: f32 = 2.0;

pub struct Energy {
    /// 0..MAX_ENERGY
    level: f32,
    /// Son yorulmadan bu yana gecen sure
    rest: f32,
    /// Tukendi: biraz dolana kadar kosulamaz, tutunulamaz
    tired: bool,
}

impl Energy {
    pub fn new() -> Energy {
        Energy { level: MAX_ENERGY as f32, rest: REST_SECS, tired: false }
    }

    /// Kayittaki enerji: az kaldiysa yine biraz dolana kadar kosulamaz
    pub fn from_saved(level: f32) -> Energy {
        let level = level.clamp(0.0, MAX_ENERGY as f32);
        Energy { level, rest: 0.0, tired: level < RECOVERED }
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn tired(&self) -> bool {
        self.tired
    }

    /// Bir hareketin bedeli
    pub fn spend(&mut self, cost: f32) {
        if cost > 0.0 {
            self.rest = 0.0;
            self.level = (self.level - cost).max(0.0);
            self.tired |= self.level <= 0.0;
        }
    }

    pub fn tick(&mut self, dt: f32, sprinting: bool) {
        let max = MAX_ENERGY as f32;
        if sprinting {
            self.spend(dt * max / SPRINT_SECS);
            return;
        }
        self.rest += dt;
        if self.rest >= REST_SECS {
            self.level = (self.level + dt * max / REFILL_SECS).min(max);
            self.tired &= self.level < RECOVERED;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(e: &mut Energy, secs: f32, sprinting: bool) {
        (0..(secs * 20.0).round() as i32).for_each(|_| e.tick(0.05, sprinting));
    }

    #[test]
    fn sprinting_drains_then_rest_refills_slowly() {
        let mut e = Energy::new();
        run(&mut e, SPRINT_SECS / 2.0, true);
        assert!((e.level() - 5.0).abs() < 0.1 && !e.tired());
        // Bekleme bitmeden dolmaz
        run(&mut e, REST_SECS - 0.2, false);
        assert!((e.level() - 5.0).abs() < 0.1);
        run(&mut e, REFILL_SECS, false);
        assert_eq!(e.level(), MAX_ENERGY as f32);
    }

    #[test]
    fn moves_cost_energy_and_delay_the_refill() {
        let mut e = Energy::new();
        for cost in [JUMP_COST, GRAB_COST, CLIMB_COST] {
            e.spend(cost);
        }
        let left = e.level();
        assert!((left - (MAX_ENERGY as f32 - JUMP_COST - GRAB_COST - CLIMB_COST)).abs() < 0.001);
        run(&mut e, REST_SECS - 0.2, false);
        assert_eq!(e.level(), left);
        e.spend(99.0);
        assert!(e.level() == 0.0 && e.tired());
    }

    #[test]
    fn empty_energy_stops_sprinting_until_recovered() {
        let mut e = Energy::new();
        run(&mut e, SPRINT_SECS + 0.5, true);
        assert!(e.level() == 0.0 && e.tired());
        run(&mut e, REST_SECS + 1.0, false);
        assert!(e.level() > 0.0 && e.tired());
        run(&mut e, REFILL_SECS * 0.2, false);
        assert!(!e.tired());
    }

    #[test]
    fn saved_energy_continues_where_it_was() {
        let mut e = Energy::from_saved(0.0);
        assert!(e.level() == 0.0 && e.tired());
        run(&mut e, REST_SECS - 0.2, false);
        assert_eq!(e.level(), 0.0);
        assert!(!Energy::from_saved(5.0).tired());
    }
}
