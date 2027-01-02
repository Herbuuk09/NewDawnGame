use super::*;

// ======================= CULLING =======================
// Backface culling (chunk duzeyinde): kameraya arkasini donmus yuzleri cizme.
// dir: 0=ust 1=alt 2=+x 3=-x 4=+z 5=-z
// Sinir chunk'in dis yuzudur: basamak, dal ve merdivenin yuzleri blok izgarasinda
// degil blogun icinde durur, kenardaki blogun icinden de gorunurler
pub fn chunk_face_hidden(dir: u8, cx: i32, cz: i32, max_y: i32, eye: Vec3) -> bool {
    let min_x = cx as f32 * 16.0;
    let min_z = cz as f32 * 16.0;
    match dir {
        0 => eye.y < -0.5,
        1 => eye.y > max_y as f32 + 0.5,
        2 => eye.x < min_x - 0.5,
        3 => eye.x > min_x + 15.5,
        4 => eye.z < min_z - 0.5,
        5 => eye.z > min_z + 15.5,
        _ => false,
    }
}

/// Bir dikdortgenin (x0..x1, z0..z1) goze en yakin ve en uzak yatay uzakligi
fn rect_distances(ex: f32, ez: f32, x0: f32, x1: f32, z0: f32, z1: f32) -> (f32, f32) {
    let ddx = (x0 - ex).max(0.0).max(ex - x1);
    let ddz = (z0 - ez).max(0.0).max(ez - z1);
    let far_x = (ex - x0).abs().max((ex - x1).abs());
    let far_z = (ez - z0).abs().max((ez - z1).abs());
    ((ddx * ddx + ddz * ddz).sqrt(), (far_x * far_x + far_z * far_z).sqrt())
}

/// Dikdortgenin gozden gorunen aci araligi, "bin" biriminde (lo < hi)
fn rect_span(ex: f32, ez: f32, x0: f32, x1: f32, z0: f32, z1: f32, bins: f32) -> (f32, f32) {
    let center = ((z0 + z1) * 0.5 - ez).atan2((x0 + x1) * 0.5 - ex);
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for (px, pz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
        let mut a = (pz - ez).atan2(px - ex) - center;
        if a > std::f32::consts::PI {
            a -= std::f32::consts::TAU;
        } else if a < -std::f32::consts::PI {
            a += std::f32::consts::TAU;
        }
        lo = lo.min(a);
        hi = hi.max(a);
    }
    let scale = bins / std::f32::consts::TAU;
    ((center + lo) * scale, (center + hi) * scale)
}

/// Bir karenin (chunk ya da uzak bolge parcasi) yukseklikleri
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileBounds {
    /// Karenin her yerinde bu yukseklige kadar dolu (UNKNOWN: engel sayilmaz)
    pub low: i16,
    /// Cizilen en yuksek nokta
    pub high: i16,
}

const UNKNOWN: i16 = i16::MIN;
const EMPTY: TileBounds = TileBounds { low: UNKNOWN, high: UNKNOWN };

/// Bir uzak bolgenin kenari kac kareye bolunur
pub const REGION_TILES: usize = 8;
/// Kare kenari (blok): chunk ve kucuk bolge / buyuk bolge
const TILE_BLOCKS: [i32; 2] = [16, REGION * BIG_REGION * 16 / REGION_TILES as i32];

/// Uzak bolgenin kareleri: `tops` cizilen ust yuzeyler (`size` x `size` hucre),
/// `vertices` agaclarin tepeleri icin (bolge kosesine gore x, y, z).
/// Su saydam oldugu icin engel sayilmaz.
pub(super) fn region_tiles(tops: &[Option<(i32, u8)>], size: usize, blocks: f32, vertices: impl Iterator<Item = [f32; 3]>) -> Vec<TileBounds> {
    let cells = size / REGION_TILES;
    let mut tiles = vec![TileBounds { low: i16::MAX, high: 0 }; REGION_TILES * REGION_TILES];
    for (i, top) in tops.iter().enumerate() {
        let t = &mut tiles[(i / size / cells) * REGION_TILES + (i % size) / cells];
        t.low = match top {
            Some((y, b)) if *b != WATER => t.low.min(*y as i16),
            _ => UNKNOWN,
        };
        t.high = t.high.max(top.map_or(0, |(y, _)| y as i16 + 1));
    }
    let at = |v: f32| ((v / blocks * REGION_TILES as f32) as usize).min(REGION_TILES - 1);
    for [x, y, z] in vertices {
        let t = &mut tiles[at(z) * REGION_TILES + at(x)];
        t.high = t.high.max(y.ceil() as i16);
    }
    tiles
}

