use super::*;
use super::mesh::{finish_builders, pack_geometry, shade_color, side_uv, water_mesh, MeshBuilder, MeshOutput};
use super::terrain::{sampled_height, surface_for_height, top_block_y};
use super::trees::tree_at;
use super::jobs::RegionJob;

/// Yuzey blogunun altindaki katman (gen_chunk_data ile ayni kural)
fn lod_sub_block(surface: u8) -> u8 {
    match surface {
        GRASS | DIRT | FARMLAND => DIRT,
        SAND => SAND,
        _ => STONE,
    }
}

/// (x, z) sutununu iceren LOD hucresinin `step` adimla cizildigi yukseklik.
/// Koordinat chunk disinda olabilir: komsu chunk'in ornekleme noktasi taklit edilir
/// (build_lod_mesh'teki `(x + step / 2).min(15)` ile ayni kural).
fn lod_cell_height(surface: &impl Fn(i32, i32, i32) -> (i32, u8), x: i32, z: i32, step: i32) -> i32 {
    let sample = |c: i32| {
        let base = c.div_euclid(16) * 16;
        let start = c.rem_euclid(16) / step * step;
        base + (start + step / 2).min(15)
    };
    surface(sample(x), sample(z), step).0
}

/// LOD duvar parcasi. Koordinatlar 2 kati tam sayi (blok kenarlari .5'te):
/// birlestirirken kayan nokta karsilastirmasi yok.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct WallSeg {
    face: u8,
    /// Duvar duzleminin koordinati (x ya da z)
    plane: i32,
    material: u8,
    /// Ust yuz dokusuyla cizilir (en kaba LOD'da cimen / kar yamaclar: 16'lik
    /// hucrelerin yuksek duvarlari uzaktan toprak rengi lekeler gibi gorunmesin)
    top_tex: bool,
    /// Ust kenar ve alt kenar
    b1: i32,
    b0: i32,
    /// Hucrenin ust yuzeyi (doku hizasi icin)
    top: i32,
    /// Duvar boyunca baslangic / bitis (z ya da x)
    a0: i32,
    a1: i32,
}

/// Birlestirilmis bir duvarin en fazla uzunlugu (yarim blok biriminde = 64 blok)
const MAX_WALL_HALF: i32 = 128;

/// Ayni duzlemdeki, ayni yukseklik ve malzemedeki bitisik duvar parcalarini
/// birlestirip cizer.
fn emit_walls(mut walls: Vec<WallSeg>, builders: &mut FastMap<(u8, u8), MeshBuilder>) {
    walls.sort_unstable();
    let mut i = 0;
    while i < walls.len() {
        let mut seg = walls[i];
        i += 1;
        while i < walls.len() {
            let next = walls[i];
            let same = (next.face, next.plane, next.material, next.top_tex, next.b1, next.b0, next.top)
                == (seg.face, seg.plane, seg.material, seg.top_tex, seg.b1, seg.b0, seg.top);
            // UV bir bayta paketlenir: emit_tops gibi en fazla 64 blok (128 yarim birim)
            if !same || next.a0 != seg.a1 || next.a1 - seg.a0 > MAX_WALL_HALF {
                break;
            }
            seg.a1 = next.a1;
            i += 1;
        }
        // Tek parca zaten uzunsa birlestirme onu kisaltamaz: girdi 64 blogu asmamali
        debug_assert!(seg.a1 - seg.a0 <= MAX_WALL_HALF, "LOD duvari 64 bloktan uzun");
        // Dikeyde de UV bir bayt: 64 bloktan uzun duvar (512'lik dunyada yuksek
        // yapi) ustten asagi 64'luk parcalara bolunur
        let mut hi = seg.b1;
        while hi > seg.b0 {
            let lo = (hi - MAX_WALL_HALF).max(seg.b0);
            emit_wall_piece(&seg, lo, hi, builders);
            hi = lo;
        }
    }
}

