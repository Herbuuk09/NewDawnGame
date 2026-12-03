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
//!  * blok isigi: kaynakta seviyesi (mesale 14), her adimda 1 azalir;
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
        AIR | GLASS | TORCH | DOOR | DOOR_TOP | DOOR_OPEN | DOOR_TOP_OPEN => Some(0),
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
    sky.iter().zip(blk.iter()).map(|(&s, &b)| pack(s, b)).collect()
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