/// Bolgenin ayri cizilebilen en kucuk parcasi (indeks)
const MIN_RANGE: u32 = 600;

/// Karenin Z egrisindeki sirasi: yan yana kareler tamponda da yakin durur,
/// gorunen parca az cizim cagrisina sigar
fn z_order(tile: u32) -> u32 {
    let n = REGION_TILES as u32;
    let (x, z) = (tile % n, tile / n);
    (0..3).map(|b| (x >> b & 1) << (2 * b) | (z >> b & 1) << (2 * b + 1)).sum()
}

/// Dortgenleri karelerine gore siralar: once tek karede kalanlar, sonra
/// birkac kareye uzananlar (ilk karesiyle; hepsinin bitleri birlesir). Boylece
/// bolgenin yalnizca gorunen kareleri cizilir.
pub(super) fn sort_by_tile(g: &mut PackedGeometry, corner: (i32, i32), blocks: f32) {
    let split = g.water.map_or(g.vertices.len(), |w| (w.start / 6 * 4) as usize);
    let n = REGION_TILES as i32;
    let at = |v: f32| ((v / blocks * n as f32).floor() as i32).clamp(0, n - 1);
    let mut quads: Vec<(bool, bool, u32, u64, &[ChunkVertex])> = Vec::with_capacity(g.vertices.len() / 4);
    for (i, q) in g.vertices.chunks_exact(4).enumerate() {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in q.iter().map(|v| v.decode_pos(g.origin)) {
            for (k, v) in [p[0] - corner.0 as f32 + 0.5, p[2] - corner.1 as f32 + 0.5].into_iter().enumerate() {
                (lo[k], hi[k]) = (lo[k].min(v), hi[k].max(v));
            }
        }
        // Tam sinirda biten dortgen komsu kareye sayilmaz
        let end = |k: usize| at(hi[k] - 0.01).max(at(lo[k]));
        let (x0, z0) = (at(lo[0]), at(lo[1]));
        let mut tiles = 0u64;
        for (x, z) in (z0..=end(1)).flat_map(|z| (x0..=end(0)).map(move |x| (x, z))) {
            tiles |= 1 << (z * n + x);
        }
        quads.push((i * 4 >= split, tiles.count_ones() > 1, z_order(tiles.trailing_zeros()), tiles, q));
    }
    quads.sort_by_key(|q| (q.0, q.1, q.2));
    let mut vertices = Vec::with_capacity(g.vertices.len());
    let mut ranges: Vec<TileRange> = Vec::new();
    let mut last = None;
    for (water, wide, first, tiles, q) in quads {
        // Kucuk parcalar komsusuyla birlesir: her karede gezilen liste kisa kalir
        let key = Some((wide, first));
        if ranges.last().is_none_or(|r| r.water != water || r.count >= MIN_RANGE && last != key) {
            ranges.push(TileRange { tiles: 0, start: (vertices.len() / 4 * 6) as u32, count: 0, water });
        }
        last = key;
        if let Some(r) = ranges.last_mut() {
            r.tiles |= tiles;
            r.count += 6;
        }
        vertices.extend_from_slice(q);
    }
    g.vertices = vertices;
    g.tiles = ranges;
}

/// Esit kareli yukseklik izgarasi
struct Grid {
    tile: i32,
    origin: (i32, i32),
    size: (i32, i32),
    cells: Vec<TileBounds>,
}

