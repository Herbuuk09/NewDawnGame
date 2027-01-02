//! Voxel isik hacmi: oyuncunun cevresindeki 8 x 8 chunk'in (128 x 128 x 128
//! blok) rengi ve isigi, iki duz dokuda. Son islem (postfx.rs) bununla isigin
//! bloklardan sekmesini (voxel cone tracing) ve sisi, chunk shader'i sudaki
//! yansimayi (isin izleme) hesaplar.
//!
//! Her chunk dokuda kendi 320 x 128'lik dortgeninde durur; yeri koordinatinin
//! 8'e gore kalanidir: oyuncu yururken yalnizca yeni gelen chunk'lar yuklenir.
//! Dortgenin icinde uc seviye var: 1, 2 ve 4 blokluk hucreler.
use super::BlockAtlas;
use crate::blocks::LEAVES;
use crate::world::light::{block_of, opacity, sky_of};
use crate::world::{idx, Chunk, World};
use macroquad::miniquad;
use macroquad::prelude::*;

/// Hacmin eni (chunk) ve yuksekligi (blok)
const SPAN: i32 = 8;
const HEIGHT: usize = 128;
const RECT: (usize, usize) = (320, 128);
/// Bir karede yuklenen en fazla chunk
const PER_FRAME: usize = 2;

/// Shader'lara eklenen okuma islevleri. `Vox`: xy hacmin baslangici (cizim
/// kokune gore, x ve z), zw cizim kokunun 128'e gore kalani.
/// Seviye 0 / 1 / 2: hucre 1 / 2 / 4 blok. Hucre: floor(konum + 0.5).
pub const VOXEL_GLSL: &str = r#"
uniform sampler2D VoxColor; // rgb: blogun rengi (bos hucrede rg isigi, b icindeki bos kupun eni), a: doluluk
uniform sampler2D VoxLight; // r: gokyuzu, g: blok isigi
uniform highp vec4 Vox;

bool vox_inside(vec3 cell) {
    return cell.x >= Vox.x && cell.z >= Vox.y && cell.x < Vox.x + 128.0 && cell.z < Vox.y + 128.0
        && cell.y >= 0.0 && cell.y < 128.0;
}
// Hacim oyuncuyla 16 blokluk adimlarla kayar: kenari gorunmesin diye etkiler
// kameradan `from`..`to` blok arasinda soner. 1 = yakin, 0 = hacim kullanilmaz.
// Hacmin kenari her yonde en az 56 blok uzakta.
float vox_near(vec3 p, vec3 eye, float from, float to) {
    vec2 d = abs(p.xz - eye.xz);
    return 1.0 - smoothstep(from, to, max(d.x, d.y));
}
highp vec2 vox_uv(vec3 cell, float level) {
    highp vec3 c = vec3(mod(cell.x + Vox.z, 128.0), cell.y, mod(cell.z + Vox.w, 128.0));
    highp vec2 chunk = floor(c.xz / 16.0);
    float size = level < 0.5 ? 1.0 : (level < 1.5 ? 2.0 : 4.0);
    float n = 16.0 / size;
    float row = level < 0.5 ? 16.0 : 8.0;
    vec2 at = level < 0.5 ? vec2(0.0) : (level < 1.5 ? vec2(256.0, 0.0) : vec2(256.0, 64.0));
    highp vec3 l = floor(vec3(c.x - chunk.x * 16.0, c.y, c.z - chunk.y * 16.0) / size);
    at += vec2(mod(l.y, row) * n + l.x, floor(l.y / row) * n + l.z);
    return (chunk * vec2(320.0, 128.0) + at + 0.5) / vec2(2560.0, 1024.0);
}
#if __VERSION__ >= 130
// Ayni yer, tam sayilarla (islem sayisi ucte biri)
vec4 vox_color(vec3 cell, float level) {
    ivec3 c = ivec3(cell + vec3(Vox.z, 0.0, Vox.w));
    c.xz &= 127;
    int l = int(level);
    int n = 4 - l;
    int row = l == 0 ? 4 : 3;
    ivec3 q = ivec3(c.x & 15, c.y, c.z & 15) >> l;
    ivec2 at = ivec2(l == 0 ? 0 : 256, l == 2 ? 64 : 0) + ivec2(((q.y & ((1 << row) - 1)) << n) + q.x, ((q.y >> row) << n) + q.z);
    return texelFetch(VoxColor, ivec2(c.x >> 4, c.z >> 4) * ivec2(320, 128) + at, 0);
}
#else
vec4 vox_color(vec3 cell, float level) { return texture2D(VoxColor, vox_uv(cell, level)); }
#endif
"#;

