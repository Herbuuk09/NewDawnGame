//! Esyalarin voxel modelleri: item_shapes'teki bicimler 64'luk izgarada bir kez
//! orulur. Yan yana voxellerin yuzleri tek dortgende birlesir; renkleri ve yumusak
//! golgeleri ortak bir dokuda durur, boylece ince voxel az koseyle cizilir.
//! Envanter simgesi de ayni modelden cikar.
use crate::item_shapes::{has_model, shape, Cell};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Modelin incelikleri (bir birimdeki voxel): yakin, orta, uzak
const LEVELS: [i32; 3] = [64, 32, 20];
/// Yerdeki esyada orta ve uzak inceligin basladigi uzaklik (blok)
const FAR: [f32; 2] = [3.0, 9.0];
const ATLAS_W: usize = 1024;
/// Simgenin bir kez cizildigi boy (piksel)
const ICON: usize = 160;

/// Yuz yonleri; Quad::dir bunun sirasidir
pub const DIRS: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];

pub struct Quad {
    pub corners: [Vec3; 4],
    pub uv: [[f32; 2]; 4],
    pub dir: usize,
    pub color: Color,
}

pub struct Level {
    pub quads: Vec<Quad>,
    /// Mesalenin alevi: dokusuz, parlak cizilir
    pub flame: Vec<Quad>,
}

pub struct Model {
    pub levels: [Level; 3],
    pub icon: Image,
}

struct Models {
    /// Esya numarasina gore; mod esyalari `crystal`i kullanir
    items: HashMap<u8, Model>,
    crystal: Model,
    atlas: Image,
}

static MODELS: OnceLock<Models> = OnceLock::new();

/// Modelleri arka planda orer (oyun acilirken)
pub fn prepare() {
    std::thread::spawn(models);
}

fn models() -> &'static Models {
    MODELS.get_or_init(bake_all)
}

/// Esyanin modeli ve ustune carpilacak renk (bloklarda None)
pub fn find(id: u8) -> Option<(&'static Model, Color)> {
    if !has_model(id) {
        return None;
    }
    let m = models();
    Some(match m.items.get(&id) {
        Some(model) => (model, WHITE),
        None => (&m.crystal, crate::world::face_color(id, 1, 1.0, 1.0)),
    })
}

/// Bu uzakliktan bakilan esyanin inceligi
pub fn level_at(distance: f32) -> usize {
    FAR.iter().filter(|&&d| distance > d).count()
}

/// Butun modellerin ortak dokusu
pub fn texture() -> Texture2D {
    thread_local! {
        static TEXTURE: Texture2D = {
            let t = Texture2D::from_image(&models().atlas);
            t.set_filter(FilterMode::Nearest);
            t
        };
    }
    TEXTURE.with(|t| t.clone())
}

/// Dokuda yeri henuz belli olmayan yuz
struct Patch {
    quad: Quad,
    w: usize,
    h: usize,
    texels: Vec<[u8; 4]>,
}

struct Baked {
    levels: Vec<(Vec<Patch>, Vec<Quad>)>,
    icon: Image,
}

fn bake_all() -> Models {
    // Sifir numarali esya yoktur: mod kristalinin yeri
    let ids: Vec<u8> = std::iter::once(0).chain((1..=255).filter(|&id| has_model(id) && !crate::mods::is_mod_item(id))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 6));
    let mut baked: Vec<(u8, Baked)> = std::thread::scope(|s| {
        let work = || {
            let mut done = Vec::new();
            while let Some(&id) = ids.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                done.push((id, bake(id)));
            }
            done
        };
        let threads: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    let atlas = pack(baked.iter_mut().flat_map(|(_, b)| b.levels.iter_mut()).flat_map(|l| l.0.iter_mut()).collect());
    let model = |b: Baked| {
        let mut levels = b.levels.into_iter().map(|(quads, flame)| Level { quads: quads.into_iter().map(|p| p.quad).collect(), flame });
        Model { levels: std::array::from_fn(|_| levels.next().expect("her incelik orulur")), icon: b.icon }
    };
    let mut items: HashMap<u8, Model> = baked.into_iter().map(|(id, b)| (id, model(b))).collect();
    let crystal = items.remove(&0).expect("kristal orulur");
    Models { items, crystal, atlas }
}

fn bake(id: u8) -> Baked {
    let grids = LEVELS.map(|r| Grid::new(|p| shape(id, p), r));
    Baked { icon: paint_icon(&grids[0], id), levels: grids.iter().map(Grid::mesh).collect() }
}