impl Grid {
    fn new(tile: i32, lo: (i32, i32), hi: (i32, i32)) -> Grid {
        let size = ((hi.0 - lo.0).max(0), (hi.1 - lo.1).max(0));
        Grid { tile, origin: lo, size, cells: vec![EMPTY; (size.0 * size.1) as usize] }
    }

    fn index(&self, x: i32, z: i32) -> usize {
        ((z - self.origin.1) * self.size.0 + x - self.origin.0) as usize
    }

    /// Ayni yerde iki mesh de cizilebilir (bolge devralirken): ikisi de engeldir
    fn merge(&mut self, x: i32, z: i32, b: TileBounds) {
        let i = self.index(x, z);
        let c = &mut self.cells[i];
        *c = TileBounds { low: c.low.max(b.low), high: c.high.max(b.high) };
    }

    /// (x, z) karesinden baslayan `n` x `n` karenin dunyadaki yeri: x0, x1, z0, z1
    fn rect(&self, x: i32, z: i32, n: i32) -> [f32; 4] {
        let t = self.tile;
        [(x * t) as f32 - 0.5, ((x + n) * t) as f32 - 0.5, (z * t) as f32 - 0.5, ((z + n) * t) as f32 - 0.5]
    }
}

/// Tepelerin arkasinda kaldigi icin cizilmeyenler
#[derive(Default)]
pub struct Hidden {
    pub chunks: FastSet<(i32, i32)>,
    /// Bolgenin gizli kareleri (bit bit, REGION_TILES x REGION_TILES)
    pub regions: FastMap<RegionKey, u64>,
}

/// Goze yakin arazi sutun sutun: isinlar bunun uzerinde yurutulur. Kareler
/// (16 blok) en alcak sutunu kadar engeldir; bir sirtin hemen dibinde duran
/// oyuncuda o sirt kaybolurdu.
struct Columns {
    /// Kose sutunun yeri ve kenar (sutun)
    corner: (i32, i32),
    size: i32,
    heights: Vec<i16>,
}

/// Isinlar bu kadar chunk (yaricap) gider
const RAY_CHUNKS: i32 = 6;
/// Isin sonuclari bu aralikla (blok) saklanir: kare yalnizca onundeki yerle gizlenir
const RAY_STEP: f32 = 16.0;
const RAY_STEPS: usize = (RAY_CHUNKS * 16) as usize / RAY_STEP as usize;
/// Bir seferde en cok bu kadar chunk'in sutunlari okunur (ana is parcacigi)
const READ_PER_CALL: usize = 24;

/// Chunk'larin sutun yukseklikleri (0'dan itibaren kesintisiz kati), surumleriyle
#[derive(Default)]
pub struct ColumnCache(FastMap<(i32, i32), (u32, std::sync::Arc<Vec<i16>>)>);

impl ColumnCache {
    fn refresh(&mut self, world: &World, center: (i32, i32)) {
        let near = |k: &(i32, i32)| (k.0 - center.0).abs().max((k.1 - center.1).abs()) <= RAY_CHUNKS;
        let drawn = |k: &(i32, i32)| world.chunks.get(k).filter(|c| c.is_full() && c.mesh_lod == 0);
        self.0.retain(|k, v| near(k) && drawn(k).is_some_and(|c| c.version == v.0));
        let mut left = READ_PER_CALL;
        let ring = |r: i32| (-r..=r).flat_map(move |z| (-r..=r).map(move |x| (x, z))).filter(move |(x, z)| x.abs().max(z.abs()) == r);
        for (dx, dz) in (0..=RAY_CHUNKS).flat_map(ring) {
            let k = (center.0 + dx, center.1 + dz);
            if left == 0 {
                break;
            }
            if let Some(c) = drawn(&k).filter(|_| !self.0.contains_key(&k)) {
                left -= 1;
                let height = |i: i32| (0..chunk_height(&c.blocks)).take_while(|&y| is_solid(c.blocks[idx(i % 16, y, i / 16)])).last().map_or(UNKNOWN, |y| y as i16);
                self.0.insert(k, (c.version, std::sync::Arc::new((0..256).map(height).collect())));
            }
        }
    }
}

