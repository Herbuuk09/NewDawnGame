//! Nehirler: her bolgede yuksekte bir kaynak secilir, oradan denize giden en
//! kolay yol aranir (alcak yerden gecmek ucuzdur). Yol yumusatilir, kaynaktan
//! uzaklastikca genisler ve araziye vadi olarak oyulur. Su her yerde deniz
//! seviyesindedir; akisin yonu ve hizi da yoldan gelir (bkz. water.rs).
//!
//! Hepsi seed'den hesaplanir: her chunk ve her oyuncu ayni nehri bulur.
use super::terrain::{base_height, hash2, Terrain};
use crate::SEA;
use macroquad::prelude::*;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::{Arc, Mutex};

/// Bolge basina en fazla bir kaynak (blok)
const REGION: i32 = 320;
/// Yol aranan izgaranin araligi ve kaynaktan en fazla uzakligi (dugum)
const GRID: i32 = 12;
const SEARCH: i32 = 45;
/// Bundan kisa yol nehir olmaz (dugum)
const MIN_NODES: usize = 7;
/// Vadinin kiyidan oteye uzandigi en fazla yol (blok)
const VALLEY: f32 = 28.0;
/// Yakindaki parcalarin arandigi kare (blok)
const TILE: i32 = 64;
/// Uzak arazide nehrin en fazla genisletildigi yari en (bkz. `carve`)
const WIDEST: f32 = 9.0;

#[derive(Clone, Copy, Debug)]
struct Segment {
    a: Vec2,
    b: Vec2,
    /// Iki ucta yari genislik ve akisin payi (denizde 0'a iner)
    half: (f32, f32),
    flow: (f32, f32),
}

type Segments = Arc<Vec<Segment>>;
type Key = (u32, i32, i32);

/// Bir noktaya en yakin nehir
#[derive(Clone, Copy, Debug)]
pub struct River {
    /// Nehrin ortasina uzaklik ve yari genislik (blok)
    pub distance: f32,
    pub half: f32,
    /// Akisin yonu (birim)
    pub dir: Vec2,
    flow: f32,
}

impl River {
    /// Yatagin / vadinin izin verdigi en yuksek zemin
    fn ground(&self, half: f32) -> f32 {
        let t = self.distance - half;
        if t < 0.0 {
            let d = self.distance / half;
            SEA as f32 - 1.0 - (0.6 + half * 0.55) * (1.0 - d * d)
        } else {
            SEA as f32 + 0.6 + t * 0.45 + t * t * 0.03
        }
    }

    pub fn depth(&self) -> f32 {
        (SEA as f32 - self.ground(self.half).round()).max(0.0)
    }

    /// Nehrin denize karismadan onceki payi 0..1
    pub fn strength(&self) -> f32 {
        self.flow
    }

    /// Akisin hizi (blok / sn): kaynaga yakin dar kolda cabuk, asagida yavas
    pub fn velocity(&self) -> Vec2 {
        if self.distance > self.half + 0.5 {
            return Vec2::ZERO;
        }
        self.dir * (self.flow * (2.2 / self.half).sqrt().clamp(0.65, 1.3))
    }
}

/// `h` yuksekligindeki sutunu nehre gore oyar. `step`: uzak arazinin ornek
/// araligi; dar nehir seyrek orneklerde kopuk kopuk gorunmesin diye genisler.
pub fn carve(h: i32, x: i32, z: i32, terrain: Terrain, step: i32) -> i32 {
    // Deniz dibi zaten yatagin altinda
    if h < SEA - 6 {
        return h;
    }
    let Some(r) = river_near(x as f32, z as f32, terrain) else {
        return h;
    };
    let half = if step < 4 { r.half } else { r.half.max((step as f32 * 0.6).min(WIDEST)) };
    h.min(r.ground(half).round() as i32)
}

