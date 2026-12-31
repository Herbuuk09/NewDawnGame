//! Agaclar: nerede yetistikleri, sekilleri (govde, dallar, tepe, kokler) ve
//! yaprak bloklarinin yuzunden cikan sapli yapraklar.
use super::mesh::MeshBuilder;
use super::terrain::put;
use super::*;

/// Agacin yatayda govdesinden en fazla uzadigi yer (blok): komsu chunk'a tasar
pub const REACH: i32 = 3;
/// Tepenin govdenin son blogundan en fazla yukselmesi
const CROWN: i32 = 5;
/// Iki uzun agacin govdesi arasinda en az bu kadar blok bosluk kalir
const SPACING: i32 = 6;
/// Yuz basina ikinci yaprak demetinin olasiligi
const SECOND_SPRIG: f32 = 0.6;

/// Dallarin yonleri: `BRANCH`in alt iki biti (bkz. blocks::branch_dir)
const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Agac varsa (zemin yuksekligi, govde boyu) doner
pub fn tree_at(x: i32, z: i32, terrain: Terrain) -> Option<(i32, i32)> {
    let seed = terrain.seed;
    let roll = |x: i32, z: i32| hash2(x, z, seed.wrapping_add(777));
    let mine = roll(x, z);
    if mine >= 0.012 {
        return None;
    }
    // Yakindaki adaylardan yalnizca biri yetisir: tepeler ic ice girmesin
    if terrain.tall_trees {
        let beaten = |dx: i32, dz: i32| {
            let other = roll(x + dx, z + dz);
            other < mine || (other == mine && (dz, dx) < (0, 0))
        };
        if (-SPACING..=SPACING).any(|dz| (-SPACING..=SPACING).any(|dx| (dx, dz) != (0, 0) && beaten(dx, dz))) {
            return None;
        }
    }
    let h = terrain_height(x, z, terrain);
    if h <= SEA + 1 || h >= 40 {
        return None;
    }
    let size = hash2(x, z, seed.wrapping_add(999));
    let th = if terrain.tall_trees { 8 + (size * 3.99) as i32 } else { 4 + (size * 2.0) as i32 };
    Some((h, th))
}

/// (`x`, `z`)ye en yakin `nth`'inci agacin dibi: olcum sahnesi icin
pub fn find_tree(x: i32, z: i32, terrain: Terrain, nth: usize) -> Option<Cell> {
    let mut found: Vec<Cell> = (-60..=60)
        .flat_map(|dz| (-60..=60).map(move |dx| (x + dx, z + dz)))
        .filter_map(|(x, z)| tree_at(x, z, terrain).map(|(h, _)| (x, h, z)))
        .collect();
    found.sort_by_key(|t| (t.0 - x).pow(2) + (t.2 - z).pow(2));
    found.get(nth).copied()
}

/// Agacin ulasabilecegi en yuksek blok
pub fn tree_top(h: i32, th: i32, terrain: Terrain) -> i32 {
    h + th + if terrain.tall_trees { CROWN } else { 1 }
}