/// Duvarin [b0, b1] (yarim blok) dilimini tek dortgen olarak cizer
fn emit_wall_piece(seg: &WallSeg, b0: i32, b1: i32, builders: &mut FastMap<(u8, u8), MeshBuilder>) {
    let h = |v: i32| v as f32 * 0.5;
    let (p, b0, b1, a0, a1) = (h(seg.plane), h(b0), h(b1), h(seg.a0), h(seg.a1));
    let quad = match seg.face {
        2 => [[p, b0, a0], [p, b1, a0], [p, b1, a1], [p, b0, a1]],
        3 => [[p, b0, a1], [p, b1, a1], [p, b1, a0], [p, b0, a0]],
        4 => [[a1, b0, p], [a1, b1, p], [a0, b1, p], [a0, b0, p]],
        _ => [[a0, b0, p], [a0, b1, p], [a1, b1, p], [a1, b0, p]],
    };
    // Tam detay mesh'iyle ayni yon (bkz. mesh::side_uv): v hucrenin ust
    // yuzeyinden asagi dogru artar (doku blok sinirlariyla hizali, ustu yukarda),
    // u yuze bakana gore soldan saga. Alt parcalarda v tam sayi kadar kaydirilir
    // (doku blok basina tekrar ettigi icin gorunum ayni, deger baytta kalir).
    let top = h(seg.top);
    let shift = (top - b1).floor();
    let (v0, v1, len) = (top - b0 - shift, top - b1 - shift, a1 - a0);
    let tex_face = if seg.top_tex { 0 } else { seg.face };
    builders
        .entry((seg.material, tex_face))
        .or_insert_with(MeshBuilder::new)
        .quad_uv(quad, [[len, v0], [len, v1], [0.0, v1], [0.0, v0]], shade_color(seg.face as usize));
}

/// Bir chunk'in LOD parcalari, birlestirilmeden once. Chunk tek basina ya da
/// bolgenin diger chunk'lariyla birlikte birlestirilir (bkz. build_region).
struct LodParts {
    /// Agaclar (dogrudan dortgen)
    builders: FastMap<(u8, u8), MeshBuilder>,
    walls: Vec<WallSeg>,
    /// Hucrelerin ust yuzeyi (n x n, n = 16 / adim)
    tops: Vec<Option<(i32, u8)>>,
}

/// Dusuk detay (LOD 1..3) mesh. `blocks` verilirse (degistirilmis chunk) yuzey
/// ondan okunur, yoksa dogrudan seed'den hesaplanir (blok verisi gerekmez).
pub(super) fn build_lod_mesh(blocks: Option<&[u8]>, cx: i32, cz: i32, terrain: Terrain, step: usize, leaf_quality: usize) -> MeshOutput {
    let mut parts = lod_parts(blocks, cx, cz, terrain, step, leaf_quality, None);
    let mut water = MeshBuilder::new();
    emit_walls(parts.walls, &mut parts.builders);
    emit_tops(&mut parts.tops, 16 / step, (cx * 16, cz * 16), step, &mut parts.builders, &mut water);
    MeshOutput {
        light: Vec::new(),
        specials: Vec::new(),
        // LOD mesh'lerinde ayni anahtarda farkli yonde yuzler olabilir: yon culling'i yok.
        opaque: finish_builders(parts.builders, false),
        water: water_mesh(water),
    }
}

/// Ust yuzeyler: ayni (yukseklik, blok) dikdortgenleri tek dortgen (ova,
/// okyanus: onlarca hucre -> 1). `origin` izgaranin dunya bloku koordinati.
/// Doku blok basina tekrar ettigi icin bir dortgen en fazla 64 blok olur (UV
/// 1 bayta sigsin).
fn emit_tops(
    tops: &mut [Option<(i32, u8)>],
    n: usize,
    origin: (i32, i32),
    step: usize,
    builders: &mut FastMap<(u8, u8), MeshBuilder>,
    water: &mut MeshBuilder,
) {
    let max_cells = (64 / step).max(1);
    for zc in 0..n {
        let mut xc = 0;
        while xc < n {
            let Some(key) = tops[zc * n + xc] else {
                xc += 1;
                continue;
            };
            let mut w = 1;
            while w < max_cells && xc + w < n && tops[zc * n + xc + w] == Some(key) {
                w += 1;
            }
            let mut h = 1;
            'grow: while h < max_cells && zc + h < n {
                for k in xc..xc + w {
                    if tops[(zc + h) * n + k] != Some(key) {
                        break 'grow;
                    }
                }
                h += 1;
            }
            for zz in zc..zc + h {
                for k in xc..xc + w {
                    tops[zz * n + k] = None;
                }
            }
            let (top_y, block) = key;
            let x0 = (origin.0 + (xc * step) as i32) as f32 - 0.5;
            let z0 = (origin.1 + (zc * step) as i32) as f32 - 0.5;
            let (tw, td) = ((w * step) as f32, (h * step) as f32);
            let (x1, z1) = (x0 + tw, z0 + td);
            let quad_xz = |y: f32| [[x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]];
            let uv = [[0.0, 0.0], [0.0, td], [tw, td], [tw, 0.0]];
            if block == WATER {
                water.quad_uv(quad_xz(top_y as f32 + 0.4), uv, WHITE);
            } else {
                builders
                    .entry((block, 0))
                    .or_insert_with(MeshBuilder::new)
                    .quad_uv(quad_xz(top_y as f32 + 0.5), uv, shade_color(0));
            }
            xc += w;
        }
    }
}

