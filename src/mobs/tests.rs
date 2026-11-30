use super::spawn::{find_spawn_surface, LOCAL_CAP, LOCAL_RADIUS};
use super::*;
use crate::protocol::MOB_FLAG_DYING;
use crate::world::{idx, GEN_VOLUME};
use crate::{GRASS, LEAVES, SAND, STONE, WATER, WOOD};

/// Duz dunya: y 0..9 tas, y 10 cimen; chunk -3..=3 (x, z: -48..63) yuklu
pub(super) fn flat_world() -> World {
    let mut world = World::new(0);
    let mut blocks = vec![0u8; GEN_VOLUME];
    for z in 0..16 {
        for x in 0..16 {
            for y in 0..10 {
                blocks[idx(x, y, z)] = STONE;
            }
            blocks[idx(x, 10, z)] = GRASS;
        }
    }
    for cz in -3..=3 {
        for cx in -3..=3 {
            world.accept_generated(cx, cz, blocks.clone());
        }
    }
    world
}

/// Cimenin ustunde duran ayak yuksekligi
pub(super) const GROUND: f32 = 10.5;

pub(super) fn run(mobs: &mut Mobs, world: &World, secs: f32, players: &[Vec3], spawn: bool) {
    let mut t = 0.0;
    while t < secs {
        mobs.tick(world, 1.0 / 60.0, players, spawn);
        t += 1.0 / 60.0;
    }
}

#[test]
fn cow_and_sheep_die_after_right_hits_and_drop_meat() {
    let world = flat_world();
    let mut mobs = Mobs::new();
    let player = vec3(0.0, GROUND, 0.0);
    let cow = mobs.spawn(MobKind::Cow, vec3(3.0, GROUND, 0.0), 0.0);
    for _ in 0..3 {
        assert!(mobs.hurt(cow, 1, player, true));
    }
    assert!(mobs.get(cow).unwrap().alive(), "inek 4 canli");
    assert_eq!(mobs.get(cow).unwrap().ai, AiState::Flee, "vurulan kacar");
    assert!(mobs.hurt(cow, 1, player, true));
    assert!(!mobs.get(cow).unwrap().alive());
    assert!(!mobs.hurt(cow, 1, player, true), "olen hayvana vurulmaz");
    // Koyun 3 canli; kazmayla (2 hasar) iki vurus
    let sheep = mobs.spawn(MobKind::Sheep, vec3(-3.0, GROUND, 0.0), 0.0);
    mobs.hurt(sheep, 2, player, false);
    assert!(mobs.get(sheep).unwrap().alive());
    mobs.hurt(sheep, 2, player, false);
    assert!(!mobs.get(sheep).unwrap().alive());
    // Devrilme bitince listeden cikar, et dusurulecek yer kalir
    run(&mut mobs, &world, DEATH_TIME + 0.1, &[player], false);
    assert!(mobs.list.is_empty());
    let mut corpses = Vec::new();
    while let Some(c) = mobs.pop_corpse() {
        corpses.push(c);
    }
    assert_eq!(corpses.len(), 2);
    assert!(corpses.iter().any(|c| c.kind == MobKind::Cow && c.killed_by_local));
    assert!(corpses.iter().any(|c| c.kind == MobKind::Sheep && !c.killed_by_local));
    // Et miktari tur araliginda ve araligin her degeri cikabilir
    for kind in [MobKind::Cow, MobKind::Sheep] {
        let (lo, hi) = kind.meat_range();
        let rolls: Vec<u32> = (0..300).map(|_| mobs.roll_meat(kind)).collect();
        assert!(rolls.iter().all(|n| (lo..=hi).contains(n)));
        for n in lo..=hi {
            assert!(rolls.contains(&n), "{:?} {} hic cikmadi", kind, n);
        }
    }
    assert_eq!(MobKind::Cow.meat_range(), (1, 3));
    assert_eq!(MobKind::Sheep.meat_range(), (1, 2));
}

