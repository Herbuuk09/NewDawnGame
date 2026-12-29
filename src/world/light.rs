//! Isik: gokyuzu isigi ve blok isigi (mesale gibi), 0..15 seviye.
//!
//! Her chunk mesh'lenirken 3x3 chunk'lik hacimde (bkz. World::padded_volume,
//! LIGHT_PAD) hesaplanir: 15 blok uzaga kadar yayilan isik chunk sinirinda
//! kesilmez. Sonuc yuzlere (yuzun onundeki hucrenin isigi) yazilir; merkez
//! chunk'in isigi hayvan / oyuncu / esya cizimi icin chunk'ta saklanir.
//!
//! Kurallar (Minecraft'a benzer):
//!  * gokyuzu: yukaridan acik sutunda 15, asagi dogru eksilmez; yana / yukari
//!    her adimda 1 azalir;
//!  * blok isigi: kaynakta seviyesi (mesale 14), her blokta 1 azalir ve duz
//!    gider: blogun arkasi golgede kalir, oraya yalnizca sekmis zayif isik ulasir;
//!  * yaprak ve su gecerken fazladan 1 azaltir; opak bloklar gecirmez.
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};

/// En parlak isik
pub const MAX_LIGHT: u8 = 15;
/// Hesap icin chunk'in her yaninda bu kadar blok (isik 15 adimda biter)
pub const LIGHT_PAD: i32 = 16;

/// Bloklarin isik seviyeleri (0 = isik vermez). Motor / ayar dosyasi
/// degistirebilir (bkz. set_emission); mesh iscileri buradan okur.
static EMISSION: [AtomicU8; 256] = {
    let mut a = [const { AtomicU8::new(0) }; 256];
    a[TORCH as usize] = AtomicU8::new(14);
    a
};

/// Varsayilan isik veren bloklar
pub const DEFAULT_EMISSION: &[(u8, u8)] = &[(TORCH, 14)];

/// Varsayilanlar yuklenir (acilista)
pub fn reset_emission() {
    for e in EMISSION.iter() {
        e.store(0, Ordering::Relaxed);
    }
    for &(b, l) in DEFAULT_EMISSION {
        EMISSION[b as usize].store(l, Ordering::Relaxed);
    }
}

/// Blogun isik seviyesini ayarlar (0..15)
pub fn set_emission(block: u8, level: u8) {
    EMISSION[block as usize].store(level.min(MAX_LIGHT), Ordering::Relaxed);
}

/// Blogun verdigi isik
pub fn emission(block: u8) -> u8 {
    EMISSION[block as usize].load(Ordering::Relaxed)
}

/// Isigi gecirir mi; geciriyorsa fazladan azalma (None = opak)
pub fn opacity(b: u8) -> Option<u8> {
    match b {
        AIR | GLASS | TORCH | DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN | LADDER => Some(0),
        _ if is_plant(b) || is_branch(b) => Some(0),
        LEAVES | WATER => Some(1),
        _ => None,
    }
}

/// Paketli isik degeri: ust 4 bit gokyuzu, alt 4 bit blok
pub fn pack(sky: u8, block: u8) -> u8 {
    sky.min(15) << 4 | block.min(15)
}

pub fn sky_of(l: u8) -> u8 {
    l >> 4
}

pub fn block_of(l: u8) -> u8 {
    l & 15
}

