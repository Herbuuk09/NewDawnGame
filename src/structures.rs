//! Terk edilmis yapilar: yikik ev, yikik kule, terk edilmis kuyu.
//!
//! Dunya CELL x CELL blokluk hucrelere bolunur; her hucrede kucuk bir ihtimalle
//! (bkz. CHANCE) tek bir yapi olur. Yer, tur ve yonu seed'den hesaplanir: ayni
//! seed her zaman ayni yapilari uretir, cok oyunculuda da herkes ayni seyi gorur.
//! Yapi hucrenin icinde kenarlardan uzak durur; bu yuzden bir chunk sadece
//! kendi hucresine bakar.
//!
//! Yapilar yipranmistir: eksik bloklar (ustte daha cok), cokmus catilar,
//! ustlerini saran yapraklar. Iclerinde kucuk oduller (komur blogu, firin) olur.
use crate::world::{hash2, idx, terrain_height};
use crate::{AIR, COAL_BLOCK, COAL_ORE, DIRT, FURNACE, LEAVES, PLANKS, SEA, STONE, WATER, WOOD};

/// Hucre boyu (blok). Ortalama ~1/CHANCE hucrede bir yapi: ~350 blokta bir.
pub const CELL: i32 = 128;
/// Bir hucrede yapi olma ihtimali
const CHANCE: f32 = 0.14;
/// Yapinin hucre kenarina en yakin uzakligi
const MARGIN: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    House,
    Tower,
    Well,
}

impl Kind {
    /// (genislik x, derinlik z) ve zeminin ustunde temizlenecek yukseklik
    fn size(self) -> (i32, i32, i32) {
        match self {
            Kind::House => (9, 7, 6),
            Kind::Tower => (7, 7, 13),
            Kind::Well => (5, 5, 5),
        }
    }
}

/// Bir yapinin dunyadaki yeri
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub kind: Kind,
    /// Kuzey-bati kosesi (dunya bloku)
    pub x0: i32,
    pub z0: i32,
    /// Zemin katinin yuksekligi
    pub floor: i32,
    /// 0..3: 90 derecelik donus (kapinin yonu)
    pub rot: u8,
    /// Yipranma tohumu
    salt: u32,
}

fn rand(a: i32, b: i32, seed: u32) -> f32 {
    hash2(a, b, seed)
}

/// Bu hucrede yapi var mi?
pub fn structure_in_cell(cell: (i32, i32), seed: u32) -> Option<Placement> {
    let s = seed.wrapping_add(0x5157_A11E);
    if rand(cell.0, cell.1, s) >= CHANCE {
        return None;
    }
    let kind = match (rand(cell.0, cell.1, s.wrapping_add(1)) * 3.0) as u32 {
        0 => Kind::House,
        1 => Kind::Tower,
        _ => Kind::Well,
    };
    let rot = (rand(cell.0, cell.1, s.wrapping_add(2)) * 4.0) as u8 % 4;
    // Donuste genislik ve derinlik yer degistirir
    let (w, d, _) = kind.size();
    let (w, d) = if rot % 2 == 1 { (d, w) } else { (w, d) };
    let span_x = CELL - 2 * MARGIN - w;
    let span_z = CELL - 2 * MARGIN - d;
    let x0 = cell.0 * CELL + MARGIN + (rand(cell.0, cell.1, s.wrapping_add(3)) * span_x as f32) as i32;
    let z0 = cell.1 * CELL + MARGIN + (rand(cell.0, cell.1, s.wrapping_add(4)) * span_z as f32) as i32;
    // Zemin: koselerin ortalamasi. Su, kumsal, dag ya da cok egimli yerde yapi yok.
    let corners = [
        terrain_height(x0, z0, seed),
        terrain_height(x0 + w - 1, z0, seed),
        terrain_height(x0, z0 + d - 1, seed),
        terrain_height(x0 + w - 1, z0 + d - 1, seed),
    ];
    let lo = *corners.iter().min().unwrap_or(&0);
    let hi = *corners.iter().max().unwrap_or(&0);
    let floor = corners.iter().sum::<i32>() / 4;
    if lo <= SEA + 1 || hi >= 42 || hi - lo > 4 {
        return None;
    }
    Some(Placement {
        kind,
        x0,
        z0,
        floor,
        rot,
        salt: s.wrapping_add(5),
    })
}

impl Placement {
    pub fn size(&self) -> (i32, i32) {
        let (w, d, _) = self.kind.size();
        if self.rot % 2 == 1 {
            (d, w)
        } else {
            (w, d)
        }
    }

