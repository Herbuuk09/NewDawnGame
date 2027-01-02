use super::*;

/// Dokusunda delik var mi (pikseli tek tek atilir)
fn cut(m: &RawMesh) -> bool {
    crate::render::has_holes(m.tex.0) || crate::blocks::is_plant(m.tex.0)
}

/// Golge dusuren yuzler bastadir; delikli dokular her grubun sonunda
fn draw_order(m: &RawMesh) -> (bool, bool, u8) {
    (m.dir >= PLANT_DIR, cut(m), m.dir)
}

// ======================= MESH URETIMI =======================
/// Bir chunk'in butun parcalarini tek vertex dizisine paketler (arka plan
/// iscisinde calisir; ana thread'e kopyalanacak bir sey kalmaz):
///  * her vertex'e dokusunun atlas hucresini yazar,
///  * opak parcalari yone gore siralar: her yon tek bir aralik olur, cizimde
///    gorunen komsu yonler tek cagriyla cizilir,
///  * su en sona, kendi araligina gider.
/// Indeks dizisi yok: vertex'ler dortgen dortgen sirali, GPU'da butun mesh'ler
/// ortak dortgen indekslerini kullanir (bkz. render::QUAD_INDICES).
pub fn pack_geometry(output: MeshOutput) -> PackedGeometry {
    let MeshOutput { mut opaque, water, light, specials } = output;
    opaque.sort_by_key(draw_order);
    let total: usize = opaque.iter().chain(water.iter()).map(|m| m.vertices.len()).sum();
    let mut vertices: Vec<ChunkVertex> = Vec::with_capacity(total);
    let mut ranges: Vec<DrawRange> = Vec::new();
    let origin = mesh_origin(opaque.iter().chain(water.iter()).flat_map(|m| m.vertices.iter()));
    // Indeks birimiyle aralik baslangici (dortgen basina 4 vertex, 6 indeks)
    let index_of = |vertex: usize| (vertex / 4 * 6) as u32;
    let append = |raw: RawMesh, vertices: &mut Vec<ChunkVertex>, is_water: bool| -> u32 {
        debug_assert!(raw.vertices.len().is_multiple_of(4), "mesh dortgenlerden olusmali");
        let cell = atlas_cell(raw.tex);
        let material = crate::render::translucency(raw.tex.0);
        let style = crate::render::vary_style(raw.tex.0, raw.tex.1);
        let start = index_of(vertices.len());
        vertices.extend(raw.vertices.iter().map(|v| {
            let mut out = ChunkVertex::encode(v, origin, is_water, cell);
            // Dal ve merdiven cubuklari blok izgarasinda durmaz: dokulari sabit
            let stick = matches!(raw.tex.0, WOOD | PLANKS) && v.tex[2] == crate::render::FINE_UV;
            out.light[2] += material + if stick { 0 } else { style * 4 };
            out
        }));
        start
    };
    for raw in opaque {
        let (dir, count, cut) = (raw.dir, index_of(raw.vertices.len()), cut(&raw));
        if count == 0 {
            continue;
        }
        let start = append(raw, &mut vertices, false);
        match ranges.last_mut() {
            Some(r) if r.dir == dir && r.cut == cut && r.start + r.count == start => r.count += count,
            _ => ranges.push(DrawRange { dir, start, count, cut }),
        }
    }
    let water_start = index_of(vertices.len());
    let water_box = water.iter().flat_map(|m| m.vertices.iter().map(|v| Vec3::from(v.pos))).fold(None, |b: Option<[Vec3; 2]>, p| {
        Some(b.map_or([p, p], |[lo, hi]| [lo.min(p), hi.max(p)]))
    });
    for raw in water {
        append(raw, &mut vertices, true);
    }
    let water_count = index_of(vertices.len()) - water_start;
    PackedGeometry {
        vertices,
        origin,
        light,
        specials,
        opaque: ranges,
        water: (water_count > 0).then_some(DrawRange {
            dir: 255,
            start: water_start,
            count: water_count,
            cut: false,
        }),
        water_box,
        tiles: Vec::new(),
    }
}

/// Ayni dokulu dortgenler (vertex'ler 4'erli)
pub struct RawMesh {
    pub tex: (u8, u8),
    pub dir: u8,
    pub vertices: Vec<MeshVertex>,
}

pub struct MeshOutput {
    pub opaque: Vec<RawMesh>,
    pub water: Vec<RawMesh>,
    /// Tam detayda merkez chunk'in isigi (16 x 16 x yukseklik, chunk blok
    /// sirasiyla; bkz. world::light). LOD'da bos.
    pub light: Vec<u8>,
    /// Ayri cizilen bloklarin (mesale, kapi) dunya konumlari. LOD'da bos.
    pub specials: Vec<Cell>,
}

/// Dortgen toplayici (indeksler ortak: bkz. pack_geometry)
pub(super) struct MeshBuilder {
    pub(super) v: Vec<MeshVertex>,
}

impl MeshBuilder {
    pub(super) fn new() -> Self {
        MeshBuilder { v: Vec::new() }
    }
    /// Her kose icin doku UV'si disaridan verilir (birlestirilmis yuzeylerde 0..N tekrar eder).
    pub(super) fn quad_uv(&mut self, p: [[f32; 3]; 4], uv: [[f32; 2]; 4], c: Color) {
        self.quad_uv_lit(p, uv, c, [[crate::render::VERTEX_LIGHT, 0]; 4]);
    }
    /// Konumu vertex'in tuttugu 1/16 bloga yuvarlar
    pub(super) fn snap(p: Vec3) -> Vec3 {
        (p * 16.0).round() / 16.0
    }
    /// Ince odun cubuk: `a` yari boyu, `p` ve `q` yari kalinliklari. Doku ezilmez:
    /// UV dokunun pikseli. Her yuz `push(yon, dortgen)` ile verilir
    fn stick(center: Vec3, a: Vec3, p: Vec3, q: Vec3, mut push: impl FnMut(Vec3, Vec<MeshVertex>), shade: impl Fn(Vec3) -> Color, light: [u8; 2]) {
        for (n, u, v) in [(p, q, a), (-p, q, a), (q, p, a), (-q, p, a), (a, p, q), (-a, p, q)] {
            let c = center + n;
            let mut b = MeshBuilder::new();
            let (w, h) = ((u.length() * 16.0).round(), (v.length() * 16.0).round());
            b.quad_uv_lit(
                [c + u - v, c + u + v, c - u + v, c - u - v].map(|p| Self::snap(p).to_array()),
                [[8.0 + w, 2.0 * h], [8.0 + w, 0.0], [8.0 - w, 0.0], [8.0 - w, 2.0 * h]],
                shade(n),
                [light; 4],
            );
            b.v.iter_mut().for_each(|v| v.tex[2] = crate::render::FINE_UV);
            push(n, b.v);
        }
    }
    /// Isikli dortgen; `light` her kosenin isigi (bkz. CornerLight)
    pub(super) fn quad_uv_lit(&mut self, p: [[f32; 3]; 4], uv: [[f32; 2]; 4], c: Color, light: CornerLight) {
        let shade = (c.r * 255.0).round().clamp(0.0, 255.0) as u8;
        // Dortgen 0-2 kosegeninden iki ucgene bolunur: isigi birbirine yakin
        // olan koseler birlessin (yoksa kosede kirik gorunur)
        let diff = |a: usize, b: usize| {
            light[a][0].abs_diff(light[b][0]) as u32 + light[a][1].abs_diff(light[b][1]) as u32
        };
        let turn = (diff(0, 2) > diff(1, 3)) as usize;
        for i in 0..4 {
            let i = (i + turn) % 4;
            let mut v = MeshVertex::new(p[i], uv[i], shade);
            v.light = light[i];
            self.v.push(v);
        }
    }
    /// Son dortgen suya bakiyor
    fn mark_wet(&mut self, wet: bool) {
        self.v.iter_mut().rev().take(4).for_each(|v| v.tex[3] = wet as u8);
    }
    pub(super) fn finish(self) -> Vec<MeshVertex> {
        self.v
    }
    /// Baska bir builder'in dortgenlerini sona ekler
    pub(super) fn append(&mut self, other: MeshBuilder) {
        self.v.extend(other.v);
    }
}