impl Columns {
    fn new(near: &[((i32, i32), std::sync::Arc<Vec<i16>>)], center: (i32, i32)) -> Columns {
        let size = (RAY_CHUNKS * 2 + 1) * 16;
        let corner = ((center.0 - RAY_CHUNKS) * 16, (center.1 - RAY_CHUNKS) * 16);
        let mut heights = vec![UNKNOWN; (size * size) as usize];
        for ((cx, cz), h) in near {
            for z in 0..16 {
                let at = ((cz * 16 - corner.1 + z) * size + cx * 16 - corner.0) as usize;
                let row = z as usize * 16;
                heights[at..at + 16].copy_from_slice(&h[row..row + 16]);
            }
        }
        Columns { corner, size, heights }
    }

    /// Her sutun, `n` blok cevresinin en alcagi olur: goz o kadar yana
    /// oynasa da isin yine engele carpar
    fn shrink(&mut self, n: i32) {
        let size = self.size as usize;
        for stride in [1, size] {
            for _ in 0..n {
                let old = self.heights.clone();
                for i in stride..old.len() - stride {
                    self.heights[i] = old[i - stride].min(old[i]).min(old[i + stride]);
                }
            }
        }
    }

    /// Gozden `angle` yonune isin: her RAY_STEP sonunda, altindaki her seyin
    /// kesin olarak araziye carptigi egim
    fn ray(&self, eye: Vec3, slack: f32, angle: f32) -> [f32; RAY_STEPS] {
        let mut out = [f32::NEG_INFINITY; RAY_STEPS];
        let (dz, dx) = angle.sin_cos();
        // Sutunlar tam sayida ortali
        let (px, pz) = (eye.x + 0.5 - self.corner.0 as f32, eye.z + 0.5 - self.corner.1 as f32);
        let (mut x, mut z) = (px.floor() as i32, pz.floor() as i32);
        let (sx, sz) = (if dx < 0.0 { -1 } else { 1 }, if dz < 0.0 { -1 } else { 1 });
        let (tx, tz) = (1.0 / dx.abs().max(1e-6), 1.0 / dz.abs().max(1e-6));
        let edge = |p: f32, s: i32| if s > 0 { p.floor() + 1.0 - p } else { p - p.floor() };
        let (mut nx, mut nz) = (edge(px, sx) * tx, edge(pz, sz) * tz);
        let (mut from, mut best) = (0.0f32, f32::NEG_INFINITY);
        let mut step = 0;
        while step < RAY_STEPS {
            let to = nx.min(nz);
            // Bu adimin sonunu gecen sutun bir sonraki adima sayilir
            while step < RAY_STEPS && to > (step + 1) as f32 * RAY_STEP {
                out[step] = best;
                step += 1;
            }
            if x < 0 || z < 0 || x >= self.size || z >= self.size {
                out[step.min(RAY_STEPS - 1)..].fill(best);
                break;
            }
            let top = self.heights[(z * self.size + x) as usize];
            if top != UNKNOWN && from > slack {
                let rise = top as f32 + 0.5 - eye.y - slack;
                best = best.max(rise / if rise >= 0.0 { from + slack } else { to - slack });
            }
            from = to;
            if nx < nz {
                (x, nx) = (x + sx, nx + tx);
            } else {
                (z, nz) = (z + sz, nz + tz);
            }
        }
        out
    }
}

/// Hesap icin dunyadan alinan yukseklikler: hesap arka planda yapilabilsin
pub struct HorizonMap {
    grids: [Grid; 2],
    center: (i32, i32),
    near: Vec<((i32, i32), std::sync::Arc<Vec<i16>>)>,
    chunks: Vec<(i32, i32)>,
    regions: Vec<RegionKey>,
}

/// Bolgenin karelerinin izgaradaki ilk karesi
fn region_corner(rk: RegionKey) -> (i32, i32) {
    (rk.0 * REGION_TILES as i32, rk.1 * REGION_TILES as i32)
}

