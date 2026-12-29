//! Hayvan kaydi (dunya klasorunde ANIMALS_FILE).
//!
//! Bicim (kucuk endian):
//!   "NDHV" | surum u8 | sayi u32 | sayi x kayit
//!   kayit: tur u8 | x f32 | y f32 | z f32 | yaw f32 | can u8   (surum 1: 18 bayt)
//!          | yuva x f32 | yuva z f32 | islenmeyeli f32 (oyun saati)
//!          | bayrak u8 (1 serbest, 2 haritada yurudu)          (surum 2: 31 bayt)
//!   surum 3, kayitlardan sonra: kare sayisi u32 | x i32 | z i32 | gun u32 (bkz. spawn.rs)
//! Numaralar yazilmaz: yuklenince yeniden verilir (sayac devam eder).
//! Bozuk / eksik dosya: hayvansiz (ya da gecerli bastaki kayitlar), cokmez.
use super::store::StoredMob;
use super::{MobKind, Mobs};
use crate::protocol::valid_position;
use macroquad::prelude::*;
use std::collections::HashMap;

pub const ANIMALS_FILE: &str = "hayvanlar.bin";
const MAGIC: &[u8; 4] = b"NDHV";
const VERSION: u8 = 3;
const HEADER: usize = 9;
const RECORD_V1: usize = 18;
const RECORD: usize = 31;
const ROAMS: u8 = 1;
const MOVED: u8 = 2;
/// Okunacak en fazla hayvan (bozuk dosya bellegi sisirmesin)
pub const MAX_SAVED_MOBS: usize = 200_000;

/// Kayittaki bir hayvan
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedMob {
    pub kind: MobKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: i32,
    pub home: Vec2,
    /// Son islendiginden beri gecen oyun saati (haritanin disinda kalanlar)
    pub away: f32,
    pub roams: bool,
    pub moved: bool,
}

impl SavedMob {
    /// Yuvasi bulundugu yer olan, serbest oldugu bilinmeyen canli
    pub fn new(kind: MobKind, pos: Vec3, yaw: f32, hp: i32) -> SavedMob {
        SavedMob { kind, pos, yaw, hp, home: vec2(pos.x, pos.z), away: 0.0, roams: false, moved: false }
    }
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
        for v in [m.home.x, m.home.y, m.away] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push((m.roams as u8 * ROAMS) | (m.moved as u8 * MOVED));
    }
    out
}

/// Dosyayi cozer; gecersiz kayitlar atlanir, bilinmeyen surum / bozuk baslik bos liste
pub fn decode(bytes: &[u8]) -> Vec<SavedMob> {
    if bytes.len() < HEADER || &bytes[..4] != MAGIC {
        return Vec::new();
    }
    let record = match bytes[4] {
        1 => RECORD_V1,
        2 | VERSION => RECORD,
        _ => return Vec::new(),
    };
    let count = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]) as usize;
    // Kesik dosya: tam olan kayitlar okunur
    let count = count.min(MAX_SAVED_MOBS).min((bytes.len() - HEADER) / record);
    let f = |b: &[u8], at: usize| f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let mut out = Vec::with_capacity(count);
    for r in bytes[HEADER..HEADER + count * record].chunks_exact(record) {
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
        let mut m = SavedMob::new(kind, Vec3::from_array(p), yaw, hp.min(kind.max_hp()));
        if record == RECORD {
            let home = [f(r, 18), p[1], f(r, 22)];
            if valid_position(home) {
                m.home = vec2(home[0], home[2]);
            }
            let away = f(r, 26);
            m.away = if away.is_finite() { away.max(0.0) } else { 0.0 };
            m.roams = r[30] & ROAMS != 0;
            m.moved = r[30] & MOVED != 0;
        }
        out.push(m);
    }
    out
}

/// Suru konmus kareler (surum 3 oncesinde yok)
fn decode_cells(bytes: &[u8]) -> HashMap<(i32, i32), u32> {
    if bytes.len() < HEADER || &bytes[..4] != MAGIC || bytes[4] != VERSION {
        return HashMap::new();
    }
    let int = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let from = (int(bytes, 5) as usize).saturating_mul(RECORD).saturating_add(HEADER + 4);
    let cells = bytes.get(from..).unwrap_or(&[]);
    cells.chunks_exact(12).map(|c| ((int(c, 0) as i32, int(c, 4) as i32), int(c, 8))).collect()
}

impl Mobs {
    /// Kaydedilecek hayvanlar: etkinler (olmekte olanlar haric) ve saklananlar
    pub fn saved(&self) -> Vec<SavedMob> {
        let mut out = Vec::with_capacity(self.list.len() + self.stored_len());
        out.extend(
            self.list
                .iter()
                .filter(|m| m.alive() && m.hp > 0 && m.kind != MobKind::Zombie)
                .map(|m| SavedMob { home: m.home, roams: m.roams, ..SavedMob::new(m.kind, m.pos, m.yaw, m.hp) }),
        );
        let now = self.now();
        out.extend(self.stored_iter().filter(|s| s.kind != MobKind::Zombie).map(|s| SavedMob {
            home: s.home,
            away: (now - s.until).max(0.0) as f32,
            roams: s.roams,
            moved: s.moved,
            ..SavedMob::new(s.kind, s.pos_at(now), s.yaw, s.hp)
        }));
        out
    }

    /// Kayit dosyasinin icerigi
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut out = encode(&self.saved());
        out.extend_from_slice(&(self.cells.len() as u32).to_le_bytes());
        for (&(x, z), day) in &self.cells {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            out.extend_from_slice(&day.to_le_bytes());
        }
        out
    }

    /// Dunyaya giris: kayit dosyasindan (bkz. load_saved)
    pub fn load_bytes(&mut self, world_id: u32, bytes: &[u8]) {
        self.load_saved(world_id, decode(bytes));
        self.cells = decode_cells(bytes);
    }

    /// Dunyaya giris: eski hayvanlar silinir, kayittakiler gizli haritaya
    /// eklenir (oyuncu yaklasinca ve chunk yuklenince beden kazanir). Dunya bu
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
            // Saat 0'a gore; ilk karede dunyanin saatine kaydirilir (live_on_map)
            let at = -s.away as f64;
            self.put(StoredMob {
                id,
                kind: s.kind,
                pos: s.pos,
                to: s.pos,
                start: at,
                arrive: at,
                until: at,
                yaw: s.yaw,
                hp,
                home: s.home,
                roams: s.roams,
                moved: s.moved,
                night_born: false,
            });
        }
        self.dirty = false;
    }
}