/// Yuzleri ortak dokuya boylarina gore raf raf dizer ve UV'lerini yazar
fn pack(mut patches: Vec<&mut Patch>) -> Image {
    patches.sort_by_key(|p| std::cmp::Reverse(p.h));
    let (mut x, mut y, mut row) = (0, 0, 0);
    let mut spots = Vec::with_capacity(patches.len());
    for p in &patches {
        if x + p.w > ATLAS_W {
            (x, y, row) = (0, y + row, 0);
        }
        spots.push((x, y));
        x += p.w;
        row = row.max(p.h);
    }
    let height = (y + row).max(1);
    let mut bytes = vec![0; ATLAS_W * height * 4];
    for (p, (x, y)) in patches.into_iter().zip(spots) {
        for (i, texel) in p.texels.iter().enumerate() {
            let at = ((y + i / p.w) * ATLAS_W + x + i % p.w) * 4;
            bytes[at..at + 4].copy_from_slice(texel);
        }
        // Kenar komsu yuzun rengine tasmasin
        let inset = 0.05;
        let (u0, u1) = ((x as f32 + inset) / ATLAS_W as f32, ((x + p.w) as f32 - inset) / ATLAS_W as f32);
        let (v0, v1) = ((y as f32 + inset) / height as f32, ((y + p.h) as f32 - inset) / height as f32);
        p.quad.uv = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    }
    Image { bytes, width: ATLAS_W as u16, height: height as u16 }
}

struct Grid {
    /// Bir birimdeki voxel ve izgaranin kenari
    r: i32,
    n: i32,
    cells: Vec<Option<Cell>>,
}

/// Isinin carptigi voxel, yuzu ve uzakligi (voxel)
type Strike = (IVec3, IVec3, f32);

impl Grid {
    fn new(shape: impl Fn(Vec3) -> Option<Cell>, r: i32) -> Self {
        let n = r + r / 8 + 4;
        let at = |i: i32| (i as f32 + 0.5 - n as f32 * 0.5) / r as f32;
        let cells = (0..n * n * n).map(|i| shape(vec3(at(i % n), at(i / (n * n)), at(i / n % n)))).collect();
        Grid { r, n, cells }
    }

    fn at(&self, p: IVec3) -> Option<Cell> {
        if p.min_element() < 0 || p.max_element() >= self.n {
            return None;
        }
        self.cells[((p.y * self.n + p.z) * self.n + p.x) as usize]
    }

    fn solid(&self, p: IVec3) -> bool {
        self.at(p).is_some_and(|c| !c.glow)
    }

    fn cast(&self, from: Vec3, dir: Vec3, max: f32) -> Option<Strike> {
        // Sifira bolme olmasin
        let dir = dir + 1e-5;
        let inv = dir.recip();
        let (a, b) = (-from * inv, (Vec3::splat(self.n as f32) - from) * inv);
        let enter = a.min(b);
        let start = enter.max_element().max(0.0);
        let end = a.max(b).min_element().min(max);
        if start >= end {
            return None;
        }
        let mut cell = (from + dir * (start + 1e-3)).floor().as_ivec3();
        let step = dir.signum().as_ivec3();
        let mut next = (cell.as_vec3() + dir.signum().max(Vec3::ZERO) - from) * inv;
        let axis = |v: Vec3| if v.x <= v.y && v.x <= v.z { 0 } else if v.y <= v.z { 1 } else { 2 };
        let face = |k: usize| {
            let mut n = IVec3::ZERO;
            n[k] = -step[k];
            n
        };
        let (mut t, mut normal) = (start, face(axis(-enter)));
        loop {
            if self.at(cell).is_some() {
                return Some((cell, normal, t));
            }
            let k = axis(next);
            t = next[k];
            if t > end {
                return None;
            }
            cell[k] += step[k];
            next[k] += inv[k].abs();
            normal = face(k);
        }
    }

    /// Yumusak normal: cevredeki bosluga bakar (basamaklar noktalanmasin)
    fn normal(&self, cell: IVec3, face: IVec3) -> Vec3 {
        let k = (self.r / 16).max(2);
        let mut open = Vec3::ZERO;
        for (y, z, x) in (-k..=k).flat_map(|y| (-k..=k).flat_map(move |z| (-k..=k).map(move |x| (y, z, x)))) {
            let o = ivec3(x, y, z);
            if o.length_squared() <= k * k && !self.solid(cell + o) {
                open += o.as_vec3();
            }
        }
        (open.normalize_or_zero() * 0.72 + face.as_vec3() * 0.28).normalize_or(Vec3::Y)
    }