/// Bu karenin hacmi (shader'lara gider)
#[derive(Clone, Copy, Debug)]
pub struct VoxelFrame {
    pub color: miniquad::TextureId,
    pub light: miniquad::TextureId,
    pub vox: Vec4,
    /// Hacimde bu yuksekligin ustu bostur
    pub top: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct Tile {
    key: (i32, i32),
    /// Yuklenen surum; None: bos (chunk henuz hazir degil)
    version: Option<u32>,
    /// En yuksek dolu blogun ustu
    top: u32,
}

#[derive(Default)]
pub struct VoxelVolume {
    textures: Option<(miniquad::TextureId, miniquad::TextureId)>,
    tiles: Vec<Option<Tile>>,
    world: u32,
    atlas: Option<miniquad::TextureId>,
    colors: Vec<[u8; 3]>,
    /// Bos chunk'in iki dortgeni (acik gokyuzu)
    open: (Vec<u8>, Vec<u8>),
}

impl VoxelVolume {
    /// Oyuncunun cevresindeki degisen chunk'lari yukler (karede en cok PER_FRAME)
    pub fn update(&mut self, world: &World, atlas: &BlockAtlas, camera: Vec3, rel: Vec3) -> VoxelFrame {
        let atlas_id = atlas.texture.raw_miniquad_id();
        if self.atlas != Some(atlas_id) {
            self.colors = atlas.block_colors();
            self.atlas = Some(atlas_id);
            self.tiles.clear();
        }
        if self.world != world.id || self.tiles.is_empty() {
            self.world = world.id;
            self.tiles = vec![None; (SPAN * SPAN) as usize];
        }
        let (color, light) = *self.textures.get_or_insert_with(|| {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let mut make = || {
                ctx.new_render_texture(miniquad::TextureParams {
                    width: (RECT.0 as i32 * SPAN) as u32,
                    height: (RECT.1 as i32 * SPAN) as u32,
                    min_filter: miniquad::FilterMode::Nearest,
                    mag_filter: miniquad::FilterMode::Nearest,
                    ..Default::default()
                })
            };
            (make(), make())
        });
        let (fx, fz) = (first_chunk(camera.x), first_chunk(camera.z));
        let mut todo: Vec<(i32, i32, (i32, i32))> = Vec::new();
        for z in fz..fz + SPAN {
            for x in fx..fx + SPAN {
                let old = self.tiles[slot(x, z)].filter(|t| t.key == (x, z));
                let ready = world.chunks.get(&(x, z)).filter(|c| usable(c)).map(|c| c.version);
                let urgent = match (old, ready) {
                    (None, _) => 0,
                    (Some(t), Some(v)) if t.version != Some(v) => 1,
                    _ => continue,
                };
                let d = (x * 16 + 8 - camera.x as i32).pow(2) + (z * 16 + 8 - camera.z as i32).pow(2);
                todo.push((urgent, d, (x, z)));
            }
        }
        todo.sort_unstable();
        let upload = |key: (i32, i32), c: &[u8], l: &[u8]| {
            let (x, y) = (key.0.rem_euclid(SPAN) * RECT.0 as i32, key.1.rem_euclid(SPAN) * RECT.1 as i32);
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.texture_update_part(color, x, y, RECT.0 as i32, RECT.1 as i32, c);
            ctx.texture_update_part(light, x, y, RECT.0 as i32, RECT.1 as i32, l);
        };
        // Sirasi gelmeyen yerde 128 blok otedeki chunk duruyor: okunursa siyah ve
        // kirmizi lekeler cikar. Kendi chunk'i gelene dek bos sayilir.
        if self.open.0.is_empty() {
            self.open = pack(world, (0, 0), None, &self.colors);
        }
        for &(_, _, key) in todo.iter().skip(PER_FRAME).filter(|t| t.0 == 0) {
            upload(key, &self.open.0, &self.open.1);
            self.tiles[slot(key.0, key.1)] = Some(Tile { key, version: None, top: 0 });
        }
        for &(_, _, key) in todo.iter().take(PER_FRAME) {
            let chunk = world.chunks.get(&key).filter(|c| usable(c));
            let (c, l) = pack(world, key, chunk, &self.colors);
            upload(key, &c, &l);
            self.tiles[slot(key.0, key.1)] = Some(Tile { key, version: chunk.map(|c| c.version), top: filled_top(&c) });
        }
        VoxelFrame {
            color,
            light,
            top: self.tiles.iter().flatten().map(|t| t.top).max().unwrap_or(0) as f32,
            vox: vec4(
                (fx * 16) as f32 - rel.x,
                (fz * 16) as f32 - rel.z,
                (rel.x as i32).rem_euclid(128) as f32,
                (rel.z as i32).rem_euclid(128) as f32,
            ),
        }
    }

