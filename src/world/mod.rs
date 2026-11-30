use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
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
mod physics;
mod store;
mod stream;
mod terrain;

pub use cull::{chunk_face_hidden, compute_occlusion};
pub use jobs::{prepare_area, AreaLoader};
pub use physics::{cell_of, collides, has_support, is_solid, raycast};
pub use store::{geometry_totals, rle_decode, rle_decode_chunk, rle_encode, rle_encode_chunk, Chunk, World};
pub use stream::{cap_full_detail, ChunkWorker, StreamParams};
pub use terrain::{biome_name, chunk_height, find_spawn, gen_chunk_data, hash2, idx, terrain_height};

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
/// LOD seviyesi -> ornekleme adimi (blok)
const LOD_STEPS: [usize; 4] = [1, 2, 4, 8];
/// Blok verisinin bellekte kalici tutuldugu yaricap (chunk). Oyuncunun
/// etkilesimi (carpisma, kirma/koyma, yerdeki esyalar, betikler) bunun cok
/// icinde kalir. Daha uzaktaki tam detay chunk'lar sadece mesh'iyle durur.
pub const SIM_RADIUS: i32 = 8;

/// Uzak arazi (en kaba LOD halkasi) REGION x REGION chunk'lik bolgeler halinde
/// TEK mesh olarak uretilir ve cizilir. Binlerce kucuk mesh yerine birkac yuz
/// buyuk mesh: cizim cagrisi ve suruculerin tampon basina bellek yuku 64'te bir.
pub const REGION: i32 = 8;

pub fn region_of(cx: i32, cz: i32) -> (i32, i32) {
    (cx.div_euclid(REGION), cz.div_euclid(REGION))
}

/// Bolgenin oyuncuya en yakin chunk'inin uzakligi^2 (chunk biriminde)
pub fn region_near_d2(rk: (i32, i32), pcx: i32, pcz: i32) -> i32 {
    let nx = pcx.clamp(rk.0 * REGION, rk.0 * REGION + REGION - 1);
    let nz = pcz.clamp(rk.1 * REGION, rk.1 * REGION + REGION - 1);
    (nx - pcx) * (nx - pcx) + (nz - pcz) * (nz - pcz)
}

/// Bolgenin chunk'lari
pub fn region_chunks(rk: (i32, i32)) -> impl Iterator<Item = (i32, i32)> {
    (0..REGION).flat_map(move |dz| (0..REGION).map(move |dx| (rk.0 * REGION + dx, rk.1 * REGION + dz)))
}
/// Kenar komsulari dahil (18 x yukseklik x 18) dolgulu hacim genisligi.
/// Hacmin yuksekligi chunk'in dolu kismi kadardir (bkz. World::padded_volume).
const PAD: i32 = 18;

fn pidx(x: i32, y: i32, z: i32) -> usize {
    ((y * PAD + (z + 1)) * PAD + (x + 1)) as usize
}

pub use crate::blocks::{block_name, face_color};
