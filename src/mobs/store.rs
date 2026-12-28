//! Etkin / saklanan hayvanlar.
//!
//! Etkin hayvanlar (`Mobs::list`) simule edilir ve cizilir. Bir oyuncunun
//! varlik mesafesinde (`Mobs::active_radius`) olmayan ya da chunk'i bellekte
//! olmayan hayvan SAKLANIR: chunk'ina gore `Mobs::stored`'a konur (simule
//! edilmez, cizilmez, kayitta yazilir). Oyuncu geri gelince ve chunk
//! yuklenince ayni yerde yeniden etkin olur. En fazla ACTIVE_CAP hayvan etkin:
//! fazlasi varsa oyunculara en yakinlar etkin kalir.
use super::{ai, Mob, MobKind, Mobs};
use crate::world::{cell_of, World};
use macroquad::prelude::*;

/// Ayni anda simule edilen en fazla hayvan
pub const ACTIVE_CAP: usize = 256;
/// Etkin / saklanan ayriminin yenilenme araligi (sn)
pub const REFRESH_INTERVAL: f32 = 0.25;

/// Saklanan (simule edilmeyen) hayvan
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoredMob {
    pub id: u64,
    pub kind: MobKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: i32,
}

impl StoredMob {
    pub fn from_mob(m: &Mob) -> StoredMob {
        StoredMob { id: m.id, kind: m.kind, pos: m.pos, yaw: m.yaw, hp: m.hp }
    }

    pub fn to_mob(self) -> Mob {
        let mut m = Mob::new(self.id, self.kind, self.pos, self.yaw);
        m.hp = self.hp.clamp(1, self.kind.max_hp());
        m
    }
}

/// Konumun chunk'i (saklama anahtari; ai::chunk_loaded ile ayni)
pub fn chunk_key(pos: Vec3) -> (i32, i32) {
    let c = cell_of(pos);
    (c.0.div_euclid(16), c.2.div_euclid(16))
}

/// Yatay uzaklik karesi
pub fn horizontal_d2(a: Vec3, b: Vec3) -> f32 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    dx * dx + dz * dz
}

/// En yakin oyuncuya yatay uzaklik karesi (oyuncu yoksa sonsuz)
pub fn nearest_d2(pos: Vec3, players: &[Vec3]) -> f32 {
    players.iter().fold(f32::INFINITY, |best, p| best.min(horizontal_d2(pos, *p)))
}

/// Chunk'in herhangi bir yeri bir oyuncunun `r2` (yatay uzaklik karesi) icinde mi?
fn chunk_near(key: (i32, i32), players: &[Vec3], r2: f32) -> bool {
    let cx = key.0 as f32 * 16.0 + 7.5;
    let cz = key.1 as f32 * 16.0 + 7.5;
    players.iter().any(|p| {
        let dx = ((p.x - cx).abs() - 8.5).max(0.0);
        let dz = ((p.z - cz).abs() - 8.5).max(0.0);
        dx * dx + dz * dz <= r2
    })
}

impl Mobs {
    /// Hayvani sakla (simulasyondan cikar); zombi saklanmaz, silinir
    pub(super) fn store(&mut self, m: &Mob) {
        if m.kind == MobKind::Zombie {
            return;
        }
        self.stored.entry(chunk_key(m.pos)).or_default().push(StoredMob::from_mob(m));
        self.stored_count += 1;
    }

    /// Saklanan hayvan sayisi
    pub fn stored_len(&self) -> usize {
        self.stored_count
    }

