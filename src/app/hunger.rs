//! Aclik asamasi: tokluk azalmasi, aclik hasari ve yemek yeme.
//!
//! Kurallar `survival::Hunger`'da; burada sadece oyun durumuna baglanir.
//! Can yenilenmesinin tokluga bagli kismi `simulate_player`'da (Health::tick).
use super::*;

/// Aclik hasarini uygular. Oyuncu bu hasarla olduyse true (olum nedeni Starve).
fn apply_starvation(health: &mut Health, damage: i32) -> bool {
    damage > 0 && health.damage(damage)
}

impl App {
    pub(super) fn tick_hunger(&mut self, f: &mut Frame) {
        let bench_survival = self.bench.as_ref().is_some_and(|b| b.survival());
        let ticking = self.world_ticking(f);
        let can_eat = self.state == State::Playing && !self.chat.open;
        let g = &mut self.game;
        // Olcumde tokluk hep dolu (ekran goruntusunde tam simgeler)
        if bench_survival {
            g.hunger.reset();
            return;
        }
        if !ticking || g.god_mode || g.health.dead {
            g.hunger.eating = None;
            g.hunger.prev_on_ground = g.player.on_ground;
            return;
        }
        // Ziplama: yerden yukari dogru ayrildi
        let on_ground = g.player.on_ground;
        let jumped = g.hunger.prev_on_ground && !on_ground && g.player.vel.y > 0.0;
        g.hunger.prev_on_ground = on_ground;
        let act = HungerActivity {
            sprinting: g.player.sprinting,
            jumped,
            mining: g.breaking.is_some(),
        };
        let food_before = g.hunger.food;
        let damage = g.hunger.tick(f.dt, act);

        // Yeme: secili yuvadaki yemek, sag tus basili. Firina bakarken sag tik
        // firini acar (egilirken degil), yemek yenmez.
        let at_furnace = !g.player.crouching
            && f.target.is_some_and(|(hit, _)| g.world.get(hit.0, hit.1, hit.2) == FURNACE);
        let want = can_eat
            && !g.inventory_open
            && !g.map_open
            && !g.admin_open
            && !at_furnace
            && is_mouse_button_down(MouseButton::Right);
        if g.hunger.tick_eating(&mut g.inventory, g.selected, want, f.dt) {
            g.name_timer = g.name_timer.max(1.2);
        }
        // Yerken kol sallanir (digerleri de gorur)
        if g.hunger.eating.is_some() && g.player_anim.swing(None) {
            g.swing_seq = g.swing_seq.wrapping_add(1);
        }
        if g.hunger.food != food_before {
            g.world.unsaved_changes = true;
        }

        // Aclik hasari: oldurduyse olum bir kez, Starve nedeniyle bildirilir
        if apply_starvation(&mut g.health, damage) && g.health.take_death() {
            self.on_death(DeathCause::Starve);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::hunger::STARVE_SECS;

    /// Tokluk 0'da STARVE_SECS'de can gider; sonuncusu oldurur ve olum
    /// bir kez bildirilir
    #[test]
    fn starvation_kills_and_reports_once() {
        let mut health = Health::new();
        let mut hunger = Hunger::new();
        hunger.food = 0;
        let mut deaths = 0;
        let mut t = 0.0;
        while t < STARVE_SECS * (MAX_HEALTH as f32 + 3.0) {
            let damage = hunger.tick(0.1, HungerActivity::default());
            if apply_starvation(&mut health, damage) && health.take_death() {
                deaths += 1;
            }
            // simulate_player'daki gibi: olum ikinci kez bildirilmez
            assert!(!health.take_death());
            t += 0.1;
        }
        assert!(health.dead);
        assert_eq!(deaths, 1);
        // Tokluk 0 iken can dolmaz
        let mut h = Health::new();
        assert!(!h.damage(2));
        assert!(!h.tick(100.0, hunger.can_regen()));
    }
}
