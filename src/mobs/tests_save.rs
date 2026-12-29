//! Hayvan kaydi, saklama / etkinlestirme, varlik mesafesi ve yogunluk testleri
use super::save::{decode, encode, MAX_SAVED_MOBS};
use super::spawn::{LOCAL_CAP, LOCAL_RADIUS};
use super::store::ACTIVE_CAP;
use super::tests::{flat_world, run, GROUND};
use super::*;

fn saved(kind: MobKind, x: f32, z: f32, hp: i32) -> SavedMob {
    SavedMob { home: vec2(x + 3.0, z), away: 1.5, roams: true, ..SavedMob::new(kind, vec3(x, GROUND, z), 0.5, hp) }
}

#[test]
fn save_load_roundtrip_keeps_animals_and_ids_unique() {
    let world = flat_world();
    let mut mobs = Mobs::new();
    mobs.set_entity_distance(2);
    let player = vec3(0.0, GROUND, 0.0);
    let a = mobs.spawn(MobKind::Cow, vec3(5.0, GROUND, 0.0), 1.0);
    mobs.spawn(MobKind::Sheep, vec3(45.0, GROUND, 0.0), -1.0);
    let dying = mobs.spawn(MobKind::Sheep, vec3(-5.0, GROUND, 0.0), 0.0);
    mobs.hurt(a, 1, player, true);
    mobs.hurt(dying, GOD_DAMAGE, player, true);
    run(&mut mobs, &world, 0.1, &[player], false);
    assert_eq!(mobs.stored_len(), 1);
    assert!(mobs.take_dirty(), "dogma / vurulma kayit ister");
    // Olmekte olan yazilmaz; etkin + saklanan yazilir
    let bytes = mobs.save_bytes();
    let back = decode(&bytes);
    assert_eq!(back.len(), 2);
    let cow = back.iter().find(|m| m.kind == MobKind::Cow).unwrap();
    assert_eq!(cow.hp, MobKind::Cow.max_hp() - 1);
    assert_eq!(back, mobs.saved());
    // Yeni oturum: ayni World'e bagli, bind_world silmez
    let mut loaded = Mobs::new();
    loaded.load_saved(42, back);
    loaded.bind_world(42);
    assert_eq!(loaded.stored_len(), 2);
    assert!(!loaded.take_dirty());
    loaded.set_entity_distance(4);
    run(&mut loaded, &world, 0.1, &[player], false);
    assert_eq!(loaded.list.len(), 2, "menzilde: etkin");
    let new_id = loaded.spawn(MobKind::Cow, vec3(0.0, GROUND, 9.0), 0.0);
    let mut ids: Vec<u64> = loaded.list.iter().map(|m| m.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3, "numaralar tekil");
    assert!(loaded.list.iter().filter(|m| m.id != new_id).all(|m| m.id < new_id));
    // Baska dunya: silinir
    loaded.bind_world(43);
    assert!(loaded.list.is_empty() && loaded.stored_len() == 0);
}

#[test]
fn corrupt_or_missing_animal_file_never_crashes() {
    assert!(decode(&[]).is_empty());
    assert!(decode(b"XXXX\x01\x00\x00\x00\x00").is_empty());
    let good = vec![saved(MobKind::Cow, 1.0, 2.0, 4), saved(MobKind::Sheep, 3.0, 4.0, 3)];
    let bytes = encode(&good);
    assert_eq!(decode(&bytes), good);
    // Bilinmeyen surum: hayvansiz
    let mut v2 = bytes.clone();
    v2[4] = 99;
    assert!(decode(&v2).is_empty());
    // Kesik dosya: tam kayitlar okunur
    assert_eq!(decode(&bytes[..bytes.len() - 3]), good[..1].to_vec());
    // Sayi yalan soyluyorsa (cok buyuk) sadece var olan kayitlar
    let mut big = bytes.clone();
    big[5..9].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(decode(&big), good);
    // Gecersiz kayitlar atlanir, can kirpilir, yaw sarilir
    let mut bad = vec![
        SavedMob { pos: vec3(f32::NAN, 0.0, 0.0), ..good[0] },
        SavedMob { pos: vec3(1e9, 0.0, 0.0), ..good[0] },
        SavedMob { hp: 0, ..good[0] },
        SavedMob { hp: 200, yaw: f32::INFINITY, ..good[1] },
        SavedMob { yaw: 10.0, ..good[0] },
    ];
    let mut bytes = encode(&bad);
    bytes[9 + 31 * 2] = 7; // ucuncu kaydin turu bilinmiyor (zaten atlanir)
    bytes[9] = 9; // ilk kaydin turu bilinmiyor
    let back = decode(&bytes);
    assert_eq!(back.len(), 2);
    assert_eq!(back[0].hp, MobKind::Sheep.max_hp());
    assert_eq!(back[0].yaw, 0.0);
    assert!(back[1].yaw.abs() <= std::f32::consts::PI);
    // Rastgele cop
    for n in 0..64usize {
        let junk: Vec<u8> = (0..n * 7).map(|i| (i * 31 + n) as u8).collect();
        let _ = decode(&junk);
        let mut framed = b"NDHV\x01".to_vec();
        framed.extend_from_slice(&junk);
        assert!(decode(&framed).len() <= MAX_SAVED_MOBS);
    }
    bad.clear();
    assert!(decode(&encode(&bad)).is_empty());
}

