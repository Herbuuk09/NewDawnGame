//! Akan su: chunk chunk tutulan hiz ve basinc alani (Navier-Stokes) ve su
//! yuzundeki halkalar (dalga denklemi). Hesap arka planda yurur; ana is
//! parcacigi degisen chunk'lari yollar, biten alani alir.
//!
//! Su sutunu tek hucredir (1 blok = 1 metre), hizlar hucrelerin yuzlerinde
//! durur. Her adimda: hiz kendi akisiyla tasinir, bolgenin akintisi iter, dip
//! ve kiyi yavaslatir, sonra basinc cozulup hizdan cikarilir. Su sikismadigi
//! icin (giren = cikan) dar ve sig yerde hizlanir, kayanin iki yanina ayrilir.
//!
//! Diziler 16 x 16 chunk'lik halkadir: chunk'in yeri koordinatinin 16'ya gore
//! kalanidir (GPU dokulari da ayni duzende, bkz. render/water.rs).
use super::rivers::river_near;
use super::terrain::{chunk_height, Terrain};
use super::{idx, is_solid, World};
use crate::WATER;
use macroquad::prelude::*;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Halkanin eni (blok)
pub const FIELD: usize = 256;
/// Oyuncunun cevresinde hesaplanan chunk yaricapi
const RADIUS: i32 = 6;
/// Halka dalgalarin hucresi: blok basina 4
const RIPPLE_CELLS: i32 = 4;
/// Dalga hesabi saniyede 30, akis 10 kez
const RIPPLE_STEP: f32 = 1.0 / 30.0;
const FLOW_EVERY: u32 = 3;
const FLOW_STEP: f32 = RIPPLE_STEP * FLOW_EVERY as f32;
/// En hizli akinti (blok / sn): yuzen oyuncu (2 blok / sn) karsi koyabilir
const MAX_FLOW: f32 = 1.7;
/// Iki yani kapali dar gecitte su ayrica hizlanir (goze gorunsun): 3 blok ve
/// altinda bu kadar, NARROW_WIDTH blokta hic; hizin son siniri
const NARROW_BOOST: f32 = 0.9;
const NARROW_WIDTH: i32 = 7;
const NARROW_MAX: f32 = 1.95;
/// Dokudaki hiz araligi (-FLOW_RANGE..FLOW_RANGE)
const FLOW_RANGE: f32 = 2.0;
/// En yuksek halka (blok)
const RIPPLE_RANGE: f32 = 0.25;
/// Dokuda gosterilen en yuksek halka sirti (blok)
const RIPPLE_SHOWN: f32 = 0.05;
/// Bu derinlikten sonrasi akisi degistirmez (blok)
const DEEP: f32 = 4.0;
/// Su bu sayida blokta bir 1 atmosfer basinc ekler (10 metre)
const ATMOSPHERE_DEPTH: f32 = 10.0;

/// Bolge akintisinin itisi ve dip surtunmesi (1 / sn)
const DRIVE: f32 = 0.5;
const BED_DRAG: f32 = 0.08;
/// Onu kapatilan nehirde basinc sinirsiz birikmesin
const LEAK: f32 = 0.002;
const PRESSURE_ROUNDS: usize = 14;

#[inline]
fn at(x: i32, z: i32) -> usize {
    (z.rem_euclid(FIELD as i32) as usize) * FIELD + x.rem_euclid(FIELD as i32) as usize
}

fn slot(cx: i32, cz: i32) -> usize {
    (cz.rem_euclid(16) * 16 + cx.rem_euclid(16)) as usize
}

/// Bir chunk'in su sutunlari: (yuzey yuksekligi, derinlik); su yoksa derinlik 0
type Columns = Vec<(i16, u8)>;

fn scan(blocks: &[u8], max_y: i32) -> Columns {
    let top = max_y.min(chunk_height(blocks) - 1);
    let mut out = Vec::with_capacity(256);
    for z in 0..16 {
        for x in 0..16 {
            let water = |y: i32| y >= 0 && blocks[idx(x, y, z)] == WATER;
            let level = (0..=top).rev().find(|&y| water(y));
            out.push(level.map_or((-1, 0), |y| (y as i16, (0..=y).rev().take_while(|&y| water(y)).take(255).count() as u8)));
        }
    }
    out
}

/// Akinti: nehirde yatagin boyunca gole / denize; durgun suda yoktur, nehrin
/// getirdigi su orada yavaslayip durur. Ikinci deger nehrin tasidigi su
/// (hiz x derinlik payi).
fn current(x: f32, z: f32, terrain: Terrain) -> (Vec2, Vec2) {
    river_near(x, z, terrain).map_or((Vec2::ZERO, Vec2::ZERO), |r| {
        let v = r.velocity();
        (v, v * (r.depth() / DEEP).min(1.0))
    })
}

/// Bir hucrenin cevresi (render.rs `obstacle_distance` ile ayni sira)
const AROUND: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];

/// Suya dokunan sey: konum (x, z), yaricap (blok), kuvvet
type Splash = (Vec2, f32, f32);

struct Request {
    /// Degisen chunk'lar; None: artik bilinmiyor
    chunks: Vec<((i32, i32), Option<Columns>)>,
    splashes: Vec<Splash>,
    center: (i32, i32),
}

#[derive(Default)]
struct Reply {
    flow: Option<(Vec<Vec2>, Vec<u8>)>,
    ripple: Option<(Vec<f32>, Vec<u8>)>,
}

