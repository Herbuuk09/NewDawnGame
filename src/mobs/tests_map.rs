//! Gizli harita testleri: uzakta yasama, telafi, beden kazanma, agil ve yer alti
use super::save::{decode, encode};
use super::store::MAP_RADIUS;
use super::tests::{flat_world, run, GROUND};
use super::*;
use crate::world::{find_spawn, terrain_height};
use crate::{COBBLESTONE, SEA};

/// Dunyanin saatini ilerleterek isletir
fn pass(mobs: &mut Mobs, world: &mut World, hours: f32, players: &[Vec3]) {
    let dt = 0.1;
    let steps = (hours as f64 * routine::secs_per_hour() / dt as f64) as usize;
    for _ in 0..steps {
        crate::daytime::advance(&mut world.time_of_day, &mut world.day, dt);
        mobs.tick(world, dt, players, false);
    }
}

fn skip(world: &mut World, days: u32) {
    world.day += days;
}

/// Uretilen karada `n` serbest koyun; merkez de doner
fn herd(world: &World, n: usize) -> (Vec3, Vec<SavedMob>) {
    let (x, z) = find_spawn(world.terrain());
    let mut list = Vec::new();
    for i in 0..400 {
        let p = vec2(x as f32, z as f32) + Vec2::from_angle(i as f32 * 2.4) * i as f32 * 0.5;
        let h = terrain_height(p.x.round() as i32, p.y.round() as i32, world.terrain());
        if h > SEA && list.len() < n {
            let at = vec3(p.x, h as f32 + 0.5, p.y);
            list.push(SavedMob { roams: true, ..SavedMob::new(MobKind::Sheep, at, 0.0, 4) });
        }
    }
    assert_eq!(list.len(), n);
    (vec3(x as f32, 0.0, z as f32), list)
}

fn flat(p: Vec3) -> Vec2 {
    vec2(p.x, p.z)
}

#[test]
fn mapped_mobs_keep_living_without_bodies() {
    let mut world = World::new(0);
    let (center, list) = herd(&world, 40);
    let mut mobs = Mobs::new();
    mobs.load_saved(1, list);
    let players = [center + vec3(700.0, 60.0, 0.0)];
    pass(&mut mobs, &mut world, 0.1, &players);
    let spots = |m: &Mobs| -> HashMap<u64, Vec3> { m.stored_iter().map(|s| (s.id, s.pos_at(m.now()))).collect() };
    let before = spots(&mobs);
    pass(&mut mobs, &mut world, 1.0, &players);
    let after = spots(&mobs);
    assert!(mobs.list.is_empty() && after.len() == 40 && mobs.stored_len() == 40);
    let moved = after.iter().filter(|(id, p)| p.distance(before[id]) > 1.0).count();
    assert!(moved > 25, "{moved}");
    for (id, p) in &after {
        // Karada kalir ve bir saatte yuruyebileceginden uzaga gitmez
        assert!(terrain_height(p.x.round() as i32, p.z.round() as i32, world.terrain()) >= SEA, "{p}");
        assert!(flat(*p).distance(flat(before[id])) < 1.2 * routine::secs_per_hour() as f32);
    }
    // Konum yururken surekli akar: bir karede ziplamaz
    let last = spots(&mobs);
    pass(&mut mobs, &mut world, 0.2 / routine::secs_per_hour() as f32, &players);
    assert!(spots(&mobs).iter().all(|(id, p)| flat(*p).distance(flat(last[id])) < 0.7));
}

#[test]
fn herd_rests_near_home_at_night() {
    let mut world = World::new(0);
    let (center, list) = herd(&world, 40);
    let mut mobs = Mobs::new();
    mobs.load_saved(1, list);
    let players = [center + vec3(700.0, 60.0, 0.0)];
    world.time_of_day = 9.0;
    pass(&mut mobs, &mut world, 5.0, &players);
    let still: Vec<Vec3> = mobs.stored_iter().map(|s| s.pos_at(mobs.now())).collect();
    pass(&mut mobs, &mut world, 0.5, &players);
    let now = mobs.now();
    let resting = mobs.stored_iter().filter(|s| still.contains(&s.pos_at(now))).count();
    assert!(resting > 30, "{resting}");
}