/// `x, z`yi etkileyen (yataginda ya da vadisinde oldugu) nehir
pub fn river_near(x: f32, z: f32, terrain: Terrain) -> Option<River> {
    if !terrain.rivers {
        return None;
    }
    thread_local! {
        // Ardisik sutunlar ayni karededir: kilit yalnizca kare degisince alinir
        static LAST: RefCell<Option<(Key, Segments)>> = const { RefCell::new(None) };
    }
    let key = (terrain.seed, (x.floor() as i32).div_euclid(TILE), (z.floor() as i32).div_euclid(TILE));
    LAST.with_borrow_mut(|last| {
        if last.as_ref().is_none_or(|l| l.0 != key) {
            *last = Some((key, tile(key)));
        }
        let p = vec2(x, z);
        let mut best: Option<River> = None;
        for s in last.iter().flat_map(|l| l.1.iter()) {
            let ab = s.b - s.a;
            let t = ((p - s.a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let distance = p.distance(s.a + ab * t);
            let half = s.half.0 + (s.half.1 - s.half.0) * t;
            if distance - half < VALLEY + WIDEST && best.is_none_or(|b| distance - half < b.distance - b.half) {
                best = Some(River { distance, half, dir: ab.normalize_or_zero(), flow: s.flow.0 + (s.flow.1 - s.flow.0) * t });
            }
        }
        best
    })
}

type Store = Mutex<Option<HashMap<Key, Segments>>>;

/// Hesaplanani saklar; hesap kilit disinda yapilir (isciler birbirini beklemez)
fn cached(store: &Store, key: Key, make: impl FnOnce() -> Vec<Segment>) -> Segments {
    let with = |f: &mut dyn FnMut(&mut HashMap<Key, Segments>) -> Option<Segments>| {
        f(store.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
    };
    if let Some(s) = with(&mut |m| m.get(&key).cloned()) {
        return s;
    }
    let made = Arc::new(make());
    with(&mut |m| {
        if m.len() > 50_000 {
            m.clear();
        }
        m.insert(key, made.clone())
    });
    made
}

/// Karenin icindeki (ya da vadisi kareye giren) nehir parcalari
fn tile(key: Key) -> Segments {
    static TILES: Store = Mutex::new(None);
    cached(&TILES, key, || {
        let (seed, tx, tz) = key;
        let reach = (SEARCH + 1) * GRID + (VALLEY + WIDEST) as i32;
        let regions = |t: i32| (t * TILE - reach).div_euclid(REGION)..=(t * TILE + TILE + reach).div_euclid(REGION);
        let lo = vec2((tx * TILE) as f32, (tz * TILE) as f32);
        let hi = lo + TILE as f32;
        let mut near = Vec::new();
        for rz in regions(tz) {
            for rx in regions(tx) {
                near.extend(plan((seed, rx, rz)).iter().copied().filter(|s| {
                    let pad = Vec2::splat(VALLEY + WIDEST + s.half.0.max(s.half.1));
                    (s.a.min(s.b) - pad).cmple(hi).all() && (s.a.max(s.b) + pad).cmpge(lo).all()
                }));
            }
        }
        near
    })
}

/// Bolgenin nehri (yoksa bos)
fn plan(key: Key) -> Segments {
    static PLANS: Store = Mutex::new(None);
    cached(&PLANS, key, || {
        let path = find_path(key).unwrap_or_default();
        // Koseleri iki kez yuvarla
        let smooth = (0..2).fold(path, |p, _| {
            let mut out = vec![p.first().copied().unwrap_or_default()];
            for w in p.windows(2) {
                out.extend([w[0].lerp(w[1], 0.25), w[0].lerp(w[1], 0.75)]);
            }
            out.extend(p.last());
            out
        });
        let total: f32 = smooth.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut gone = 0.0;
        let mut out = Vec::with_capacity(smooth.len());
        for w in smooth.windows(2) {
            let next = gone + w[0].distance(w[1]);
            let half = |s: f32| (1.3 + s * 0.011).min(5.5);
            let flow = |s: f32| ((total - s) / 24.0).clamp(0.0, 1.0);
            if next > gone {
                out.push(Segment { a: w[0], b: w[1], half: (half(gone), half(next)), flow: (flow(gone), flow(next)) });
            }
            gone = next;
        }
        out
    })
}

/// Kaynaktan denize giden en ucuz yol (Dijkstra)
fn find_path((seed, rx, rz): Key) -> Option<Vec<Vec2>> {
    let height = |i: i32, j: i32| base_height(i * GRID, j * GRID, seed);
    // Kaynak: bolgede denenen yerlerin en yuksegi
    let spring = (0..8)
        .map(|k| {
            let at = |s: u32| (hash2(rx, rz, seed.wrapping_add(8100 + k * 2 + s)) * (REGION - 1) as f32) as i32;
            ((rx * REGION + at(0)).div_euclid(GRID), (rz * REGION + at(1)).div_euclid(GRID))
        })
        .filter(|&(i, j)| (30..=44).contains(&height(i, j)))
        .max_by_key(|&(i, j)| height(i, j))?;
    let side = (2 * SEARCH + 1) as usize;
    let node = |i: i32, j: i32| ((j - spring.1 + SEARCH) as usize) * side + (i - spring.0 + SEARCH) as usize;
    let mut cost = vec![u32::MAX; side * side];
    let mut from = vec![(0, 0); side * side];
    let mut queue = BinaryHeap::from([(Reverse(0u32), spring)]);
    cost[node(spring.0, spring.1)] = 0;
    while let Some((Reverse(c), (i, j))) = queue.pop() {
        if c > cost[node(i, j)] {
            continue;
        }
        let open_sea = height(i, j) <= SEA - 4 && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(a, b)| height(i + a, j + b) < SEA);
        if open_sea {
            let mut path = vec![(i, j)];
            while let Some(&at) = path.last().filter(|&&p| p != spring) {
                path.push(from[node(at.0, at.1)]);
            }
            if path.len() < MIN_NODES {
                return None;
            }
            path.reverse();
            // Dugumler izgaradan kaydirilir: nehir duz cizgi gibi gitmez
            let shift = |i: i32, j: i32, s: u32| (hash2(i, j, seed.wrapping_add(8200 + s)) - 0.5) * GRID as f32 * 0.8;
            let point = |&(i, j): &(i32, i32)| vec2((i * GRID) as f32 + shift(i, j, 0), (j * GRID) as f32 + shift(i, j, 1));
            return Some(path.iter().map(point).collect());
        }
        for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (x, z) = (i + a, j + b);
            if (x - spring.0).abs() > SEARCH || (z - spring.1).abs() > SEARCH {
                continue;
            }
            let climb = (height(x, z) - SEA).max(0) as f32 * 0.12;
            let wander = hash2(x, z, seed.wrapping_add(8300)) * 1.6;
            let long = if a * b == 0 { 100.0 } else { 141.0 };
            let next = c + (long * (1.0 + climb + wander)) as u32;
            if next < cost[node(x, z)] {
                cost[node(x, z)] = next;
                from[node(x, z)] = (i, j);
                queue.push((Reverse(next), (x, z)));
            }
        }
    }
    None
}

/// `x, z`ye en yakin nehrin ortasindan bir nokta ve akis yonu (olcum ve
/// testler icin): kiyidan en az `inland` parca iceride
pub fn find_river(x: i32, z: i32, terrain: Terrain, inland: usize) -> Option<(Vec2, Vec2)> {
    let (rx, rz) = (x.div_euclid(REGION), z.div_euclid(REGION));
    let at = vec2(x as f32, z as f32);
    (-3..=3)
        .flat_map(|i| (-3..=3).map(move |j| (terrain.seed, rx + i, rz + j)))
        .filter_map(|key| {
            let p = plan(key);
            let s = p.get(p.len().checked_sub(inland)?)?;
            Some((s.a, (s.b - s.a).normalize_or_zero()))
        })
        .min_by(|a, b| a.0.distance_squared(at).total_cmp(&b.0.distance_squared(at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{gen_chunk_data, idx, is_solid, terrain_height};
    use crate::WATER;

    fn rivers(seed: u32) -> Vec<Segments> {
        (0..36).map(|i| plan((seed, i % 6 - 3, i / 6 - 3))).filter(|p| !p.is_empty()).collect()
    }

    /// Her nehir kaynaktan denize kadar kesintisiz sudur ve asagida genistir
    #[test]
    fn rivers_run_unbroken_to_the_sea() {
        for seed in [1u32, 7, 20_261_128] {
            let all = rivers(seed);
            println!("seed {seed}: 36 bolgede {} nehir", all.len());
            assert!(all.len() >= 8, "{}", all.len());
            for p in &all {
                assert!(p.last().unwrap().half.1 > p[0].half.0 + 0.5);
                let end = p.last().unwrap().b;
                assert!(base_height(end.x.round() as i32, end.y.round() as i32, seed) < SEA, "denize varmali");
                for s in p.iter() {
                    let (x, z) = (s.a.x.round() as i32, s.a.y.round() as i32);
                    assert!(terrain_height(x, z, seed.into()) < SEA, "{x} {z}");
                }
            }
        }
    }

    #[test]
    fn chunks_hold_the_river_and_old_worlds_do_not() {
        let terrain = Terrain::from(7);
        let (p, dir) = find_river(0, 0, terrain, 30).unwrap();
        let (x, z) = (p.x.round() as i32, p.y.round() as i32);
        let i = |y: i32| idx(x.rem_euclid(16), y, z.rem_euclid(16));
        let chunk = |t: Terrain| gen_chunk_data(x.div_euclid(16), z.div_euclid(16), t).blocks;
        let new = chunk(terrain);
        assert_eq!(new[i(SEA)], WATER);
        assert!(!is_solid(new[i(SEA + 1)]));
        let r = river_near(p.x, p.y, terrain).unwrap();
        assert!(r.velocity().dot(dir) > 0.5 && r.depth() >= 1.0, "{r:?}");
        let old = Terrain { rivers: false, ..terrain };
        assert!(river_near(p.x, p.y, old).is_none());
        assert_eq!(terrain_height(x, z, old), base_height(x, z, 7));
    }
}