/// Arka plandaki hesap
struct Sim {
    terrain: Terrain,
    slots: Vec<Option<((i32, i32), bool)>>,
    level: Vec<i16>,
    depth: Vec<u8>,
    /// Hucrenin bati (x) ve kuzey (z) yuzundeki hiz, yuzun acikligi 0..1
    u: Vec<f32>,
    w: Vec<f32>,
    open_u: Vec<f32>,
    open_w: Vec<f32>,
    /// Bolgenin akintisi (yuzlerde)
    drive_u: Vec<f32>,
    drive_w: Vec<f32>,
    /// Hucreye disaridan katilan su: nehri besleyen kaynaklar (denizde geri alinir)
    source: Vec<f32>,
    pressure: Vec<f32>,
    /// Halkalar: yukseklik ve hizi
    h: Vec<f32>,
    v: Vec<f32>,
    center: (i32, i32),
    calm: bool,
    steps: u32,
}

impl Sim {
    fn new(terrain: Terrain) -> Sim {
        let zero = || vec![0.0f32; FIELD * FIELD];
        Sim {
            terrain,
            slots: vec![None; 256],
            level: vec![-1; FIELD * FIELD],
            depth: vec![0; FIELD * FIELD],
            u: zero(),
            w: zero(),
            open_u: zero(),
            open_w: zero(),
            drive_u: zero(),
            drive_w: zero(),
            source: zero(),
            pressure: zero(),
            h: zero(),
            v: zero(),
            center: (0, 0),
            calm: true,
            steps: 0,
        }
    }

    fn known(&self, x: i32, z: i32) -> bool {
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        self.slots[slot(cx, cz)].is_some_and(|(k, _)| k == (cx, cz))
    }

    /// Iki komsu hucrenin arasi ne kadar acik. Bilinmeyen yere (hesabin
    /// siniri) su serbestce akar; kiyi ve kaya kapalidir.
    fn opening(&self, a: (i32, i32), b: (i32, i32)) -> f32 {
        let side = |(x, z): (i32, i32)| self.known(x, z).then(|| (self.level[at(x, z)], self.depth[at(x, z)]));
        let share = |d: u8| (d as f32 / DEEP).min(1.0);
        match (side(a), side(b)) {
            (Some((la, da)), Some((lb, db))) if la == lb => share(da.min(db)),
            (Some((_, d)), None) | (None, Some((_, d))) => share(d),
            _ => 0.0,
        }
    }

    fn load(&mut self, chunks: Vec<((i32, i32), Option<Columns>)>) {
        let mut touched = Vec::new();
        for ((cx, cz), columns) in chunks {
            let fresh = self.slots[slot(cx, cz)].is_none_or(|(k, _)| k != (cx, cz));
            self.slots[slot(cx, cz)] = columns.as_ref().map(|c| ((cx, cz), c.iter().any(|c| c.1 > 0)));
            for i in 0..256 {
                let (x, z) = (cx * 16 + (i % 16) as i32, cz * 16 + (i / 16) as i32);
                let k = at(x, z);
                (self.level[k], self.depth[k]) = columns.as_ref().map_or((-1, 0), |c| c[i]);
                if fresh {
                    let face = |dx: f32, dz: f32| current(x as f32 + dx, z as f32 + dz, self.terrain);
                    let (west, north) = (face(-0.5, 0.0), face(0.0, -0.5));
                    (self.drive_u[k], self.drive_w[k]) = (west.0.x, north.0.y);
                    self.source[k] = face(0.5, 0.0).1.x - west.1.x + face(0.0, 0.5).1.y - north.1.y;
                    (self.u[k], self.w[k], self.pressure[k]) = (self.drive_u[k], self.drive_w[k], 0.0);
                }
            }
            touched.push((cx, cz));
        }
        for (cx, cz) in touched {
            for z in cz * 16..=cz * 16 + 16 {
                for x in cx * 16..=cx * 16 + 16 {
                    let k = at(x, z);
                    self.open_u[k] = self.opening((x - 1, z), (x, z));
                    self.open_w[k] = self.opening((x, z - 1), (x, z));
                }
            }
        }
    }

    /// Suyu olan chunk'larin butun hucreleri
    fn cells(&self) -> Vec<(i32, i32)> {
        self.slots.iter().flatten().filter(|s| s.1).map(|s| s.0).collect()
    }

    fn sample(field: &[f32], x: f32, z: f32) -> f32 {
        let (fx, fz) = (x.floor(), z.floor());
        let (i, j, tx, tz) = (fx as i32, fz as i32, x - fx, z - fz);
        let row = |j: i32| field[at(i, j)] * (1.0 - tx) + field[at(i + 1, j)] * tx;
        row(j) * (1.0 - tz) + row(j + 1) * tz
    }

