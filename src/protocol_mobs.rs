//! Hayvan (inek, koyun) ag mesajlarinin ortak kurallari. protocol.rs'in alt
//! modulu: hem oyun hem dedicated sunucu derler (sunucu hayvan simule etmez,
//! gelen AttackMob'u yok sayar).
use super::{valid_position, Fighter, ATTACK_COOLDOWN_MS};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Hayvan turu kodlari (MobSnap.kind)
pub const MOB_COW: u8 = 0;
pub const MOB_SHEEP: u8 = 1;
pub const MOB_ZOMBIE: u8 = 2;
/// Hurt.from: vuran oyuncu degil, zombi
pub const ZOMBIE_ATTACKER: u64 = u64::MAX;
/// .bbmodel modelli canlilar: MOB_CUSTOM_BASE + modelin sirasi
pub const MOB_CUSTOM_BASE: u8 = 16;
/// MobSnap.flags: vurulmus (kizariyor)
pub const MOB_FLAG_HURT: u8 = 1;
/// MobSnap.flags: oluyor (yana devrilir)
pub const MOB_FLAG_DYING: u8 = 2;
/// Tek mesajdaki en fazla hayvan (fazlasi atilir)
pub const MAX_MOB_SNAPS: usize = 64;
/// Host bir istemciye sadece bu yatay uzakliktaki hayvanlari yollar (8 chunk).
/// Host sadece etkin hayvanlari yollar (host'un varlik mesafesi icinde, yakindan
/// uzaga sirali): istemcinin gordugu alan bu ikisinin kucugu.
pub const MOB_VIEW_RANGE: f32 = 128.0;
/// Hayvana vurus: saldiranin ve hayvanin ayak konumlari arasi en fazla
/// uzaklik. Istemcideki erim blok erimi 6 (gozden kutuya); hayvan boyu ve ag
/// gecikmesi icin pay birakildi.
pub const MOB_ATTACK_REACH: f32 = 9.0;
/// Host -> istemci hayvan listesi araligi (sn)
pub const MOB_SNAP_INTERVAL: f32 = 0.1;

/// Agdaki bir hayvan: numara, tur, ayak konumu, bakis yonu, bayraklar
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct MobSnap {
    pub id: u64,
    pub kind: u8,
    pub p: [f32; 3],
    pub yaw: f32,
    #[serde(default)]
    pub flags: u8,
}

/// Bilinen hayvan turu mu?
pub fn valid_mob_kind(kind: u8) -> bool {
    matches!(kind, MOB_COW | MOB_SHEEP | MOB_ZOMBIE) || kind >= MOB_CUSTOM_BASE
}

/// Hayvan kaydi gecerli mi? (tur, sonlu konum ve yon)
pub fn valid_mob_snap(s: &MobSnap) -> bool {
    valid_mob_kind(s.kind) && valid_position(s.p) && s.yaw.is_finite()
}

/// Gonderilecek kayit: konum ve yon 1/100'e yuvarlanir (JSON kisa kalir),
/// yaw -PI..PI'ye sarilir
pub fn quantize_mob_snap(s: MobSnap) -> MobSnap {
    let q = |v: f32| (v * 100.0).round() / 100.0;
    let pi = std::f32::consts::PI;
    let yaw = (s.yaw + pi).rem_euclid(pi * 2.0) - pi;
    MobSnap { p: [q(s.p[0]), q(s.p[1]), q(s.p[2])], yaw: q(yaw), ..s }
}

/// Host'tan gelen liste: en fazla MAX_MOB_SNAPS kayit, gecersizler atilir
pub fn sanitize_mob_snaps(list: Vec<MobSnap>) -> Vec<MobSnap> {
    let mut list = list;
    list.truncate(MAX_MOB_SNAPS);
    list.retain(valid_mob_snap);
    list
}

/// Hayvan `mob` (ayak konumu) oyuncunun (ayak konumu) gorus alaninda mi?
pub fn mob_in_view(player: [f32; 3], mob: [f32; 3]) -> bool {
    let (dx, dz) = (mob[0] - player[0], mob[2] - player[2]);
    dx * dx + dz * dz <= MOB_VIEW_RANGE * MOB_VIEW_RANGE
}