/// Dogal bir agaci tasiyan en alttaki govde blogu `cut` kesilince devrilen
/// bloklar: agacin yer ustunde kalan her seyi. Daha yukaridan kesilen agac ve
/// araya bosluk acilinca altta kalan kutuk devrilmez. Agacin dunyada ilk
/// yetistigi hali bilinir: oyuncunun koydugu odun da devrilmez.
pub fn cut_tree(world: &World, cut: Cell) -> Vec<Cell> {
    let terrain = world.terrain();
    let (x, z) = (cut.0, cut.2);
    let Some((h, th)) = tree_at(x, z, terrain).filter(|&(h, th)| (h + 1..=h + th).contains(&cut.1)) else {
        return Vec::new();
    };
    let mut grown = vec![AIR; GEN_VOLUME];
    grow(&mut grown, (8, 8), (x, z), (h, th), terrain);
    let on_trunk = cut.1 > h + 1 && world.get(x, cut.1 - 1, z) == WOOD;
    let whole = (cut.1 + 1..=h + th).all(|y| world.get(x, y, z) == WOOD);
    if on_trunk || !whole {
        return Vec::new();
    }
    (h + 1..GEN_HEIGHT)
        .flat_map(|y| (0..16).flat_map(move |dz| (0..16).map(move |dx| (dx, y, dz))))
        .filter_map(|(dx, y, dz)| {
            let (b, c) = (grown[idx(dx, y, dz)], (x + dx - 8, y, z + dz - 8));
            // Boslugun altindaki kutuk yerinde kalir
            let stump = (dx, dz) == (8, 8) && y <= cut.1;
            (b != AIR && !stump && world.get(c.0, c.1, c.2) == b).then_some(c)
        })
        .collect()
}

/// Devrilen agacin bir yuzu (dunya koordinatinda)
pub struct TreePart {
    /// (blok, yuz) dokusu
    pub tex: (u8, u8),
    /// Ait oldugu blogun ortasi
    pub cell: Vec3,
    pub corners: [Vec3; 4],
    pub uv: [[f32; 2]; 4],
}

/// Agac bloklarinin gorunen yuzleri, dallari ve sapli yapraklari: chunk
/// mesh'indekiyle ayni gorunur. `hidden`: bitisik bloklarin arasindaki yuzler de
/// (bloklar tek tek yok olurken ici bos gorunmesin)
pub fn tree_parts(blocks: &[(Cell, u8)], hidden: bool) -> Vec<TreePart> {
    let cubes: FastSet<Cell> = blocks.iter().filter(|b| !is_branch(b.1)).map(|b| b.0).collect();
    let mut out = Vec::new();
    for &(c, b) in blocks {
        let at = vec3(c.0 as f32, c.1 as f32, c.2 as f32);
        if is_branch(b) {
            super::mesh::branch_quads(at, b, [0, 0], |dir, quad| {
                let tex = (WOOD, if dir < 6 { dir } else { 2 });
                out.extend(quad.chunks_exact(4).map(|q| TreePart {
                    tex,
                    cell: at,
                    corners: std::array::from_fn(|i| Vec3::from_array(q[i].pos)),
                    uv: std::array::from_fn(|i| [0, 1].map(|k| (q[i].tex[k] as f32 - 128.0) / 16.0)),
                }));
            });
            continue;
        }
        // block_cube_corners sirasi: +X, -X, ust, alt, +Z, -Z
        for (dir, (corners, uv)) in [2u8, 3, 0, 1, 4, 5].into_iter().zip(crate::character::block_cube_corners(at, Vec3::ONE)) {
            let n = [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)][dir as usize];
            let covered = cubes.contains(&(c.0 + n.0, c.1 + n.1, c.2 + n.2));
            if !covered || hidden {
                out.push(TreePart { tex: (b, dir), cell: at, corners, uv });
            }
            if b == LEAVES && !covered {
                sprigs(c, dir as usize, |kind, corners| {
                    out.push(TreePart { tex: (LEAF_SPRIG, kind), cell: at, corners, uv: [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]] })
                });
            }
        }
    }
    out
}