    fn flow_step(&mut self) {
        let chunks = self.cells();
        let each = |f: &mut dyn FnMut(i32, i32)| {
            for &(cx, cz) in &chunks {
                for z in cz * 16..cz * 16 + 16 {
                    for x in cx * 16..cx * 16 + 16 {
                        f(x, z);
                    }
                }
            }
        };
        // Tasinma (hiz kendi akisiyla ilerler), bolgenin akintisi ve dip surtunmesi
        let (mut nu, mut nw) = (self.u.clone(), self.w.clone());
        each(&mut |x, z| {
            let k = at(x, z);
            let step = |v: f32, target: f32, depth: u8| {
                let drag = DRIVE + BED_DRAG * DEEP / (depth.max(1) as f32).min(DEEP);
                v + (DRIVE * target - drag * v) * FLOW_STEP
            };
            let (e, s) = (at(x + 1, z), at(x, z + 1));
            let (n, b) = (at(x, z - 1), at(x - 1, z));
            if self.open_u[k] > 0.0 {
                let w = 0.25 * (self.w[k] + self.w[s] + self.w[b] + self.w[at(x - 1, z + 1)]);
                let v = Self::sample(&self.u, x as f32 - self.u[k] * FLOW_STEP, z as f32 - w * FLOW_STEP);
                nu[k] = step(v, self.drive_u[k], self.depth[k].max(self.depth[b]));
            } else {
                nu[k] = 0.0;
            }
            if self.open_w[k] > 0.0 {
                let u = 0.25 * (self.u[k] + self.u[e] + self.u[n] + self.u[at(x + 1, z - 1)]);
                let v = Self::sample(&self.w, x as f32 - u * FLOW_STEP, z as f32 - self.w[k] * FLOW_STEP);
                nw[k] = step(v, self.drive_w[k], self.depth[k].max(self.depth[n]));
            } else {
                nw[k] = 0.0;
            }
        });
        (self.u, self.w) = (nu, nw);
        // Basinc: her hucrede giren su cikana esit olana kadar. Onceki adimin
        // basincindan baslar; chunk'tan chunk'a kendiliginden yayilir.
        for _ in 0..PRESSURE_ROUNDS {
            each(&mut |x, z| {
                let k = at(x, z);
                if self.depth[k] == 0 {
                    return;
                }
                let (e, s) = (at(x + 1, z), at(x, z + 1));
                let (a, b, c, d) = (self.open_u[k], self.open_u[e], self.open_w[k], self.open_w[s]);
                let sum = a + b + c + d;
                if sum <= 0.0 {
                    return;
                }
                let out = b * self.u[e] - a * self.u[k] + d * self.w[s] - c * self.w[k] - self.source[k];
                let p = &self.pressure;
                let near = a * p[at(x - 1, z)] + b * p[e] + c * p[at(x, z - 1)] + d * p[s];
                self.pressure[k] += 1.6 * ((near - out) / (sum + LEAK) - self.pressure[k]);
            });
        }
        each(&mut |x, z| {
            let (k, p) = (at(x, z), &self.pressure);
            if self.open_u[k] > 0.0 {
                self.u[k] = (self.u[k] - p[k] + p[at(x - 1, z)]).clamp(-MAX_FLOW, MAX_FLOW);
            }
            if self.open_w[k] > 0.0 {
                self.w[k] = (self.w[k] - p[k] + p[at(x, z - 1)]).clamp(-MAX_FLOW, MAX_FLOW);
            }
        });
    }

    /// Hucrenin ortasindaki hiz
    fn velocity(&self, x: i32, z: i32) -> Vec2 {
        let (k, e, s) = (at(x, z), at(x + 1, z), at(x, z + 1));
        let v = vec2(self.u[k] + self.u[e], self.w[k] + self.w[s]) * 0.5;
        let speed = v.length();
        if speed < 0.08 {
            return v;
        }
        // Gecidin hemen onunde ve arkasinda yumusak gecis
        let along = v / speed;
        let near = |i: i32| {
            let p = (vec2(x as f32, z as f32) + along * i as f32).round();
            self.narrowness(p.x as i32, p.y as i32, along) * (1.0 - i.abs() as f32 / 4.0)
        };
        let narrow = (-3..=3).map(near).fold(0.0, f32::max);
        v * ((speed * (1.0 + NARROW_BOOST * narrow)).min(NARROW_MAX.max(speed)) / speed)
    }

    /// Akisa dik yonde gecidin darligi: iki kiyi arasi 3 blok ve altinda 1,
    /// NARROW_WIDTH ve ustunde 0
    fn narrowness(&self, x: i32, z: i32, along: Vec2) -> f32 {
        // Kiyilar eksene paralel aranir: capraz adim kose arasindan kacabilir
        let (dx, dz) = if along.x.abs() > along.y.abs() { (0, 1) } else { (1, 0) };
        let level = self.level[at(x, z)];
        let shut = |i: i32| {
            let (px, pz) = (x + dx * i, z + dz * i);
            self.known(px, pz) && (self.depth[at(px, pz)] == 0 || self.level[at(px, pz)] != level)
        };
        if shut(0) {
            return 0.0;
        }
        let (Some(a), Some(b)) = ((1..NARROW_WIDTH).find(|&i| shut(-i)), (1..NARROW_WIDTH).find(|&i| shut(i))) else {
            return 0.0;
        };
        ((NARROW_WIDTH - (a + b - 1)) as f32 / (NARROW_WIDTH - 3) as f32).clamp(0.0, 1.0)
    }

    /// Cevredeki 8 hucreden suyu kesenler (kaya, kiyi), `AROUND` sirasiyla bit
    /// bit: kopuk bunlarin dibinde durur. Bilinmeyen yer engel sayilmaz.
    fn obstacles(&self, x: i32, z: i32) -> u8 {
        let k = at(x, z);
        AROUND.iter().enumerate().fold(0, |bits, (i, (dx, dz))| {
            let n = at(x + dx, z + dz);
            let blocks = self.known(x + dx, z + dz) && (self.depth[n] == 0 || self.level[n] != self.level[k]);
            bits | (blocks as u8) << i
        })
    }