    pub fn release(&mut self) {
        if let Some((a, b)) = self.textures.take() {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.delete_texture(a);
            ctx.delete_texture(b);
        }
        self.tiles.clear();
    }
}

/// Pencere kamerayi ortalar: her yonde en az 56 blok
fn first_chunk(v: f32) -> i32 {
    (v / 16.0).round() as i32 - SPAN / 2
}

fn slot(x: i32, z: i32) -> usize {
    (z.rem_euclid(SPAN) * SPAN + x.rem_euclid(SPAN)) as usize
}

/// Bloklari ve isigi hazir, bekleyen degisikligi yok
fn usable(c: &Chunk) -> bool {
    c.is_full() && !c.light.is_empty() && !c.dirty
}

/// Isini durduran blok
fn fills(b: u8) -> bool {
    b == LEAVES || opacity(b).is_none()
}

/// Seviyenin dortgendeki yeri: (baslangic x, y, hucre sayisi, satirdaki kat)
const LEVELS: [(usize, usize, usize, usize); 3] = [(0, 0, 16, 16), (256, 0, 8, 8), (256, 64, 4, 8)];

fn texel(level: usize, x: usize, y: usize, z: usize) -> usize {
    let (ox, oy, n, row) = LEVELS[level];
    ((oy + y / row * n + z) * RECT.0 + ox + y % row * n + x) * 4
}

/// Chunk'in iki dortgeni: (renk + doluluk, isik)
fn pack(world: &World, key: (i32, i32), chunk: Option<&Chunk>, colors: &[[u8; 3]]) -> (Vec<u8>, Vec<u8>) {
    let size = RECT.0 * RECT.1 * 4;
    let (mut color, mut light) = (vec![0u8; size], vec![0u8; size]);
    let open = [255, 0, 0, 255];
    let level = |l: u8| [sky_of(l) * 17, block_of(l) * 17, 0, 255];
    for y in 0..HEIGHT {
        for z in 0..16 {
            for x in 0..16 {
                let o = texel(0, x, y, z);
                let i = idx(x as i32, y as i32, z as i32);
                let Some((c, &b)) = chunk.and_then(|c| Some((c, c.blocks.get(i)?))) else {
                    light[o..o + 4].copy_from_slice(&open);
                    color[o..o + 4].copy_from_slice(&[open[0], open[1], 0, 0]);
                    continue;
                };
                let lit = |x: i32, y: i32, z: i32| {
                    if (0..16).contains(&x) && (0..16).contains(&z) && y >= 0 {
                        c.light.get(idx(x, y, z)).copied().unwrap_or(0xF0)
                    } else {
                        world.light_at(key.0 * 16 + x, y, key.1 * 16 + z)
                    }
                };
                let (x, y, z) = (x as i32, y as i32, z as i32);
                if !fills(b) {
                    let l = level(lit(x, y, z));
                    light[o..o + 4].copy_from_slice(&l);
                    // Bos hucrenin rengi yoktur: yerinde isigi durur, shader tek dokuyu okur
                    color[o..o + 4].copy_from_slice(&[l[0], l[1], 0, 0]);
                    continue;
                }
                let [r, g, bl] = colors.get(b as usize).copied().unwrap_or([128; 3]);
                color[o..o + 4].copy_from_slice(&[r, g, bl, 255]);
                // Dolu hucre: yuzlerine dusen en parlak isik
                let (mut sky, mut blk) = (0, 0);
                for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                    let l = lit(x + dx, y + dy, z + dz);
                    sky = sky.max(sky_of(l));
                    blk = blk.max(block_of(l));
                }
                light[o..o + 4].copy_from_slice(&[sky * 17, blk * 17, 0, 255]);
            }
        }
    }
    mark_empty(&mut color);
    // Kaba seviyeler: 2 x 2 x 2 ortalama (renk doluluga, isik aydinliga gore)
    for l in 1..LEVELS.len() {
        let n = LEVELS[l].2;
        for y in 0..HEIGHT >> l {
            for z in 0..n {
                for x in 0..n {
                    let (mut rgb, mut full, mut lights, mut seen) = ([0u32; 3], 0u32, [0u32; 2], 0u32);
                    for k in 0..8 {
                        let o = texel(l - 1, x * 2 + (k & 1), y * 2 + (k >> 1 & 1), z * 2 + (k >> 2));
                        let a = color[o + 3] as u32;
                        full += a;
                        (0..3).for_each(|i| rgb[i] += color[o + i] as u32 * a);
                        if light[o] as u32 + light[o + 1] as u32 > 0 {
                            seen += 1;
                            (0..2).for_each(|i| lights[i] += light[o + i] as u32);
                        }
                    }
                    let o = texel(l, x, y, z);
                    (0..3).for_each(|i| color[o + i] = (rgb[i] / full.max(1)) as u8);
                    color[o + 3] = (full / 8) as u8;
                    (0..2).for_each(|i| light[o + i] = (lights[i] / seen.max(1)) as u8);
                    light[o + 3] = 255;
                }
            }
        }
    }
    (color, light)
}