/// Agaci chunk'a koyar. (`x`, `z`) govdenin chunk'a gore yeri: disarida
/// olabilir, tasan bloklar atilir.
pub fn grow(blocks: &mut [u8], (x, z): (i32, i32), (wx, wz): (i32, i32), (h, th): (i32, i32), terrain: Terrain) {
    let top = h + th;
    if !terrain.tall_trees {
        for y in (top - 2)..=(top + 1) {
            let r: i32 = if y >= top { 1 } else { 2 };
            for dz in -r..=r {
                for dx in -r..=r {
                    if r != 2 || dx.abs() != 2 || dz.abs() != 2 {
                        put(blocks, x + dx, y, z + dz, LEAVES, false);
                    }
                }
            }
        }
        (h + 1..=top).for_each(|y| put(blocks, x, y, z, WOOD, true));
        return;
    }
    let mut rng = Rng::new(wx, wz, terrain.seed);
    // Govde topragin iki blok altina iner
    (h - 2..=top).for_each(|y| put(blocks, x, y, z, WOOD, true));
    // Kokler: bir yana uzun (ucu asagi kivrilir), iki yana kisa. Yalniz topragin icinde
    let turn = rng.below(4);
    let mut root = |dx: i32, y: i32, dz: i32| {
        let (x, z) = (x + dx, z + dz);
        if (0..16).contains(&x) && (0..16).contains(&z) && blocks[idx(x, y, z)] == DIRT {
            blocks[idx(x, y, z)] = WOOD;
        }
    };
    for (i, reach) in [2, 1, 1].into_iter().enumerate() {
        let (dx, dz) = DIRS[(turn + i) % 4];
        (1..=reach).for_each(|k| root(dx * k, h - 1, dz * k));
        if reach == 2 {
            root(dx * 2, h - 2, dz * 2);
        }
    }
    // Dallar: her biri ayri yana, ayri yukseklikte; alti yurumeye acik kalir
    let mut order = [0, 1, 2, 3];
    for i in (1..4).rev() {
        order.swap(i, rng.below(i + 1));
    }
    let count = 2 + (rng.next() < 0.35) as usize;
    for (k, &dir) in order[..count].iter().enumerate() {
        let off = (2 + k as i32 + rng.below(2) as i32).min(th - 4);
        let up = rng.next() < 0.6 || off == th - 4;
        branch(blocks, (x, top - off, z), dir, up, &mut rng);
    }
    crown(blocks, (x, top, z), &mut rng);
}

/// Bir blokluk dal ve ucundaki yaprak obegi
fn branch(blocks: &mut [u8], (x, y, z): Cell, dir: usize, up: bool, rng: &mut Rng) {
    let (dx, dz) = DIRS[dir];
    put(blocks, x + dx, y, z + dz, BRANCH + dir as u8 + if up { 4 } else { 0 }, false);
    let g = if up { 1 } else { -1 };
    // a: govdeden uzaklik, b: yukari, w: yana
    let mut leaf = |a: i32, b: i32, w: i32| put(blocks, x + dx * a + dz.abs() * w, y + b, z + dz * a + dx.abs() * w, LEAVES, false);
    let w = if rng.next() < 0.5 { 1 } else { -1 };
    for (a, b, w) in [(2, 0, 0), (2, g, 0), (2, 0, w), (3, 0, 0)] {
        leaf(a, b, w);
    }
    for ((a, b, w), chance) in [((2, g, w), 0.6), ((2, 0, -w), 0.45), ((2, g, -w), 0.35), ((3, g, 0), 0.55), ((3, 0, w), 0.3), ((2, g * 2, 0), 0.25)] {
        if rng.next() < chance {
            leaf(a, b, w);
        }
    }
}