    /// Hucre ortasindaki hiz ve dokusu (hiz, engeller, su var mi)
    fn flow_result(&self) -> (Vec<Vec2>, Vec<u8>) {
        let mut flow = vec![Vec2::ZERO; FIELD * FIELD];
        let mut pixels = vec![0u8; FIELD * FIELD * 4];
        for p in pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&[128, 128, 0, 0]);
        }
        for (cx, cz) in self.cells() {
            for z in cz * 16..cz * 16 + 16 {
                for x in cx * 16..cx * 16 + 16 {
                    let k = at(x, z);
                    if self.depth[k] == 0 {
                        continue;
                    }
                    let v = self.velocity(x, z);
                    flow[k] = v;
                    let c = |v: f32| ((v / FLOW_RANGE * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                    pixels[k * 4..k * 4 + 4].copy_from_slice(&[c(v.x), c(v.y), self.obstacles(x, z), 255]);
                }
            }
        }
        (flow, pixels)
    }

    /// Halka hucresinin (blok basina RIPPLE_CELLS) altinda su var mi
    fn wet(&self, x: i32, z: i32) -> bool {
        self.depth[at(x.div_euclid(RIPPLE_CELLS), z.div_euclid(RIPPLE_CELLS))] > 0
    }

    /// Klasik dalga: her hucre komsularinin ortalamasina cekilir. true: su kipirdiyor
    fn ripple_step(&mut self, center: (i32, i32), splashes: &[Splash]) -> bool {
        let half = FIELD as i32 / 2;
        let (dx, dz) = (center.0 - self.center.0, center.1 - self.center.1);
        // Pencere kayinca yeni giren serit bos baslar
        if dx.abs() >= FIELD as i32 || dz.abs() >= FIELD as i32 {
            self.h.fill(0.0);
            self.v.fill(0.0);
        } else {
            let strip = |old: i32, d: i32| if d > 0 { old + half..old + half + d } else { old - half + d..old - half };
            for x in strip(self.center.0, dx) {
                (0..FIELD as i32).for_each(|z| (self.h[at(x, z)], self.v[at(x, z)]) = (0.0, 0.0));
            }
            for z in strip(self.center.1, dz) {
                (0..FIELD as i32).for_each(|x| (self.h[at(x, z)], self.v[at(x, z)]) = (0.0, 0.0));
            }
        }
        self.center = center;
        for &(p, radius, force) in splashes {
            let c = (p + 0.5) * RIPPLE_CELLS as f32;
            let r = (radius * RIPPLE_CELLS as f32).clamp(1.0, 12.0);
            // Itilen su cevresinde yukselir: toplam su degismez. Yoksa bir blokluk
            // suda yuzey dumduz asagi inerdi, halka gorunmezdi.
            let n = (r * 2.0).ceil() as i32;
            let (ix, iz) = (c.x.floor() as i32, c.y.floor() as i32);
            let mut pushed: Vec<(usize, f32)> = Vec::new();
            for z in iz - n..=iz + n {
                for x in ix - n..=ix + n {
                    let inside = (x - center.0).abs() < half - 2 && (z - center.1).abs() < half - 2;
                    let d = vec2(x as f32 + 0.5, z as f32 + 0.5).distance(c) / r;
                    if d < 2.0 && inside && self.wet(x, z) {
                        pushed.push((at(x, z), (1.0 - d * d).max(0.0)));
                    }
                }
            }
            let mean = pushed.iter().map(|p| p.1).sum::<f32>() / pushed.len().max(1) as f32;
            for (k, push) in pushed {
                self.v[k] -= force * (push - mean);
                self.calm = false;
            }
        }
        if self.calm {
            return false;
        }
        // Dalga hizi 2.5 blok / sn
        let k = (2.5 * RIPPLE_STEP * RIPPLE_CELLS as f32).powi(2);
        let (x0, z0) = (center.0 - half, center.1 - half);
        let wet: Vec<bool> = (0..FIELD * FIELD).map(|i| self.wet(x0 + (i % FIELD) as i32, z0 + (i / FIELD) as i32)).collect();
        let mut energy = 0.0f32;
        for j in 1..FIELD - 1 {
            for i in 1..FIELD - 1 {
                let c = j * FIELD + i;
                if !wet[c] {
                    continue;
                }
                let (x, z) = (x0 + i as i32, z0 + j as i32);
                let me = self.h[at(x, z)];
                // Kiyidan yansir: kati komsu yerine kendisi
                let side = |n: usize, dx: i32, dz: i32| if wet[n] { self.h[at(x + dx, z + dz)] } else { me };
                let sum = side(c - 1, -1, 0) + side(c + 1, 1, 0) + side(c - FIELD, 0, -1) + side(c + FIELD, 0, 1);
                self.v[at(x, z)] = (self.v[at(x, z)] + (sum - 4.0 * me) * k) * 0.982;
            }
        }
        for j in 0..FIELD {
            for i in 0..FIELD {
                let m = at(x0 + i as i32, z0 + j as i32);
                // Pencerenin kenarinda soner, geri yansimaz
                let edge = i.min(j).min(FIELD - 1 - i).min(FIELD - 1 - j) as f32;
                let keep = if wet[j * FIELD + i] && edge > 0.0 { (0.8 + edge * 0.0125).min(1.0) } else { 0.0 };
                self.v[m] *= keep;
                self.h[m] = ((self.h[m] + self.v[m]) * keep * 0.997).clamp(-RIPPLE_RANGE, RIPPLE_RANGE);
                energy = energy.max(self.h[m].abs()).max(self.v[m].abs());
            }
        }
        if energy < 0.0015 {
            self.h.fill(0.0);
            self.v.fill(0.0);
            self.calm = true;
        }
        true
    }

    /// Halkalarin dokusu: yuzeyin egimi (x, z) ve sirti, 128 duz
    fn ripple_pixels(&self) -> Vec<u8> {
        let mut pixels = vec![128u8; FIELD * FIELD * 4];
        let slope = |a: f32, b: f32| ((a - b) * RIPPLE_CELLS as f32 * 0.5 * 255.0 + 128.0).round().clamp(0.0, 255.0) as u8;
        for (k, p) in pixels.chunks_exact_mut(4).enumerate() {
            let (x, z) = ((k % FIELD) as i32, (k / FIELD) as i32);
            p[0] = slope(self.h[at(x + 1, z)], self.h[at(x - 1, z)]);
            p[1] = slope(self.h[at(x, z + 1)], self.h[at(x, z - 1)]);
            // Halkanin sirti: cevresinden ne kadar yuksek (icinde kalan duz
            // cukur koyu bir daire gibi gorunmesin)
            let near = [(3, 0), (-3, 0), (0, 3), (0, -3)].iter().map(|(dx, dz)| self.h[at(x + dx, z + dz)]).sum::<f32>() / 4.0;
            p[2] = ((self.h[k] - near) / RIPPLE_SHOWN * 127.0 + 128.0).round().clamp(0.0, 255.0) as u8;
        }
        pixels
    }

    fn run(&mut self, r: Request) -> Reply {
        let changed = !r.chunks.is_empty();
        self.load(r.chunks);
        self.steps = self.steps.wrapping_add(1);
        let mut reply = Reply::default();
        if self.steps.is_multiple_of(FLOW_EVERY) || changed {
            self.flow_step();
            reply.flow = Some(self.flow_result());
        }
        if self.ripple_step(r.center, &r.splashes) {
            reply.ripple = Some((self.h.clone(), self.ripple_pixels()));
        }
        reply
    }
}