#[test]
fn far_mobs_are_stored_and_come_back() {
    let world = flat_world();
    let mut mobs = Mobs::new();
    mobs.set_entity_distance(2);
    assert_eq!(mobs.active_radius, 32.0);
    let player = vec3(0.0, GROUND, 0.0);
    let near = mobs.spawn(MobKind::Cow, vec3(20.0, GROUND, 0.0), 0.0);
    let far = mobs.spawn(MobKind::Sheep, vec3(45.0, GROUND, 3.0), 0.0);
    run(&mut mobs, &world, 0.1, &[player], false);
    assert!(mobs.get(near).is_some());
    assert!(mobs.get(far).is_none(), "menzil disi etkin degil");
    assert_eq!(mobs.stored_len(), 1, "silinmez, saklanir");
    // Baska bir oyuncunun menzilindeyse ayni numarayla geri gelir
    run(&mut mobs, &world, 0.3, &[player, vec3(40.0, GROUND, 0.0)], false);
    let back = mobs.get(far).expect("geri geldi");
    assert_eq!(back.pos, vec3(45.0, GROUND, 3.0));
    assert_eq!(mobs.stored_len(), 0);
    // Hic oyuncu yoksa hepsi saklanir
    run(&mut mobs, &world, 0.3, &[], false);
    assert!(mobs.list.is_empty());
    assert_eq!(mobs.stored_len(), 2);
}

#[test]
fn spawn_surface_needs_grass_with_headroom_in_loaded_chunk() {
    let mut world = flat_world();
    assert_eq!(find_spawn_surface(&world, 1, 1), Some(10));
    world.set(2, 10, 2, SAND);
    assert_eq!(find_spawn_surface(&world, 2, 2), None, "kum");
    world.set(3, 11, 3, WOOD);
    assert_eq!(find_spawn_surface(&world, 3, 3), None, "ustunde agac");
    world.set(4, 12, 4, LEAVES);
    assert_eq!(find_spawn_surface(&world, 4, 4), None, "1 blok bosluk yetmez");
    world.set(5, 10, 5, WATER);
    assert_eq!(find_spawn_surface(&world, 5, 5), None, "su");
    // Yuklenmemis chunk (World::get orayi tas sayar): kullanilmaz
    assert_eq!(find_spawn_surface(&world, 1000, 1000), None);
}

#[test]
fn spawning_fills_area_up_to_cap_on_grass_only() {
    let world = flat_world();
    let mut mobs = Mobs::new();
    let player = vec3(8.0, GROUND, 8.0);
    run(&mut mobs, &world, 120.0, &[player], true);
    assert!(!mobs.list.is_empty(), "hayvan dogmali");
    // Sayilan alanda (LOCAL_RADIUS) en fazla LOCAL_CAP dogar (saklananlar dahil)
    assert!(mobs.list.len() + mobs.stored_len() <= 40);
    let near = mobs
        .list
        .iter()
        .filter(|m| vec2(m.pos.x - player.x, m.pos.z - player.z).length() <= LOCAL_RADIUS)
        .count();
    assert!(near <= LOCAL_CAP + 3, "{}", near);
    for m in &mobs.list {
        let d = vec2(m.pos.x - player.x, m.pos.z - player.z).length();
        assert!(d <= mobs.active_radius);
        assert!((m.pos.y - GROUND).abs() < 0.01, "cimenin ustunde durur: {:?}", m.pos);
        assert!(!ai::collides(&world, m.pos, m.kind));
    }
    // Olcum modu gibi dogurma kapaliysa hic dogmaz
    let mut none = Mobs::new();
    run(&mut none, &world, 10.0, &[player], false);
    assert!(none.list.is_empty());
}