    /// Saklananlar (kayit / test)
    pub fn stored_iter(&self) -> impl Iterator<Item = &StoredMob> + '_ {
        self.stored.values().flatten()
    }

    /// `center`in `radius` (yatay) icindeki saklanan hayvan sayisi
    pub(super) fn stored_near(&self, center: Vec3, radius: f32) -> usize {
        if self.stored_count == 0 {
            return 0;
        }
        let r2 = radius * radius;
        let lo = chunk_key(center - vec3(radius, 0.0, radius));
        let hi = chunk_key(center + vec3(radius, 0.0, radius));
        let mut n = 0;
        for cz in lo.1..=hi.1 {
            for cx in lo.0..=hi.0 {
                if let Some(v) = self.stored.get(&(cx, cz)) {
                    n += v.iter().filter(|s| horizontal_d2(s.pos, center) <= r2).count();
                }
            }
        }
        n
    }

    /// Etkin / saklanan ayrimini yenile: menzil disina cikan ya da chunk'i
    /// bosaltilan hayvan saklanir; menzile giren (chunk'i yuklu) saklanan
    /// hayvan etkin olur. En fazla ACTIVE_CAP etkin: en yakinlar secilir.
    /// Etkin liste en yakindan uzaga siralanir (ag listesi once yakinlari yollar).
    pub(super) fn refresh_active(&mut self, world: &World, players: &[Vec3]) {
        let r2 = self.active_radius * self.active_radius;
        // 1) Etkinlerden menzil disi / chunk'i bosalan saklanir
        let mut i = 0;
        while i < self.list.len() {
            let m = &self.list[i];
            let loaded = ai::chunk_loaded(world, m.pos);
            if !m.alive() {
                // Devrilen hayvan animasyonunu bitirir; chunk'i gittiyse silinir
                if loaded {
                    i += 1;
                } else {
                    self.list.swap_remove(i);
                }
                continue;
            }
            if loaded && nearest_d2(m.pos, players) <= r2 {
                i += 1;
                continue;
            }
            let m = self.list.swap_remove(i);
            self.store(&m);
        }
        // 2) Etkin olabilecek saklananlar: (uzaklik karesi, chunk, sira)
        let mut cand = std::mem::take(&mut self.cand_buf);
        cand.clear();
        if !players.is_empty() {
            for (key, v) in &self.stored {
                if !chunk_near(*key, players, r2) || !world.is_full(key.0, key.1) {
                    continue;
                }
                for (j, s) in v.iter().enumerate() {
                    let d2 = nearest_d2(s.pos, players);
                    if d2 <= r2 {
                        cand.push((d2, *key, j));
                    }
                }
            }
        }
        // 3) Sinir: etkin + aday ACTIVE_CAP'i asarsa en yakin ACTIVE_CAP kalir
        let mut limit = f32::INFINITY;
        if self.list.len() + cand.len() > ACTIVE_CAP {
            let mut d = std::mem::take(&mut self.d2_buf);
            d.clear();
            d.extend(self.list.iter().filter(|m| m.alive()).map(|m| nearest_d2(m.pos, players)));
            d.extend(cand.iter().map(|c| c.0));
            let keep = ACTIVE_CAP.saturating_sub(self.list.iter().filter(|m| !m.alive()).count());
            if keep == 0 {
                limit = -1.0;
            } else if keep < d.len() {
                let (_, nth, _) = d.select_nth_unstable_by(keep - 1, f32::total_cmp);
                limit = *nth;
            }
            self.d2_buf = d;
            let mut i = 0;
            while i < self.list.len() {
                let m = &self.list[i];
                if m.alive() && nearest_d2(m.pos, players) > limit {
                    let m = self.list.swap_remove(i);
                    self.store(&m);
                } else {
                    i += 1;
                }
            }
        }
        // 4) Adaylari etkinlestir: ayni chunk'ta buyuk siradan kucuge
        //    (swap_remove diger adaylarin sirasini bozmasin)
        cand.retain(|c| c.0 <= limit);
        cand.sort_unstable_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
        for &(_, key, j) in &cand {
            if self.list.len() >= ACTIVE_CAP {
                break;
            }
            let Some(v) = self.stored.get_mut(&key) else {
                continue;
            };
            let s = v.swap_remove(j);
            self.stored_count -= 1;
            let mut m = s.to_mob();
            m.ai_timer = 0.5 + 2.5 * self.rand();
            self.list.push(m);
        }
        self.cand_buf = cand;
        self.stored.retain(|_, v| !v.is_empty());
        // Yakindan uzaga (ayirma yapmayan siralama)
        self.list.sort_unstable_by(|a, b| nearest_d2(a.pos, players).total_cmp(&nearest_d2(b.pos, players)));
    }
}