#[test]
fn time_away_from_the_map_is_made_up_on_return() {
    let mut world = World::new(0);
    let (center, list) = herd(&world, 40);
    let mut mobs = Mobs::new();
    mobs.load_saved(1, list.clone());
    let far = [center + vec3(MAP_RADIUS + 1500.0, 60.0, 0.0)];
    let near = [center + vec3(700.0, 60.0, 0.0)];
    // Numaralar yukleme sirasiyla verilir
    let gone = |m: &Mobs, from: &[SavedMob]| -> Vec<f32> {
        m.stored_iter().map(|s| flat(s.pos_at(m.now())).distance(flat(from[s.id as usize - 1].pos))).collect()
    };
    pass(&mut mobs, &mut world, 1.0, &far);
    skip(&mut world, 3);
    pass(&mut mobs, &mut world, 0.1, &far);
    assert!(gone(&mobs, &list).iter().all(|d| *d == 0.0), "haritanin disinda islenmez");
    assert!(mobs.dots(&far).all(|d| d.life == Life::Paused));
    // Kayit ve yukleme aradaki sureyi unutmaz
    let mut mobs2 = Mobs::new();
    let list2 = decode(&mobs.save_bytes());
    mobs2.load_saved(2, list2.clone());
    for (m, from) in [(&mut mobs, &list), (&mut mobs2, &list2)] {
        pass(m, &mut world, 2.5 / routine::secs_per_hour() as f32, &near);
        let d = gone(m, from);
        assert!(d.iter().filter(|d| **d > 2.0).count() > 25, "{d:?}");
        assert!(d.iter().all(|d| *d < 100.0), "{d:?}");
        assert!(m.dots(&near).all(|d| d.life == Life::Mapped));
    }
}

#[test]
fn clock_set_back_does_not_freeze_the_map() {
    let mut world = World::new(0);
    let (center, list) = herd(&world, 20);
    let mut mobs = Mobs::new();
    mobs.load_saved(1, list);
    let players = [center + vec3(700.0, 60.0, 0.0)];
    world.time_of_day = 8.0;
    pass(&mut mobs, &mut world, 0.2, &players);
    world.time_of_day = 1.0;
    pass(&mut mobs, &mut world, 0.1, &players);
    let now = mobs.now();
    assert!(mobs.stored_iter().all(|s| s.start <= now && s.until < now + 2.0));
}

#[test]
fn returning_mobs_appear_on_real_ground() {
    let mut world = flat_world();
    let mut mobs = Mobs::new();
    let list = (0..20).map(|i| {
        // Haritada yurumus: yuksekligi kaba, biri de evin damina denk gelmis
        let at = vec3(-20.0 + i as f32 * 2.0, 25.0, 6.0);
        SavedMob { roams: true, moved: true, ..SavedMob::new(MobKind::Cow, at, 0.0, 5) }
    });
    mobs.load_saved(1, list.collect());
    for x in -2..=2 {
        world.set(x, 14, 6, COBBLESTONE);
    }
    run(&mut mobs, &world, 0.1, &[vec3(0.0, GROUND, 0.0)], false);
    assert_eq!(mobs.list.len(), 20);
    assert!(mobs.list.iter().all(|m| (m.pos.y - GROUND).abs() < 0.6), "zeminde");
}

#[test]
fn penned_mobs_stay_in_their_pen() {
    let mut world = flat_world();
    for i in -4..=4 {
        for y in 11..=12 {
            for (x, z) in [(i, -4), (i, 4), (-4, i), (4, i)] {
                world.set(x, y, z, COBBLESTONE);
            }
        }
    }
    assert!(!store::can_leave(&world, vec3(0.0, GROUND, 0.0)));
    assert!(store::can_leave(&world, vec3(8.0, GROUND, 0.0)));
    let mut mobs = Mobs::new();
    let id = mobs.spawn(MobKind::Cow, vec3(0.0, GROUND, 0.0), 0.0);
    pass(&mut mobs, &mut world, 0.05, &[Vec3::ZERO]);
    let far = [vec3(700.0, 60.0, 0.0)];
    pass(&mut mobs, &mut world, 0.02, &far);
    let at = mobs.stored_iter().next().expect("haritada").pos;
    skip(&mut world, 2);
    pass(&mut mobs, &mut world, 1.0, &far);
    pass(&mut mobs, &mut world, 0.01, &[Vec3::ZERO]);
    let m = mobs.get(id).expect("geri geldi");
    assert!(m.pos.distance(at) < 1.0, "{} {at}", m.pos);
}

#[test]
fn buried_monster_is_heard_but_has_no_body_until_close() {
    let mut world = flat_world();
    // Yerin altinda, x 0..2'de kapali bir oda
    for x in 0..=2 {
        for z in 0..=2 {
            for y in 1..=3 {
                world.set(x, y, z, crate::AIR);
            }
        }
    }
    let chunk = world.chunks.get_mut(&(0, 0)).unwrap();
    chunk.light = vec![crate::world::light::pack(0, 0); chunk.blocks.len()];
    let mut mobs = Mobs::new();
    let id = mobs.spawn(MobKind::Zombie, vec3(1.0, 0.5, 1.0), 0.0);
    let above = vec3(1.0, GROUND, 1.0);
    run(&mut mobs, &world, 0.3, &[above], false);
    assert!(mobs.get(id).is_none() && mobs.stored_len() == 1, "haritada");
    let voice = (0..400).find_map(|_| mobs.tick_voice(&world, vec3(-20.0, GROUND, 1.0), 0.1)).expect("duyulur");
    assert!(voice.muffled && voice.sound == crate::sound::Sound::Zombie);
    assert!((voice.pos - vec3(1.0, 0.5, 1.0)).length() < 0.1);
    // Kazarak yaklasinca belirir
    run(&mut mobs, &world, 0.3, &[vec3(1.0, 6.5, 1.0)], false);
    assert!(mobs.get(id).is_some());
}