    /// Yuzun gorebildigi aciklik (0..1)
    fn open(&self, cell: IVec3, face: IVec3) -> f32 {
        const RAYS: i32 = 28;
        let n = face.as_vec3();
        let u = if face.y != 0 { Vec3::X } else { Vec3::Y };
        let v = n.cross(u);
        let from = cell.as_vec3() + 0.5 + n * 0.52;
        let reach = self.r as f32 * 0.35;
        let sum: f32 = (0..RAYS)
            .map(|i| {
                let up = ((i as f32 + 0.5) / RAYS as f32).sqrt();
                let (s, c) = (i as f32 * 2.39996).sin_cos();
                let flat = (1.0 - up * up).sqrt();
                self.cast(from, n * up + u * (flat * c) + v * (flat * s), reach).map_or(1.0, |h| (h.2 / reach).powi(2))
            })
            .sum();
        sum / RAYS as f32
    }

    /// Yuzun dokudaki rengi: isik yukaridan ve iki yassi yuzden gelir, esya
    /// elde nasil dondurulurse dondurulsun dogru durur
    fn texel(&self, cell: IVec3, face: IVec3) -> [u8; 4] {
        let n = self.normal(cell, face);
        let light = 0.70 + 0.24 * n.y + 0.16 * n.z.abs() - 0.10 * n.x;
        let k = light * (0.50 + 0.50 * self.open(cell, face));
        let c = self.at(cell).map_or([0; 3], |c| c.color).map(|v| (v as f32 * k * 1.18).round().min(255.0) as u8);
        [c[0], c[1], c[2], 255]
    }

    /// Gorunen yuzler, dilim dilim en buyuk dortgenlere birlestirilir
    fn mesh(&self) -> (Vec<Patch>, Vec<Quad>) {
        let (mut patches, mut flame) = (Vec::new(), Vec::new());
        for (dir, face) in DIRS.iter().enumerate() {
            let face = face.as_ivec3();
            let k = dir / 2;
            // u x v = yuzun yonu: koseler disaridan bakana gore hep ayni sirada
            let (mut u, mut v) = (IVec3::ZERO, IVec3::ZERO);
            (u[(k + 1) % 3], v[(k + 2) % 3]) = (1, 1);
            if dir % 2 == 1 {
                std::mem::swap(&mut u, &mut v);
            }
            for depth in 0..self.n {
                let cell = |a: i32, b: i32| {
                    let mut c = u * a + v * b;
                    c[k] = depth;
                    c
                };
                // Alevde yalnizca ayni renk birlesir, esyada butun yuzler
                let key = |a: i32, b: i32| -> Option<Option<[u8; 3]>> {
                    let c = self.at(cell(a, b))?;
                    let hidden = if c.glow { self.at(cell(a, b) + face).is_some() } else { self.solid(cell(a, b) + face) };
                    (!hidden).then_some(c.glow.then_some(c.color))
                };
                let n = self.n;
                let mut left: Vec<_> = (0..n * n).map(|i| key(i % n, i / n)).collect();
                for b in 0..n {
                    for a in 0..n {
                        let Some(kind) = left[(b * n + a) as usize] else { continue };
                        let same = |left: &[Option<Option<[u8; 3]>>], a: i32, b: i32| a < n && b < n && left[(b * n + a) as usize] == Some(kind);
                        let w = (1..).find(|&w| !same(&left, a + w, b)).unwrap_or(1);
                        let h = (1..).find(|&h| !(0..w).all(|i| same(&left, a + i, b + h))).unwrap_or(1);
                        for i in 0..w * h {
                            left[((b + i / w) * n + a + i % w) as usize] = None;
                        }
                        let corner = cell(a, b) + face.max(IVec3::ZERO);
                        let corners = [corner, corner + u * w, corner + u * w + v * h, corner + v * h]
                            .map(|c| (c.as_vec3() - n as f32 * 0.5) / self.r as f32);
                        let color = kind.map_or(WHITE, |c| Color::from_rgba(c[0], c[1], c[2], 255));
                        let quad = Quad { corners, uv: [[0.0; 2]; 4], dir, color };
                        if kind.is_some() {
                            flame.push(quad);
                        } else {
                            let texels = (0..w * h).map(|i| self.texel(cell(a + i % w, b + i / w), face)).collect();
                            patches.push(Patch { quad, w: w as usize, h: h as usize, texels });
                        }
                    }
                }
            }
        }
        (patches, flame)
    }
}