#[test]
fn physics_gravity_step_up_and_unloaded_freeze() {
    let mut world = flat_world();
    let mut mobs = Mobs::new();
    let player = vec3(0.0, GROUND, 0.0);
    // Havada dogan hayvan yere duser ve orada durur
    let id = mobs.spawn(MobKind::Cow, vec3(0.0, 20.0, 0.0), 0.0);
    run(&mut mobs, &world, 2.0, &[player], false);
    assert!((mobs.get(id).unwrap().pos.y - GROUND).abs() < 0.01);
    // Doguya yururken 1 blokluk basamaga cikar
    for x in 3..=8 {
        for z in -3..=3 {
            world.set(x, 11, z, STONE);
        }
    }
    mobs.list.clear();
    let id = mobs.spawn(MobKind::Sheep, vec3(0.0, GROUND, 0.0), 0.0);
    let start_walk = |mobs: &mut Mobs| {
        let m = mobs.list.iter_mut().find(|m| m.id == id).unwrap();
        m.ai = AiState::Wander;
        m.target_yaw = 0.0;
        m.speed = 1.2;
        m.ai_timer = 100.0;
    };
    for _ in 0..40 {
        start_walk(&mut mobs);
        run(&mut mobs, &world, 0.1, &[player], false);
    }
    let m = mobs.get(id).unwrap();
    assert!(m.pos.x > 3.0 && (m.pos.y - (GROUND + 1.0)).abs() < 0.01, "basamak: {:?}", m.pos);
    // Chunk'i yuklu olmayan yerdeki hayvan donar (dunyadan dusmez)
    mobs.list.clear();
    let at = vec3(500.0, 30.0, 500.0);
    let id = mobs.spawn(MobKind::Cow, at, 0.0);
    run(&mut mobs, &world, 1.0, &[at], false);
    assert!(mobs.get(id).is_none(), "yuklu olmayan chunk'ta etkin degil");
    let s = mobs.stored_iter().find(|s| s.id == id).unwrap();
    assert_eq!(s.pos, at);
}

#[test]
fn client_mirror_follows_snapshots() {
    let mut mobs = Mobs::new();
    let snap = |id: u64, x: f32, flags: u8| MobSnap { id, kind: MOB_COW, p: [x, GROUND, 0.0], yaw: 0.5, flags };
    assert!(!mobs.apply_snapshot(&[snap(1, 0.0, 0), snap(2, 5.0, 0)]));
    assert_eq!(mobs.list.len(), 2);
    // Konum yumusakca hedefe yaklasir
    mobs.apply_snapshot(&[snap(1, 1.0, 0), snap(2, 5.0, 0)]);
    mobs.tick_mirror(0.05);
    let x = mobs.get(1).unwrap().pos.x;
    assert!(x > 0.0 && x < 1.0, "{}", x);
    for _ in 0..60 {
        mobs.tick_mirror(1.0 / 60.0);
    }
    assert!((mobs.get(1).unwrap().pos.x - 1.0).abs() < 0.01);
    // Listede olmayan silinir
    mobs.apply_snapshot(&[snap(1, 1.0, 0)]);
    assert!(mobs.get(2).is_none());
    // Vurdugumuz hayvan olmeye baslarsa puan (bir kez); devrilme bitince silinir
    mobs.predict_hit(1);
    assert!(mobs.get(1).unwrap().hurt_flash > 0.0);
    assert!(mobs.apply_snapshot(&[snap(1, 1.0, MOB_FLAG_DYING)]));
    assert!(!mobs.apply_snapshot(&[snap(1, 1.0, MOB_FLAG_DYING)]));
    mobs.apply_snapshot(&[]);
    assert!(mobs.get(1).is_some(), "devrilme bitene kadar kalir");
    for _ in 0..60 {
        mobs.tick_mirror(1.0 / 60.0);
    }
    assert!(mobs.list.is_empty());
}

#[test]
fn world_change_clears_mobs() {
    let mut mobs = Mobs::new();
    mobs.bind_world(1);
    mobs.spawn(MobKind::Cow, Vec3::ZERO, 0.0);
    mobs.bind_world(1);
    assert_eq!(mobs.list.len(), 1);
    mobs.bind_world(2);
    assert!(mobs.list.is_empty());
}
