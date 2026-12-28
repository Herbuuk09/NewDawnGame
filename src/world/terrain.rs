use super::*;

// ======================= GURULTU =======================
pub fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((z as u32).wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(2246822519));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0xFFFF) as f32 / 65535.0
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    let fx = x - x0;
    let fz = z - z0;
    let (ix, iz) = (x0 as i32, z0 as i32);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2(ix, iz, seed);
    let b = hash2(ix + 1, iz, seed);
    let c = hash2(ix, iz + 1, seed);
    let d = hash2(ix + 1, iz + 1, seed);
    lerp(lerp(a, b, sx), lerp(c, d, sx), sz)
}

pub fn fbm(x: f32, z: f32, seed: u32, octaves: u32) -> f32 {
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    let mut sum = 0.0f32;
    let mut norm = 0.0f32;
    for i in 0..octaves {
        sum += amp * value_noise(x * freq, z * freq, seed.wrapping_add(i * 101));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

// ======================= DUNYA URETIMI =======================
/// Araziyi belirleyen her sey. `rivers`: nehirlerden once kurulan dunyalarda
/// kapali kalir; yoksa oyuncunun degistirdigi yerlerin yaninda arazi yarilir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terrain {
    pub seed: u32,
    pub rivers: bool,
}

/// Yeni dunya
impl From<u32> for Terrain {
    fn from(seed: u32) -> Terrain {
        Terrain { seed, rivers: true }
    }
}

pub fn terrain_height(x: i32, z: i32, terrain: Terrain) -> i32 {
    sampled_height(x, z, terrain, 1)
}

/// `step` araliklarla orneklenen uzak arazinin yuksekligi (bkz. rivers::carve)
pub(super) fn sampled_height(x: i32, z: i32, terrain: Terrain, step: i32) -> i32 {
    super::rivers::carve(base_height(x, z, terrain.seed), x, z, terrain, step)
}

/// Nehirler oyulmadan onceki arazi
pub(super) fn base_height(x: i32, z: i32, seed: u32) -> i32 {
    let (fx, fz) = (x as f32, z as f32);
    let cont = fbm(fx * 0.006, fz * 0.006, seed, 4); // kitalar / okyanuslar
    let hills = fbm(fx * 0.03, fz * 0.03, seed.wrapping_add(50), 4); // tepeler
    let h = 28.0 + (cont - 0.5) * 70.0 + (hills - 0.5) * 16.0 + (cont - 0.60).max(0.0) * 70.0;
    (h.round() as i32).clamp(2, 56)
}

/// Uretilmis (degistirilmemis) bir sutunun LOD yuzeyi: (yukseklik, blok)
pub(super) fn surface_for_height(h: i32) -> (i32, u8) {
    if h < SEA {
        (SEA, WATER)
    } else if h >= 48 {
        (h, SNOW)
    } else if h >= 40 {
        (h, STONE)
    } else if h <= SEA + 1 {
        (h, SAND)
    } else {
        (h, GRASS)
    }
}

/// Oyuncunun bulundugu yerin biyom adi (arazi uretimiyle ayni kurallar)
pub fn biome_name(x: i32, z: i32, terrain: Terrain) -> &'static str {
    let h = terrain_height(x, z, terrain);
    if h < SEA && base_height(x, z, terrain.seed) >= SEA {
        "Nehir"
    } else if h < SEA - 8 {
        "Derin Okyanus"
    } else if h < SEA {
        "Okyanus"
    } else if h <= SEA + 1 {
        "Sahil"
    } else if h >= 48 {
        "Karlı Dağlar"
    } else if h >= 40 {
        "Kayalık Dağlar"
    } else if h >= 33 {
        "Ormanlık Tepeler"
    } else {
        "Çayır"
    }
}

// Agac varsa (zemin yuksekligi, govde boyu) doner
pub fn tree_at(x: i32, z: i32, terrain: Terrain) -> Option<(i32, i32)> {
    let seed = terrain.seed;
    if hash2(x, z, seed.wrapping_add(777)) >= 0.012 {
        return None;
    }
    let h = terrain_height(x, z, terrain);
    if h <= SEA + 1 || h >= 40 {
        return None;
    }
    let th = 4 + (hash2(x, z, seed.wrapping_add(999)) * 2.0) as i32;
    Some((h, th))
}

/// Cimenin ustunde yetisen ot. Otlar obek obektir: kimi yer sik, kimi yer seyrek
pub fn wild_grass_at(x: i32, z: i32, seed: u32) -> Option<u8> {
    let patch = value_noise(x as f32 * 0.07, z as f32 * 0.07, seed.wrapping_add(6060));
    let chance = 0.04 + 0.5 * ((patch - 0.4) / 0.6).max(0.0);
    let roll = hash2(x, z, seed.wrapping_add(6161));
    if roll >= chance {
        None
    } else if roll < chance * 0.3 {
        Some(TALL_GRASS)
    } else {
        Some(SHORT_GRASS)
    }
}