pub(super) fn finish_builders(builders: FastMap<(u8, u8), MeshBuilder>, keep_dir: bool) -> Vec<RawMesh> {
    let mut out = Vec::new();
    for ((block, face), builder) in builders {
        let vertices = builder.finish();
        if vertices.is_empty() {
            continue;
        }
        out.push(RawMesh {
            // Her dunya yonunun kendi dokusu (acinimin hangi hucresi: bkz.
            // resource_packs::block_net::face_for_dir)
            tex: (block, face),
            dir: if keep_dir { face } else { 255 },
            vertices,
        });
    }
    out
}

/// Yan yuz (x / z yonlu) dortgeninin doku koordinatlari. Kose sirasi butun yan
/// yuzlerde ayni: [sag-alt, sag-ust, sol-ust, sol-alt] (yuze disaridan bakana gore).
/// Doku resminin ilk satiri (v = 0) blogun USTUNE, u = 0 SOLUNA gelir; bloklar
/// arasinda doku her blokta tekrar eder (u, v tam sayi). Eskiden v asagidan
/// yukari ve u sagdan sola artiyordu: yan dokular 180 derece donuk cikiyordu
/// (firinin atesi ustte, asagi dogru).
pub(super) fn side_uv(width: usize, height: usize) -> [[f32; 2]; 4] {
    let (w, h) = (width as f32, height as f32);
    [[w, h], [w, 0.0], [0.0, 0.0], [0.0, h]]
}

/// Birlestirilmis bir dortgenin bir kenari en fazla bu kadar blok: UV'ler
/// vertex'te bir bayta (-128..127) paketlenir (bkz. render::ChunkVertex).
/// 16'lik yatay yuzler bunu zaten asmaz; dikey (yan) yuzler 512'lik dunyada asabilir.
const MAX_MERGE: usize = 64;

/// Dortgen koselerinin isigi [gokyuzu, blok], her biri 0..60 (seviye x 4:
/// koseye degen en cok dort hucrenin ortalamasi). Maskede sira:
/// (u0, v0), (u0, v1), (u1, v1), (u1, v0).
pub(super) type CornerLight = [[u8; 2]; 4];

/// Birlestirilen yuz: ayni blok, ayni kose isiklari
#[derive(Clone, Copy, PartialEq)]
struct Face {
    block: u8,
    light: CornerLight,
    /// Onundeki hucre su: shader dogrudan isigi ve golgeyi derinlikle soldurur
    wet: bool,
}

impl Face {
    /// Isik bu eksende degismiyorsa yan yana yuzler tek dortgen olabilir
    fn flat_u(&self) -> bool {
        self.light[0] == self.light[3] && self.light[1] == self.light[2]
    }
    fn flat_v(&self) -> bool {
        self.light[0] == self.light[1] && self.light[3] == self.light[2]
    }
}

/// u ekseni ters gezen yuzlerin (-X, +Z) kose sirasi
fn mirrored(l: CornerLight) -> CornerLight {
    [l[3], l[2], l[1], l[0]]
}

/// `mask` satirlari v, sutunlari u. Her Some hucre bir dortgene girer ve None
/// olur: cagri bitince maske tamamen bostur (tekrar kullanilabilir).
fn greedy_mask<const U: usize, F>(mask: &mut [[Option<Face>; U]], mut emit: F)
where
    F: FnMut(Face, usize, usize, usize, usize),
{
    let rows = mask.len();
    for v in 0..rows {
        let mut u = 0;
        while u < U {
            let Some(block) = mask[v][u] else {
                u += 1;
                continue;
            };
            let mut width = 1;
            while block.flat_u() && u + width < U && mask[v][u + width] == Some(block) {
                width += 1;
            }
            let mut height = 1;
            'height: while block.flat_v() && v + height < rows && height < MAX_MERGE {
                for x in u..u + width {
                    if mask[v + height][x] != Some(block) {
                        break 'height;
                    }
                }
                height += 1;
            }
            for y in v..v + height {
                for x in u..u + width {
                    mask[y][x] = None;
                }
            }
            emit(block, u, v, width, height);
            u += width;
        }
    }
}

/// Dolgulu hacim (bkz. World::padded_volume). Yuksekligi uzunlugundan cikar;
/// ustu hava.
struct Volume<'a>(&'a [u8]);

impl Volume<'_> {
    #[inline]
    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 {
            return STONE;
        }
        *self.0.get(pidx(x, y, z)).unwrap_or(&AIR)
    }

    fn height(&self) -> i32 {
        (self.0.len() / (PAD * PAD) as usize) as i32
    }
}

/// Tam detay (LOD 0) mesh: greedy birlestirilmis kati yuzeyler + su.
/// Sadece y = 0..=max_y (ve hacmin yuksekligi) taranir: 512'lik dunyada da
/// normal arazi ~64 katman isler.
#[cfg(test)]
pub fn build_full_mesh(vol: &[u8], cx: i32, cz: i32, max_y: i32) -> MeshOutput {
    build_full_mesh_facing(vol, cx, cz, max_y, &Facings::default(), 1.into())
}

/// Yonlu bloklar: chunk icindeki (x, y, z) -> donme (0..4, bkz. facing_tex_dir).
/// Burada olmayan blok donmemistir (ON yuz +Z).
pub type Facings = FastMap<(i32, i32, i32), u8>;

