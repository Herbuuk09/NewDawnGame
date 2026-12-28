//! Arazi basamaklari: dogal zeminin yukseldigi yerlerin kiminde, obek obek, yarim
//! blok yuksek, yarim blok derin bir basamak durur (cimende topragi gorunur; kum, tas
//! ve kar kendi dokusunda).
//!
//! Basamak bir blok degildir: kayda ve aga girmez, yerinde duran dogal
//! bloklardan cikarilir. Cizim (`add_steps`) ve carpisma (physics) ayni `mask`i
//! kullanir; yandaki blok kirilinca basamak da kalkar.
use super::mesh::{is_cube, shade_color, shows_behind, CornerLight, MeshBuilder};
use super::terrain::value_noise;
use super::*;

/// Basamagin boyu (blok)
pub const HEIGHT: f32 = 0.5;
/// Cimen basamagin yaninda gorunen yesil kenar (doku pikseli)
const LIP: i32 = 2;

/// Arazi uretiminin zemine koydugu blok mu
fn is_ground(b: u8) -> bool {
    matches!(b, GRASS | DIRT | SAND | STONE | SNOW | COAL_ORE | IRON_ORE)
}

/// Bu sutunda basamak cikabilir mi: obekler birkac blok genis, araziyle birlikte
/// sabit; aralarda zemin duz blok kalir
pub fn grows_at(x: i32, z: i32, seed: u32) -> bool {
    value_noise(x as f32 * 0.16, z as f32 * 0.16, seed.wrapping_add(7070)) > 0.56
}

/// `c` hucresinin basamakli ceyrekleri: bit (x yarisi) + 2 * (z yarisi).
/// `height` sutunun uretilmis yuksekligi: oyuncunun yaptigi yapilarin onunde
/// ve kazilan yerlerde basamak cikmaz.
pub fn mask(get: impl Fn(i32, i32, i32) -> u8, height: impl Fn(i32, i32) -> i32, (x, y, z): Cell) -> u8 {
    if !matches!(get(x, y - 1, z), GRASS | SAND | STONE | SNOW) || !matches!(get(x, y, z), AIR | SHORT_GRASS | TALL_GRASS) {
        return 0;
    }
    // Yukseklik hesabi pahali: once bloklara bakilir
    const AROUND: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];
    let mut rises = AROUND.map(|(dx, dz)| is_ground(get(x + dx, y, z + dz)));
    if rises == [false; 8] || height(x, z) != y - 1 {
        return 0;
    }
    for (rise, (dx, dz)) in rises.iter_mut().zip(AROUND) {
        *rise = *rise && height(x + dx, z + dz) >= y;
    }
    (0..4).filter(|&i| rises[i & 1] || rises[2 + (i >> 1)] || rises[4 + i]).fold(0, |m, i| m | 1 << i)
}

/// Basamak yuzu; olculer doku pikseli (1/16 blok), chunk kosesine gore.
/// Ust yuzde a = x, b = z, plane = y; yanlarda a = yatay eksen, b = y.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Rect {
    block: u8,
    dir: usize,
    plane: i32,
    a: [i32; 2],
    b: [i32; 2],
    /// Koselerin isigi: (a0, b0), (a0, b1), (a1, b1), (a1, b0)
    light: CornerLight,
}

impl Rect {
    /// Koseler ve doku koordinatlari (kose sirasi mesh'in oteki yuzleriyle ayni)
    fn quad(&self) -> ([[f32; 3]; 4], [[f32; 2]; 4], CornerLight) {
        let ([a0, a1], [b0, b1]) = (self.a, self.b);
        let mut corners = [(a0, b0, 0), (a0, b1, 1), (a1, b1, 2), (a1, b0, 3)];
        // -X ve +Z'nin sag kenari uzak uctur (bkz. mesh::side_uv)
        let flip = matches!(self.dir, 3 | 4);
        if flip {
            corners = [corners[3], corners[2], corners[1], corners[0]];
        }
        let start = |v: i32| v.div_euclid(16) * 16;
        let place = |v: i32| v as f32 / 16.0 - 0.5;
        // Yesil kenar cimenin yan dokusunun ust satirlaridir
        let lift = if self.block == GRASS { 8 } else { 0 };
        (
            corners.map(|(a, b, _)| match self.dir {
                0 => [a, self.plane, b],
                2 | 3 => [self.plane, b, a],
                _ => [a, b, self.plane],
            })
            .map(|p| p.map(place)),
            corners.map(|(a, b, _)| match self.dir {
                0 => [a - start(a0), b - start(b0)],
                _ => [if flip { a - start(a0) } else { start(a1 + 15) - a }, start(b0) + 16 - b - lift],
            })
            .map(|t| t.map(|v| v as f32)),
            corners.map(|(_, _, i)| self.light[i]),
        )
    }
}

