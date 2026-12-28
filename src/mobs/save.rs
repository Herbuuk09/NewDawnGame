//! Hayvan kaydi (dunya klasorunde ANIMALS_FILE).
//!
//! Bicim (kucuk endian):
//!   "NDHV" | surum u8 | sayi u32 | sayi x kayit
//!   kayit: tur u8 | x f32 | y f32 | z f32 | yaw f32 | can u8   (18 bayt)
//! Numaralar yazilmaz: yuklenince yeniden verilir (sayac devam eder).
//! Bozuk / eksik dosya: hayvansiz (ya da gecerli bastaki kayitlar), cokmez.
use super::store::{chunk_key, StoredMob};
use super::{MobKind, Mobs};
use crate::protocol::valid_position;
use macroquad::prelude::*;

pub const ANIMALS_FILE: &str = "hayvanlar.bin";
const MAGIC: &[u8; 4] = b"NDHV";
const VERSION: u8 = 1;
const HEADER: usize = 9;
const RECORD: usize = 18;
/// Okunacak en fazla hayvan (bozuk dosya bellegi sisirmesin)
pub const MAX_SAVED_MOBS: usize = 200_000;

/// Kayittaki bir hayvan
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedMob {
    pub kind: MobKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: i32,
}

/// Yaw'i -PI..PI'ye sarar (aralikta olana dokunmaz)
fn wrap_yaw(yaw: f32) -> f32 {
    let pi = std::f32::consts::PI;
    if (-pi..=pi).contains(&yaw) {
        return yaw;
    }
    (yaw + pi).rem_euclid(pi * 2.0) - pi
}

pub fn encode(list: &[SavedMob]) -> Vec<u8> {
    let list = &list[..list.len().min(MAX_SAVED_MOBS)];
    let mut out = Vec::with_capacity(HEADER + list.len() * RECORD);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&(list.len() as u32).to_le_bytes());
    for m in list {
        out.push(m.kind.wire());
        for v in [m.pos.x, m.pos.y, m.pos.z, m.yaw] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(m.hp.clamp(0, 255) as u8);
    }
    out
}

/// Dosyayi cozer; gecersiz kayitlar atlanir, bilinmeyen surum / bozuk baslik bos liste
pub fn decode(bytes: &[u8]) -> Vec<SavedMob> {
    if bytes.len() < HEADER || &bytes[..4] != MAGIC || bytes[4] != VERSION {
        return Vec::new();
    }
    let count = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]) as usize;
    // Kesik dosya: tam olan kayitlar okunur
    let count = count.min(MAX_SAVED_MOBS).min((bytes.len() - HEADER) / RECORD);
    let f = |b: &[u8], at: usize| f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let mut out = Vec::with_capacity(count);
    for r in bytes[HEADER..HEADER + count * RECORD].chunks_exact(RECORD) {
        let Some(kind) = MobKind::from_wire(r[0]) else {
            continue;
        };
        let p = [f(r, 1), f(r, 5), f(r, 9)];
        if !valid_position(p) {
            continue;
        }
        let hp = r[17] as i32;
        if hp <= 0 {
            continue;
        }
        let yaw = f(r, 13);
        let yaw = if yaw.is_finite() { wrap_yaw(yaw) } else { 0.0 };
        out.push(SavedMob { kind, pos: Vec3::from_array(p), yaw, hp: hp.min(kind.max_hp()) });
    }
    out
}

impl Mobs {
    /// Kaydedilecek hayvanlar: etkinler (olmekte olanlar haric) ve saklananlar
    pub fn saved(&self) -> Vec<SavedMob> {
        let mut out = Vec::with_capacity(self.list.len() + self.stored_len());
        out.extend(
            self.list
                .iter()
                .filter(|m| m.alive() && m.hp > 0 && m.kind != MobKind::Zombie)
                .map(|m| SavedMob { kind: m.kind, pos: m.pos, yaw: m.yaw, hp: m.hp }),
        );
        out.extend(self.stored_iter().map(|s| SavedMob { kind: s.kind, pos: s.pos, yaw: s.yaw, hp: s.hp }));
        out
    }

    /// Kayit dosyasinin icerigi
    pub fn save_bytes(&self) -> Vec<u8> {
        encode(&self.saved())
    }

    /// Dunyaya giris: eski hayvanlar silinir, kayittakiler saklanan olarak
    /// eklenir (oyuncu yaklasinca ve chunk yuklenince etkinlesir). Dunya bu
    /// World::id'ye baglanir: bind_world yuklenenleri silmez.
    pub fn load_saved(&mut self, world_id: u32, saved: Vec<SavedMob>) {
        self.clear();
        if self.world_id != Some(world_id) {
            self.rng ^= world_id.wrapping_mul(0x9E37_79B9) | 1;
        }
        self.world_id = Some(world_id);
        for s in saved.into_iter().take(MAX_SAVED_MOBS) {
            let id = self.next_id;
            self.next_id += 1;
            let hp = s.hp.clamp(1, s.kind.max_hp());
            let m = StoredMob { id, kind: s.kind, pos: s.pos, yaw: s.yaw, hp };
            self.stored.entry(chunk_key(s.pos)).or_default().push(m);
            self.stored_count += 1;
        }
        self.dirty = false;
    }
}