/// Yan yonlerin donme sirasi: +Z, +X, -Z, -X (Y ekseni etrafinda 90 derece)
const SIDE_CYCLE: [usize; 4] = [4, 2, 5, 3];

/// `rot` kadar donmus blogun `dir` yonundeki dunya yuzunde acinimin hangi
/// (donmemis) yonunun dokusu gorunur. Ust / alt yon degismez.
pub fn facing_tex_dir(dir: usize, rot: u8) -> usize {
    match SIDE_CYCLE.iter().position(|&d| d == dir) {
        Some(i) => SIDE_CYCLE[(i + 4 - (rot as usize % 4)) % 4],
        None => dir,
    }
}

/// ON yuzu `front` dunya yonune (2..6) bakan blogun donmesi
pub fn rot_for_front(front: usize) -> u8 {
    SIDE_CYCLE.iter().position(|&d| d == front).unwrap_or(0) as u8
}

/// Tam detay mesh'i; yonlu bloklar (`facing`) birlestirilmeden, donmus
/// dokuyla tek tek cizilir.
/// Dalin yuzleri: govdeden uca yatay cubuk ve ortasindan 45 derece cikan kucuk
/// dal. `add(yon, dortgen)`; egik yuzler yon culling'ine girmez (PLANT_DIR).
pub(super) fn branch_quads(at: Vec3, b: u8, light: [u8; 2], mut add: impl FnMut(u8, Vec<MeshVertex>)) {
    let Some(((dx, dz), up)) = branch_dir(b) else {
        return;
    };
    let (along, side) = (vec3(dx as f32, 0.0, dz as f32), vec3(dz as f32, 0.0, dx as f32));
    let shade = |n: Vec3| shade_color(face_of(n));
    let half = super::physics::BRANCH_THICK * 0.5;
    MeshBuilder::stick(at, along * 0.5, Vec3::Y * half, side * half, |n, q| add(face_of(n) as u8, q), shade, light);
    let rise = along + Vec3::Y * up as f32;
    let across = along - Vec3::Y * up as f32;
    MeshBuilder::stick(at + rise * 0.28, rise * 0.32, across * 0.09, side * 0.125, |_, q| add(PLANT_DIR, q), shade, light);
}

/// Yonun baktigi yuz (0 ust, 1 alt, 2..=5 yanlar)
fn face_of(n: Vec3) -> usize {
    match n {
        n if n.y.abs() > n.x.abs().max(n.z.abs()) => (n.y < 0.0) as usize,
        n if n.x.abs() > n.z.abs() => 2 + (n.x < 0.0) as usize,
        n => 4 + (n.z < 0.0) as usize,
    }
}

/// Merdivenin cubuklari: iki dik kol ve dort basamak. `wall`: duvara dogru yon;
/// kollar duvardan bir piksel ayrik durur
fn ladder_quads(at: Vec3, wall: Vec3, light: [u8; 2], mut add: impl FnMut(u8, Vec<MeshVertex>)) {
    let side = vec3(wall.z.abs(), 0.0, wall.x.abs());
    let mut stick = |center: Vec3, a: Vec3, p: Vec3, q: Vec3| {
        MeshBuilder::stick(center, a, p, q, |n, quad| add(face_of(n) as u8, quad), |n| shade_color(face_of(n)), light);
    };
    let px = 1.0 / 16.0;
    for s in [-1.0, 1.0] {
        stick(at + wall * 0.375 + side * (0.3125 * s), Vec3::Y * 0.5, side * px, wall * px);
    }
    for i in 0..4 {
        let y = -0.375 + 0.25 * i as f32;
        stick(at + wall * (6.5 * px) + Vec3::Y * y, side * 0.25, Vec3::Y * px, wall * (0.5 * px));
    }
}