#[test]
fn zombies_left_behind_die_at_dawn() {
    let mut world = flat_world();
    world.time_of_day = 14.0;
    let mut mobs = Mobs::new();
    mobs.spawn(MobKind::Zombie, vec3(0.0, GROUND, 0.0), 0.0);
    mobs.list[0].night_born = true;
    let far = [vec3(700.0, 60.0, 0.0)];
    pass(&mut mobs, &mut world, 0.1, &far);
    assert_eq!(mobs.stored_len(), 1, "gece haritada");
    assert!(mobs.saved().is_empty(), "kaydedilmez");
    skip(&mut world, 1);
    world.time_of_day = 3.0;
    pass(&mut mobs, &mut world, 0.05, &far);
    assert_eq!(mobs.stored_len(), 0);
}

#[test]
fn far_bodies_are_ticked_less_but_walk_as_far() {
    let world = flat_world();
    let walk = |player: Vec3| {
        let mut mobs = Mobs::new();
        let id = mobs.spawn(MobKind::Sheep, vec3(-20.0, GROUND, 0.0), 0.0);
        run(&mut mobs, &world, 0.5, &[player], false);
        let m = &mut mobs.list[0];
        (m.ai, m.target_yaw, m.speed, m.ai_timer) = (AiState::Wander, 0.0, 1.2, 100.0);
        let from = m.pos.x;
        run(&mut mobs, &world, 10.0, &[player], false);
        mobs.get(id).unwrap().shown().x - from
    };
    let (near, far) = (walk(vec3(-20.0, GROUND, 3.0)), walk(vec3(60.0, GROUND, 40.0)));
    assert!(near > 10.0 && (near - far).abs() < 0.4, "{near} {far}");
}

/// Haritadaki butun karelere bakilacak kadar bekler
fn settle_all(mobs: &mut Mobs, world: &World, players: &[Vec3]) {
    for _ in 0..200 {
        mobs.tick(world, 0.1, players, true);
    }
}

#[test]
fn far_country_is_full_of_herds() {
    let world = World::new(0);
    let (center, _) = herd(&world, 1);
    let mut mobs = Mobs::new();
    settle_all(&mut mobs, &world, &[center]);
    let far = |lo: f32, hi: f32| {
        mobs.dots(&[center]).filter(|d| (lo..hi).contains(&flat(d.pos).distance(flat(center)))).count()
    };
    let (mid, edge) = (far(100.0, 500.0), far(500.0, MAP_RADIUS));
    assert!(mid > 40 && edge > 150, "{mid} {edge}");
    assert!(mobs.stored_len() < 2000, "{}", mobs.stored_len());
    assert!(mobs.stored_iter().all(|s| terrain_height(s.pos.x.round() as i32, s.pos.z.round() as i32, world.terrain()) >= SEA));
    // Uzaklasinca yeni yer de doludur
    let there = center + vec3(1500.0, 0.0, 0.0);
    settle_all(&mut mobs, &world, &[there]);
    let near = mobs.dots(&[there]).filter(|d| flat(d.pos).distance(flat(there)) < MAP_RADIUS).count();
    assert!(near > 150, "{near}");
}

#[test]
fn hunted_herds_do_not_return_on_reload_but_over_days() {
    let mut world = World::new(0);
    let (center, _) = herd(&world, 1);
    let mut mobs = Mobs::new();
    settle_all(&mut mobs, &world, &[center]);
    let full = mobs.stored_len();
    mobs.stored.clear();
    mobs.stored_count = 0;
    let bytes = mobs.save_bytes();
    let mut back = Mobs::new();
    back.load_bytes(1, &bytes);
    settle_all(&mut back, &world, &[center]);
    assert_eq!(back.stored_len(), 0, "yeniden giriste geri gelmez");
    for _ in 0..40 {
        skip(&mut world, 1);
        settle_all(&mut back, &world, &[center]);
    }
    let again = back.stored_len();
    assert!(again > full / 5 && again < full * 2, "{again} / {full}");
}

#[test]
fn old_animal_files_still_load() {
    let list = [SavedMob::new(MobKind::Cow, vec3(1.0, 20.5, 2.0), 0.3, 4)];
    let new = encode(&list);
    let mut old = new[..9 + 18].to_vec();
    old[4] = 1;
    assert_eq!(decode(&old), list);
}
