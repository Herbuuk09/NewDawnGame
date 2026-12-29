//! Hayvan asamasi: dogma, yapay zeka, vurma ve et dusurme.
//!
//! Tek oyunculu ve host: hayvanlar burada simule edilir (oyuncularin hepsinin
//! cevresinde dogar), host listeyi ~10 Hz istemcilere yollar. Istemci simule
//! etmez: gelen listeyi yumusatarak gosterir, vurusunu host'a sorar.
use super::*;
use crate::mobs::{Prey, GOD_DAMAGE, ZOMBIE_DAMAGE};

/// Oyuncunun vurus hasari: alete gore (bkz. survival::tool_damage); tanri modunda olum
pub fn mob_damage(held: Option<u8>, god: bool) -> i32 {
    if god {
        GOD_DAMAGE
    } else {
        crate::survival::tool_damage(held)
    }
}

impl App {
    pub(super) fn tick_mobs(&mut self, f: &mut Frame) {
        let g = &mut self.game;
        g.mobs.bind_world(g.world.id);
        // Varlik mesafesi: etkinlik (host'ta tum oyuncularin cevresi) ve cizim
        g.mobs.active_radius = self.settings.mob_radius as f32;
        if !self.world_ticking(f) {
            return;
        }
        let g = &mut self.game;
        let client = self.net.session.as_ref().is_some_and(|s| !s.is_host());
        // Oyuncularin ayak konumlari: yerel oyuncu + (host) diger oyuncular
        let mut players = std::mem::take(&mut g.mobs.players_buf);
        players.clear();
        players.push(g.player.pos);
        players.extend(self.net.remotes.values().filter_map(|r| r.feet()));
        if self.bench.is_none() {
            if let Some(v) = g.mobs.tick_voice(&g.world, g.player.pos, f.dt) {
                let to = v.pos - g.player.pos;
                // Kameranin sagi
                let right = vec2(-g.player.yaw.sin(), g.player.yaw.cos());
                let side = 0.5 + 0.35 * right.dot(vec2(to.x, to.z).normalize_or_zero());
                self.block_sounds.play_at(v.sound, to.length(), side, v.muffled);
            }
        }
        if client {
            g.mobs.players_buf = players;
            g.mobs.tick_mirror(f.dt);
            g.mobs.tick_bodies(&g.world, f.dt);
            return;
        }
        let started = Instant::now();
        if let Some(list) = self.bench.as_mut().and_then(|b| b.take_mobs(g.world.terrain(), g.player.pos)) {
            g.mobs.load_saved(g.world.id, list);
        }
        // Zombilerin hedefleri: olu ve god modunda olmayanlar
        g.mobs.prey.clear();
        if !g.health.dead && !g.god_mode {
            g.mobs.prey.push(Prey { id: None, feet: g.player.pos });
        }
        g.mobs.prey.extend(self.net.remotes.iter().filter_map(|(id, r)| {
            r.state.filter(|s| !s.dead && !s.god).map(|s| Prey { id: Some(*id), feet: Vec3::from_array(s.p) })
        }));
        let allow_spawn = self.bench.as_ref().is_none_or(|b| b.wild_mobs());
        g.mobs.tick(&g.world, f.dt, &players, allow_spawn);
        g.mobs.players_buf = players;
        g.mobs.tick_bodies(&g.world, f.dt);
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_MOBS, started);
        }
        // Dogma / olum / vurulma kayda yazilsin (yurumek kayit istemez)
        if g.mobs.take_dirty() {
            g.world.unsaved_changes = true;
        }
        // Devrilmesi biten hayvanlar: cig et (tek oyunculu yerel, host'ta ag esyasi)
        while let Some(c) = g.mobs.pop_corpse() {
            let count = g.mobs.roll_meat(c.kind);
            let at = c.pos + vec3(0.0, 0.6, 0.0);
            if count > 0 {
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, c.kind.meat(), count, 2.0, 0.4);
            }
            if c.killed_by_local {
                g.xp += 1;
            }
        }
        while let Some(bite) = self.game.mobs.pop_bite() {
            let dir = bite.dir.to_array();
            match (bite.target, self.net.session.as_mut()) {
                (None, _) => self.apply_hurt(ZOMBIE_DAMAGE, protocol::ZOMBIE_ATTACKER, dir),
                (Some(id), Some(session)) => session.send_zombie_hit(id, ZOMBIE_DAMAGE, dir),
                _ => {}
            }
        }
        // Host: hayvan listesi istemcilere
        let g = &mut self.game;
        if let Some(session) = self.net.session.as_mut() {
            g.mobs.snap_timer += f.dt;
            if g.mobs.snap_timer >= protocol::MOB_SNAP_INTERVAL {
                g.mobs.snap_timer = 0.0;
                g.mobs.fill_snapshots();
                session.send_mobs(&g.mobs.snaps_buf);
            }
        }
    }

    /// Yerel oyuncu bakilan hayvana vurdu. Istemci: host'a sorulur (hemen
    /// kizarir); tek oyunculu / host: hasar hemen uygulanir.
    pub(super) fn hit_mob_local(&mut self, id: u64, held: Option<u8>) {
        let g = &mut self.game;
        match self.net.session.as_mut().filter(|s| !s.is_host()) {
            Some(session) => {
                session.attack_mob(id);
                g.mobs.predict_hit(id);
            }
            None => {
                let damage = mob_damage(held, g.god_mode);
                g.mobs.hurt(id, damage, g.player.pos, true);
            }
        }
    }

    /// Host: bir istemcinin hayvan vurusu (bekleme suresi host'ta dogrulandi).
    /// Erim, hayvanin ve saldiranin host'taki konumlarindan olculur; hasar
    /// saldiranin eldeki esyasina (ag durumu) gore.
    pub(super) fn hit_mob_remote(&mut self, attacker: u64, id: u64) {
        let Some(state) = self.net.remotes.get(&attacker).and_then(|r| r.state) else {
            return;
        };
        if state.dead {
            return;
        }
        let g = &mut self.game;
        let Some(mob) = g.mobs.get(id).filter(|m| m.alive()) else {
            return;
        };
        if !protocol::mob_in_reach(state.p, mob.pos.to_array()) {
            return;
        }
        let held = (state.held != 0).then_some(state.held);
        let damage = mob_damage(held, state.god);
        g.mobs.hurt(id, damage, Vec3::from_array(state.p), false);
    }

    /// Istemci: host'tan gelen hayvan listesi
    pub(super) fn apply_mob_snapshot(&mut self, snaps: &[protocol::MobSnap]) {
        if self.net.session.as_ref().is_some_and(|s| s.is_host()) {
            return;
        }
        let g = &mut self.game;
        g.mobs.bind_world(g.world.id);
        if g.mobs.apply_snapshot(snaps) {
            g.xp += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::MobKind;

    #[test]
    fn damage_depends_on_tool_and_god_mode() {
        assert_eq!(mob_damage(None, false), 1);
        assert_eq!(mob_damage(Some(STONE), false), 1);
        assert_eq!(mob_damage(Some(WOODEN_PICKAXE), false), 2);
        assert!(mob_damage(None, true) >= MobKind::Cow.max_hp());
    }
}