/// Uzak agac: govde ve tepe birer kutu. `ground`: topragin ustu
fn lod_tree(builders: &mut FastMap<(u8, u8), MeshBuilder>, (x, ground, z): (f32, f32, f32), th: f32, tall: bool, crown: bool) {
    let mut lump = |block: u8, half: f32, y0: f32, y1: f32| {
        let (x0, x1, z0, z1) = (x - half, x + half, z - half, z + half);
        let top = [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]];
        let sides = [
            (2, [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]]),
            (3, [[x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [x0, y0, z0]]),
            (4, [[x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [x0, y0, z1]]),
            (5, [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]]),
        ];
        let (w, h) = ((half * 2.0) as usize, (y1 - y0).round() as usize);
        for (face, quad) in std::iter::once((0, top)).chain(sides) {
            let uv = side_uv(w, if face == 0 { w } else { h });
            builders.entry((block, face as u8)).or_insert_with(MeshBuilder::new).quad_uv(quad, uv, shade_color(face));
        }
    };
    lump(WOOD, 0.5, ground, ground + th);
    if crown {
        let (half, low, high) = if tall { (2.5, 1.5, 3.5) } else { (2.0, 1.0, 1.5) };
        lump(LEAVES, half, ground + th - low, ground + th + high);
    }
}