/// Dogal tepe: ortadaki buyuk yumagin cevresine dort kucuk yumak biner,
/// kenarlari duzensizdir. (`x`, `y`, `z`): govdenin son blogu
fn crown(blocks: &mut [u8], (x, y, z): Cell, rng: &mut Rng) {
    // (merkez, yatay yaricap, dikey yaricap)
    let mut balls = [(vec3(0.0, 1.0, 0.0), 2.5, 2.3); 5];
    let mut turn = rng.next() * std::f32::consts::TAU;
    for b in &mut balls[1..] {
        turn += 1.57 + rng.range(-0.4, 0.4);
        let out = rng.range(1.0, 1.7);
        let center = vec3(turn.cos() * out, rng.range(-0.3, 2.2), turn.sin() * out);
        *b = (center, rng.range(1.4, 1.9), rng.range(1.2, 1.6));
    }
    const LOW: i32 = -2;
    const SIDE: i32 = 2 * REACH + 3;
    const TALL: i32 = CROWN - LOW + 3;
    // Kenarda birer bos hucre: komsu sayarken sinir kontrolu gerekmez
    let at = |i: i32, j: i32, k: i32| (((j - LOW + 1) * SIDE + k + REACH + 1) * SIDE + i + REACH + 1) as usize;
    let mut full = [false; (SIDE * SIDE * TALL) as usize];
    let cells = || (LOW..=CROWN).flat_map(|j| (-REACH..=REACH).flat_map(move |k| (-REACH..=REACH).map(move |i| (i, j, k))));
    for (i, j, k) in cells() {
        let p = vec3(i as f32, j as f32, k as f32);
        let near = balls.iter().map(|&(c, r, h)| {
            let d = (p - c) / vec3(r, h, r);
            d.length_squared()
        });
        full[at(i, j, k)] = near.fold(f32::MAX, f32::min) + rng.range(-0.12, 0.3) < 1.0;
    }
    for (i, j, k) in cells() {
        let around = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
        // Tek basina sarkan yaprak kalmasin
        if full[at(i, j, k)] && around.iter().filter(|a| full[at(i + a.0, j + a.1, k + a.2)]).count() > 1 {
            put(blocks, x + i, y + j, z + k, LEAVES, false);
        }
    }
}

/// Agacin yerinden cikan rastgele sayilar: her chunk ayni agaci uretir
struct Rng(u32);

impl Rng {
    fn new(x: i32, z: i32, seed: u32) -> Rng {
        let part = |salt: u32| (hash2(x, z, seed.wrapping_add(salt)) * 65535.0) as u32;
        Rng((part(1201) << 16 | part(1202)) | 1)
    }
    /// 0..1
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f32) as usize
    }
}