    /// Yapinin yerel (donmemis) koordinatindaki blogu: (x, y, z), y zeminin ustu.
    /// None = dokunma, Some(AIR) = bosalt.
    fn local_block(&self, x: i32, y: i32, z: i32) -> Option<u8> {
        let (w, d, _) = self.kind.size();
        let keep = |p: f32| rand(x * 7 + y * 131, z * 13 - y * 17, self.salt) < p;
        let edge_x = x == 0 || x == w - 1;
        let edge_z = z == 0 || z == d - 1;
        match self.kind {
            Kind::House => {
                if y == 0 {
                    // Taban: tas cerceve, ici tahta (yer yer toprak gorunur)
                    return Some(if edge_x || edge_z { STONE } else if keep(0.85) { PLANKS } else { DIRT });
                }
                let corner = edge_x && edge_z;
                // Kapi: on duvarin ortasi, 2 blok
                let door = z == 0 && x == w / 2 && y <= 2;
                if door {
                    return Some(AIR);
                }
                if y <= 3 && (edge_x || edge_z) {
                    // Koseler kutuk; duvarlar tahta, ustlere dogru yikik
                    let window = y == 2 && !corner && (x % 3 == 1) && edge_z;
                    if window {
                        return Some(AIR);
                    }
                    let p = [0.0, 0.95, 0.8, 0.55][y as usize];
                    return Some(if corner { WOOD } else if keep(p) { PLANKS } else { AIR });
                }
                if y == 4 {
                    // Cokmus cati: tahtanin bir kismi, ustunu yaprak sarmis
                    if keep(0.35) {
                        return Some(PLANKS);
                    }
                    if keep(0.25) {
                        return Some(LEAVES);
                    }
                    return Some(AIR);
                }
                // Ic: bir firin ve kose de kucuk bir hazine
                if y == 1 && x == 1 && z == d - 2 {
                    return Some(FURNACE);
                }
                if y == 1 && x == w - 2 && z == d - 2 {
                    return Some(COAL_BLOCK);
                }
                if y <= 4 {
                    return Some(AIR);
                }
                None
            }
            Kind::Tower => {
                let top = 12;
                if y == 0 {
                    return Some(STONE);
                }
                // Kose kesik kare: yuvarlak gibi
                let cut = edge_x && edge_z;
                if cut {
                    return if y <= 2 { Some(STONE) } else { None };
                }
                let door = z == 0 && x == w / 2 && y <= 2;
                if door {
                    return Some(AIR);
                }
                if edge_x || edge_z {
                    // Ustu yikik: yukari ciktikca daha cok tas eksik
                    let p = 1.0 - (y as f32 / top as f32).powi(2) * 0.85;
                    if y > top || !keep(p) {
                        return if y <= top { Some(AIR) } else { None };
                    }
                    // Mazgal pencereler
                    if y % 4 == 2 && (x == w / 2 || z == d / 2) {
                        return Some(AIR);
                    }
                    return Some(STONE);
                }
                // Ic: kat dosemeleri (yer yer cokmus), en altta hazine
                if y == 5 || y == 9 {
                    return Some(if keep(0.6) { PLANKS } else { AIR });
                }
                if y == 1 && x == w / 2 && z == d / 2 {
                    return Some(COAL_BLOCK);
                }
                if y == 1 && (x + z) % 3 == 0 && keep(0.4) {
                    return Some(COAL_ORE);
                }
                if y <= top {
                    return Some(AIR);
                }
                None
            }
            Kind::Well => {
                let cx = w / 2;
                let cz = d / 2;
                let inner = (x - cx).abs() <= 1 && (z - cz).abs() <= 1;
                let center = x == cx && z == cz;
                if y == 0 {
                    // Ortada su, cevresinde tas bilezik
                    return Some(if center { WATER } else if inner || keep(0.7) { STONE } else { DIRT });
                }
                if y == 1 && inner && !center {
                    return Some(if keep(0.8) { STONE } else { AIR });
                }
                // Dort kose direk ve yari cokmus tahta cati
                let post = (x - cx).abs() == 1 && (z - cz).abs() == 1;
                if post && y <= 3 {
                    return Some(if y == 3 && !keep(0.6) { AIR } else { WOOD });
                }
                if y == 4 && inner {
                    return Some(if keep(0.5) { PLANKS } else { AIR });
                }
                if y <= 4 {
                    return Some(AIR);
                }
                None
            }
        }
    }

