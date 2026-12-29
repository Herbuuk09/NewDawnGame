//! Hayvan yapay zekasi (dur / dolas / kac) ve fizik (yercekimi, blok
//! carpismasi, 1 blokluk basamaga ziplama, suda yuzme).
use super::{routine, AiState, Mob, MobKind};
use crate::world::{cell_of, is_solid, solid_top, World};
use crate::WATER;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

/// Yercekimi (blok / sn^2) ve en hizli dusus
const GRAVITY: f32 = 24.0;
const MAX_FALL: f32 = 30.0;
/// 1 blokluk basamaga ziplama hizi (~1.17 blok yukselir)
const JUMP_SPEED: f32 = 7.5;
/// Yarim blokluk arazi basamagina kucuk sicrama
const HOP_SPEED: f32 = 5.4;
/// Kacarken kosma hizi (blok / sn)
const FLEE_SPEED: f32 = 3.0;
/// Bu kadar bloktan derin dusus olan yere yurumez
const MAX_DROP: i32 = 3;
/// Duran canlinin zemini bu aralikla yeniden denenir (sn)
const STILL_CHECK: f32 = 0.25;
/// Ayagin alt orneklemesi: zemine tam degmek carpisma sayilmaz
const FEET_EPS: f32 = 0.001;

/// Iki aci arasindaki en kisa fark (-PI..PI)
pub fn angle_diff(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

/// `yaw`'i `target`'a en fazla `max_step` radyan dondur
pub fn turn_towards(yaw: f32, target: f32, max_step: f32) -> f32 {
    let d = angle_diff(yaw, target);
    let out = yaw + d.clamp(-max_step, max_step);
    (out + PI).rem_euclid(TAU) - PI
}

/// Hayvanin bulundugu chunk'in blok verisi bellekte mi? (degilse donar)
pub fn chunk_loaded(world: &World, pos: Vec3) -> bool {
    let c = cell_of(pos);
    world.is_full(c.0.div_euclid(16), c.2.div_euclid(16))
}

/// Ayagi `pos`ta duran `kind` hayvaninin kutusu kati bloga giriyor mu?
pub fn collides(world: &World, pos: Vec3, kind: MobKind) -> bool {
    let hw = kind.half_width();
    let h = kind.height();
    for dx in [-hw, hw] {
        for dz in [-hw, hw] {
            for dy in [FEET_EPS, h * 0.5, h] {
                if solid_top(world, vec3(pos.x + dx, pos.y + dy, pos.z + dz)).is_some() {
                    return true;
                }
            }
        }
    }
    false
}

/// Kutudan tasan govde ve kafanin (bkz. MobKind::overhang) kac noktasi kati
/// blogun icinde. Hareket ve donus bu sayiyi artiramaz: hayvan bloga girmez,
/// bir sekilde girmisse (yanina blok kondu) cikabilir.
pub fn body_hits(world: &World, pos: Vec3, yaw: f32, kind: MobKind) -> usize {
    let (sin, cos) = yaw.sin_cos();
    let mut hits = 0;
    for &(ahead, half, low, high) in kind.overhang() {
        for side in [-half, 0.0, half] {
            for y in [low, high] {
                let p = pos + vec3(cos * ahead - sin * side, y, sin * ahead + cos * side);
                hits += solid_top(world, p).is_some() as usize;
            }
        }
    }
    hits
}

/// Hayvani `yaw`a dondurur; govdesi ya da kafasi bloga girecekse donmez,
/// yer acmak icin biraz geri cekilir
fn turn(m: &mut Mob, world: &World, yaw: f32) {
    let now = body_hits(world, m.pos, m.yaw, m.kind);
    if body_hits(world, m.pos, yaw, m.kind) <= now {
        m.yaw = yaw;
        return;
    }
    let back = m.pos - vec3(m.yaw.cos(), 0.0, m.yaw.sin()) * 0.03;
    if !collides(world, back, m.kind) && body_hits(world, back, m.yaw, m.kind) <= now {
        m.pos = back;
    }
}

/// Ayak hizasi suyun icinde mi?
fn in_water(world: &World, pos: Vec3) -> bool {
    let c = cell_of(pos + vec3(0.0, 0.4, 0.0));
    world.get(c.0, c.1, c.2) == WATER
}

/// `dir` yonunde bir adim ilerisi guvenli mi? (MAX_DROP'tan derin ucurum ya
/// da su yoksa). Onunde duvar varsa guvenli sayilir (ziplar ya da takilir).
fn ahead_safe(world: &World, m: &Mob, dir: Vec2) -> bool {
    let probe = m.pos + vec3(dir.x, 0.0, dir.y) * (m.kind.half_width() + 0.4);
    let c = cell_of(probe - vec3(0.0, 0.5, 0.0));
    if is_solid(world.get(c.0, c.1 + 1, c.2)) {
        return true;
    }
    for d in 0..MAX_DROP {
        let b = world.get(c.0, c.1 - d, c.2);
        if b == WATER {
            return false;
        }
        if is_solid(b) {
            return true;
        }
    }
    false
}

/// Bir blok yururken bacagin aldigi aci (radyan)
pub const STRIDE: f32 = 4.5;

/// Yurume animasyonu: `speed` gercek yatay hiz (blok / sn)
pub fn animate(m: &mut Mob, speed: f32, dt: f32) {
    let want = (speed / 1.2).min(1.3);
    m.walk_amount += (want - m.walk_amount) * (1.0 - (-dt * 8.0).exp());
    m.walk_phase = (m.walk_phase + speed * dt * STRIDE) % TAU;
}

/// Durum makinesi: dur -> dolas -> dur; vurulunca kac. `r`: 0..1 rastgele.
fn think(m: &mut Mob, world: &World, dt: f32, r: [f32; 3]) {
    m.ai_timer -= dt;
    match m.ai {
        AiState::Idle => {
            m.speed = 0.0;
            if m.ai_timer <= 0.0 {
                let resting = routine::resting(m.kind, world.time_of_day);
                let reach = routine::reach(resting);
                if resting && m.home.distance(vec2(m.pos.x, m.pos.z)) <= reach {
                    m.ai_timer = 4.0 + 6.0 * r[2];
                    return;
                }
                m.ai = AiState::Wander;
                m.target_yaw = routine::heading(m.pos, &mut m.home, reach, r[0]);
                m.speed = 0.9 + 0.4 * r[1];
                m.ai_timer = 2.0 + 3.0 * r[2];
            }
        }
        AiState::Wander => {
            if m.ai_timer <= 0.0 {
                m.ai = AiState::Idle;
                m.speed = 0.0;
                m.ai_timer = 2.0 + 4.0 * r[1];
            }
        }
        AiState::Flee => {
            m.speed = FLEE_SPEED;
            let away = m.pos - m.flee_from;
            if away.x * away.x + away.z * away.z > 1e-4 {
                m.target_yaw = away.z.atan2(away.x);
            }
            if m.ai_timer <= 0.0 {
                m.ai = AiState::Idle;
                m.speed = 0.0;
                m.ai_timer = 1.0 + 2.0 * r[1];
            }
        }
        AiState::Chase(target) => {
            let to = target - m.pos;
            m.target_yaw = to.z.atan2(to.x);
            // Dibine girince durur, ic ice gecmez
            m.speed = if to.x * to.x + to.z * to.z > 0.8 { super::zombie::CHASE_SPEED } else { 0.0 };
        }
    }
    if m.yaw == m.target_yaw {
        return;
    }
    let rate = if matches!(m.ai, AiState::Flee | AiState::Chase(_)) { 8.0 } else { 3.0 };
    turn(m, world, turn_towards(m.yaw, m.target_yaw, rate * dt));
}

/// Bir hayvanin bir karesi (host / tek oyunculu)
pub fn step(m: &mut Mob, world: &World, dt: f32, r: [f32; 3]) {
    m.hurt_flash = (m.hurt_flash - dt).max(0.0);
    // Chunk'i bellekte olmayan hayvan donar (yere dusup dunyadan cikmasin)
    if !chunk_loaded(world, m.pos) {
        return;
    }
    if let Some(t) = m.death_timer.as_mut() {
        *t += dt;
        m.speed = 0.0;
    } else {
        think(m, world, dt, r);
    }
    if m.ai == AiState::Idle && m.on_ground && m.alive() && m.still > 0.0 && m.knock.length_squared() < 1e-3 {
        m.still -= dt;
        animate(m, 0.0, dt);
        return;
    }
    let dir = vec2(m.yaw.cos(), m.yaw.sin());
    // Hedef yone donmeden yurumez
    let facing = angle_diff(m.yaw, m.target_yaw).abs() < 0.8;
    let mut walk = if m.speed > 0.0 && facing { dir * m.speed * crate::tuning::get().mob_speed } else { Vec2::ZERO };
    if walk != Vec2::ZERO && m.on_ground && !ahead_safe(world, m, dir) {
        walk = Vec2::ZERO;
        if m.ai == AiState::Flee {
            // Ucurum / su: yana dogru kac
            m.flee_from = m.pos + vec3(-dir.y, 0.0, dir.x) * 4.0;
        } else if !matches!(m.ai, AiState::Chase(_)) {
            m.ai = AiState::Idle;
            m.speed = 0.0;
            m.ai_timer = 1.0 + 2.0 * r[2];
        }
    }
    let water = in_water(world, m.pos);
    let slow = if water { 0.6 } else { 1.0 };
    let flow = if water { world.flow_at(m.pos + vec3(0.0, 0.4, 0.0)) } else { Vec3::ZERO };
    m.vel.x = walk.x * slow + m.knock.x + flow.x;
    m.vel.z = walk.y * slow + m.knock.z + flow.z;
    m.knock *= (-dt * 6.0).exp();
    if water {
        // Suda yavasca yuzeye cikar
        m.vel.y = (m.vel.y + 10.0 * dt).min(1.0);
    } else {
        m.vel.y = (m.vel.y - GRAVITY * dt).max(-MAX_FALL);
    }
    let before = m.pos;
    let airborne = !m.on_ground;
    let blocked = physics(m, world, dt);
    m.still = if water || airborne { 0.0 } else { STILL_CHECK };
    // Basamak: yururken onune yarim ya da 1 blok cikinca zipla (ustu bossa)
    if blocked && m.on_ground && m.alive() && walk != Vec2::ZERO {
        let free = |rise: f32| {
            let up = m.pos + vec3(0.0, rise, 0.0);
            !collides(world, up, m.kind) && !collides(world, up + vec3(dir.x, 0.0, dir.y) * 0.3, m.kind)
        };
        if let Some((_, speed)) = [(0.55, HOP_SPEED), (1.05, JUMP_SPEED)].into_iter().find(|j| free(j.0)) {
            m.vel.y = speed;
        }
    }
    if water && blocked && walk != Vec2::ZERO {
        // Suda kiyiya tirmanmak icin biraz yukari
        m.vel.y = m.vel.y.max(3.0);
    }
    let moved = vec2(m.pos.x - before.x, m.pos.z - before.z).length() / dt.max(1e-4);
    animate(m, moved, dt);
    if blocked {
        // Takilan canli seyrek islenirken duvara kaymasin (bkz. Mob::shown)
        (m.vel.x, m.vel.z) = (0.0, 0.0);
    }
}

/// Hizla hareket ve eksen eksen carpisma. Yatayda bir yere takildiysa true.
fn physics(m: &mut Mob, world: &World, dt: f32) -> bool {
    let fastest = m.vel.abs().max_element() * dt;
    let steps = ((fastest / 0.3).ceil() as i32).clamp(1, 8);
    let h = dt / steps as f32;
    let mut blocked = false;
    m.on_ground = false;
    for _ in 0..steps {
        let hits = body_hits(world, m.pos, m.yaw, m.kind);
        for axis in [0usize, 2] {
            let mut p = m.pos;
            p[axis] += m.vel[axis] * h;
            if collides(world, p, m.kind) || body_hits(world, p, m.yaw, m.kind) > hits {
                blocked = true;
                m.knock[axis] = 0.0;
            } else {
                m.pos = p;
            }
        }
        let mut p = m.pos;
        p.y += m.vel.y * h;
        // Yukari ziplarken kafa tavana girmesin (inerken govde takilmaz)
        let bumps = m.vel.y > 0.0 && body_hits(world, p, m.yaw, m.kind) > body_hits(world, m.pos, m.yaw, m.kind);
        if !collides(world, p, m.kind) && !bumps {
            m.pos = p;
            continue;
        }
        if m.vel.y < 0.0 {
            // Zemine otur: ayak, girdigi blogun ya da basamagin tam ustune
            let snapped = vec3(p.x, ((p.y + FEET_EPS) * 2.0).floor() * 0.5 + 0.5, p.z);
            if !collides(world, snapped, m.kind) {
                m.pos = snapped;
            }
            m.on_ground = true;
        }
        m.vel.y = 0.0;
    }
    blocked
}