/// Acik suyun dalgasi (blok): x, z dunya konumu, `t` saniye. Ayni formul:
/// render.rs `wave`. 256 blokta ve WAVE_PERIOD saniyede bir basa doner.
pub fn wave(x: f32, z: f32, t: f32) -> f32 {
    let k = std::f32::consts::TAU / FIELD as f32;
    let (x, z) = (x.rem_euclid(FIELD as f32) * k, z.rem_euclid(FIELD as f32) * k);
    0.045 * (21.0 * x + 12.0 * z + 1.2 * t).sin() + 0.030 * (31.0 * z - 17.0 * x + 1.7 * t).sin() + 0.018 * (47.0 * x + 9.0 * z - 2.3 * t).sin()
}

const WAVE_PERIOD: f32 = std::f32::consts::TAU * 10.0;

/// Yuzeyden `depth` blok asagidaki basinc (atmosfer): yuzeyde 1, her blokta 0.1 artar
pub fn pressure_at(depth: f32) -> f32 {
    1.0 + depth.max(0.0) / ATMOSPHERE_DEPTH
}

/// Dunyanin suyu (ana is parcacigindaki yani)
#[derive(Default)]
pub struct Water {
    worker: Option<(Sender<Request>, Receiver<Reply>)>,
    waiting: bool,
    clock: f32,
    scan_timer: f32,
    /// Dalganin saati (sn)
    pub time: f32,
    /// Yuklenen chunk'lar ve surumleri
    sent: super::FastMap<(i32, i32), u32>,
    queue: Vec<((i32, i32), Option<Columns>)>,
    splashes: Vec<Splash>,
    flow: Vec<Vec2>,
    ripple: Vec<f32>,
    /// Halkalarin gecerli oldugu yer (x, z)
    center: Vec2,
    /// GPU'ya yuklenmeyi bekleyen dokular
    pub flow_pixels: Option<Vec<u8>>,
    pub ripple_pixels: Option<Vec<u8>>,
}

impl Water {
    /// Suya dokunuldu: `radius` blok, `force` 0..1
    pub fn splash(&mut self, p: Vec3, radius: f32, force: f32) {
        if self.splashes.len() < 64 && force > 0.0 {
            self.splashes.push((vec2(p.x, p.z), radius, force.min(1.0) * 0.12));
        }
    }

    /// Yuzeyin durgun suya gore yuksekligi (blok)
    fn swell(&self, x: f32, z: f32) -> f32 {
        let near = (vec2(x, z) - self.center).abs().max_element() < 30.0;
        let c = |v: f32| ((v + 0.5) * RIPPLE_CELLS as f32).floor() as i32;
        let ring = if near { self.ripple.get(at(c(x), c(z))).copied().unwrap_or(0.0) } else { 0.0 };
        wave(x, z, self.time) + ring
    }
}

impl World {
    /// `cell`deki suyun yuzeyindeki hucre
    fn water_top(&self, (x, y, z): super::Cell) -> i32 {
        (y..y + 128).take_while(|&y| self.get(x, y, z) == WATER).last().unwrap_or(y)
    }

    /// Suyun dalgali yuzunun yuksekligi; `p` suda degilse None. Ustu kapali
    /// (tavana dayali) suda yuzey tavandir.
    pub fn water_surface(&self, p: Vec3) -> Option<f32> {
        let c = super::cell_of(p);
        if self.get(c.0, c.1, c.2) != WATER {
            return None;
        }
        let top = self.water_top(c);
        if is_solid(self.get(c.0, top + 1, c.2)) {
            return Some(top as f32 + 0.5);
        }
        Some(top as f32 + 0.4 + self.water.swell(p.x, p.z))
    }

    /// `p`nin ustundeki su (blok; su disinda 0)
    pub fn water_depth(&self, p: Vec3) -> f32 {
        let c = super::cell_of(p);
        if self.get(c.0, c.1, c.2) != WATER {
            return 0.0;
        }
        (self.water_top(c) as f32 + 0.4 - p.y).max(0.0)
    }