/// `pack`in renk dortgenindeki en yuksek dolu hucrenin ustu
fn filled_top(color: &[u8]) -> u32 {
    let full = |y: &usize| (0..256).any(|i| color[texel(0, i % 16, *y, i / 16) + 3] != 0);
    (0..HEIGHT).rev().find(full).map_or(0, |y| y as u32 + 1)
}

/// Bos hucrelere, icinde durduklari en buyuk bos kupun enini (1..16 blok; yeri
/// kendi enine hizali) yazar: isin boslukta blok blok ilerlemez
fn mark_empty(color: &mut [u8]) {
    let n = 16;
    let mut empty: Vec<bool> = (0..n * n * HEIGHT).map(|i| color[texel(0, i % n, i / (n * n), i / n % n) + 3] == 0).collect();
    let mut size = vec![1u8; empty.len()];
    for wide in [2, 4, 8, 16] {
        let half = wide / 2;
        for i in (0..empty.len()).filter(|i| i % n % wide == 0 && i / n % n % wide == 0 && i / (n * n) % wide == 0) {
            // Kupun bilgisi kosesinde durur
            empty[i] = (0..8).all(|k| empty[i + (k & 1) * half + (k >> 1 & 1) * half * n + (k >> 2) * half * n * n]);
            if empty[i] {
                for y in 0..wide {
                    for z in 0..wide {
                        let row = i + y * n * n + z * n;
                        size[row..row + wide].fill(wide as u8);
                    }
                }
            }
        }
    }
    for (i, &s) in size.iter().enumerate() {
        let o = texel(0, i % n, i / (n * n), i / n % n);
        if color[o + 3] == 0 {
            color[o + 2] = s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::{AIR, GRASS, STONE};

    #[test]
    fn levels_do_not_overlap_and_fit() {
        let mut used = vec![false; RECT.0 * RECT.1];
        for (l, &(_, _, n, _)) in LEVELS.iter().enumerate() {
            for y in 0..HEIGHT >> l {
                for z in 0..n {
                    for x in 0..n {
                        let t = texel(l, x, y, z) / 4;
                        assert!(!std::mem::replace(&mut used[t], true), "seviye {l}: {x} {y} {z}");
                    }
                }
            }
        }
    }

    /// Shader'daki `vox_near` en cok 52 blokta biter: hacmin kayan kenarina
    /// ve yeni yuklenen chunk'lara hic ulasmaz
    #[test]
    fn window_edge_stays_beyond_the_fade() {
        for i in -4000..4000 {
            let v = i as f32 * 0.25;
            let start = (first_chunk(v) * 16) as f32;
            assert!(v - start >= 56.0 && start + (SPAN * 16) as f32 - v >= 56.0, "{v}");
        }
    }

    #[test]
    fn empty_cells_know_their_empty_cube() {
        let mut color = vec![0u8; RECT.0 * RECT.1 * 4];
        let solid = [(3, 4, 5), (0, 0, 0), (9, 20, 9), (15, 100, 2)];
        for (x, y, z) in solid {
            color[texel(0, x, y, z) + 3] = 255;
        }
        assert_eq!(filled_top(&color), 101);
        mark_empty(&mut color);
        let clear = |x: usize, y: usize, z: usize, s: usize| solid.iter().all(|&(a, b, c)| a / s != x / s || b / s != y / s || c / s != z / s);
        for y in 0..HEIGHT {
            for z in 0..16 {
                for x in 0..16 {
                    let o = texel(0, x, y, z);
                    if color[o + 3] == 0 {
                        let s = color[o + 2] as usize;
                        assert!(s.is_power_of_two() && s <= 16 && clear(x, y, z, s) && (s == 16 || !clear(x, y, z, s * 2)), "{x} {y} {z}: {s}");
                    }
                }
            }
        }
    }

    #[test]
    fn packs_color_fill_and_light() {
        let world = World::new(1);
        let mut blocks = vec![AIR; 16 * 16 * 64];
        blocks[..16 * 16 * 4].fill(STONE);
        blocks[idx(3, 4, 5)] = GRASS;
        let mut chunk = Chunk::new_full(blocks, false);
        chunk.light = vec![0xF0; 16 * 16 * 64];
        chunk.light[..16 * 16 * 4].fill(0);
        chunk.light[idx(4, 4, 5)] = 0xF7;
        let mut colors = vec![[0; 3]; 256];
        colors[STONE as usize] = [100, 100, 100];
        colors[GRASS as usize] = [40, 160, 30];
        let (c, l) = pack(&world, (0, 0), Some(&chunk), &colors);
        let grass = texel(0, 3, 4, 5);
        assert_eq!(&c[grass..grass + 4], &[40, 160, 30, 255]);
        assert_eq!(&l[grass..grass + 2], &[255, 7 * 17]);
        assert_eq!(c[texel(0, 3, 5, 5) + 3], 0);
        // Tasin icine isik girmez, ustune girer
        assert_eq!(l[texel(0, 8, 1, 8)], 0);
        assert_eq!(l[texel(0, 8, 3, 8)], 255);
        // Kaba seviyeler: tamamen tas, sekizde bir cim
        assert_eq!(c[texel(1, 2, 0, 2) + 3], 255);
        assert_eq!(c[texel(1, 1, 2, 2) + 3], 31);
        assert_eq!(c[texel(2, 0, 0, 0) + 3], 255);
        // Olmayan chunk: acik gokyuzu
        let (c, l) = pack(&world, (0, 0), None, &colors);
        assert_eq!((c[grass + 3], l[grass]), (0, 255));
    }
}