/// Yer altindaki taslarin arasina kucuk komur damarlari serpistirilir:
/// 3x3x3'luk bolgelerin bir kismi damar olur, damarin bloklarinin yarisi komurdur.
/// Demir cevheri: komurden seyrek, daha derinde (y <= 40), kucuk damarlar
pub fn iron_at(x: i32, y: i32, z: i32, seed: u32) -> bool {
    if y > 40 {
        return false;
    }
    let (rx, ry, rz) = (x.div_euclid(2), y.div_euclid(2), z.div_euclid(2));
    let region = hash2(
        rx.wrapping_mul(53).wrapping_add(ry.wrapping_mul(6007)),
        rz.wrapping_sub(ry.wrapping_mul(92_821)),
        seed.wrapping_add(5151),
    );
    if region >= 0.025 {
        return false;
    }
    hash2(
        x.wrapping_mul(17).wrapping_add(y.wrapping_mul(613)),
        z.wrapping_mul(11).wrapping_sub(y.wrapping_mul(457)),
        seed.wrapping_add(5252),
    ) < 0.6
}

pub fn coal_at(x: i32, y: i32, z: i32, seed: u32) -> bool {
    let (rx, ry, rz) = (x.div_euclid(3), y.div_euclid(3), z.div_euclid(3));
    let region = hash2(
        rx.wrapping_mul(31).wrapping_add(ry.wrapping_mul(7919)),
        rz.wrapping_sub(ry.wrapping_mul(104_729)),
        seed.wrapping_add(4242),
    );
    if region >= 0.06 {
        return false;
    }
    hash2(
        x.wrapping_mul(13).wrapping_add(y.wrapping_mul(977)),
        z.wrapping_mul(7).wrapping_sub(y.wrapping_mul(331)),
        seed.wrapping_add(4343),
    ) < 0.5
}

pub struct ChunkData {
    pub blocks: Vec<u8>,
}

pub fn idx(x: i32, y: i32, z: i32) -> usize {
    ((y * 16 + z) * 16 + x) as usize
}

/// Blok dizisinin yuksekligi (katman). Bunun ustu hep hava.
#[inline]
pub fn chunk_height(blocks: &[u8]) -> i32 {
    (blocks.len() / LAYER) as i32
}

/// Diziyi y katmanini da icerecek kadar (SECTION'a yuvarlayarak) havayla uzatir.
/// y dunyanin disindaysa bir sey yapmaz.
pub fn grow_chunk(blocks: &mut Vec<u8>, y: i32) {
    if !(0..CH).contains(&y) {
        return;
    }
    let need = (((y / SECTION) + 1) * SECTION).min(CH) as usize * LAYER;
    if blocks.len() < need {
        blocks.resize(need, AIR);
    }
}

/// Hava olmayan en yuksek blok (hic yoksa 0). Diziyi sondan tarar: ustteki
/// bos katmanlar hizla gecilir.
pub fn top_block_y(blocks: &[u8]) -> i32 {
    blocks.iter().rposition(|&b| b != AIR).map_or(0, |i| (i / LAYER) as i32)
}

/// Kaydedilecek / saklanacak uzunluk: dolu kismi kapsayan SECTION katlari, en
/// az GEN_HEIGHT (64'luk chunk eski surumlerle de okunabilsin).
pub fn chunk_used_len(blocks: &[u8]) -> usize {
    let top = top_block_y(blocks);
    let h = (((top / SECTION) + 1) * SECTION).max(GEN_HEIGHT);
    (h as usize * LAYER).min(blocks.len())
}

pub fn put(blocks: &mut [u8], x: i32, y: i32, z: i32, b: u8, force: bool) {
    if !(0..16).contains(&x) || !(0..16).contains(&z) || y < 0 || y >= chunk_height(blocks) {
        return;
    }
    let i = idx(x, y, z);
    if force || blocks[i] == AIR {
        blocks[i] = b;
    }
}