/// Bir chunk'in LOD hucreleri, duvar parcalari ve agaclari.
/// `region` verilirse (bolge mesh'i) ayni bolgedeki komsu chunk'larin ayni
/// adimla cizildigi bilinir: kenar duvarlari gereksiz yere derine inmez.
fn lod_parts(
    blocks: Option<&[u8]>,
    cx: i32,
    cz: i32,
    terrain: Terrain,
    step: usize,
    leaf_quality: usize,
    region: Option<RegionKey>,
) -> LodParts {
    // Taramaya chunk'in en yuksek dolu katmanindan basla (512'lik dunyada bos
    // ust katmanlari her sutunda tekrar tarama)
    let scan_top = blocks.map_or(0, top_block_y);
    let surface = |x: i32, z: i32, step: i32| -> (i32, u8) {
        if let Some(blocks) = blocks {
            if (0..16).contains(&x) && (0..16).contains(&z) {
                let mut top_y = scan_top;
                let skipped = |b: u8| matches!(b, AIR | WOOD | LEAVES | LADDER) || is_plant(b) || is_branch(b);
                while top_y > 0 && skipped(blocks[idx(x, top_y, z)]) {
                    top_y -= 1;
                }
                // Govdenin koku topraga iner: yuzey yine cimendir
                let ground = terrain_height(cx * 16 + x, cz * 16 + z, terrain);
                if top_y < ground && blocks.get(idx(x, ground, z)) == Some(&WOOD) {
                    return (ground, GRASS);
                }
                return (top_y, blocks[idx(x, top_y, z)]);
            }
        }
        surface_for_height(sampled_height(cx * 16 + x, cz * 16 + z, terrain, step))
    };

    let mut builders: FastMap<(u8, u8), MeshBuilder> = FastMap::default();
    // Ust yuzeyler izgaraya yazilir, birlestirme sonra (emit_tops)
    let n = 16 / step;
    let mut tops: Vec<Option<(i32, u8)>> = vec![None; n * n];
    let mut walls: Vec<WallSeg> = Vec::new();
    for z in (0..16).step_by(step) {
        for x in (0..16).step_by(step) {
            let sx = (x + step / 2).min(15) as i32;
            let sz = (z + step / 2).min(15) as i32;
            let (top_y, block) = surface(sx, sz, step as i32);
            if block == AIR {
                continue;
            }
            tops[(z / step) * n + x / step] = Some((top_y, block));
            if block != WATER {
                // Dikey duvarlar: komsu ne kadar alcakta CIZILIYORSA oraya kadar iner,
                // boylece yamaclarda ve chunk sinirlarinda arkadan gokyuzu gorunmez.
                let (xi, zi, si) = (x as i32, z as i32, step as i32);
                for face in [2usize, 3, 4, 5] {
                    // Komsu taraftaki kenar sutunlari (en fazla 16: en buyuk LOD adimi).
                    // Sabit dizi: hucre basina bellek ayirmasi yok.
                    let mut edge_buf = [(0i32, 0i32); 16];
                    for k in 0..si {
                        edge_buf[k as usize] = match face {
                            2 => (xi + si, zi + k),
                            3 => (xi - 1, zi + k),
                            4 => (xi + k, zi + si),
                            _ => (xi + k, zi - 1),
                        };
                    }
                    let edge = &edge_buf[..si as usize];
                    let inside = edge.iter().all(|(ex, ez)| (0..16).contains(ex) && (0..16).contains(ez));
                    // Komsu chunk ayni bolgede mi (ayni adimla cizilir)
                    let same_region = region.is_some_and(|rk| {
                        let (ex, ez) = edge[0];
                        region_contains(rk, cx + ex.div_euclid(16), cz + ez.div_euclid(16))
                    });
                    let neighbor_y = if inside || same_region {
                        // Ayni adim: komsu hucre tek bir ornekle cizilir
                        let (ex, ez) = edge[0];
                        lod_cell_height(&surface, ex, ez, si)
                    } else {
                        // Komsu chunk baska bir detay seviyesinde olabilir (tam detay
                        // ya da 2/4/8'lik adim): hepsinin en alcagina kadar in.
                        edge.iter()
                            .flat_map(|&(ex, ez)| {
                                LOD_STEPS
                                    .iter()
                                    .map(move |&s| (ex, ez, s as i32))
                            })
                            .map(|(ex, ez, s)| lod_cell_height(&surface, ex, ez, s))
                            .min()
                            .unwrap_or(top_y)
                    };
                    if neighbor_y >= top_y {
                        continue;
                    }
                    // Koordinatlar 2 kati (bkz. WallSeg). 1 blokluk etek: su yuzeyiyle
                    // duvar arasinda ince yarik kalmasin.
                    let top2 = 2 * top_y + 1;
                    let bottom2 = (2 * neighbor_y - 1).max(-1);
                    let sub = lod_sub_block(block);
                    // Yakindaki arazi gibi katmanli: 1 blok yuzey, 3 blok alt katman,
                    // alti tas. En uzak halkada (8'lik hucre, 1.500+ blok) bu seritler
                    // pikselden ince: tek katman. En kaba LOD'da (16'lik hucre) yamac
                    // yuzey blogunun ust dokusuyla.
                    let far_slope = step >= 16 && sub != block;
                    let layers: &[(i32, i32, u8)] = if far_slope {
                        &[(i32::MIN, top2, block)]
                    } else if step >= 8 {
                        &[(i32::MIN, top2, sub)]
                    } else {
                        &[(top2 - 2, top2, block), (top2 - 8, top2 - 2, sub), (i32::MIN, top2 - 8, STONE)]
                    };
                    let (cell_x0, cell_z0) = (2 * (cx * 16 + xi) - 1, 2 * (cz * 16 + zi) - 1);
                    let (plane, a0) = match face {
                        2 => (cell_x0 + 2 * si, cell_z0),
                        3 => (cell_x0, cell_z0),
                        4 => (cell_z0 + 2 * si, cell_x0),
                        _ => (cell_z0, cell_x0),
                    };
                    for &(lo, hi, material) in layers {
                        let (b0, b1) = (lo.max(bottom2), hi);
                        if b1 <= b0 {
                            continue;
                        }
                        walls.push(WallSeg {
                            face: face as u8,
                            plane,
                            material,
                            top_tex: far_slope,
                            b1,
                            b0,
                            top: top2,
                            a0,
                            a1: a0 + 2 * si,
                        });
                    }
                }
            }

            // Yakin halkada hucrenin butun agaclari, uzakta yalniz ortasindaki
            let spots = if step == 2 { 0..2 } else { step as i32 / 2..step as i32 / 2 + 1 };
            for (dx, dz) in spots.clone().flat_map(|dz| spots.clone().map(move |dx| (dx, dz))) {
                let (tx, tz) = (cx * 16 + x as i32 + dx, cz * 16 + z as i32 + dz);
                // Uzakta genisletilen nehrin icinde agac kalmasin
                if let Some((h, th)) = tree_at(tx, tz, terrain).filter(|_| block != WATER) {
                    lod_tree(&mut builders, (tx as f32, h as f32 + 0.5, tz as f32), th as f32, terrain.tall_trees, leaf_quality > 0);
                }
            }
        }
    }

    LodParts {
        builders,
        walls,
        tops,
    }
}

