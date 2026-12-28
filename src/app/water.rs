//! Suyun her kare islenmesi: akinti hesabi ve suya dokunanlarin (oyuncular,
//! hayvanlar, dusen esyalar) cikardigi halkalar.
use super::*;

/// Halka araligi (sn): suda ilerleyen govde bu sikliktan daha sik dalga cikarmaz
const WAKE_INTERVAL: f32 = 0.12;

/// Suda ilerleyen govdenin halkasi (konum, yaricap, kuvvet). Yalnizca su
/// yuzunu yaran govde: dipte yuruyen halka cikarmaz.
fn wake(world: &World, feet: Vec3, height: f32, half_width: f32, moved: Vec3, dt: f32) -> Option<(Vec3, f32, f32)> {
    let speed = moved.length() / dt.max(1e-3);
    let surface = world.water_surface(feet + vec3(0.0, 0.1, 0.0))?;
    (speed > 0.4 && surface < feet.y + height).then(|| (feet, half_width + 0.1, (speed * 0.08).min(0.7)))
}

impl App {
    pub(super) fn tick_water(&mut self, f: &Frame) {
        if !self.world_ticking(f) {
            return;
        }
        let g = &mut self.game;
        for (at, force) in g.dropped.splashes.drain(..) {
            g.world.water.splash(at, 0.4, force);
        }
        g.wake_timer += f.dt;
        if g.wake_timer >= WAKE_INTERVAL {
            let dt = std::mem::take(&mut g.wake_timer);
            let me = (!g.player.flying).then_some((g.player.pos, 1.8, 0.3));
            let others = self.net.remotes.values().filter(|r| r.visible()).map(|r| (r.avatar.pos, 1.8, 0.3));
            let mobs = g.mobs.list.iter().map(|m| (m.pos, 1.0, m.kind.half_width()));
            let bodies: Vec<_> = me
                .into_iter()
                .chain(others)
                .chain(mobs)
                .filter(|b| (b.0 - g.player.pos).length_squared() < 30.0 * 30.0)
                .collect();
            let mut wakes = Vec::new();
            for &(feet, height, width) in &bodies {
                // Ayni govdenin onceki yeri: en yakin eski nokta
                let old = g.wake_from.iter().copied().min_by(|a, b| a.distance_squared(feet).total_cmp(&b.distance_squared(feet)));
                if let Some(old) = old.filter(|o| o.distance(feet) < 3.0) {
                    wakes.extend(wake(&g.world, feet, height, width, feet - old, dt));
                }
            }
            g.wake_from = bodies.iter().map(|b| b.0).collect();
            for (at, radius, force) in wakes {
                g.world.water.splash(at, radius, force);
            }
        }
        g.world.tick_water(g.player.pos, f.dt);
    }
}