/// Uc uca gelen, esit isikli yuzleri tek yuzde toplar: once a, sonra b boyunca
fn merge(rects: &mut Vec<Rect>) {
    // UV'ler bir bayta sigar (+-127 piksel)
    const LONGEST: i32 = 96;
    let flat = |r: &Rect| r.light == [r.light[0]; 4];
    for along_b in [false, true] {
        let ends = |r: &Rect| if along_b { (r.b, r.a) } else { (r.a, r.b) };
        rects.sort_unstable_by_key(|r| (r.block, r.dir, r.plane, ends(r).1, ends(r).0));
        rects.dedup_by(|next, kept| {
            let (n, k) = (ends(next), ends(kept));
            let joins = (next.block, next.dir, next.plane, n.1, next.light) == (kept.block, kept.dir, kept.plane, k.1, kept.light)
                && flat(kept)
                && n.0[0] == k.0[1]
                && n.0[1] - k.0[0] <= LONGEST;
            if joins {
                if along_b { kept.b[1] = next.b[1] } else { kept.a[1] = next.a[1] }
            }
            joins
        });
    }
}

/// Bir hucrenin basamaginin ustu ve yanlari. `light`: hucrenin kose isiklari
/// (ust yuz sirasi); `beside(dx, dz)`: yandaki hucrenin ayni hizadaki basamagi
/// (dolu blokta 15).
fn faces((x, y, z): Cell, mask: u8, ground: u8, light: CornerLight, beside: impl Fn(i32, i32) -> u8, rects: &mut Vec<Rect>) {
    let (x, y, z) = (x * 16, y * 16, z * 16);
    let top = y + (HEIGHT * 16.0) as i32;
    // Hucre icindeki noktanin isigi: koselerden, zeminin kendi isigiyla ayni gecis
    let lit = |px: i32, pz: i32| -> [u8; 2] {
        let (tx, tz) = (px as f32 / 16.0, pz as f32 / 16.0);
        [0, 1].map(|k| {
            let l = light.map(|c| c[k] as f32);
            let (a, b) = (l[0] + (l[3] - l[0]) * tx, l[1] + (l[2] - l[1]) * tx);
            (a + (b - a) * tz).round() as u8
        })
    };
    let has = |m: u8, hx: i32, hz: i32| m >> (hx + 2 * hz) & 1 == 1;
    // Dolu yarilarin kapladigi aralik
    let span = |open: [bool; 2]| (open != [false; 2]).then_some([if open[0] { 0 } else { 8 }, if open[1] { 16 } else { 8 }]);
    for row in 0..2 {
        if let Some([a0, a1]) = span([has(mask, 0, row), has(mask, 1, row)]) {
            let (b0, b1) = (row * 8, row * 8 + 8);
            let light = [lit(a0, b0), lit(a0, b1), lit(a1, b1), lit(a1, b0)];
            rects.push(Rect { block: ground, dir: 0, plane: top, a: [x + a0, x + a1], b: [z + b0, z + b1], light });
        }
    }
    for dir in 2..6usize {
        let sign = if dir % 2 == 0 { 1 } else { -1 };
        let along_z = dir < 4;
        let next = if along_z { beside(sign, 0) } else { beside(0, sign) };
        for line in 0..2 {
            let front = line + sign;
            let covering = if (0..2).contains(&front) { mask } else { next };
            let at = |m: u8, l: i32, a: i32| if along_z { has(m, l, a) } else { has(m, a, l) };
            let Some([a0, a1]) = span([0, 1].map(|a| at(mask, line, a) && !at(covering, front & 1, a))) else {
                continue;
            };
            let plane = (line + (sign > 0) as i32) * 8;
            let [l0, l1] = [a0, a1].map(|a| if along_z { lit(plane, a) } else { lit(a, plane) });
            let (base, across) = if along_z { (z, x) } else { (x, z) };
            let mut side = |block: u8, b: [i32; 2]| {
                rects.push(Rect { block, dir, plane: across + plane, a: [base + a0, base + a1], b, light: [l0, l0, l1, l1] })
            };
            if ground == GRASS {
                side(GRASS, [top - LIP, top]);
                side(DIRT, [y, top - LIP]);
            } else {
                side(ground, [y, top]);
            }
        }
    }
}