/// Bolgenin butun chunk'lari (64 ya da buyuk bolgede 1024) tek geometri olarak. Ust yuzeyler ve duvarlar bolge
/// genelinde birlestirilir: chunk sinirlari mesh'te iz birakmaz (bir okyanus
/// 16 blokluk karelere bolunmez).
pub(super) fn build_region(job: &RegionJob) -> (PackedGeometry, (i32, Vec<TileBounds>)) {
    let step = LOD_STEPS[(job.lod as usize).clamp(1, MAX_LOD as usize)];
    let n = 16 / step;
    let span = region_span(job.rk);
    let size = span as usize * n;
    let mut tops: Vec<Option<(i32, u8)>> = vec![None; size * size];
    let mut walls: Vec<WallSeg> = Vec::new();
    let mut builders: FastMap<(u8, u8), MeshBuilder> = FastMap::default();
    for (cx, cz) in region_chunks(job.rk) {
        let blocks = job
            .modified
            .iter()
            .find(|(k, _)| *k == (cx, cz))
            .and_then(|(_, rle)| rle_decode_chunk(rle));
        let parts = lod_parts(blocks.as_deref(), cx, cz, job.terrain, step, job.leaf_quality, Some(job.rk));
        let ox = (cx - job.rk.0 * span) as usize * n;
        let oz = (cz - job.rk.1 * span) as usize * n;
        for row in 0..n {
            let dst = (oz + row) * size + ox;
            tops[dst..dst + n].copy_from_slice(&parts.tops[row * n..row * n + n]);
        }
        walls.extend(parts.walls);
        for (key, b) in parts.builders {
            builders.entry(key).or_insert_with(MeshBuilder::new).append(b);
        }
    }
    // emit_tops tuketir: kareler icin bir kopyasi
    let surface = tops.clone();
    let mut water = MeshBuilder::new();
    emit_walls(walls, &mut builders);
    let origin = (job.rk.0 * span * 16, job.rk.1 * span * 16);
    emit_tops(&mut tops, size, origin, step, &mut builders, &mut water);
    let mut geometry = pack_geometry(MeshOutput {
        light: Vec::new(),
        specials: Vec::new(),
        opaque: finish_builders(builders, false),
        water: water_mesh(water),
    });
    sort_by_tile(&mut geometry, origin, (span * 16) as f32);
    let local = geometry.vertices.iter().map(|v| {
        let p = v.decode_pos(geometry.origin);
        [p[0] - origin.0 as f32, p[1], p[2] - origin.1 as f32]
    });
    let tiles = region_tiles(&surface, size, (span * 16) as f32, local);
    // Gorunurluk kutusu icin en yuksek nokta (mesh'in kendisinden, ucuz ve kesin)
    let max_y = geometry
        .vertices
        .iter()
        .map(|v| v.decode_pos(geometry.origin)[1])
        .fold(0.0f32, f32::max)
        .ceil() as i32;
    (geometry, (max_y, tiles))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::{chunk_bounds, procedural_bounds};

    #[test]
    fn lod_walls_merge_only_when_contiguous_and_equal() {
        let seg = |a0: i32, b0: i32| WallSeg { face: 2, plane: 9, material: STONE, top_tex: false, b1: 21, b0, top: 21, a0, a1: a0 + 4 };
        // Bitisik ve ayni: tek dortgen, u = toplam uzunluk (2 + 2 blok)
        let mut builders = FastMap::default();
        emit_walls(vec![seg(4, 1), seg(0, 1)], &mut builders);
        let v = builders.remove(&(STONE, 2)).unwrap().finish();
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].tex[0], 128 + 4);
        // Arada bosluk ya da farkli yukseklik: ayri kalir
        let mut builders = FastMap::default();
        emit_walls(vec![seg(0, 1), seg(8, 1), seg(4, 3)], &mut builders);
        assert_eq!(builders.remove(&(STONE, 2)).unwrap().finish().len(), 12);
    }

    #[test]
    fn lod_walls_merge_is_capped_at_64_blocks() {
        // 100 bitisik ayni parca (her biri 2 blok) = 200 blok: 64 + 64 + 64 + 8
        let walls: Vec<WallSeg> = (0..100)
            .map(|k| WallSeg { face: 2, plane: 9, material: STONE, top_tex: false, b1: 21, b0: 1, top: 21, a0: k * 4, a1: k * 4 + 4 })
            .collect();
        let mut builders = FastMap::default();
        emit_walls(walls, &mut builders);
        let v = builders.remove(&(STONE, 2)).unwrap().finish();
        assert_eq!(v.len(), 4 * 4);
        let mut total = 0;
        for quad in v.chunks(4) {
            let len = quad[0].tex[0] as i32 - 128;
            assert!(len > 0 && len <= 64, "duvar 64 bloktan uzun: {len}");
            total += len;
        }
        assert_eq!(total, 200);
    }

    #[test]
    fn region_geometry_and_distances() {
        assert_eq!(region_of(-1, 8), (-1, 1, 0));
        assert_eq!(big_region_of(-1, 40), (-1, 1, 1));
        assert_eq!(region_parent((-1, 5, 0)), (-1, 1, 1));
        assert_eq!(region_children((1, 0, 1)).count(), 16);
        assert!(region_children((1, -1, 1)).all(|k| region_parent(k) == (1, -1, 1)));
        assert_eq!(region_chunks((0, 0, 1)).count(), 1024);
        assert_eq!(region_chunks((1, -1, 0)).count(), 64);
        assert!(region_chunks((1, -1, 0)).all(|c| region_of(c.0, c.1) == (1, -1, 0)));
        assert!(region_chunks((1, -1, 1)).all(|c| big_region_of(c.0, c.1) == (1, -1, 1)));
        // Oyuncu bolgenin icindeyse en yakin uzaklik 0, yanindaysa 1
        assert_eq!(region_near_d2((0, 0, 0), 3, 3), 0);
        assert_eq!(region_near_d2((1, 0, 0), 7, 3), 1);
        assert_eq!(region_near_d2((1, 0, 1), 7, 3), 25 * 25);
        // 64 chunk tek geometride; degistirilmis chunk kayittan cizilir
        let mut blocks = gen_chunk_data(8, 0, 5.into()).blocks;
        // Dev bir direk (dunyanin tepesine kadar), en kaba LOD'un ornekledigi
        // sutunda (8'lik hucrenin ortasi)
        crate::world::terrain::grow_chunk(&mut blocks, CH - 1);
        for y in 0..CH {
            blocks[idx(4, y, 4)] = PLANKS;
        }
        let job = RegionJob {
            world_id: 0,
            terrain: 5.into(),
            rk: (1, 0, 0),
            version: 1,
            lod: 3,
            leaf_quality: 1,
            modified: vec![((8, 0), rle_encode(&blocks))],
        };
        let (geom, (max_y, _)) = build_region(&job);
        assert!(!geom.is_empty());
        assert_eq!(geom.opaque.len(), 1, "bolge tek opak aralik olmali");
        // Kareler butun dortgenleri birer kez kapsar, sirali ve bitisiktir
        let mut end = 0;
        for t in &geom.tiles {
            assert!(t.tiles != 0 && t.start == end);
            end += t.count;
            for v in &geom.vertices[(t.start / 6 * 4) as usize..(end / 6 * 4) as usize] {
                let p = v.decode_pos(geom.origin);
                let near = (0..64).filter(|i| t.tiles >> i & 1 == 1).any(|i| {
                    let (x, z) = (128.0 + (i % 8) as f32 * 16.0, (i / 8) as f32 * 16.0);
                    p[0] > x - 3.1 && p[0] < x + 18.6 && p[2] > z - 3.1 && p[2] < z + 18.6
                });
                assert!(near, "dortgen karesinin disinda: {p:?}");
            }
        }
        assert_eq!(end as usize, geom.vertices.len() / 4 * 6);
        let wet: u32 = geom.tiles.iter().filter(|t| t.water).map(|t| t.count).sum();
        assert_eq!(wet, geom.water.map_or(0, |w| w.count), "su araliklari ayri kalir");
        assert!(max_y >= CH - 1, "degistirilmis chunk'taki direk bolge mesh'inde olmali");
        // 500 blokluk duvar parcalara bolunur: hicbir UV bayttan tasmaz
        assert!(geom.vertices.iter().all(|v| v.tex()[0] > 0 && v.tex()[0] < 255 && v.tex()[1] > 0 && v.tex()[1] < 255));
        // Buyuk bolge (32 x 32 chunk, 16'lik hucre): ayni direk, UV yine baytta
        // (16'lik hucre chunk'in ortasini (8, 8) ornekler)
        for y in 0..CH {
            blocks[idx(8, y, 8)] = PLANKS;
        }
        let big = RegionJob { rk: (0, 0, 1), lod: MAX_LOD, modified: vec![((8, 0), rle_encode(&blocks))], ..job };
        let (geom, (max_y, _)) = build_region(&big);
        assert!(!geom.is_empty());
        assert!(max_y >= CH - 1, "buyuk bolge degistirilmis chunk'i da cizer");
        assert!(geom.vertices.iter().all(|v| v.tex()[0] > 0 && v.tex()[0] < 255 && v.tex()[1] > 0 && v.tex()[1] < 255));
        // Buyuk bolgenin kaplami: tam ortasindaki bir chunk'in 16'lik hucresi
        assert!(geom.vertices.iter().all(|v| v.decode_pos(geom.origin)[0] > -20.0 && v.decode_pos(geom.origin)[0] < 32.0 * 16.0 + 20.0));
    }

    /// Elle: bolge geometrisinin dagilimi (ust yuzey / duvar / agac)
    /// cargo test --release region_breakdown -- --ignored --nocapture
    #[test]
    #[ignore]
    fn region_breakdown() {
        for lod in 1..=MAX_LOD as usize {
            let step = LOD_STEPS[lod];
            let (mut tops_v, mut walls_v, mut trees_v) = (0, 0, 0);
            for r in 0..6 {
                let rk = (r * 3 - 7, r * 2 + 4, 0);
                let n = 16 / step;
                let size = REGION as usize * n;
                let mut tops = vec![None; size * size];
                let mut walls = Vec::new();
                for (cx, cz) in region_chunks(rk) {
                    let parts = lod_parts(None, cx, cz, 1234.into(), step, 1, Some(rk));
                    let (ox, oz) = ((cx - rk.0 * REGION) as usize * n, (cz - rk.1 * REGION) as usize * n);
                    for row in 0..n {
                        let dst = (oz + row) * size + ox;
                        tops[dst..dst + n].copy_from_slice(&parts.tops[row * n..row * n + n]);
                    }
                    walls.extend(parts.walls);
                    trees_v += parts.builders.values().map(|b| b.v.len()).sum::<usize>();
                }
                let mut wb = FastMap::default();
                emit_walls(walls, &mut wb);
                walls_v += wb.values().map(|b| b.v.len()).sum::<usize>();
                let (mut tb, mut water) = (FastMap::default(), MeshBuilder::new());
                emit_tops(&mut tops, size, (0, 0), step, &mut tb, &mut water);
                tops_v += tb.values().map(|b| b.v.len()).sum::<usize>() + water.v.len();
            }
            println!("lod {lod}: ust {} duvar {} agac {} (6 bolge)", tops_v, walls_v, trees_v);
        }
    }

    /// Elle calistirilir (release): cargo test --release lod_mesh_timing -- --ignored --nocapture
    #[test]
    #[ignore]
    fn lod_mesh_timing() {
        for step in [2usize, 4, 8, 16] {
            let started = std::time::Instant::now();
            let mut verts = 0;
            for i in 0..200 {
                let out = build_lod_mesh(None, i % 20, i / 20, 1234.into(), step, 1);
                verts += out.opaque.iter().map(|m| m.vertices.len()).sum::<usize>();
            }
            println!(
                "step {}: {:.3} ms/chunk, {} vertex/chunk",
                step,
                started.elapsed().as_secs_f64() * 1000.0 / 200.0,
                verts / 200
            );
        }
    }

    #[test]
    fn lod_mesh_procedural_matches_bounds() {
        let (max_y, min_solid) = procedural_bounds(5, 5, 99.into());
        let (bmax, bmin) = chunk_bounds(&gen_chunk_data(5, 5, 99.into()).blocks);
        assert_eq!(min_solid, bmin);
        assert!(max_y >= bmax);
        let out = build_lod_mesh(None, 5, 5, 99.into(), 4, 1);
        assert!(!out.opaque.is_empty() || !out.water.is_empty());
    }
}