pub fn build_full_mesh_facing(vol: &[u8], cx: i32, cz: i32, max_y: i32, facing: &Facings, terrain: Terrain) -> MeshOutput {
    let v = Volume(vol);
    let rotated = |x: i32, y: i32, z: i32| !facing.is_empty() && facing.contains_key(&(x, y, z));
    let max_y = max_y.min(v.height() - 1).clamp(0, CH - 1);
    // Isik: 3x3 chunk'lik hacimde (yuzler onlerindeki hucrenin isigini alir)
    let vh = v.height().max(0);
    let lights = light::compute(vol, PAD as usize, vh as usize);
    let lit = |x: i32, y: i32, z: i32| -> u8 {
        if y >= vh {
            return light::pack(15, 0);
        }
        if y < 0 {
            return 0;
        }
        *lights.get(pidx(x, y, z)).unwrap_or(&0)
    };
    // Yuzun kose isiklari: yuzun onundeki hucre `c` ve ayni duzlemdeki
    // komsulari. Opak hucreler ortalamaya girmez; iki yani da kapaliysa
    // capraz hucrenin isigi koseden sizmaz.
    let corners = |c: [i32; 3], u: usize, w: usize| -> CornerLight {
        let at = |du: i32, dw: i32| -> Option<u8> {
            let mut q = c;
            q[u] += du;
            q[w] += dw;
            light::opacity(v.get(q[0], q[1], q[2])).map(|_| lit(q[0], q[1], q[2]))
        };
        let own = lit(c[0], c[1], c[2]);
        [(-1, -1), (-1, 1), (1, 1), (1, -1)].map(|(du, dw)| {
            let (a, b) = (at(du, 0), at(0, dw));
            let d = if a.is_some() || b.is_some() { at(du, dw) } else { None };
            let (mut sky, mut blk, mut n) = (0u32, 0u32, 0u32);
            for l in [Some(own), a, b, d].into_iter().flatten() {
                sky += light::sky_of(l) as u32;
                blk += light::block_of(l) as u32;
                n += 1;
            }
            [((sky * 4 + n / 2) / n) as u8, ((blk * 4 + n / 2) / n) as u8]
        })
    };
    let key = |block: u8, light: CornerLight, front: u8| Face { block, light, wet: front == WATER };
    // Yan yuz maskesi: (max_y + 1) satir, butun dilimlerde tekrar kullanilir
    // (greedy_mask her seferinde bosaltir)
    let mut side_mask = vec![[None::<Face>; 16]; (max_y + 1) as usize];
    let mut builders: FastMap<(u8, u8), MeshBuilder> = FastMap::default();
    // Kup olarak cizilen blok, arkasi gorunen komsu (cam, mesale, kapi
    // arkasindaki yuz cizilir; cam-cam arasi cizilmez)
    let visible = |b: u8, n: u8| is_cube(b) && shows_behind(n) && n != b;
    let shade = [1.0, 0.5, 0.8, 0.8, 0.65, 0.65];
    let base_x = cx * 16;
    let base_z = cz * 16;

    // Y eksenli yuzler: ayni blok yuzlerini X/Z duzleminde birlestir.
    for y in 0..=max_y {
        for (face, normal_y) in [(0usize, 1i32), (1usize, -1i32)] {
            let mut mask = [[None; 16]; 16];
            for z in 0..16 {
                for x in 0..16 {
                    let b = v.get(x, y, z);
                    if visible(b, v.get(x, y + normal_y, z)) && !rotated(x, y, z) {
                        mask[z as usize][x as usize] = Some(key(b, corners([x, y + normal_y, z], 0, 2), v.get(x, y + normal_y, z)));
                    }
                }
            }
            greedy_mask(&mut mask[..], |k, x, z, width, depth| {
                let (b, l) = (k.block, k.light);
                let yv = y as f32 + if face == 0 { 0.5 } else { -0.5 };
                let x0 = (base_x + x as i32) as f32 - 0.5;
                let z0 = (base_z + z as i32) as f32 - 0.5;
                let x1 = x0 + width as f32;
                let z1 = z0 + depth as f32;
                let quad = [[x0, yv, z0], [x0, yv, z1], [x1, yv, z1], [x1, yv, z0]];
                let (tw, td) = (width as f32, depth as f32);
                let uv = [[0.0, 0.0], [0.0, td], [tw, td], [tw, 0.0]];
                let builder = builders.entry((b, face as u8)).or_insert_with(MeshBuilder::new);
                builder.quad_uv_lit(quad, uv, Color::new(shade[face], shade[face], shade[face], 1.0), l);
                builder.mark_wet(k.wet);
            });
        }
    }

    // X eksenli yuzler: ayni blok yuzlerini Y/Z duzleminde birlestir.
    for x in 0..=16 {
        for (face, normal_x) in [(2usize, 1i32), (3usize, -1i32)] {
            let bx = x - if normal_x > 0 { 1 } else { 0 };
            if !(0..16).contains(&bx) {
                continue;
            }
            let mask = &mut side_mask;
            for y in 0..=max_y {
                for z in 0..16 {
                    let b = v.get(bx, y, z);
                    if visible(b, v.get(bx + normal_x, y, z)) && !rotated(bx, y, z) {
                        mask[y as usize][z as usize] = Some(key(b, corners([bx + normal_x, y, z], 2, 1), v.get(bx + normal_x, y, z)));
                    }
                }
            }
            greedy_mask(mask, |k, z, y, width, height| {
                let b = k.block;
                let l = if face == 2 { k.light } else { mirrored(k.light) };
                let xv = (base_x + x) as f32 - 0.5;
                let z0 = (base_z + z as i32) as f32 - 0.5;
                let z1 = z0 + width as f32;
                let y0 = y as f32 - 0.5;
                let y1 = y0 + height as f32;
                let quad = if face == 2 {
                    [[xv, y0, z0], [xv, y1, z0], [xv, y1, z1], [xv, y0, z1]]
                } else {
                    [[xv, y0, z1], [xv, y1, z1], [xv, y1, z0], [xv, y0, z0]]
                };
                let builder = builders.entry((b, face as u8)).or_insert_with(MeshBuilder::new);
                builder.quad_uv_lit(quad, side_uv(width, height), Color::new(shade[face], shade[face], shade[face], 1.0), l);
                builder.mark_wet(k.wet);
            });
        }
    }

    // Z eksenli yuzler: ayni blok yuzlerini X/Y duzleminde birlestir.
    for z in 0..=16 {
        for (face, normal_z) in [(4usize, 1i32), (5usize, -1i32)] {
            let bz = z - if normal_z > 0 { 1 } else { 0 };
            if !(0..16).contains(&bz) {
                continue;
            }
            let mask = &mut side_mask;
            for y in 0..=max_y {
                for x in 0..16 {
                    let b = v.get(x, y, bz);
                    if visible(b, v.get(x, y, bz + normal_z)) && !rotated(x, y, bz) {
                        mask[y as usize][x as usize] = Some(key(b, corners([x, y, bz + normal_z], 0, 1), v.get(x, y, bz + normal_z)));
                    }
                }
            }
            greedy_mask(mask, |k, x, y, width, height| {
                let b = k.block;
                let l = if face == 4 { mirrored(k.light) } else { k.light };
                let zv = (base_z + z) as f32 - 0.5;
                let x0 = (base_x + x as i32) as f32 - 0.5;
                let x1 = x0 + width as f32;
                let y0 = y as f32 - 0.5;
                let y1 = y0 + height as f32;
                let quad = if face == 4 {
                    [[x1, y0, zv], [x1, y1, zv], [x0, y1, zv], [x0, y0, zv]]
                } else {
                    [[x0, y0, zv], [x0, y1, zv], [x1, y1, zv], [x1, y0, zv]]
                };
                let builder = builders.entry((b, face as u8)).or_insert_with(MeshBuilder::new);
                builder.quad_uv_lit(quad, side_uv(width, height), Color::new(shade[face], shade[face], shade[face], 1.0), l);
                builder.mark_wet(k.wet);
            });
        }
    }

    super::steps::add_steps(|x, y, z| v.get(x, y, z), |(x, y, z)| corners([x, y, z], 0, 2), (cx, cz), terrain, &mut builders);

    // Su yuzeyleri (ayri, seffaf cizilir). Blok basina bir dortgen: dalga
    // kose noktalarini oynatir (render.rs CHUNK_VERTEX), birlestirilmez.
    // Yanlar ve alt yalnizca arkasi gorunen komsuda (cam, kapi, hava): camdan
    // bakinca su yok gibi gorunmesin.
    let mut water_builder = MeshBuilder::new();
    let ends = |n: u8| n != WATER && shows_behind(n);
    for y in 0..=max_y {
        for z in 0..16 {
            for x in 0..16 {
                if v.get(x, y, z) != WATER {
                    continue;
                }
                let (x0, y1, z0) = ((base_x + x) as f32 - 0.5, y as f32 + 0.4, (base_z + z) as f32 - 0.5);
                let (x1, y0, z1) = (x0 + 1.0, (y - 1) as f32 + 0.4, z0 + 1.0);
                if ends(v.get(x, y + 1, z)) {
                    water_builder.quad_uv_lit(
                        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
                        WHITE,
                        corners([x, y + 1, z], 0, 2),
                    );
                }
                for (face, (dx, dy, dz)) in [(1, (0, -1, 0)), (2, (1, 0, 0)), (3, (-1, 0, 0)), (4, (0, 0, 1)), (5, (0, 0, -1))] {
                    if !ends(v.get(x + dx, y + dy, z + dz)) {
                        continue;
                    }
                    let quad = match face {
                        1 => [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]],
                        2 => [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
                        3 => [[x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [x0, y0, z0]],
                        4 => [[x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [x0, y0, z1]],
                        _ => [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
                    };
                    let l = lit(x + dx, y + dy, z + dz);
                    let l = [light::sky_of(l) * 4, light::block_of(l) * 4];
                    water_builder.quad_uv_lit(quad, side_uv(1, 1), shade_color(face), [l; 4]);
                }
            }
        }
    }

    // Yonlu bloklar: her yuz tek dortgen; yan yuzlere donmus acinim hucresi,
    // ust / alt dokusu da ON kenari one gelecek sekilde dondurulur.
    let mut rot_builders: FastMap<(u8, u8, u8), MeshBuilder> = FastMap::default();
    for (&(x, y, z), &rot) in facing {
        if !(0..16).contains(&x) || !(0..16).contains(&z) || y < 0 || y > max_y {
            continue;
        }
        let b = v.get(x, y, z);
        let x0 = (base_x + x) as f32 - 0.5;
        let z0 = (base_z + z) as f32 - 0.5;
        let y0 = y as f32 - 0.5;
        let (x1, y1, z1) = (x0 + 1.0, y0 + 1.0, z0 + 1.0);
        for face in 0..6usize {
            let n = match face {
                0 => (0, 1, 0),
                1 => (0, -1, 0),
                2 => (1, 0, 0),
                3 => (-1, 0, 0),
                4 => (0, 0, 1),
                _ => (0, 0, -1),
            };
            if !visible(b, v.get(x + n.0, y + n.1, z + n.2)) {
                continue;
            }
            let (quad, uv) = match face {
                0 | 1 => {
                    let yv = if face == 0 { y1 } else { y0 };
                    let c = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
                    let r = rot as usize % 4;
                    let uv = [c[(4 - r) % 4], c[(5 - r) % 4], c[(6 - r) % 4], c[(7 - r) % 4]];
                    ([[x0, yv, z0], [x0, yv, z1], [x1, yv, z1], [x1, yv, z0]], uv)
                }
                2 => ([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], side_uv(1, 1)),
                3 => ([[x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [x0, y0, z0]], side_uv(1, 1)),
                4 => ([[x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [x0, y0, z1]], side_uv(1, 1)),
                _ => ([[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]], side_uv(1, 1)),
            };
            let tex = facing_tex_dir(face, rot) as u8;
            let (u, w) = [(0, 2), (2, 1), (0, 1)][face / 2];
            let l = corners([x + n.0, y + n.1, z + n.2], u, w);
            let l = if face == 3 || face == 4 { mirrored(l) } else { l };
            let builder = rot_builders.entry((b, face as u8, tex)).or_insert_with(MeshBuilder::new);
            builder.quad_uv_lit(quad, uv, Color::new(shade[face], shade[face], shade[face], 1.0), l);
            builder.mark_wet(v.get(x + n.0, y + n.1, z + n.2) == WATER);
        }
    }
    // Dallar (yatay cubuk ve ortasindan 45 derece cikan kucuk dal) ve merdivenler
    for y in 0..=max_y {
        for z in 0..16 {
            for x in 0..16 {
                let b = v.get(x, y, z);
                if !is_branch(b) && b != LADDER {
                    continue;
                }
                let l = lit(x, y, z);
                let light = [light::sky_of(l) * 4, light::block_of(l) * 4];
                let at = vec3((base_x + x) as f32, y as f32, (base_z + z) as f32);
                if b == LADDER {
                    let wall = facing.get(&(x, y, z)).and_then(|&f| super::physics::torch_wall(f)).unwrap_or(Vec3::Z);
                    ladder_quads(at, wall, light, |dir, quad| {
                        rot_builders.entry((PLANKS, dir, 2)).or_insert_with(MeshBuilder::new).v.extend(quad);
                    });
                    continue;
                }
                branch_quads(at, b, light, |dir, quad| {
                    rot_builders.entry((WOOD, dir, 2)).or_insert_with(MeshBuilder::new).v.extend(quad);
                });
            }
        }
    }
    let mut opaque = finish_builders(builders, true);
    for ((block, face, tex), builder) in rot_builders {
        let vertices = builder.finish();
        if !vertices.is_empty() {
            opaque.push(RawMesh { tex: (block, tex), dir: face, vertices });
        }
    }

    // Merkez chunk'in isigi (chunk blok sirasi: y, z, x)
    let mut center_light = vec![0u8; (16 * 16 * vh) as usize];
    for y in 0..vh {
        for z in 0..16 {
            let src = pidx(0, y, z);
            let dst = ((y * 16 + z) * 16) as usize;
            center_light[dst..dst + 16].copy_from_slice(&lights[src..src + 16]);
        }
    }
    // Ayri cizilen bloklar (mesale, kapi), bitkiler ve yaprak bloklarinin yapraklari
    let mut sprigs: FastMap<u8, MeshBuilder> = FastMap::default();
    let mut plants: FastMap<(u8, u8), MeshBuilder> = FastMap::default();
    let mut specials = Vec::new();
    for y in 0..=max_y {
        for z in 0..16 {
            for x in 0..16 {
                let b = v.get(x, y, z);
                if b == TORCH || is_door(b) {
                    specials.push((base_x + x, y, base_z + z));
                } else if b == LEAVES {
                    for (dir, n) in [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)].into_iter().enumerate() {
                        let front = (x + n.0, y + n.1, z + n.2);
                        if v.get(front.0, front.1, front.2) != AIR {
                            continue;
                        }
                        let l = lit(front.0, front.1, front.2);
                        let light = [light::sky_of(l) * 4, light::block_of(l) * 4];
                        super::trees::sprigs((base_x + x, y, base_z + z), dir, |kind, quad| {
                            sprigs.entry(kind).or_insert_with(MeshBuilder::new).quad_uv_lit(
                                quad.map(|p| p.to_array()),
                                [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
                                shade_color(dir),
                                [light; 4],
                            )
                        });
                    }
                } else if is_plant(b) {
                    let l = lit(x, y, z);
                    let light = [light::sky_of(l) * 4, light::block_of(l) * 4];
                    let at = (base_x + x, y, base_z + z);
                    add_plant(plants.entry((b, 4)).or_insert_with(MeshBuilder::new), at, light);
                    // Uzun otun ucu ustteki hucrede (bossa); dokusu acinimin UST yuzu
                    if b == TALL_GRASS && v.get(x, y + 1, z) == AIR {
                        add_plant(plants.entry((b, 0)).or_insert_with(MeshBuilder::new), (at.0, y + 1, at.2), light);
                    }
                }
            }
        }
    }
    opaque.extend(plants.into_iter().map(|(tex, b)| RawMesh { tex, dir: PLANT_DIR, vertices: b.finish() }));
    opaque.extend(sprigs.into_iter().map(|(kind, b)| RawMesh { tex: (LEAF_SPRIG, kind), dir: SPRIG_DIR, vertices: b.finish() }));
    MeshOutput {
        opaque,
        water: water_mesh(water_builder),
        light: center_light,
        specials,
    }
}

/// Bitki yuzlerinin yonu: hep cizilir (iki yandan gorunur) ve golge dusurmez.
/// Opak araliklarin sonunda durur.
pub const PLANT_DIR: u8 = 6;
/// Yaprak bloklarinin yuzundeki yapraklar: bitkiler gibi, ama yalniz yakinda
/// cizilir (bkz. scene::SPRIG_DISTANCE). Yonlerin sonuncusu.
pub const SPRIG_DIR: u8 = 7;

/// Bir hucreye capraz iki dik yuz. Kimi hucrede resim aynalanir: yan yana
/// otlar birbirinin aynisi durmasin.
fn add_plant(builder: &mut MeshBuilder, (x, y, z): Cell, light: [u8; 2]) {
    let (x0, y0, z0) = (x as f32 - 0.5, y as f32 - 0.5, z as f32 - 0.5);
    let (x1, y1, z1) = (x0 + 1.0, y0 + 1.0, z0 + 1.0);
    let (l, r) = if (x ^ z) & 1 == 0 { (0.0, 1.0) } else { (1.0, 0.0) };
    let uv = [[r, 1.0], [r, 0.0], [l, 0.0], [l, 1.0]];
    for (za, zb) in [(z1, z0), (z0, z1)] {
        let quad = [[x1, y0, za], [x1, y1, za], [x0, y1, zb], [x0, y0, zb]];
        // Biraz koyu: yere gore parlamasin
        builder.quad_uv_lit(quad, uv, shade_color(2), [light; 4]);
    }
}

/// Kup olarak mesh'e giren blok (mesale, merdiven, kapi, dal ve bitkiler ayri cizilir)
pub fn is_cube(b: u8) -> bool {
    b != AIR && b != WATER && b != TORCH && b != LADDER && !is_door(b) && !is_plant(b) && !is_branch(b)
}

/// Arkasindaki yuzu gostermeyen (gizlemeyen) blok
pub fn shows_behind(n: u8) -> bool {
    matches!(n, AIR | WATER | GLASS | TORCH | LADDER) || is_door(n) || is_plant(n) || is_branch(n)
}

pub(super) fn water_mesh(builder: MeshBuilder) -> Vec<RawMesh> {
    let vertices = builder.finish();
    if vertices.is_empty() {
        return Vec::new();
    }
    vec![RawMesh {
        tex: (WATER, 0),
        dir: 255,
        vertices,
    }]
}

/// Yuz yonune gore golge: tam detay mesh'iyle AYNI degerler (ust, alt, x, x, z, z),
/// boylece uzak arazi yakindakiyle ayni renkte gorunur.
const FACE_SHADE: [f32; 6] = [1.0, 0.5, 0.8, 0.8, 0.65, 0.65];

pub(super) fn shade_color(face: usize) -> Color {
    let s = FACE_SHADE[face.min(5)];
    Color::new(s, s, s, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Suyun ustu, camdan gorunen yani ve altindaki yuzlerin su isareti
    #[test]
    fn water_faces_and_wet_blocks() {
        let mut vol = vec![AIR; (PAD * PAD * 24) as usize];
        let mut set = |x: i32, y: i32, z: i32, b: u8| vol[pidx(x, y, z)] = b;
        for (x, z) in (-1..=16).flat_map(|x| (-1..=16).map(move |z| (x, z))) {
            set(x, 0, z, STONE);
        }
        // Tas zeminde iki su blogu; +x yaninda cam, digerlerinde tas
        for (x, y, z) in [(5, 1, 4), (5, 1, 6), (4, 1, 5), (5, 2, 4), (5, 2, 6), (4, 2, 5)] {
            set(x, y, z, STONE);
        }
        (1..=2).for_each(|y| set(5, y, 5, WATER));
        (1..=2).for_each(|y| set(6, y, 5, GLASS));
        let count = |vol: &[u8]| {
            let out = build_full_mesh(vol, 0, 0, 10);
            let wet = out.opaque.iter().flat_map(|m| &m.vertices).filter(|v| v.tex[3] != 0).count() / 4;
            (out.water.iter().map(|m| m.vertices.len() / 4).sum::<usize>(), wet)
        };
        // Ust yuz + camdan gorunen iki yan; suya bakan: zemin 1, tas 3 x 2, cam 2
        assert_eq!(count(&vol).0, 3);
        assert!(count(&vol).1 >= 4, "{}", count(&vol).1);
        // Ustu camla kapali suyun yuzu yine cizilir, tasla kapalininki cizilmez
        vol[pidx(5, 3, 5)] = GLASS;
        assert_eq!(count(&vol).0, 3);
        vol[pidx(5, 3, 5)] = STONE;
        assert_eq!(count(&vol).0, 2);
        // Susuz ayni cukurda isaretli yuz yok
        (1..=2).for_each(|y| vol[pidx(5, y, 5)] = AIR);
        assert_eq!(count(&vol), (0, 0));
    }

    #[test]
    fn full_mesh_is_one_buffer_with_direction_ranges() {
        let seed = 12345;
        let mut world = World::new(seed);
        prepare_area(&mut world, 0, 0, 1);
        let mesh = world.chunks[&(0, 0)].mesh.as_ref().expect("chunk mesh'i yok");
        assert!(!mesh.opaque.is_empty());
        // Her yon en fazla bir kez, sirali ve ust uste binmeden
        let mut end = 0;
        let mut last_dir = None;
        for r in &mesh.opaque {
            assert!(r.dir <= SPRIG_DIR, "tam detayda yon bilinmeli");
            assert!(last_dir.is_none_or(|d| d < r.dir), "yonler sirali ve tekil olmali");
            assert_eq!(r.start, end, "araliklar bitisik olmali");
            assert!(r.count > 0 && r.count % 6 == 0);
            end = r.start + r.count;
            last_dir = Some(r.dir);
        }
        if let Some(w) = mesh.water {
            assert_eq!(w.start, end, "su opak araliklarin hemen ardindan gelmeli");
        }
    }

    /// Bitki capraz iki yuz olur (uzun ot iki hucre), altindaki blogun ustunu gizlemez
    #[test]
    fn plants_are_crossed_quads_that_hide_nothing() {
        let quads = |plant: u8| {
            let mut vol = vec![AIR; (PAD * CH * PAD) as usize];
            vol[pidx(5, 10, 5)] = STONE;
            vol[pidx(5, 11, 5)] = plant;
            let out = build_full_mesh(&vol, 0, 0, 11);
            let count = |plants: bool| -> usize {
                out.opaque.iter().filter(|m| (m.dir == PLANT_DIR) == plants).map(|m| m.vertices.len() / 4).sum()
            };
            assert!(out.specials.is_empty());
            (count(false), count(true))
        };
        assert_eq!(quads(SHORT_GRASS), (6, 2));
        assert_eq!(quads(TALL_GRASS), (6, 4));
        assert_eq!(quads(WHEAT_RIPE), (6, 2));
    }

    /// Tek blok (dunya hucresi (x, 10, z)): mesh tam olarak [x-0.5, x+0.5] kupunu
    /// kaplar (fizik cell_of / raycast / hedef cercevesi ile ayni) ve yan yuz
    /// dokusunun ust satiri (v = 0) blogun ustunde. Negatif chunk'ta da.
    #[test]
    fn single_block_fills_its_unit_cube_and_side_texture_is_upright() {
        for (cx, cz) in [(0, 0), (-1, -2)] {
            let mut vol = vec![AIR; (PAD * CH * PAD) as usize];
            let (lx, y, lz) = (5, 10, 7);
            vol[pidx(lx, y, lz)] = STONE;
            let out = build_full_mesh(&vol, cx, cz, CH - 1);
            let (wx, wz) = ((cx * 16 + lx) as f32, (cz * 16 + lz) as f32);
            let mut faces = 0;
            for m in &out.opaque {
                faces += 1;
                for v in &m.vertices {
                    let [px, py, pz] = v.pos;
                    assert!((px - wx).abs() == 0.5 && (pz - wz).abs() == 0.5, "{:?}", v.pos);
                    assert!((py - y as f32).abs() == 0.5);
                    if m.dir >= 2 {
                        // Yan yuz: ust kenarda v = 0, alt kenarda v = 1
                        let tv = v.tex[1] as i32 - 128;
                        assert_eq!(tv, if py > y as f32 { 0 } else { 1 }, "yon {}", m.dir);
                        // +x yuzune bakanin solu +z: u = 0 orada (ayna yok)
                        let tu = v.tex[0] as i32 - 128;
                        if m.dir == 2 {
                            assert_eq!(tu, if pz > wz { 0 } else { 1 });
                        }
                    }
                }
            }
            assert_eq!(faces, 6);
        }
    }

    /// Kullanicinin renkli acinimi (her hucrenin sol-ust ceyreginde beyaz
    /// isaret) -> yon dokulari -> tek blogun mesh UV'leri: her dunya yuzunde
    /// dogru hucre; yan yuzler disaridan bakana dik ve aynasiz; UST'te ON
    /// kenari resmin altinda, ALT'ta ustunde; SOL / SAG one bakanin solu / sagi.
    #[test]
    fn net_cells_land_on_world_faces_upright_and_unmirrored() {
        use crate::resource_packs::block_net::tests::{colored_net, face_color, px, MARK};
        use crate::resource_packs::block_net::{face_for_dir, split_faces, NetFace};
        let normals = [Vec3::Y, -Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z];
        let normal_of = |f: NetFace| normals[(0..6).find(|&d| face_for_dir(d) == f).unwrap()];
        // ON +Z'de; ona bakanin (bakis -ON) sagi SAG yuzu, solu SOL yuzu
        assert_eq!(normal_of(NetFace::Front), Vec3::Z);
        let right_of_viewer = (-normal_of(NetFace::Front)).cross(Vec3::Y);
        assert_eq!(normal_of(NetFace::Right), right_of_viewer);
        assert_eq!(normal_of(NetFace::Left), -right_of_viewer);
        assert_eq!(normal_of(NetFace::Back), -Vec3::Z);

        let n = 8;
        let tiles = split_faces(&colored_net(n, 3 * n, 4 * n)).unwrap();
        let mut vol = vec![AIR; (PAD * CH * PAD) as usize];
        vol[pidx(5, 10, 7)] = FURNACE;
        let out = build_full_mesh(&vol, 0, 0, CH - 1);
        let center = vec3(5.0, 10.0, 7.0);
        let mut seen = 0;
        for m in &out.opaque {
            let dir = m.dir as usize;
            assert_eq!(m.tex, (FURNACE, m.dir), "her yon kendi dokusunu kullanmali");
            let tile = tiles[dir].as_ref().unwrap();
            let face = face_for_dir(dir);
            // Isaretin (acinimdaki resmin sol-ust ceyregi) dokudaki yeri; ALT
            // aynali oldugu icin orada sol-altta. Karsi ceyrek yuzun rengi.
            let quarter = |q: u32| if q == 0 { n / 4 } else { 3 * n / 4 };
            let (qu, qv) = [(0, 0), (0, 1), (1, 0), (1, 1)]
                .into_iter()
                .find(|&(a, b)| px(tile, quarter(a), quarter(b)) == MARK)
                .expect("isaret yok");
            assert_eq!((qu, qv), (0, if face == NetFace::Down { 1 } else { 0 }));
            assert_eq!(px(tile, quarter(1 - qu), quarter(1 - qv)), face_color(face));
            let uv = |q: u32| if q == 0 { 0.25 } else { 0.75 };
            // Isaretin dunyadaki yeri (kose UV'leri 0 / 1)
            let at = |u: f32, v: f32| {
                m.vertices.iter().fold(Vec3::ZERO, |acc, vx| {
                    let (cu, cv) = (vx.tex[0] as f32 - 128.0, vx.tex[1] as f32 - 128.0);
                    acc + Vec3::from(vx.pos) * (1.0 - (u - cu).abs()) * (1.0 - (v - cv).abs())
                })
            };
            let p = at(uv(qu), uv(qv)) - center;
            let left = normal_of(NetFace::Left);
            match face {
                // Resmin ustu ARKA tarafta (ON altta), solu SOL tarafta
                NetFace::Up => assert!(p.dot(normal_of(NetFace::Back)) > 0.0 && p.dot(left) > 0.0, "{p}"),
                // Resmin ustu ON tarafta, solu SOL tarafta
                NetFace::Down => assert!(p.dot(normal_of(NetFace::Front)) > 0.0 && p.dot(left) > 0.0, "{p}"),
                _ => {
                    // Yan yuz: isaret ustte ve disaridan bakanin solunda
                    let viewer_left = -(-normals[dir]).cross(Vec3::Y);
                    assert!(p.y > 0.0 && p.dot(viewer_left) > 0.0, "{face:?} {p}");
                }
            }
            seen += 1;
        }
        assert_eq!(seen, 6);
    }

    /// 512'lik dunyada dunyanin tepesine kadar direk: yan yuzler 64 bloktan
    /// uzun birlestirilmez (UV bayti tasmaz), en ustteki blogun ust yuzu var.
    #[test]
    fn tall_pillar_sides_are_split_and_top_is_drawn() {
        let mut vol = vec![AIR; (PAD * CH * PAD) as usize];
        for y in 0..CH {
            vol[pidx(5, y, 5)] = STONE;
        }
        let out = build_full_mesh(&vol, 0, 0, CH - 1);
        let mut side_total = 0.0;
        let mut top_y = f32::MIN;
        for m in &out.opaque {
            for q in m.vertices.chunks(4) {
                for v in q {
                    assert!(v.tex[0] > 0 && v.tex[0] < 255 && v.tex[1] > 0 && v.tex[1] < 255, "UV tasti: {:?}", v.tex);
                }
                if m.dir >= 2 {
                    let (lo, hi) = q.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.pos[1]), b.max(v.pos[1])));
                    assert!(hi - lo <= MAX_MERGE as f32);
                    side_total += hi - lo;
                }
                if m.dir == 0 {
                    top_y = top_y.max(q[0].pos[1]);
                }
            }
        }
        assert_eq!(side_total, 4.0 * CH as f32, "4 yan yuz, her biri dunyanin boyu");
        assert_eq!(top_y, CH as f32 - 0.5);
        // Kisa hacim (dolu kisim kadar) ayni sonucu verir: ustu hava sayilir
        let short: Vec<u8> = vol[..(PAD * 20 * PAD) as usize].to_vec();
        let a = build_full_mesh(&short, 0, 0, CH - 1);
        let b = build_full_mesh(&vol[..(PAD * 20 * PAD) as usize], 0, 0, 19);
        let count = |o: &MeshOutput| o.opaque.iter().map(|m| m.vertices.len()).sum::<usize>();
        assert_eq!(count(&a), count(&b));
    }

    /// 12 baytlik GPU vertex'i: shader'in hesapladigi konum (decode_pos, render.rs
    /// CHUNK_VERTEX ile ayni islem sirasi) uretilen f32 konumla BIT BIT ayni:
    /// tam detay, butun LOD adimlari (agac, duvar, su dahil) ve her yukseklikte su.
    #[test]
    fn compact_vertex_positions_are_bit_exact() {
        fn check(out: MeshOutput) -> usize {
            let mut opaque: Vec<&RawMesh> = out.opaque.iter().collect();
            opaque.sort_by_key(|m| draw_order(m));
            let expected: Vec<([f32; 3], u8, [u8; 2])> = opaque
                .iter()
                .copied()
                .chain(out.water.iter())
                .flat_map(|m| m.vertices.iter().map(|v| (v.pos, v.color[0], [v.tex[0], v.tex[1]])))
                .collect();
            let packed = pack_geometry(out);
            assert_eq!(packed.vertices.len(), expected.len());
            for (v, (pos, shade, uv)) in packed.vertices.iter().zip(&expected) {
                let got = v.decode_pos(packed.origin);
                for k in 0..3 {
                    assert_eq!(got[k].to_bits(), pos[k].to_bits(), "{got:?} != {pos:?} (koken {:?})", packed.origin);
                }
                assert_eq!(v.shade(), *shade);
                assert_eq!([v.tex()[0], v.tex()[1]], *uv);
            }
            expected.len()
        }
        let seed = 9;
        let mut world = World::new(seed);
        let mut total = 0;
        for (cx, cz) in [(0, 0), (-3, 5), (40, -77), (-2000, 1500)] {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (x, z) = (cx + dx, cz + dz);
                    world.accept_generated(x, z, gen_chunk_data(x, z, seed.into()).blocks);
                }
            }
            let vol = world.padded_volume(cx, cz).unwrap();
            let max_y = world.chunks[&(cx, cz)].max_y;
            total += check(build_full_mesh(&vol, cx, cz, max_y));
            for step in LOD_STEPS[1..].iter() {
                for leaf in 0..3 {
                    total += check(super::super::lod::build_lod_mesh(None, cx, cz, seed.into(), *step, leaf));
                }
            }
        }
        assert!(total > 1000);
        // Her yukseklikte su yuzeyi (y + 0.4) ve en uc koseler
        let mut vol = vec![AIR; (PAD * CH * PAD) as usize];
        for y in 0..CH - 1 {
            vol[pidx(y % 16, y, (y / 16) % 16)] = WATER;
        }
        for y in 0..CH {
            vol[pidx(15, y, 15)] = STONE;
        }
        for (cx, cz) in [(0, 0), (-1, -1), (60000, -60000)] {
            let out = build_full_mesh(&vol, cx, cz, CH - 1);
            assert!(!out.water.is_empty());
            check(out);
        }
    }

    #[test]
    fn packing_encodes_uv_atlas_and_indices() {
        let mut b = MeshBuilder::new();
        // 5 blokluk birlestirilmis yuz ve negatif UV'li (LOD duvari) bir yuz
        b.quad_uv(
            [[0.0; 3], [0.0, 1.0, 0.0], [5.0, 1.0, 0.0], [5.0, 0.0, 0.0]],
            [[0.0, 0.0], [0.0, 1.0], [5.0, 1.0], [5.0, 0.0]],
            Color::new(0.8, 0.8, 0.8, 1.0),
        );
        b.quad_uv([[0.0; 3]; 4], [[0.0, -20.0], [0.0, 3.0], [8.0, 3.0], [8.0, -20.0]], WHITE);
        let vertices = b.finish();
        let packed = pack_geometry(MeshOutput {
            light: Vec::new(),
            specials: Vec::new(),
            opaque: vec![RawMesh { tex: (STONE, 2), dir: 2, vertices }],
            water: Vec::new(),
        });
        // 8 bayt konum / doku + 4 bayt isik
        assert_eq!(std::mem::size_of::<ChunkVertex>(), 12);
        let v = &packed.vertices;
        assert_eq!((v[2].tex()[0], v[2].tex()[1]), (128 + 5, 128 + 1));
        assert_eq!(v[4].tex()[1], 128 - 20);
        assert_eq!(v[0].shade(), 204);
        assert_eq!(v[2].decode_pos(packed.origin), [5.0, 1.0, 0.0]);
        let cell = atlas_cell((STONE, 2));
        assert!(v.iter().all(|x| x.tex()[2] == cell[0] && x.tex()[3] == cell[1]));
        // Ortak dortgen indeksleri: iki dortgen = 12 indeks
        assert_eq!(quad_indices::<u16>(2), vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]);
        assert_eq!(packed.opaque, vec![DrawRange { dir: 2, start: 0, count: 12, cut: false }]);
        assert!(packed.water.is_none());
    }
}