/// Yaprak blogunun acik yuzunden (`dir` yonu) cikan egik yaprak demetleri.
/// Yuze yatik durup 22-48 derece kalkarlar: hem karsidan hem kenardan gorunur.
/// `add`: (dokunun cesidi, dortgen)
pub(super) fn sprigs((x, y, z): Cell, dir: usize, mut add: impl FnMut(u8, [Vec3; 4])) {
    let mut rng = Rng::new(x.wrapping_mul(31).wrapping_add(y), z.wrapping_mul(17).wrapping_sub(y.wrapping_mul(7)), dir as u32);
    let normal = [Vec3::Y, -Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z][dir];
    let (a, b) = [(Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::X, Vec3::Y)][dir / 2];
    let first = if rng.next() < 0.5 { 1.0 } else { -1.0 };
    for side in [first, -first] {
        if side != first && rng.next() >= SECOND_SPRIG {
            break;
        }
        let (a, b) = if rng.next() < 0.5 { (a, b) } else { (b, a) };
        let center = vec3(x as f32, y as f32, z as f32) + normal * rng.range(0.53, 0.6) + a * rng.range(-0.2, 0.2) + b * rng.range(-0.2, 0.2);
        let tilt = side * rng.range(22f32, 48.0).to_radians();
        let half = rng.range(0.46, 0.58);
        let (u, v) = (a * half, (b * tilt.cos() + normal * tilt.sin()) * half);
        add(rng.below(crate::render::ATLAS_FACES) as u8, [center + u - v, center + u + v, center - u + v, center - u - v].map(MeshBuilder::snap));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    /// Agaclar chunk sinirinda kesilmez: her agac, tek basina genis bir alanda
    /// buyudugu sekliyle dunyada vardir
    #[test]
    fn tall_trees_are_whole_across_chunks_and_apart() {
        let terrain = Terrain::from(7);
        let mut chunks: HashMap<(i32, i32), Vec<u8>> = HashMap::new();
        let mut trees = Vec::new();
        for z in -80..80 {
            for x in -80..80 {
                if let Some(t) = tree_at(x, z, terrain) {
                    trees.push((x, z, t));
                }
            }
        }
        assert!(trees.len() > 20, "{}", trees.len());
        let mut heights = HashSet::new();
        let mut seen = HashSet::new();
        for &(x, z, (h, th)) in &trees {
            assert!(trees.iter().all(|o| (o.0, o.1) == (x, z) || (o.0 - x).abs().max((o.1 - z).abs()) > SPACING));
            heights.insert(th);
            // Tek basina: bos bir chunk'in ortasinda
            let mut alone = vec![AIR; GEN_VOLUME];
            grow(&mut alone, (8, 8), (x, z), (h, th), terrain);
            let mut leaves = 0;
            for (i, &b) in alone.iter().enumerate().filter(|(_, &b)| b != AIR) {
                let (dx, y, dz) = (i as i32 % 16 - 8, i as i32 / 256, i as i32 / 16 % 16 - 8);
                assert!(dx.abs().max(dz.abs()) <= REACH && y <= tree_top(h, th, terrain));
                assert!(b == WOOD || y > h + 2, "yaprak ve dal bas hizasinda olmamali");
                let (wx, wz) = (x + dx, z + dz);
                let key = (wx.div_euclid(16), wz.div_euclid(16));
                let blocks = chunks.entry(key).or_insert_with(|| gen_chunk_data(key.0, key.1, terrain).blocks);
                // Komsu agac ya da yamac hucreyi once doldurmus olabilir, bos kalamaz
                assert_ne!(blocks[idx(wx.rem_euclid(16), y, wz.rem_euclid(16))], AIR);
                leaves += (b == LEAVES) as usize;
                if let Some((dir, _)) = crate::blocks::branch_dir(b) {
                    seen.insert(b);
                    assert_eq!((dir.0, dir.1), (dx, dz), "dal govdeden disari uzanir");
                }
            }
            assert!(leaves > 60, "{leaves}");
        }
        assert!(heights.len() > 2 && seen.len() > 4);
    }

    #[test]
    fn roots_stay_under_the_grass_and_old_worlds_keep_their_trees() {
        let terrain = Terrain::from(7);
        let old = Terrain { tall_trees: false, ..terrain };
        let (mut roots, mut kept) = (0, 0);
        for i in 0..144 {
            let (cx, cz) = (i % 12 - 6, i / 12 - 6);
            let blocks = gen_chunk_data(cx, cz, terrain).blocks;
            let before = gen_chunk_data(cx, cz, old).blocks;
            let bare = gen_chunk_data(cx, cz, Terrain { wild_grass: false, ..terrain }).blocks;
            assert!(blocks.iter().zip(&bare).all(|(&a, &b)| a == b || crate::blocks::is_plant(a) && b == AIR), "otsuz dunyada yalnizca ot eksik");
            assert!(before.iter().all(|&b| crate::blocks::branch_dir(b).is_none()));
            for z in 0..16 {
                for x in 0..16 {
                    let h = terrain_height(cx * 16 + x, cz * 16 + z, terrain);
                    let trunk = tree_at(cx * 16 + x, cz * 16 + z, terrain).is_some();
                    let under = (0..h).filter(|&y| blocks[idx(x, y, z)] == WOOD).count();
                    assert_eq!(blocks[idx(x, h, z)] == WOOD, trunk, "yuzeyde yalniz govde");
                    roots += (under > 0 && !trunk) as usize;
                    if let Some((h, th)) = tree_at(cx * 16 + x, cz * 16 + z, old) {
                        assert!((4..=6).contains(&th));
                        assert!(before[idx(x, h + 1, z)] == WOOD && before[idx(x, h, z)] == GRASS);
                        kept += 1;
                    }
                }
            }
        }
        assert!(roots > 20 && kept > 20, "{roots} {kept}");
    }
}
