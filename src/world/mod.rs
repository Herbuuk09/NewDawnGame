use super::*;
use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

mod cull;
mod jobs;
mod lod;
mod mesh;
pub mod light;
mod physics;
pub mod rivers;
mod steps;
mod store;
mod stream;
mod terrain;
mod trees;
pub mod water;

mod fade;
pub use fade::fade_value;
use fade::{FadeClock, Ghost};
pub use cull::{chunk_face_hidden, ColumnCache, REGION_TILES, Hidden, HorizonMap, TileBounds};
use cull::{region_tiles, sort_by_tile};
pub use jobs::{prepare_area, AreaLoader};
pub use mesh::{is_cube, rot_for_front, shows_behind, PLANT_DIR, SPRIG_DIR};
#[cfg(test)]
pub use mesh::facing_tex_dir;
pub use physics::{block_box, door_box, ladder_mount, on_ladder, side_vec, torch_flame, torch_matrix, torch_mount, torch_support, torch_wall, TORCH_STICK};
pub use physics::{branch_floor, BRANCH_THICK, cell_of, collides, collides_crawling, floor_near, overhang, is_solid, raycast, solid_boxes, solid_top, REACH};
pub use store::{geometry_totals, rle_decode, rle_decode_chunk, rle_encode, rle_encode_chunk, Chunk, World};
pub use stream::{cap_full_detail, full_detail_radius, lod_level, ChunkWorker, StreamParams};
pub use trees::{cut_tree, find_tree, tree_parts, TreePart};
pub use terrain::{biome_name, chunk_height, find_spawn, gen_chunk_data, hash2, idx, map_surface, terrain_height, Terrain};

// ======================= HIZLI HASH =======================
// Chunk anahtarlari (i32, i32) icin std'nin SipHash'i gereksiz yavas; her karede
// on binlerce arama yapildigi icin basit bir FxHash kullaniyoruz.
#[derive(Default, Clone, Copy)]
pub struct FxHasher {
    hash: u64,
}

const FX_SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FxHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(FX_SEED);
    }
}

impl Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.add(b as u64);
        }
    }
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
    }
    fn write_i32(&mut self, i: i32) {
        self.add(i as u32 as u64);
    }
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    fn finish(&self) -> u64 {
        self.hash
    }
}

pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
pub type FastSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

// ======================= SABITLER =======================
// Dikey yerlesim: bir chunk'in blok dizisi y-ana sirali (idx = (y*16+z)*16+x),
// yani her y katmani ardisik 256 bayt. Dizi sadece KULLANILAN yukseklik kadar
// uzun tutulur (SECTION'in kati, en az GEN_HEIGHT, en fazla CH): normal arazi
// 64 katman (16 KB) kalir; oyuncu daha yuksege blok koyunca dizi havayla
// uzatilir (bkz. terrain::grow_chunk). Dizinin disindaki y her zaman HAVA.
// Boylece CH = 512 olsa da bellek, RLE, mesh ve LOD sadece dolu yuksekligi tarar.
/// Bir y katmani (16 x 16 blok)
pub const LAYER: usize = 256;
/// Chunk dizisi bu kadar katmanlik dilimlerle uzar / kisalir
pub const SECTION: i32 = 16;
/// Uretilen arazinin (ve eski 64'luk kayitlarin) chunk yuksekligi
pub const GEN_HEIGHT: i32 = 64;
/// Bir chunk'in olabilecek en buyuk blok dizisi (16 x CH x 16)
pub const CHUNK_VOLUME: usize = (16 * CH * 16) as usize;
/// Uretilen chunk'in blok dizisi (16 x GEN_HEIGHT x 16)
pub const GEN_VOLUME: usize = GEN_HEIGHT as usize * LAYER;
const _: () = assert!(CH % SECTION == 0 && GEN_HEIGHT % SECTION == 0 && GEN_HEIGHT <= CH);
/// Chunk'in henuz hic mesh'i yok
pub const NO_MESH: u8 = 255;
/// LOD seviyesi -> ornekleme adimi (blok). 4 = 16'lik hucre: sadece cok uzak
/// (ekranda bir blogun pikselden cok kucuk kaldigi) buyuk bolgelerde.
const LOD_STEPS: [usize; 5] = [1, 2, 4, 8, 16];
/// En kaba LOD seviyesi
pub const MAX_LOD: u8 = 4;
/// Blok verisinin bellekte kalici tutuldugu yaricap (chunk). Oyuncunun
/// etkilesimi (carpisma, kirma/koyma, yerdeki esyalar, betikler) bunun cok
/// icinde kalir. Daha uzaktaki tam detay chunk'lar sadece mesh'iyle durur.
pub const SIM_RADIUS: i32 = 8;