impl HorizonMap {
    /// Su an cizilebilen chunk ve bolgeler
    pub fn new(world: &World, pcx: i32, pcz: i32, radius: i32, columns: &mut ColumnCache) -> HorizonMap {
        columns.refresh(world, (pcx, pcz));
        let near = |&(cx, cz): &(i32, i32)| chunk_d2(cx - pcx, cz - pcz) <= radius * radius;
        // Isinlanmadan hemen sonra eski yerin bolgeleri daha silinmemis olabilir:
        // ikisini birden iceren izgara bellege sigmaz
        let in_reach = |rk: RegionKey| region_near_d2(rk, pcx, pcz) <= (radius + region_span(rk)).pow(2);
        let chunks: Vec<_> = world.chunks.iter().filter(|(k, c)| c.has_mesh() && near(k) && !world.region_covers(k.0, k.1)).map(|(k, _)| *k).collect();
        let regions: Vec<_> = world.regions.iter().filter(|(k, r)| in_reach(**k) && r.mesh.is_some() && r.tiles.len() == REGION_TILES * REGION_TILES && !world.region_replaced(**k)).map(|(k, _)| *k).collect();
        let grids = [0u8, 1].map(|level| {
            let n = REGION_TILES as i32;
            let corners = regions.iter().filter(|r| r.2 == level).map(|r| (region_corner(*r), n));
            let singles = chunks.iter().filter(|_| level == 0).map(|c| (*c, 1));
            let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
            for ((x, z), n) in corners.chain(singles) {
                lo = (lo.0.min(x), lo.1.min(z));
                hi = (hi.0.max(x + n), hi.1.max(z + n));
            }
            if lo.0 > hi.0 {
                (lo, hi) = ((0, 0), (0, 0));
            }
            Grid::new(TILE_BLOCKS[level as usize], lo, hi)
        });
        let mut map = HorizonMap { grids, center: (pcx, pcz), near: columns.0.iter().map(|(k, v)| (*k, v.1.clone())).collect(), chunks, regions };
        for &(cx, cz) in &map.chunks {
            let c = &world.chunks[&(cx, cz)];
            let low = if c.min_solid >= 0 { c.min_solid as i16 } else { UNKNOWN };
            map.grids[0].merge(cx, cz, TileBounds { low, high: c.max_y as i16 + 1 });
        }
        for rk in &map.regions {
            let (x, z) = region_corner(*rk);
            for (i, t) in world.regions[rk].tiles.iter().enumerate() {
                let (dx, dz) = ((i % REGION_TILES) as i32, (i / REGION_TILES) as i32);
                map.grids[rk.2 as usize].merge(x + dx, z + dz, *t);
            }
        }
        map
    }