/// Chunk'in butun basamaklari. `get` ve `light` chunk'a gore konum alir;
/// yuzler `builders`a yonuyle girer.
pub(super) fn add_steps(
    get: impl Fn(i32, i32, i32) -> u8,
    light: impl Fn(Cell) -> CornerLight,
    (cx, cz): (i32, i32),
    terrain: Terrain,
    builders: &mut FastMap<(u8, u8), MeshBuilder>,
) {
    // Komsu hucrelerin basamaklari icin iki blok kenar payi
    const W: i32 = 20;
    let heights: Vec<i32> = (0..W * W).map(|i| terrain_height(cx * 16 + i % W - 2, cz * 16 + i / W - 2, terrain)).collect();
    let height = |x: i32, z: i32| heights[((z + 2) * W + x + 2) as usize];
    let step = |c: Cell| if grows_at(cx * 16 + c.0, cz * 16 + c.2, terrain.seed) { mask(&get, height, c) } else { 0 };
    let mut rects = Vec::new();
    for z in 0..16 {
        for x in 0..16 {
            let y = height(x, z) + 1;
            let m = step((x, y, z));
            if m == 0 {
                continue;
            }
            let beside = |dx: i32, dz: i32| {
                let b = get(x + dx, y, z + dz);
                if is_cube(b) && !shows_behind(b) { 15 } else { step((x + dx, y, z + dz)) }
            };
            faces((x, y, z), m, get(x, y - 1, z), light((x, y, z)), beside, &mut rects);
        }
    }
    merge(&mut rects);
    for r in &rects {
        let (corners, uv, light) = r.quad();
        let builder = builders.entry((r.block, r.dir as u8)).or_insert_with(MeshBuilder::new);
        let start = builder.v.len();
        let base = [(cx * 16) as f32, 0.0, (cz * 16) as f32];
        builder.quad_uv_lit(corners.map(|p| [p[0] + base[0], p[1], p[2] + base[2]]), uv, shade_color(r.dir), light);
        builder.v[start..].iter_mut().for_each(|v| v.tex[2] = crate::render::FINE_UV);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Duz zemin (y = 9), `high` sutunlari bir blok yuksek
    fn mask_of(high: &[(i32, i32)], natural: bool) -> u8 {
        let is_high = |x: i32, z: i32| high.contains(&(x, z));
        let get = |x: i32, y: i32, z: i32| match y - is_high(x, z) as i32 {
            ..9 => DIRT,
            9 => GRASS,
            _ => AIR,
        };
        mask(get, |x, z| 9 + (natural && is_high(x, z)) as i32, (0, 10, 0))
    }

    #[test]
    fn steps_follow_the_natural_rise() {
        assert_eq!(mask_of(&[], true), 0);
        assert_eq!(mask_of(&[(1, 0)], true), 0b1010);
        assert_eq!(mask_of(&[(0, -1)], true), 0b0011);
        // Ic kose, dis kose
        assert_eq!(mask_of(&[(1, 0), (0, 1)], true), 0b1110);
        assert_eq!(mask_of(&[(1, 1)], true), 0b1000);
        // Oyuncunun koydugu blogun onunde cikmaz
        assert_eq!(mask_of(&[(1, 0)], false), 0);
    }

    #[test]
    fn steps_grow_only_in_patches() {
        let n = (0..40_000).filter(|i| grows_at(i % 200, i / 200, 5)).count();
        assert!((10_000..18_000).contains(&n), "{n}");
    }

    #[test]
    fn faces_look_outward_hide_shared_sides_and_merge() {
        let mut rects = Vec::new();
        // z boyunca uc hucre, +X yarisi basamak; +X'te dolu blok
        for z in 0..3 {
            let beside = |dx: i32, dz: i32| match (dx, z + dz) {
                (1, _) => 15,
                (0, 0..3) => 0b1010,
                _ => 0,
            };
            faces((0, 10, z), 0b1010, GRASS, [[60, 0]; 4], beside, &mut rects);
        }
        merge(&mut rects);
        let mut seen: Vec<_> = rects.iter().map(|r| (r.dir, r.block, r.a[1] - r.a[0], r.b[1] - r.b[0])).collect();
        seen.sort_unstable();
        // Ust ve on yuz boydan boya tek parca; yanda yesil kenar ve toprak
        assert_eq!(
            seen,
            [(0, GRASS, 8, 48), (3, GRASS, 48, 2), (3, DIRT, 48, 6), (4, GRASS, 8, 2), (4, DIRT, 8, 6), (5, GRASS, 8, 2), (5, DIRT, 8, 6)]
        );
        for r in &rects {
            let (p, uv, _) = r.quad();
            let [a, b, c, _] = p.map(Vec3::from);
            let out = [Vec3::Y, -Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z][r.dir];
            assert!((b - a).cross(c - a).normalize().dot(out) > 0.99, "{r:?}");
            assert!(p.iter().all(|p| (0.0..=0.5).contains(&p[0]) && (9.5..=10.0).contains(&p[1])));
            assert!(uv.iter().flatten().all(|v| (0.0..127.0).contains(v)));
        }
    }
}