    /// Dunya koordinatindaki blok (donusu uygular). Yapinin disinda None.
    pub fn block_at(&self, wx: i32, y: i32, wz: i32) -> Option<u8> {
        let (w, d) = self.size();
        let (lx, lz) = (wx - self.x0, wz - self.z0);
        if lx < 0 || lz < 0 || lx >= w || lz >= d {
            return None;
        }
        let (kw, kd, _) = self.kind.size();
        let (x, z) = match self.rot {
            0 => (lx, lz),
            1 => (lz, w - 1 - lx),
            2 => (kw - 1 - lx, kd - 1 - lz),
            _ => (d - 1 - lz, lx),
        };
        self.local_block(x, y - self.floor, z)
    }
}

/// Chunk uretiminin sonunda: bu chunk'a dusen yapi parcasini yerlestirir.
/// Yapinin altindaki bosluk tasla doldurulur (havada kalmasin), icindeki
/// arazi ve agaclar temizlenir.
pub fn place_in_chunk(blocks: &mut [u8], cx: i32, cz: i32, seed: u32) {
    let cell = ((cx * 16).div_euclid(CELL), (cz * 16).div_euclid(CELL));
    let Some(p) = structure_in_cell(cell, seed) else {
        return;
    };
    let (w, d) = p.size();
    let (_, _, clear) = p.kind.size();
    let (bx, bz) = (cx * 16, cz * 16);
    // Chunk ile yapinin kesisimi
    let (x_lo, x_hi) = (p.x0.max(bx), (p.x0 + w).min(bx + 16));
    let (z_lo, z_hi) = (p.z0.max(bz), (p.z0 + d).min(bz + 16));
    if x_lo >= x_hi || z_lo >= z_hi {
        return;
    }
    for wz in z_lo..z_hi {
        for wx in x_lo..x_hi {
            let (lx, lz) = (wx - bx, wz - bz);
            let ground = terrain_height(wx, wz, seed);
            // Temel: zemin ile arazi arasi tas
            for y in (ground + 1)..p.floor {
                blocks[idx(lx, y, lz)] = STONE;
            }
            for y in p.floor..=(p.floor + clear).min(crate::world::chunk_height(blocks) - 1) {
                match p.block_at(wx, y, wz) {
                    Some(b) => blocks[idx(lx, y, lz)] = b,
                    None if y > p.floor => blocks[idx(lx, y, lz)] = AIR,
                    None => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rare_deterministic_and_inside_cell() {
        let seed = 777;
        let mut found = 0;
        let mut kinds = [0; 3];
        for cz in -20..20 {
            for cx in -20..20 {
                let a = structure_in_cell((cx, cz), seed);
                assert_eq!(a, structure_in_cell((cx, cz), seed), "ayni seed ayni yapi");
                if let Some(p) = a {
                    found += 1;
                    kinds[p.kind as usize] += 1;
                    let (w, d) = p.size();
                    // Hucrenin icinde, kenarlardan uzak
                    assert!(p.x0 >= cx * CELL + MARGIN && p.x0 + w <= (cx + 1) * CELL - MARGIN);
                    assert!(p.z0 >= cz * CELL + MARGIN && p.z0 + d <= (cz + 1) * CELL - MARGIN);
                    assert!(p.floor > SEA + 1 && p.floor < 42);
                }
            }
        }
        // 1600 hucre: nadir ama var (yaklasik %5-14; su ve daglar eler)
        assert!(found > 20 && found < 240, "{found}");
        assert!(kinds.iter().all(|&k| k > 0), "her tur cikmali: {kinds:?}");
    }

    #[test]
    fn placed_blocks_match_structure_across_chunks() {
        let seed = 777;
        let p = (-20..20)
            .flat_map(|cz| (-20..20).map(move |cx| (cx, cz)))
            .find_map(|c| structure_in_cell(c, seed).filter(|p| p.kind == Kind::House))
            .expect("bir ev bulunmali");
        // Yapinin koseleri farkli chunk'larda olabilir: her chunk kendi parcasini koyar
        let (w, d) = p.size();
        for (wx, wz) in [(p.x0, p.z0), (p.x0 + w - 1, p.z0 + d - 1)] {
            let (cx, cz) = (wx.div_euclid(16), wz.div_euclid(16));
            let blocks = crate::world::gen_chunk_data(cx, cz, seed).blocks;
            let got = blocks[idx(wx - cx * 16, p.floor, wz - cz * 16)];
            assert_eq!(got, STONE, "evin tabani kose: tas");
        }
        // Kapi bosluguna hava, firina firin
        let any_furnace = (p.x0..p.x0 + w).any(|wx| {
            (p.z0..p.z0 + d).any(|wz| p.block_at(wx, p.floor + 1, wz) == Some(FURNACE))
        });
        assert!(any_furnace);
    }
}