pub fn gen_chunk_data(cx: i32, cz: i32, terrain: Terrain) -> ChunkData {
    let seed = terrain.seed;
    // Arazi GEN_HEIGHT'in altinda kalir (en yuksek dag 56, agac tepesi +6)
    let mut blocks = vec![AIR; GEN_VOLUME];
    let mut meadow: Vec<(i32, i32, i32)> = Vec::with_capacity(LAYER);

    for z in 0..16 {
        for x in 0..16 {
            let h = terrain_height(cx * 16 + x, cz * 16 + z, terrain);
            let surface = if h <= SEA + 1 {
                SAND
            } else if h >= 48 {
                SNOW
            } else if h >= 40 {
                STONE
            } else {
                GRASS
            };
            let sub = if surface == SAND {
                SAND
            } else if surface == GRASS {
                DIRT
            } else {
                STONE
            };
            let (wx, wz) = (cx * 16 + x, cz * 16 + z);
            if surface == GRASS {
                meadow.push((x, h + 1, z));
            }
            for y in 0..=h {
                let b = if y == h {
                    surface
                } else if y >= h - 3 {
                    sub
                } else if y > 0 && coal_at(wx, y, wz, seed) {
                    COAL_ORE
                } else if y > 0 && iron_at(wx, y, wz, seed) {
                    IRON_ORE
                } else if let Some(ore) = crate::mods::ore_at(wx, y, wz, seed) {
                    ore // mod madenleri
                } else {
                    STONE
                };
                blocks[idx(x, y, z)] = b;
            }
            if h < SEA {
                for y in (h + 1)..=SEA {
                    blocks[idx(x, y, z)] = WATER;
                }
            }
        }
    }

    // Agaclar (komsu chunk'tan tasan yapraklar icin kenar payi var)
    for tz in -2..18 {
        for tx in -2..18 {
            let wx = cx * 16 + tx;
            let wz = cz * 16 + tz;
            if let Some((h, th)) = tree_at(wx, wz, terrain) {
                let top = h + th;
                for ly in (top - 2)..=(top + 1) {
                    let r: i32 = if ly >= top { 1 } else { 2 };
                    for dz in -r..=r {
                        for dx in -r..=r {
                            if r == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            put(&mut blocks, tx + dx, ly, tz + dz, LEAVES, false);
                        }
                    }
                }
                for ly in (h + 1)..=top {
                    put(&mut blocks, tx, ly, tz, WOOD, true);
                }
            }
        }
    }

    // Otlar en son: agacin dibine (dolu hucreye) gelmez
    for (x, y, z) in meadow {
        if let Some(plant) = wild_grass_at(cx * 16 + x, cz * 16 + z, seed) {
            put(&mut blocks, x, y, z, plant, false);
        }
    }

    ChunkData { blocks }
}

/// (en yuksek dolu olmayan-hava blok, her sutunda y=0'dan itibaren kesintisiz
/// kati kalan en dusuk yukseklik). Ikincisi occlusion culling icin "kesin dolu"
/// arazi yuksekligidir.
pub fn chunk_bounds(blocks: &[u8]) -> (i32, i32) {
    // En yuksek dolu katman: diziyi sondan tara (bos ust katmanlar ucuz)
    let max_y = top_block_y(blocks);
    let height = chunk_height(blocks);
    let mut min_solid = CH - 1;
    for z in 0..16 {
        for x in 0..16 {
            let mut solid_top = -1;
            for y in 0..height {
                if is_solid(blocks[idx(x, y, z)]) {
                    solid_top = y;
                } else {
                    break;
                }
            }
            min_solid = min_solid.min(solid_top);
        }
    }
    (max_y, min_solid)
}

/// Blok verisi olmadan, seed'den hesaplanan sinirlar (uzak LOD chunk'lari icin)
pub(super) fn procedural_bounds(cx: i32, cz: i32, terrain: Terrain) -> (i32, i32) {
    let mut max_y = 0;
    let mut min_solid = CH - 1;
    for z in 0..16 {
        for x in 0..16 {
            let h = terrain_height(cx * 16 + x, cz * 16 + z, terrain);
            min_solid = min_solid.min(h);
            // + 1: ustundeki ot
            max_y = max_y.max((h + 1).max(SEA));
        }
    }
    for tz in -2..18 {
        for tx in -2..18 {
            if let Some((h, th)) = tree_at(cx * 16 + tx, cz * 16 + tz, terrain) {
                max_y = max_y.max(h + th + 1);
            }
        }
    }
    (max_y.min(CH - 1), min_solid)
}

pub fn find_spawn(terrain: Terrain) -> (i32, i32) {
    let ok = |x: i32, z: i32| -> bool {
        let h = terrain_height(x, z, terrain);
        if h <= SEA + 1 || h >= 40 {
            return false;
        }
        for dz in -3..=3 {
            for dx in -3..=3 {
                if tree_at(x + dx, z + dz, terrain).is_some() {
                    return false;
                }
            }
        }
        true
    };
    if ok(0, 0) {
        return (0, 0);
    }
    for r in (4..600).step_by(4) {
        for (dx, dz) in [
            (r, 0),
            (-r, 0),
            (0, r),
            (0, -r),
            (r, r),
            (-r, -r),
            (r, -r),
            (-r, r),
        ] {
            if ok(dx, dz) {
                return (dx, dz);
            }
        }
    }
    (0, 0)
}