/// Modelin envanterdeki resmi: capraz durur, sol ustten aydinlanir; kenarlari kirpilir
fn paint_icon(grid: &Grid, id: u8) -> Image {
    use crate::blocks::{COAL, IRON_INGOT, SEEDS, STICK, TORCH};
    let tilt = |x: f32, z: f32, y: f32| Quat::from_rotation_x(x) * Quat::from_rotation_z(z) * Quat::from_rotation_y(y);
    let turn = match id {
        IRON_INGOT => tilt(0.55, 0.0, 0.55),
        COAL => tilt(0.35, 0.0, 0.55),
        TORCH => tilt(0.12, -0.25, 0.55),
        SEEDS => tilt(-0.2, 0.0, 0.3),
        _ if id == STICK || crate::survival::is_tool(id) => tilt(0.12, -0.72, 0.45),
        _ if crate::character::is_food(id) => tilt(-0.2, -0.5, 0.45),
        _ => tilt(0.12, -0.15, 0.4),
    };
    let back = turn.inverse();
    let eye = vec3(0.0, 0.25, 4.2);
    let sun = back * vec3(-0.45, 0.70, 0.95).normalize();
    let rim = back * vec3(0.8, 0.25, -0.55).normalize();
    let half = grid.n as f32 * 0.5;
    let mut known: HashMap<(IVec3, IVec3), (f32, Vec3)> = HashMap::new();
    let mut paint = |x: usize, y: usize| -> [u8; 4] {
        let at = |v: usize| (v as f32 + 0.5) / ICON as f32 - 0.5;
        let dir = (vec3(at(x) * 1.4, -at(y) * 1.4, 0.0) - eye).normalize();
        let (from, dir) = (back * eye * grid.r as f32 + half, back * dir);
        let Some((cell, face, t)) = grid.cast(from, dir, f32::MAX) else { return [0; 4] };
        let Some(c) = grid.at(cell) else { return [0; 4] };
        let color = Vec3::from(c.color.map(|v| v as f32));
        let light = if c.glow {
            Vec3::ONE
        } else {
            let (open, n) = *known.entry((cell, face)).or_insert_with(|| (grid.open(cell, face), grid.normal(cell, face)));
            let direct = n.dot(sun).max(0.0);
            let point = from + dir * t + face.as_vec3() * 0.02 + n * 1.6;
            let direct = if direct > 0.0 && grid.cast(point, sun, f32::MAX).is_none() { direct } else { 0.0 };
            let up = (turn * n).y * 0.5 + 0.5;
            vec3(0.72, 0.67, 0.58) * direct
                + vec3(0.50, 0.54, 0.62) * (0.62 + 0.45 * up) * (0.45 + 0.55 * open)
                + vec3(0.30, 0.36, 0.46) * n.dot(rim).max(0.0) * open
        };
        let c = (color * light).min(Vec3::splat(255.0));
        [c.x as u8, c.y as u8, c.z as u8, 255]
    };
    let pixels: Vec<[u8; 4]> = (0..ICON * ICON).map(|i| paint(i % ICON, i / ICON)).collect();
    // Dolu alanin cevresindeki en kucuk kare
    let full = || (0..ICON * ICON).filter(|&i| pixels[i][3] > 0).map(|i| ((i % ICON) as i32, (i / ICON) as i32));
    let (x0, y0, x1, y1) = full().fold((ICON as i32, ICON as i32, 0, 0), |b, (x, y)| (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y)));
    let side = (x1 - x0).max(y1 - y0) + 1;
    let (x0, y0) = ((x0 + x1 + 1 - side) / 2, (y0 + y1 + 1 - side) / 2);
    let get = |x: i32, y: i32| {
        let inside = x >= 0 && y >= 0 && x < ICON as i32 && y < ICON as i32;
        if inside { pixels[y as usize * ICON + x as usize] } else { [0; 4] }
    };
    let bytes = (0..side * side).flat_map(|i| get(x0 + i % side, y0 + i / side)).collect();
    Image { bytes, width: side as u16, height: side as u16 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Her esya orulur, koseleri modelin icinde, yuzleri disa bakar
    #[test]
    fn every_item_has_a_model() {
        for id in (1..=255u8).filter(|&id| has_model(id)) {
            let (model, _) = find(id).unwrap();
            let count = model.levels.each_ref().map(|l| l.quads.len());
            assert!(count[0] > count[1] && count[1] > count[2] && count[2] > 5, "{id}: {count:?}");
            assert_eq!(model.levels.iter().all(|l| !l.flame.is_empty()), id == crate::TORCH, "{id}");
            for q in model.levels.iter().flat_map(|l| l.quads.iter().chain(&l.flame)) {
                let c = &q.corners;
                assert!((c[1] - c[0]).cross(c[2] - c[0]).normalize().dot(DIRS[q.dir]) > 0.99);
                assert!(c.iter().all(|c| c.abs().max_element() <= 0.53), "{id}: {c:?}");
                assert!(q.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
            }
            assert!(model.icon.width > 40, "{id}");
        }
        assert!(find(crate::STONE).is_none());
    }
}