/// Hacmin (genislik `w`, yukseklik `h`, satir sirasi y, z, x) isigi.
/// Hacmin ustu acik gokyuzu sayilir.
pub fn compute(vol: &[u8], w: usize, h: usize) -> Vec<u8> {
    let layer = w * w;
    let n = layer * h;
    let mut sky = vec![0u8; n];
    let mut blk = vec![0u8; n];
    let mut queue: VecDeque<u32> = VecDeque::new();
    // Gokyuzu: her sutunda yukaridan ilk isik kesen bloga kadar 15
    for z in 0..w {
        for x in 0..w {
            let col = z * w + x;
            for y in (0..h).rev() {
                let i = y * layer + col;
                if opacity(vol[i]) != Some(0) {
                    break;
                }
                sky[i] = MAX_LIGHT;
            }
        }
    }
    // Yayilma kaynaklari: 15 olup altinda / yaninda daha karanlik gecirgen
    // hucre olanlar (hepsini kuyruga koymak da dogru ama yavas)
    let neighbors = |i: usize| -> [Option<usize>; 6] {
        let (y, rest) = (i / layer, i % layer);
        let (z, x) = (rest / w, rest % w);
        [
            (x + 1 < w).then(|| i + 1),
            (x > 0).then(|| i - 1),
            (z + 1 < w).then(|| i + w),
            (z > 0).then(|| i - w),
            (y + 1 < h).then(|| i + layer),
            (y > 0).then(|| i - layer),
        ]
    };
    for i in 0..n {
        if sky[i] == MAX_LIGHT && neighbors(i).iter().flatten().any(|&j| sky[j] < MAX_LIGHT - 1 && opacity(vol[j]).is_some()) {
            queue.push_back(i as u32);
        }
    }
    spread(&mut sky, vol, &mut queue, neighbors, layer, true);
    // Blok isigi: kaynaklar
    for i in 0..n {
        let e = emission(vol[i]);
        if e > 0 {
            blk[i] = e;
            queue.push_back(i as u32);
        }
    }
    spread(&mut blk, vol, &mut queue, neighbors, layer, false);
    let blk = direct_light(vol, &blk, w, h);
    sky.iter().zip(blk.iter()).map(|(&s, &b)| pack(s, b)).collect()
}

/// Kaynagi gormeyen yere kalan (duvarlardan sekmis) isigin payi: 1 / BOUNCE
const BOUNCE: u8 = 6;

/// Blok isiginin duz giden hali. `flood`: koseleri donerek yayilan isik; bir
/// kaynagin ulasabildigi hucreler onda sifirdan buyuktur.
fn direct_light(vol: &[u8], flood: &[u8], w: usize, h: usize) -> Vec<u8> {
    let layer = w * w;
    let mut out: Vec<u8> = flood.iter().map(|&f| f / BOUNCE).collect();
    for i in 0..vol.len() {
        let e = emission(vol[i]);
        if e == 0 {
            continue;
        }
        out[i] = out[i].max(e);
        let at = [(i % layer % w) as i32, (i / layer) as i32, (i % layer / w) as i32];
        let r = e as i32 - 1;
        let range = |c: i32, end: usize| (c - r).max(0)..(c + r + 1).min(end as i32);
        for y in range(at[1], h) {
            for z in range(at[2], w) {
                for x in range(at[0], w) {
                    let j = (y as usize * w + z as usize) * w + x as usize;
                    let d = [x - at[0], y - at[1], z - at[2]];
                    let level = e as f32 - ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f32).sqrt();
                    if flood[j] == 0 || level < out[j] as f32 + 0.5 {
                        continue;
                    }
                    // Hucrenin dort yerinden bakilir: golge kenari yumusar
                    const SPOTS: [[f32; 3]; 4] = [[0.3, 0.25, 0.2], [-0.3, -0.25, 0.25], [0.25, -0.2, -0.3], [-0.25, 0.3, -0.25]];
                    let sum: f32 = SPOTS
                        .iter()
                        .map(|s| ray(vol, w, at, [0, 1, 2].map(|k| d[k] as f32 + s[k])).map_or(0.0, |lost| (level - lost).max(0.0)))
                        .sum();
                    out[j] = out[j].max((sum / 4.0).round() as u8);
                }
            }
        }
    }
    out
}

/// `from` hucresinin ortasindan `d` kadar oteye duz giden isik: yolda opak blok
/// varsa None, yoksa yaprak / suda kaybettigi
fn ray(vol: &[u8], w: usize, from: [i32; 3], d: [f32; 3]) -> Option<f32> {
    let mut c = from;
    let step = d.map(|v| if v < 0.0 { -1 } else { 1 });
    let delta = d.map(|v| 1.0 / v.abs().max(1e-6));
    let mut next = delta.map(|v| v * 0.5);
    let mut lost = 0.0;
    loop {
        let k = if next[0] <= next[1] && next[0] <= next[2] { 0 } else if next[1] <= next[2] { 1 } else { 2 };
        if next[k] >= 1.0 {
            return Some(lost);
        }
        next[k] += delta[k];
        c[k] += step[k];
        // Hedef hucre hacmin icinde; ondan yarim blok tasan ornekler bakilmaz
        let i = (c[1] as usize).checked_mul(w).and_then(|v| v.checked_add(c[2] as usize)).and_then(|v| v.checked_mul(w)).and_then(|v| v.checked_add(c[0] as usize));
        lost += opacity(*vol.get(i?)?)? as f32;
    }
}