#[test]
fn density_cap_counts_stored_animals() {
    let world = flat_world();
    let player = vec3(8.0, GROUND, 8.0);
    // Menzil 1 chunk: dogan hayvanlar (20-40 blok) hemen saklanir
    let mut mobs = Mobs::new();
    mobs.set_entity_distance(1);
    run(&mut mobs, &world, 120.0, &[player], true);
    let total = mobs.list.len() + mobs.stored_len();
    assert!(total > 0, "dogmali");
    assert!(total <= LOCAL_CAP + 2, "saklananlar da sayilir: {}", total);
    // Alan saklananlarla doluysa hic dogmaz
    let mut full = Mobs::new();
    full.set_entity_distance(1);
    let herd: Vec<SavedMob> = (0..LOCAL_CAP)
        .map(|i| saved(MobKind::Sheep, player.x + 30.0, player.z + i as f32 * 2.0 - 10.0, 3))
        .collect();
    assert!(herd.iter().all(|m| (m.pos - player).length() <= LOCAL_RADIUS));
    full.load_saved(1, herd);
    run(&mut full, &world, 60.0, &[player], true);
    assert_eq!(full.list.len() + full.stored_len(), LOCAL_CAP);
}

#[test]
fn entity_radius_limits_activation_and_drawing() {
    let world = flat_world();
    let player = vec3(0.0, GROUND, 0.0);
    let mut mobs = Mobs::new();
    mobs.load_saved(1, vec![saved(MobKind::Cow, 10.0, 0.0, 4), saved(MobKind::Cow, 30.0, 0.0, 4)]);
    mobs.set_entity_distance(1);
    run(&mut mobs, &world, 0.1, &[player], false);
    assert_eq!(mobs.list.len(), 1);
    assert_eq!(mobs.stored_len(), 1);
    mobs.set_entity_distance(2);
    run(&mut mobs, &world, 0.3, &[player], false);
    assert_eq!(mobs.list.len(), 2);
    // Cizim: kameraya varlik mesafesinden yakinlar
    let drawn = |mobs: &Mobs, cam: Vec3| render::visible(&mobs.list, cam, mobs.active_radius).count();
    assert_eq!(drawn(&mobs, player), 2);
    assert_eq!(drawn(&mobs, vec3(-10.0, GROUND, 0.0)), 1);
    mobs.set_entity_distance(256);
    assert_eq!(mobs.active_radius, 4096.0);
    assert_eq!(drawn(&mobs, vec3(-1000.0, GROUND, 0.0)), 2);
}

#[test]
fn active_count_is_capped_to_nearest() {
    let world = flat_world();
    let player = vec3(8.0, GROUND, 8.0);
    let mut list = Vec::new();
    for i in 0..(ACTIVE_CAP + 150) {
        let a = i as f32 * 2.399;
        let r = 2.0 + (i % 40) as f32;
        list.push(saved(MobKind::Sheep, player.x + a.cos() * r, player.z + a.sin() * r, 3));
    }
    let mut mobs = Mobs::new();
    mobs.load_saved(1, list);
    mobs.set_entity_distance(8);
    run(&mut mobs, &world, 0.05, &[player], false);
    assert_eq!(mobs.list.len(), ACTIVE_CAP);
    assert_eq!(mobs.stored_len(), 150);
    let d = |p: Vec3| vec2(p.x - player.x, p.z - player.z).length();
    let far_active = mobs.list.iter().map(|m| d(m.pos)).fold(0.0, f32::max);
    let near_stored = mobs.stored_iter().map(|s| d(s.pos)).fold(f32::INFINITY, f32::min);
    assert!(far_active <= near_stored + 1.0, "{} {}", far_active, near_stored);
    // Liste yakindan uzaga (belirirken blok ortasina yerlesir: 1 blok pay)
    assert!(mobs.list.windows(2).all(|w| d(w[0].pos) <= d(w[1].pos) + 1.0));
}