    /// Akinti (blok / sn): yuzeyde en hizli, derine indikce yavaslar
    pub fn flow_at(&self, p: Vec3) -> Vec3 {
        let c = super::cell_of(p);
        let chunk = (c.0.div_euclid(16), c.2.div_euclid(16));
        if self.get(c.0, c.1, c.2) != WATER || !self.water.sent.contains_key(&chunk) {
            return Vec3::ZERO;
        }
        let v = self.water.flow.get(at(c.0, c.2)).copied().unwrap_or(Vec2::ZERO);
        let slow = (1.0 - self.water_depth(p) * 0.05).max(0.4);
        vec3(v.x, 0.0, v.y) * slow
    }

    /// Her kare: degisen chunk'lar arka plana gider, biten alan alinir
    pub fn tick_water(&mut self, player: Vec3, dt: f32) {
        let mut w = std::mem::take(&mut self.water);
        w.time = (w.time + dt) % WAVE_PERIOD;
        w.clock = (w.clock + dt).min(RIPPLE_STEP * 2.0);
        w.scan_timer -= dt;
        if w.scan_timer <= 0.0 {
            w.scan_timer = 0.2;
            self.scan_water(&mut w, player);
        }
        if let Some((_, results)) = &w.worker {
            if let Ok(r) = results.try_recv() {
                w.waiting = false;
                if let Some((flow, pixels)) = r.flow {
                    (w.flow, w.flow_pixels) = (flow, Some(pixels));
                }
                if let Some((ripple, pixels)) = r.ripple {
                    (w.ripple, w.ripple_pixels) = (ripple, Some(pixels));
                }
            }
        }
        // Cevrede hic chunk yokken (menu, testler) is parcacigi acilmaz
        if !w.waiting && w.clock >= RIPPLE_STEP && !w.sent.is_empty() {
            w.clock -= RIPPLE_STEP;
            w.center = vec2(player.x, player.z);
            let cell = |v: f32| ((v + 0.5) * RIPPLE_CELLS as f32).floor() as i32;
            let request = Request {
                chunks: std::mem::take(&mut w.queue),
                splashes: std::mem::take(&mut w.splashes),
                center: (cell(player.x), cell(player.z)),
            };
            let terrain = self.terrain();
            let (requests, _) = w.worker.get_or_insert_with(|| spawn(terrain));
            w.waiting = requests.send(request).is_ok();
        }
        self.water = w;
    }

    fn scan_water(&self, w: &mut Water, player: Vec3) {
        let c = super::cell_of(player);
        let (pcx, pcz) = (c.0.div_euclid(16), c.2.div_euclid(16));
        let near = |(cx, cz): (i32, i32)| (cx - pcx).abs() <= RADIUS && (cz - pcz).abs() <= RADIUS;
        // Ayni chunk siradayken yeniden taranirsa yalnizca sonuncusu gider
        let push = |queue: &mut Vec<_>, key: (i32, i32), columns: Option<Columns>| {
            queue.retain(|(k, _): &((i32, i32), Option<Columns>)| *k != key);
            queue.push((key, columns));
        };
        let gone: Vec<_> = w.sent.keys().copied().filter(|&k| !near(k) || !self.is_full(k.0, k.1)).collect();
        for key in gone {
            w.sent.remove(&key);
            push(&mut w.queue, key, None);
        }
        for cz in pcz - RADIUS..=pcz + RADIUS {
            for cx in pcx - RADIUS..=pcx + RADIUS {
                let Some(chunk) = self.chunks.get(&(cx, cz)).filter(|c| c.is_full()) else {
                    continue;
                };
                if w.sent.get(&(cx, cz)) != Some(&chunk.version) {
                    w.sent.insert((cx, cz), chunk.version);
                    push(&mut w.queue, (cx, cz), Some(scan(&chunk.blocks, chunk.max_y)));
                }
            }
        }
    }
}