/// Kuyruktaki hucrelerden isigi yayar. `sky`: asagi dogru 15 eksilmeden iner.
fn spread(
    level: &mut [u8],
    vol: &[u8],
    queue: &mut VecDeque<u32>,
    neighbors: impl Fn(usize) -> [Option<usize>; 6],
    layer: usize,
    sky: bool,
) {
    while let Some(i) = queue.pop_front() {
        let i = i as usize;
        let l = level[i];
        if l <= 1 {
            continue;
        }
        for (k, j) in neighbors(i).into_iter().enumerate() {
            let Some(j) = j else {
                continue;
            };
            let Some(extra) = opacity(vol[j]) else {
                continue;
            };
            // Asagi (k == 5) inen gokyuzu isigi gecirgen bloktan eksilmeden gecer
            let down_sky = sky && k == 5 && l == MAX_LIGHT && j + layer == i;
            let next = if down_sky { l - extra } else { l.saturating_sub(1 + extra) };
            if next > level[j] {
                level[j] = next;
                queue.push_back(j as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 20;

    fn vol(h: usize) -> Vec<u8> {
        vec![AIR; W * W * h]
    }

    fn at(x: usize, y: usize, z: usize) -> usize {
        (y * W + z) * W + x
    }

    #[test]
    fn open_sky_is_full_and_roof_shades_with_falloff() {
        reset_emission();
        let h = 12;
        let mut v = vol(h);
        // Zemin y = 0, y = 6'da 9x9 cati (x, z 5..14)
        for z in 0..W {
            for x in 0..W {
                v[at(x, 0, z)] = STONE;
                if (5..14).contains(&x) && (5..14).contains(&z) {
                    v[at(x, 6, z)] = STONE;
                }
            }
        }
        let l = compute(&v, W, h);
        assert_eq!(sky_of(l[at(1, 3, 1)]), 15, "acik alan");
        // Catinin altinda kenardan iceri girdikce kararir
        let edge = sky_of(l[at(5, 3, 9)]);
        let mid = sky_of(l[at(9, 3, 9)]);
        assert_eq!(edge, 14);
        assert!(mid < edge && mid >= 10, "orta {mid}");
        // Opak blogun icinde isik yok
        assert_eq!(l[at(9, 6, 9)], 0);
    }

    #[test]
    fn torch_light_does_not_wrap_behind_a_block() {
        reset_emission();
        let h = 10;
        let mut v = vol(h);
        for z in 0..W {
            for x in 0..W {
                v[at(x, 0, z)] = STONE;
            }
        }
        v[at(6, 1, 9)] = TORCH;
        let open = compute(&v, W, h);
        v[at(8, 1, 9)] = STONE;
        let l = compute(&v, W, h);
        // Blogun onu ve yanlari ayni, arkasi golgede
        assert_eq!(block_of(l[at(7, 1, 9)]), 13);
        assert_eq!(block_of(l[at(8, 1, 12)]), block_of(open[at(8, 1, 12)]));
        for x in 9..12 {
            assert!(block_of(open[at(x, 1, 9)]) >= 9);
            assert!(block_of(l[at(x, 1, 9)]) <= 2, "{x}: {}", block_of(l[at(x, 1, 9)]));
        }
    }

    #[test]
    fn torch_lights_closed_room_and_fades() {
        reset_emission();
        let h = 10;
        let mut v = vec![STONE; W * W * h];
        // Kapali oda: x, z 2..17, y 1..5 bos
        for y in 1..5 {
            for z in 2..17 {
                for x in 2..17 {
                    v[at(x, y, z)] = AIR;
                }
            }
        }
        v[at(9, 1, 9)] = TORCH;
        let l = compute(&v, W, h);
        assert_eq!(sky_of(l[at(9, 2, 9)]), 0, "kapali odada gok isigi yok");
        assert_eq!(block_of(l[at(9, 1, 9)]), 14);
        assert_eq!(block_of(l[at(10, 1, 9)]), 13);
        assert_eq!(block_of(l[at(14, 1, 9)]), 9);
        // Cam isigi gecirir, tas gecirmez
        assert_eq!(opacity(GLASS), Some(0));
        assert_eq!(opacity(STONE), None);
        set_emission(GLASS, 7);
        assert_eq!(emission(GLASS), 7);
        reset_emission();
        assert_eq!(emission(GLASS), 0);
    }
}
