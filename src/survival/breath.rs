//! Nefes ve bogulma: kafa suyun altindayken nefes azalir, bitince can gider.

/// Su altinda nefes (sn)
pub const MAX_AIR: f32 = 10.0;
/// Nefes bitince bu kadar sn'de HEALTH_STEP can gider
pub const DROWN_SECS: f32 = 1.0;
/// Sudan cikinca nefes bu hizla dolar (sn basina sn)
const REFILL_RATE: f32 = 5.0;
/// HUD'daki kabarcik sayisi
pub const AIR_BUBBLES: i32 = 5;

pub struct Breath {
    /// Kalan nefes (0..MAX_AIR)
    pub air: f32,
    /// Nefes bittikten sonra bir sonraki hasara kalan sure
    drown_timer: f32,
}

impl Breath {
    pub fn new() -> Breath {
        Breath { air: MAX_AIR, drown_timer: DROWN_SECS }
    }

    pub fn reset(&mut self) {
        *self = Breath::new();
    }

    /// Bir kare. `underwater`: kafa suda. Bu karede verilecek hasar (can puani).
    pub fn tick(&mut self, dt: f32, underwater: bool) -> i32 {
        if !underwater {
            self.air = (self.air + dt * REFILL_RATE).min(MAX_AIR);
            self.drown_timer = DROWN_SECS;
            return 0;
        }
        if self.air > 0.0 {
            self.air = (self.air - dt).max(0.0);
            return 0;
        }
        self.drown_timer -= dt;
        if self.drown_timer <= 0.0 {
            self.drown_timer += DROWN_SECS;
            return super::HEALTH_STEP;
        }
        0
    }

    /// HUD'da gosterilsin mi (nefes dolu degil)
    pub fn visible(&self) -> bool {
        self.air < MAX_AIR
    }

    /// Dolu kabarcik sayisi (0..AIR_BUBBLES), yukari yuvarlanir
    pub fn bubbles(&self) -> i32 {
        ((self.air / MAX_AIR) * AIR_BUBBLES as f32).ceil() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_runs_out_then_hurts_each_second_and_refills_on_surface() {
        let mut b = Breath::new();
        let mut damage = 0;
        let mut t = 0.0;
        while t < MAX_AIR - 0.05 {
            damage += b.tick(0.1, true);
            t += 0.1;
        }
        assert_eq!(damage, 0, "nefes bitmeden hasar yok");
        // Nefes bitti: 3 sn'de 3 adim
        let mut t = 0.0;
        while t < 3.0 * DROWN_SECS + 0.15 {
            damage += b.tick(0.1, true);
            t += 0.1;
        }
        assert_eq!(damage, 3 * super::super::HEALTH_STEP);
        assert_eq!(b.bubbles(), 0);
        // Sudan cikinca dolar
        for _ in 0..30 {
            b.tick(0.1, false);
        }
        assert!(!b.visible());
        assert_eq!(b.bubbles(), AIR_BUBBLES);
    }
}