    /// Ufuk (horizon) tabanli occlusion culling: gozden her yone bir isin.
    ///
    /// Kareler goze yakinliga gore islenir. Her yon dilimi icin "bu egimin
    /// altindaki her sey kesin olarak dolu araziye carpar" degeri tutulur. Bir
    /// karenin EN YUKSEK noktasi, kapladigi tum dilimlerdeki ufkun altindaysa
    /// gizlidir; bolge, butun kareleri gizliyse gizlidir. Engel olarak sadece her
    /// sutunu kesin dolu olan yukseklik ve tamamen kapsanan dilimler kullanilir:
    /// gorunur bir yer yanlislikla gizlenmez. Agaclar engel sayilmaz (yapraklarin
    /// arasi gorunur).
    ///
    /// Yakin arazide ayrica her dilimin iki kenarina birer isin yurutulur
    /// (bkz. `Columns`): oyuncunun onundeki tek sirt da engeldir.
    ///
    /// Sonuc, goz `slack` bloktan az oynadigi surece gecerlidir.
    pub fn hidden(&self, eye: Vec3, slack: f32) -> Hidden {
        const BINS: i64 = 4096;
        let bins_f = BINS as f32;
        let bin = |b: i64| b.rem_euclid(BINS) as usize;
        // Yukaridan bakan daha cok yer gorur: goz pay kadar yuksek sayilir
        let ey = eye.y + slack;
        // (uzaklik, izgara, x, z, kenar) ve egim
        let mut occluders: Vec<(f32, [f32; 4], f32)> = Vec::new();
        let mut tiles: Vec<(f32, usize, usize, [f32; 4], f32)> = Vec::new();
        for (gi, g) in self.grids.iter().enumerate() {
            for z in g.origin.1..g.origin.1 + g.size.1 {
                for x in g.origin.0..g.origin.0 + g.size.0 {
                    let i = g.index(x, z);
                    let b = g.cells[i];
                    if b.high == UNKNOWN {
                        continue;
                    }
                    // LOD agac taclari kare sinirindan ~2 blok tasabilir
                    let [x0, x1, z0, z1] = g.rect(x, z, 1);
                    let vis = [x0 - 2.5, x1 + 2.5, z0 - 2.5, z1 + 2.5];
                    let (near, far) = rect_distances(eye.x, eye.z, vis[0], vis[1], vis[2], vis[3]);
                    let rise = b.high as f32 + 0.5 - ey;
                    let slope = rise / if rise >= 0.0 { (near - slack).max(0.001) } else { far + slack };
                    tiles.push((near, gi, i, vis, slope));
                    // Tek kare ve komsulariyla 2 x 2: iki karenin birlesme
                    // cizgisine denk gelen dilimler de kapansin
                    let mut low = b.low;
                    for n in 1..=2 {
                        if n == 2 {
                            if x + 1 >= g.origin.0 + g.size.0 || z + 1 >= g.origin.1 + g.size.1 {
                                break;
                            }
                            low = low.min(g.cells[i + 1].low).min(g.cells[i + g.size.0 as usize].low).min(g.cells[i + g.size.0 as usize + 1].low);
                        }
                        if low == UNKNOWN {
                            break;
                        }
                        let rect = g.rect(x, z, n);
                        let (near, far) = rect_distances(eye.x, eye.z, rect[0], rect[1], rect[2], rect[3]);
                        if near > slack + 1.0 {
                            let rise = low as f32 + 0.5 - ey;
                            occluders.push((far, rect, rise / if rise >= 0.0 { far + slack } else { near - slack }));
                        }
                    }
                }
            }
        }
        occluders.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        tiles.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

        let mut horizon = vec![f32::NEG_INFINITY; BINS as usize];
        // Dilimin iki kenarindaki isinlardan alcak olani dilimin ufkudur
        let rays: Vec<_> = if slack <= RAY_SLACK {
            let mut columns = Columns::new(&self.near, self.center);
            columns.shrink(slack.ceil() as i32);
            (0..BINS).map(|b| columns.ray(eye, slack, b as f32 * std::f32::consts::TAU / bins_f)).collect()
        } else {
            Vec::new()
        };
        let mut passed = 0;
        // Ufkun en alcak yeri: bunun altindaki engelin hicbir etkisi olmaz
        let mut floor = f32::NEG_INFINITY;
        let mut next = 0;
        let mut hidden = [vec![false; self.grids[0].cells.len()], vec![false; self.grids[1].cells.len()]];
        for (near, gi, i, vis, top) in tiles {
            while passed < RAY_STEPS && !rays.is_empty() && (passed + 1) as f32 * RAY_STEP <= near {
                for (b, slot) in horizon.iter_mut().enumerate() {
                    *slot = slot.max(rays[b][passed].min(rays[(b + 1) % rays.len()][passed]) - 1e-3);
                }
                passed += 1;
            }
            // Sadece bu kareden KESIN daha yakin olan engelleri ufka ekle
            while next < occluders.len() && occluders[next].0 <= near {
                let (_, r, slope) = occluders[next];
                next += 1;
                if next % 512 == 0 {
                    floor = horizon.iter().copied().fold(f32::INFINITY, f32::min);
                }
                if slope <= floor {
                    continue;
                }
                let (lo, hi) = rect_span(eye.x, eye.z, r[0], r[1], r[2], r[3], bins_f);
                for b in lo.ceil() as i64..hi.floor() as i64 {
                    let slot = &mut horizon[bin(b)];
                    *slot = slot.max(slope);
                }
            }
            if near > 24.0 {
                let (lo, hi) = rect_span(eye.x, eye.z, vis[0], vis[1], vis[2], vis[3], bins_f);
                hidden[gi][i] = top < floor || (lo.floor() as i64..=hi.floor() as i64).all(|b| horizon[bin(b)] > top + 1e-4);
            }
        }
        let is_hidden = |g: usize, x: i32, z: i32| hidden[g][self.grids[g].index(x, z)];
        let tiles = |rk: &RegionKey| {
            let ((x, z), n) = (region_corner(*rk), REGION_TILES as i32);
            (0..n * n).filter(|i| is_hidden(rk.2 as usize, x + i % n, z + i / n)).fold(0u64, |m, i| m | 1 << i)
        };
        Hidden {
            chunks: self.chunks.iter().filter(|c| is_hidden(0, c.0, c.1)).copied().collect(),
            regions: self.regions.iter().map(|rk| (*rk, tiles(rk))).filter(|(_, t)| *t != 0).collect(),
        }
    }
}