fn spawn(terrain: Terrain) -> (Sender<Request>, Receiver<Reply>) {
    let (requests, incoming) = channel::<Request>();
    let (done, results) = channel();
    let started = std::thread::Builder::new().name("su".into()).spawn(move || {
        let mut sim = Sim::new(terrain);
        // Dunya kapaninca kanal kopar, is parcacigi biter
        while let Ok(r) = incoming.recv() {
            if done.send(sim.run(r)).is_err() {
                break;
            }
        }
    });
    if let Err(e) = started {
        eprintln!("Su hesabi baslatilamadi: {e}");
    }
    (requests, results)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `water(x, z)`: derinlik. 4 x 2 chunk'lik havuz, akinti +x yonunde
    fn pool(water: impl Fn(i32, i32) -> u8, steps: usize) -> Sim {
        let mut s = Sim::new(Terrain { rivers: false, ..1.into() });
        let mut chunks = Vec::new();
        for cz in 0..2 {
            for cx in 0..4 {
                let c = (0..256).map(|i| (20, water(cx * 16 + i % 16, cz * 16 + i / 16))).collect();
                chunks.push(((cx, cz), Some(c)));
            }
        }
        s.load(chunks);
        s.drive_u.fill(0.6);
        s.drive_w.fill(0.0);
        s.source.fill(0.0);
        (0..steps).for_each(|_| s.flow_step());
        s
    }

    fn speed(s: &Sim, x: i32, z: i32) -> f32 {
        s.flow_result().0[at(x, z)].length()
    }

    #[test]
    fn narrow_channel_flows_faster_than_wide_bed() {
        // 16 genisliginde yatak, ortada 6'ya daralir
        let bed = |x: i32, z: i32| {
            let half = if (26..38).contains(&x) { 3 } else { 8 };
            if (16 - half..16 + half).contains(&z) { 4 } else { 0 }
        };
        let s = pool(bed, 200);
        let (wide, narrow) = (speed(&s, 12, 16), speed(&s, 32, 16));
        assert!(wide > 0.1, "{wide}");
        assert!(narrow > wide * 1.6, "genis {wide}, dar {narrow}");
        // Giren = cikan: iki kesitten gecen su ayni
        let flux = |x: i32| (0..32).map(|z| s.u[at(x, z)] * s.open_u[at(x, z)]).sum::<f32>();
        assert!((flux(12) - flux(32)).abs() < 0.05 * flux(12), "{} {}", flux(12), flux(32));
    }

    #[test]
    fn water_goes_around_a_rock() {
        let rock = |x: i32, z: i32| (30..33).contains(&x) && (15..18).contains(&z);
        let s = pool(|x, z| if rock(x, z) || !(4..28).contains(&z) { 0 } else { 4 }, 200);
        let flow = s.flow_result().0;
        // Kayanin onunde iki yana ayrilir, yaninda hizlanir, icinden gecmez
        assert!(flow[at(28, 14)].y < -0.02 && flow[at(28, 18)].y > 0.02);
        assert!(speed(&s, 31, 14) > speed(&s, 31, 6) * 1.05);
        assert_eq!(flow[at(31, 16)], Vec2::ZERO);
        assert!(s.u[at(30, 16)] == 0.0 && s.u[at(33, 16)] == 0.0);
        // Kopugun yeri: kayaya komsu hucreler, akintidan bagimsiz
        assert_eq!(s.obstacles(29, 16), 1 << 1 | 1 << 5 | 1 << 7);
        assert_eq!((s.obstacles(33, 16) & 1, s.obstacles(29, 14)), (1, 1 << 7));
        assert_eq!((s.obstacles(20, 16), s.flow_result().1[at(29, 16) * 4 + 2]), (0, 0b1010_0010));
    }

    #[test]
    fn dead_end_stays_calm_and_shores_are_closed() {
        // Dar bir korfez: su icine akip cikamaz
        let s = pool(|x, z| if (20..23).contains(&z) && (8..40).contains(&x) { 3 } else { 0 }, 200);
        assert!((10..38).all(|x| speed(&s, x, 21) < 0.05));
    }

    #[test]
    fn splash_spreads_as_a_ring_and_fades() {
        let mut s = pool(|_, _| 4, 0);
        let c = (32 * RIPPLE_CELLS, 16 * RIPPLE_CELLS);
        s.ripple_step(c, &[(vec2(32.0, 16.0), 0.5, 0.1)]);
        assert!(s.h[at(c.0 + 16, c.1)].abs() < 1e-6, "daha varmadi");
        let mut far = 0.0f32;
        for _ in 0..60 {
            s.ripple_step(c, &[]);
            far = far.max(s.h[at(c.0 + 16, c.1)].abs());
        }
        assert!(far > 0.002, "{far}");
        for _ in 0..900 {
            s.ripple_step(c, &[]);
        }
        assert!(s.calm);
    }

    /// Bir blokluk suda da yuzey dalgalanir, topluca alcalmaz
    #[test]
    fn splash_ripples_in_a_one_block_pond() {
        let mut s = pool(|x, z| if (x, z) == (32, 16) { 1 } else { 0 }, 0);
        let c = (32 * RIPPLE_CELLS, 16 * RIPPLE_CELLS);
        s.ripple_step(c, &[(vec2(32.0, 16.0), 0.4, 0.07)]);
        let cells: Vec<usize> = (0..16).map(|i| at(c.0 + i % 4, c.1 + i / 4)).collect();
        let (mut bend, mut sink) = (0.0f32, 0.0f32);
        for _ in 0..30 {
            s.ripple_step(c, &[]);
            let h = || cells.iter().map(|&k| s.h[k]);
            bend = bend.max(h().fold(f32::MIN, f32::max) - h().fold(f32::MAX, f32::min));
            sink = sink.max((h().sum::<f32>() / 16.0).abs());
        }
        assert!(bend > 0.02 && sink < 0.005, "egim {bend}, alcalma {sink}");
    }

    #[test]
    fn wave_stays_under_the_block_top_and_repeats() {
        for i in 0..2000 {
            let (x, z, t) = (i as f32 * 0.37, i as f32 * -0.91, i as f32 * 0.05);
            assert!(wave(x, z, t).abs() < 0.1);
            assert!((wave(x, z, t) - wave(x + 256.0, z - 512.0, t + WAVE_PERIOD)).abs() < 1e-3);
        }
        assert_eq!((pressure_at(0.0), pressure_at(10.0)), (1.0, 2.0));
    }

    /// Arka plandaki hesap calisir: nehir akar
    #[test]
    fn world_water_flows_in_the_background() {
        let mut world = World::new(7);
        let (at, dir) = super::super::rivers::find_river(0, 0, world.terrain(), 40).unwrap();
        let p = vec3(at.x.round(), crate::SEA as f32, at.y.round());
        let (cx, cz) = ((p.x as i32).div_euclid(16), (p.z as i32).div_euclid(16));
        for z in cz - 2..=cz + 2 {
            for x in cx - 2..=cx + 2 {
                let blocks = super::super::gen_chunk_data(x, z, world.terrain()).blocks;
                world.accept_generated(x, z, blocks);
            }
        }
        let mut seen = 0.0f32;
        for _ in 0..400 {
            world.tick_water(p, 0.05);
            std::thread::sleep(std::time::Duration::from_millis(2));
            seen = seen.max(world.flow_at(p).dot(vec3(dir.x, 0.0, dir.y)));
        }
        assert!(seen > 0.05 && seen <= MAX_FLOW * 1.5, "{seen}");
        assert!(world.water_surface(p).is_some_and(|y| (y - p.y - 0.4).abs() < 0.2));
        assert!(world.water_depth(p - vec3(0.0, 1.0, 0.0)) > world.water_depth(p) + 0.9);
    }

    /// Nehir agzindan acik suya: akis yavas yavas soner, gol durgundur
    #[test]
    fn rivers_fade_out_in_still_water() {
        let terrain = Terrain::from(1);
        let (mouth, dir) = super::super::rivers::find_river(0, 0, terrain, 1).unwrap();
        let (cx, cz) = ((mouth.x as i32).div_euclid(16), (mouth.y as i32).div_euclid(16));
        let mut sim = Sim::new(terrain);
        let load = |i: i32| {
            let (x, z) = (cx + i % 9 - 4, cz + i / 9 - 4);
            ((x, z), Some(scan(&super::super::gen_chunk_data(x, z, terrain).blocks, i32::MAX)))
        };
        sim.load((0..81).map(load).collect());
        (0..100).for_each(|_| sim.flow_step());
        let speed = |d: i32| {
            let p = (mouth + dir * d as f32).round();
            sim.velocity(p.x as i32, p.y as i32).length()
        };
        let steps = [-28, -20, -12, -4, 8].map(speed);
        // Ilk nokta yatagin dar yerinde: orada su ayrica hizlidir (NARROW_BOOST)
        assert!(steps[0] > 0.4 && steps.windows(2).all(|w| w[1] < w[0] && w[0] - w[1] < 0.4), "{steps:?}");
        assert!([12, 20, 30].iter().all(|&d| speed(d) < 0.04));
    }

    /// Agzi daraltilan derede su acikliktan belirgin hizli akar
    #[test]
    fn narrowed_river_mouth_runs_faster() {
        let terrain = Terrain::from(1);
        let (mouth, dir) = super::super::rivers::find_river(0, 0, terrain, 1).unwrap();
        let (cx, cz) = ((mouth.x as i32).div_euclid(16), (mouth.y as i32).div_euclid(16));
        // Agizdan 12 blok iceride yatagi kesen duvar, ortasinda dar gecit
        let at_wall = (mouth - dir * 12.0).round();
        let run = |wall: bool| {
            let mut sim = Sim::new(terrain);
            let load = |i: i32| {
                let (x, z) = (cx + i % 9 - 4, cz + i / 9 - 4);
                let mut c = scan(&super::super::gen_chunk_data(x, z, terrain).blocks, i32::MAX);
                for (k, column) in c.iter_mut().enumerate().filter(|_| wall) {
                    let p = vec2((x * 16 + k as i32 % 16) as f32, (z * 16 + k as i32 / 16) as f32) - at_wall;
                    if p.dot(dir).abs() < 1.0 && (1.6..24.0).contains(&p.dot(dir.perp()).abs()) {
                        *column = (-1, 0);
                    }
                }
                ((x, z), Some(c))
            };
            sim.load((0..81).map(load).collect());
            (0..150).for_each(|_| sim.flow_step());
            sim.velocity(at_wall.x as i32, at_wall.y as i32).length()
        };
        let (open, narrow) = (run(false), run(true));
        println!("acik {open:.2}, dar {narrow:.2}");
        assert!(narrow > open * 1.8 && narrow <= NARROW_MAX, "acik {open}, dar {narrow}");
    }

    /// Uretilen nehirde su denize dogru akar
    #[test]
    fn rivers_flow_to_the_sea() {
        let mut world = World::new(7);
        let (p, dir) = super::super::rivers::find_river(0, 0, world.terrain(), 40).unwrap();
        let at = vec3(p.x.round(), crate::SEA as f32, p.y.round());
        let (cx, cz) = (at.x as i32 >> 4, at.z as i32 >> 4);
        let mut sim = Sim::new(world.terrain());
        let mut chunks = Vec::new();
        for i in 0..81 {
            let (x, z) = (cx + i % 9 - 4, cz + i / 9 - 4);
            world.accept_generated(x, z, super::super::gen_chunk_data(x, z, world.terrain()).blocks);
            let c = &world.chunks[&(x, z)];
            chunks.push(((x, z), Some(scan(&c.blocks, c.max_y))));
        }
        sim.load(chunks);
        (0..100).for_each(|_| sim.flow_step());
        let v = sim.velocity(at.x as i32, at.z as i32);
        assert!(v.dot(dir) > 0.35, "{v} {dir}");
    }

    /// Sure olcumu: `cargo test --release su_suresi -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn su_suresi() {
        let mut s = Sim::new(Terrain { rivers: false, ..1.into() });
        s.load((0..169).map(|i| ((i % 13, i / 13), Some(vec![(20, 6); 256]))).collect());
        let t = std::time::Instant::now();
        (0..50).for_each(|_| s.flow_step());
        println!("akis adimi {:?}", t.elapsed() / 50);
        let t = std::time::Instant::now();
        for _ in 0..50 {
            s.ripple_step((400, 400), &[(vec2(100.0, 100.0), 1.0, 0.1)]);
        }
        println!("halka adimi {:?}", t.elapsed() / 50);
    }
}
