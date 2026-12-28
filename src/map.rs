//! Kesif haritasi: oyuncunun bizzat bulundugu ve gectigi yerlerin kusbakisi
//! goruntusu. Her kesfedilen chunk icin 16x16 sutunun yuzey blogu ve yuksekligi
//! tutulur (chunk basina 512 bayt) ve dunyayla birlikte kaydedilir (map.bin).
//!
//! Cizim: src/screens/map.rs (M tusu).
use crate::world::{chunk_height, idx, rle_decode, rle_encode, Chunk, FastMap, FastSet};
use crate::blocks::is_plant;
use crate::AIR;

/// Oyuncunun cevresinde kesfedilmis sayilan yaricap (chunk)
pub const EXPLORE_RADIUS: i32 = 4;
/// Haritanin cizim bolgesi (chunk): bu kadar chunk'lik kareler tek doku olur
pub const MAP_REGION: i32 = 16;
const MAGIC: &[u8; 6] = b"NDMAP1";

/// Bir chunk'in haritadaki hali: sutun basina (yuzey blogu, yukseklik)
#[derive(Clone, PartialEq)]
pub struct MapTile {
    pub blocks: [u8; 256],
    pub heights: [u8; 256],
}

impl MapTile {
    fn from_chunk(c: &Chunk) -> MapTile {
        let mut tile = MapTile {
            blocks: [AIR; 256],
            heights: [0; 256],
        };
        let top = c.max_y.min(chunk_height(&c.blocks) - 1).max(0);
        for z in 0..16 {
            for x in 0..16 {
                let mut y = top;
                while y > 0 && (c.blocks[idx(x, y, z)] == AIR || is_plant(c.blocks[idx(x, y, z)])) {
                    y -= 1;
                }
                let i = (z * 16 + x) as usize;
                tile.blocks[i] = c.blocks[idx(x, y, z)];
                // Kayit bicimi sutun basina 1 bayt: 255'ten yuksek yapilar 255
                // gorunur (sadece golgelendirme icin kullanilir)
                tile.heights[i] = y.min(255) as u8;
            }
        }
        tile
    }
}

#[derive(Default)]
pub struct ExploredMap {
    pub tiles: FastMap<(i32, i32), MapTile>,
    /// Gorunumu degisen cizim bolgeleri (harita ekrani yeniden cizer)
    pub dirty: FastSet<(i32, i32)>,
    timer: f32,
    refresh_timer: f32,
}

pub fn map_region_of(cx: i32, cz: i32) -> (i32, i32) {
    (cx.div_euclid(MAP_REGION), cz.div_euclid(MAP_REGION))
}

impl ExploredMap {
    /// Oyuncunun cevresini kesfet. Yeni chunk'lar bir kez kaydedilir; oyuncunun
    /// hemen yanindakiler (kirip koyduklari gorunsun) saniyede bir yenilenir.
    /// Haritaya yeni bir sey eklendiyse true.
    pub fn explore(&mut self, chunks: &FastMap<(i32, i32), Chunk>, pcx: i32, pcz: i32, dt: f32) -> bool {
        self.timer += dt;
        self.refresh_timer += dt;
        if self.timer < 0.25 {
            return false;
        }
        self.timer = 0.0;
        let refresh = self.refresh_timer >= 1.0;
        if refresh {
            self.refresh_timer = 0.0;
        }
        let mut changed = false;
        let r = EXPLORE_RADIUS;
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz > r * r {
                    continue;
                }
                let key = (pcx + dx, pcz + dz);
                let near = dx.abs() <= 1 && dz.abs() <= 1;
                if self.tiles.contains_key(&key) && !(near && refresh) {
                    continue;
                }
                let Some(c) = chunks.get(&key).filter(|c| c.is_full()) else {
                    continue;
                };
                let tile = MapTile::from_chunk(c);
                if self.tiles.get(&key) != Some(&tile) {
                    self.tiles.insert(key, tile);
                    self.dirty.insert(map_region_of(key.0, key.1));
                    changed = true;
                }
            }
        }
        changed
    }

    /// Kayit: MAGIC, adet, sonra her chunk icin (cx, cz, uzunluk, RLE)
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(16 + self.tiles.len() * 200);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(self.tiles.len() as u32).to_le_bytes());
        let mut plane = Vec::with_capacity(512);
        for (&(cx, cz), tile) in &self.tiles {
            plane.clear();
            plane.extend_from_slice(&tile.blocks);
            plane.extend_from_slice(&tile.heights);
            let rle = rle_encode(&plane);
            out.extend_from_slice(&cx.to_le_bytes());
            out.extend_from_slice(&cz.to_le_bytes());
            out.extend_from_slice(&(rle.len() as u32).to_le_bytes());
            out.extend_from_slice(&rle);
        }
        out
    }

    /// Bozuk ya da eski dosyada bos harita (oyun acilmaya devam eder)
    pub fn decode(bytes: &[u8]) -> ExploredMap {
        let mut map = ExploredMap::default();
        let read_u32 = |b: &[u8], at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
        };
        if bytes.len() < 10 || &bytes[..6] != MAGIC {
            return map;
        }
        let Some(count) = read_u32(bytes, 6) else {
            return map;
        };
        let mut at = 10;
        for _ in 0..count {
            let (Some(cx), Some(cz), Some(len)) = (read_u32(bytes, at), read_u32(bytes, at + 4), read_u32(bytes, at + 8))
            else {
                break;
            };
            at += 12;
            let Some(data) = bytes.get(at..at + len as usize).and_then(|d| rle_decode(d, 512)) else {
                break;
            };
            at += len as usize;
            let mut tile = MapTile {
                blocks: [AIR; 256],
                heights: [0; 256],
            };
            tile.blocks.copy_from_slice(&data[..256]);
            tile.heights.copy_from_slice(&data[256..]);
            let key = (cx as i32, cz as i32);
            map.dirty.insert(map_region_of(key.0, key.1));
            map.tiles.insert(key, tile);
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{gen_chunk_data, Chunk};

    #[test]
    fn explores_nearby_and_roundtrips() {
        let mut chunks = FastMap::default();
        for cz in -5..=5 {
            for cx in -5..=5 {
                chunks.insert((cx, cz), Chunk::new_full(gen_chunk_data(cx, cz, 9.into()).blocks, false));
            }
        }
        let mut map = ExploredMap::default();
        map.explore(&chunks, 0, 0, 1.0);
        assert!(map.tiles.contains_key(&(0, 0)) && map.tiles.contains_key(&(4, 0)));
        assert!(!map.tiles.contains_key(&(4, 4)), "yaricap disi kesfedilmemeli");
        // Yuzey: en ustteki hava olmayan blok
        let tile = &map.tiles[&(0, 0)];
        let c = &chunks[&(0, 0)];
        let h = tile.heights[0] as i32;
        assert_ne!(c.blocks[idx(0, h, 0)], AIR);
        assert!((h + 1..chunk_height(&c.blocks)).all(|y| matches!(c.blocks[idx(0, y, 0)], AIR) || is_plant(c.blocks[idx(0, y, 0)])));
        // Kaydet / oku
        let back = ExploredMap::decode(&map.encode());
        assert_eq!(back.tiles.len(), map.tiles.len());
        assert!(back.tiles[&(0, 0)] == *tile);
        // Bozuk dosya oyunu durdurmaz
        assert!(ExploredMap::decode(b"bozuk").tiles.is_empty());
    }
}