/// Uzak arazi (LOD halkasi) REGION x REGION chunk'lik bolgeler halinde
/// TEK mesh olarak uretilir ve cizilir. Binlerce kucuk mesh yerine birkac yuz
/// buyuk mesh: cizim cagrisi ve suruculerin tampon basina bellek yuku 64'te bir.
pub const REGION: i32 = 8;
/// En kaba LOD (MAX_LOD) halkasinda BIG_REGION x BIG_REGION bolge tek bir buyuk
/// bolge olur (32 x 32 chunk). 256 + 256 gibi dev gorus mesafelerinde binlerce
/// bolge cizim cagrisini yuzlere indirir.
pub const BIG_REGION: i32 = 4;

/// Bolge anahtari: (x, z, boy). Boy 0 = REGION chunk'lik bolge, 1 = buyuk bolge
/// (REGION * BIG_REGION chunk). x, z kendi boyunun izgarasinda.
pub type RegionKey = (i32, i32, u8);

/// Bolgenin kenar uzunlugu (chunk)
pub fn region_span(rk: RegionKey) -> i32 {
    if rk.2 == 0 {
        REGION
    } else {
        REGION * BIG_REGION
    }
}

pub fn region_of(cx: i32, cz: i32) -> RegionKey {
    (cx.div_euclid(REGION), cz.div_euclid(REGION), 0)
}

/// Chunk'i iceren buyuk bolge
pub fn big_region_of(cx: i32, cz: i32) -> RegionKey {
    let span = REGION * BIG_REGION;
    (cx.div_euclid(span), cz.div_euclid(span), 1)
}

/// Kucuk bolgeyi iceren buyuk bolge
pub fn region_parent(rk: RegionKey) -> RegionKey {
    (rk.0.div_euclid(BIG_REGION), rk.1.div_euclid(BIG_REGION), 1)
}

/// Buyuk bolgenin kucuk bolgeleri
pub fn region_children(bk: RegionKey) -> impl Iterator<Item = RegionKey> {
    (0..BIG_REGION).flat_map(move |dz| (0..BIG_REGION).map(move |dx| (bk.0 * BIG_REGION + dx, bk.1 * BIG_REGION + dz, 0)))
}

/// Chunk bolgenin icinde mi
pub fn region_contains(rk: RegionKey, cx: i32, cz: i32) -> bool {
    let span = region_span(rk);
    cx.div_euclid(span) == rk.0 && cz.div_euclid(span) == rk.1
}

/// Chunk biriminde yatay uzaklik^2. Dunyanin bir ucundan otekine isinlaninca
/// kare i32'ye sigmaz; tasinca uzaktaki yer yakin sanilip hic bosaltilmazdi.
pub fn chunk_d2(dx: i32, dz: i32) -> i32 {
    let d = i64::from(dx).pow(2) + i64::from(dz).pow(2);
    d.min(i64::from(i32::MAX)) as i32
}

/// Bolgenin oyuncuya en yakin chunk'inin uzakligi^2 (chunk biriminde)
pub fn region_near_d2(rk: RegionKey, pcx: i32, pcz: i32) -> i32 {
    let span = region_span(rk);
    let nx = pcx.clamp(rk.0 * span, rk.0 * span + span - 1);
    let nz = pcz.clamp(rk.1 * span, rk.1 * span + span - 1);
    chunk_d2(nx - pcx, nz - pcz)
}

/// Bolgenin chunk'lari
pub fn region_chunks(rk: RegionKey) -> impl Iterator<Item = (i32, i32)> {
    let span = region_span(rk);
    (0..span).flat_map(move |dz| (0..span).map(move |dx| (rk.0 * span + dx, rk.1 * span + dz)))
}
/// Cevre chunk'lar dahil dolgulu hacim genisligi: chunk + her yanda
/// light::LIGHT_PAD (isik komsu chunk'lardan da gelir). Hacmin yuksekligi
/// 3x3 chunk'in dolu kismi kadardir (bkz. World::padded_volume).
const PAD: i32 = 16 + 2 * light::LIGHT_PAD;

fn pidx(x: i32, y: i32, z: i32) -> usize {
    ((y * PAD + (z + light::LIGHT_PAD)) * PAD + (x + light::LIGHT_PAD)) as usize
}

pub use crate::blocks::{block_name, face_color};