/// Goz bundan cok oynayacaksa (hizli ucus) isin yurutulmez
const RAY_SLACK: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// Basamagin -X yuzu blogun ortasinda (x = 15) durur: goz kenardaki blogun
    /// icindeyken de gorunur
    #[test]
    fn faces_inside_the_border_blocks_stay_visible() {
        for (dir, eye) in [(3, vec3(14.9, 20.0, 8.0)), (2, vec3(0.1, 20.0, 8.0)), (5, vec3(8.0, 20.0, 14.9)), (4, vec3(8.0, 20.0, 0.1))] {
            assert!(!chunk_face_hidden(dir, 0, 0, 40, eye), "{dir}");
        }
        assert!(chunk_face_hidden(3, 0, 0, 40, vec3(16.0, 20.0, 8.0)));
        assert!(chunk_face_hidden(2, 0, 0, 40, vec3(-1.0, 20.0, 8.0)));
    }

    #[test]
    fn occlusion_never_hides_flat_open_terrain() {
        let mut world = World::new(1);
        for cz in -6..=6 {
            for cx in -6..=6 {
                let mut c = Chunk::new_far();
                c.max_y = 20;
                c.min_solid = 20;
                c.mesh_lod = 1;
                world.chunks.insert((cx, cz), c);
            }
        }
        let hidden = HorizonMap::new(&world, 0, 0, 6, &mut Default::default()).hidden(vec3(8.0, 22.6, 8.0), 2.0).chunks;
        assert!(hidden.is_empty());
    }

    #[test]
    fn occlusion_hides_behind_wall() {
        let mut world = World::new(1);
        for cz in -8..=8 {
            for cx in 0..=8 {
                let mut c = Chunk::new_far();
                // x=2 chunk'lari dev bir duvar, arkasi alcak
                let h = if cx == 2 { 60 } else { 5 };
                c.max_y = h;
                c.min_solid = h;
                c.mesh_lod = 1;
                world.chunks.insert((cx, cz), c);
            }
        }
        let hidden = HorizonMap::new(&world, 0, 0, 8, &mut Default::default()).hidden(vec3(8.0, 7.0, 8.0), 2.0).chunks;
        assert!(hidden.contains(&(6, 0)));
        assert!(!hidden.contains(&(2, 0)));
    }

    /// Gercek arazide: gizli denen hicbir karenin tepesi gozden gorunmez
    /// (goz pay icinde oynasa da). Isin, sutun sutun arazide yurutulur.
    #[test]
    fn hidden_tiles_are_really_behind_terrain() {
        let terrain: Terrain = 7.into();
        let r = 14;
        let mut world = World::new(7);
        let mut height = FastMap::default();
        let mut columns: FastMap<(i32, i32), _> = FastMap::default();
        for cz in -r..=r {
            for cx in -r..=r {
                let mut c = Chunk::new_far();
                let mut lo = CH;
                let mut tops = vec![0i16; 256];
                let mut hi = 0;
                for i in 0..256 {
                    let (x, z) = (cx * 16 + i % 16, cz * 16 + i / 16);
                    let h = terrain_height(x, z, terrain);
                    height.insert((x, z), h);
                    tops[i as usize] = h as i16;
                    (lo, hi) = (lo.min(h), hi.max(h));
                }
                (c.max_y, c.min_solid, c.mesh_lod) = (hi, lo, 1);
                world.chunks.insert((cx, cz), c);
                columns.insert((cx, cz), std::sync::Arc::new(tops));
            }
        }
        let (mut coarse, mut fine) = (0, 0);
        for (ex, ez, up, slack) in [(8, 8, 2.1, 1.5), (-40, 30, 2.1, 0.3), (60, -50, 2.1, 0.8), (8, 8, 30.0, 0.3), (60, -50, 170.0, 2.0), (-90, 70, 1.6, 0.3)] {
            let eye = vec3(ex as f32, height[&(ex, ez)] as f32 + up, ez as f32);
            let mut map = HorizonMap::new(&world, 0, 0, r, &mut Default::default());
            coarse += map.hidden(eye, slack).chunks.len();
            map.center = (ex.div_euclid(16), ez.div_euclid(16));
            let near = |k: &(i32, i32)| (k.0 - map.center.0).abs().max((k.1 - map.center.1).abs()) <= RAY_CHUNKS;
            map.near = columns.iter().filter(|(k, _)| near(k)).map(|(k, h)| (*k, h.clone())).collect();
            let hidden = map.hidden(eye, slack).chunks;
            fine += hidden.len();
            for &(cx, cz) in &hidden {
                for i in (0..256).step_by(5) {
                    let (x, z) = (cx * 16 + i % 16, cz * 16 + i / 16);
                    let to = vec3(x as f32, height[&(x, z)] as f32 + 0.5, z as f32);
                    for from in [eye, eye + Vec3::Y * (slack * 0.9), eye + vec3(0.6, 0.0, -0.6) * slack] {
                        let steps = (from.distance(to) * 4.0) as i32;
                        let blocked = (1..steps - 4).any(|s| {
                            let p = from.lerp(to, s as f32 / steps as f32);
                            p.y < height[&(p.x.round() as i32, p.z.round() as i32)] as f32 + 0.5
                        });
                        assert!(blocked, "gorunen sutun gizlendi: {x} {z}, goz {from}");
                    }
                }
            }
        }
        assert!(coarse > 0 && fine > coarse, "isinlar daha cok yer gizlemeli: {coarse} -> {fine}");
    }

    /// 29 milyonuncu bloga isinlaninca eski yerin arazisi daha silinmemis olur
    #[test]
    fn terrain_left_behind_by_a_teleport_is_skipped() {
        let mut world = World::new(1);
        let far = 29_000_000 / 16;
        for (cx, cz) in [(0, 0), (far, far), (far + 1, far)] {
            let mut c = Chunk::new_far();
            (c.max_y, c.min_solid, c.mesh_lod) = (20, 20, 1);
            world.chunks.insert((cx, cz), c);
        }
        let map = HorizonMap::new(&world, far, far, 12, &mut Default::default());
        assert_eq!((map.chunks.len(), map.grids[0].size), (2, (2, 1)));
        for rk in [region_of(0, 0), big_region_of(-40, 7)] {
            assert_eq!(region_near_d2(rk, far, far), i32::MAX);
        }
    }

    #[test]
    fn region_tiles_keep_the_lowest_ground_and_the_highest_tree() {
        // 16 x 16 hucre: kare basina 2 x 2
        let mut tops = vec![Some((40, GRASS)); 256];
        tops[1] = Some((30, GRASS));
        tops[2] = Some((SEA, WATER));
        let t = region_tiles(&tops, 16, 128.0, [[5.0, 55.0, 5.0]].into_iter());
        assert_eq!(t[0], TileBounds { low: 30, high: 55 });
        assert_eq!((t[1].low, t[1].high), (UNKNOWN, 41));
        assert_eq!(t[63], TileBounds { low: 40, high: 41 });
    }
}