/// Saldiran (ayak) hayvana (ayak) vurabilecek kadar yakin mi?
pub fn mob_in_reach(attacker: [f32; 3], mob: [f32; 3]) -> bool {
    if !valid_position(attacker) || !valid_position(mob) {
        return false;
    }
    let d = [mob[0] - attacker[0], mob[1] - attacker[1], mob[2] - attacker[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= MOB_ATTACK_REACH * MOB_ATTACK_REACH
}

/// Hayvana vurus istegi zamanlama / durum olarak gecerli mi? Saldiran
/// biliniyor, olu degil ve son kabul edilen vurusundan beri bekleme suresi
/// (ATTACK_COOLDOWN_MS) gecti. Erimi oyun kendi hayvan tablosuyla olcer.
pub fn mob_attack_allowed(attacker: Option<Fighter>, last: Option<Instant>, now: Instant) -> bool {
    let Some(att) = attacker else {
        return false;
    };
    if att.dead || !valid_position(att.p) {
        return false;
    }
    !last.is_some_and(|l| now.saturating_duration_since(l) < Duration::from_millis(ATTACK_COOLDOWN_MS))
}

#[cfg(test)]
mod tests {
    use super::super::{decode, encode, Msg};
    use super::*;

    fn snap(p: [f32; 3]) -> MobSnap {
        MobSnap { id: 3, kind: MOB_SHEEP, p, yaw: 1.0, flags: MOB_FLAG_HURT }
    }

    #[test]
    fn mob_snapshot_roundtrip_and_validation() {
        let list = vec![quantize_mob_snap(snap([1.234, 20.5, -3.333])), snap([5.0, 6.0, 7.0])];
        match decode(&encode(&Msg::Mobs(list.clone()))) {
            Some(Msg::Mobs(back)) => assert_eq!(sanitize_mob_snaps(back), list),
            other => panic!("{:?}", other),
        }
        assert_eq!(quantize_mob_snap(snap([1.234, 0.0, 0.0])).p[0], 1.23);
        // NaN konum: gecersiz (agda null olur, mesaj hic cozulmez)
        assert!(!valid_mob_snap(&snap([f32::NAN, 0.0, 0.0])));
        assert!(decode(&encode(&Msg::Mobs(vec![snap([f32::NAN, 0.0, 0.0])]))).is_none());
        assert!(!valid_mob_snap(&MobSnap { yaw: f32::INFINITY, ..snap([0.0; 3]) }));
        assert!(!valid_mob_snap(&MobSnap { kind: 9, ..snap([0.0; 3]) }));
        // Gecersizler suzulur, fazla kayit kirpilir
        let mixed = vec![snap([0.0; 3]), MobSnap { kind: 7, ..snap([0.0; 3]) }, snap([1e9, 0.0, 0.0])];
        assert_eq!(sanitize_mob_snaps(mixed).len(), 1);
        assert_eq!(sanitize_mob_snaps(vec![snap([0.0; 3]); MAX_MOB_SNAPS + 5]).len(), MAX_MOB_SNAPS);
        // AttackMob gidip gelir
        assert!(matches!(decode(&encode(&Msg::AttackMob { id: 77 })), Some(Msg::AttackMob { id: 77 })));
    }

    #[test]
    fn mob_attack_reach_view_and_cooldown() {
        assert!(mob_in_reach([0.0; 3], [3.0, 1.0, 0.0]));
        assert!(mob_in_reach([0.0; 3], [7.0, 0.0, 0.0]));
        assert!(!mob_in_reach([0.0; 3], [9.5, 0.0, 0.0]));
        assert!(!mob_in_reach([f32::NAN, 0.0, 0.0], [0.0; 3]));
        assert!(mob_in_view([0.0; 3], [120.0, 50.0, 0.0]));
        assert!(!mob_in_view([0.0; 3], [95.0, 0.0, 95.0]));
        let now = Instant::now();
        let alive = Some(Fighter::alive([0.0; 3]));
        assert!(mob_attack_allowed(alive, None, now));
        assert!(!mob_attack_allowed(None, None, now));
        assert!(!mob_attack_allowed(Some(Fighter { dead: true, ..Fighter::alive([0.0; 3]) }), None, now));
        assert!(!mob_attack_allowed(alive, Some(now), now + Duration::from_millis(100)));
        assert!(mob_attack_allowed(alive, Some(now), now + Duration::from_millis(ATTACK_COOLDOWN_MS)));
    }
}
