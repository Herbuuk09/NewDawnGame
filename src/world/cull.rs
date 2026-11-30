use super::*;

// ======================= CULLING =======================
// Backface culling (chunk duzeyinde): kameraya arkasini donmus yuzleri cizme.
// dir: 0=ust 1=alt 2=+x 3=-x 4=+z 5=-z
pub fn chunk_face_hidden(dir: u8, cx: i32, cz: i32, max_y: i32, eye: Vec3) -> bool {
    let min_x = cx as f32 * 16.0;
    let min_z = cz as f32 * 16.0;
    match dir {
        0 => eye.y < 0.5,
        1 => eye.y > max_y as f32 - 0.5,
        2 => eye.x < min_x + 0.5,
        3 => eye.x > min_x + 14.5,
        4 => eye.z < min_z + 0.5,
        5 => eye.z > min_z + 14.5,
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

/// Ufuk (horizon) tabanli occlusion culling.
///
/// Chunk'lar goze yakinliga gore islenir. Her yon dilimi icin "bu egimin
/// altindaki her sey kesin olarak dolu araziye carpar" degeri tutulur. Bir chunk'in
/// EN YUKSEK noktasinin egimi, kapladigi tum dilimlerdeki ufkun altindaysa gizlidir.
/// Engel olarak sadece her sutunu kesin dolu olan yukseklik (min_solid) ve sadece
/// tamamen kapsanan dilimler kullanilir; bu yuzden gorunur bir chunk yanlislikla
/// gizlenmez (eski isin-ornekleme yontemi uzak arazide bosluklar birakiyordu).
pub fn compute_occlusion(world: &World, eye: Vec3, pcx: i32, pcz: i32, radius: i32) -> FastSet<(i32, i32)> {
    const BINS: usize = 2048;
    struct Item {
        key: (i32, i32),
        dmin_vis: f32,
        span_vis: (f32, f32),
        slope_top: f32,
        occluder: Option<(i64, (f32, f32), f32)>,
    }
    let bins_f = BINS as f32;
    let radius_sq = radius * radius;
    let mut items: Vec<Item> = Vec::with_capacity(world.chunks.len());
    for (&(cx, cz), c) in &world.chunks {
        if !c.has_mesh() {
            continue;
        }
        let dx = cx - pcx;
        let dz = cz - pcz;
        if dx * dx + dz * dz > radius_sq {
            continue;
        }
        let x0 = cx as f32 * 16.0 - 0.5;
        let z0 = cz as f32 * 16.0 - 0.5;
        let (x1, z1) = (x0 + 16.0, z0 + 16.0);
        // LOD agac taclari chunk sinirindan ~2 blok tasabilir
        let (vx0, vx1, vz0, vz1) = (x0 - 2.5, x1 + 2.5, z0 - 2.5, z1 + 2.5);
        let (dmin_vis, dmax_vis) = rect_distances(eye.x, eye.z, vx0, vx1, vz0, vz1);
        let top = c.max_y as f32 + 1.5;
        let slope_top = if top >= eye.y {
            (top - eye.y) / dmin_vis.max(0.001)
        } else {
            (top - eye.y) / dmax_vis.max(0.001)
        };
        let span_vis = rect_span(eye.x, eye.z, vx0, vx1, vz0, vz1, bins_f);
        let (dmin_occ, dmax_occ) = rect_distances(eye.x, eye.z, x0, x1, z0, z1);
        let occluder = if c.min_solid >= 0 && dmin_occ > 1.0 {
            let h = c.min_solid as f32 + 0.5;
            let slope = if h >= eye.y {
                (h - eye.y) / dmax_occ
            } else {
                (h - eye.y) / dmin_occ
            };
            Some((
                (dmax_occ * 64.0).ceil() as i64,
                rect_span(eye.x, eye.z, x0, x1, z0, z1, bins_f),
                slope,
            ))
        } else {
            None
        };
        items.push(Item {
            key: (cx, cz),
            dmin_vis,
            span_vis,
            slope_top,
            occluder,
        });
    }
    items.sort_unstable_by(|a, b| a.dmin_vis.total_cmp(&b.dmin_vis));

    let mut horizon = vec![f32::NEG_INFINITY; BINS];
    let mut pending: BinaryHeap<Reverse<(i64, usize)>> = BinaryHeap::new();
    let mut occluded = FastSet::default();
    for i in 0..items.len() {
        let dmin_key = (items[i].dmin_vis * 64.0).floor() as i64;
        // Sadece bu chunk'tan KESIN daha yakin olan engelleri ufka ekle
        while let Some(&Reverse((dmax_key, j))) = pending.peek() {
            if dmax_key > dmin_key {
                break;
            }
            pending.pop();
            if let Some((_, (lo, hi), slope)) = items[j].occluder {
                let mut b = lo.ceil() as i64;
                let end = hi.floor() as i64; // [b, b+1) tamamen icinde olmali
                while b < end {
                    let slot = &mut horizon[b.rem_euclid(BINS as i64) as usize];
                    if slope > *slot {
                        *slot = slope;
                    }
                    b += 1;
                }
            }
        }
        let item = &items[i];
        if item.dmin_vis > 24.0 {
            let (lo, hi) = item.span_vis;
            let mut hidden = true;
            let mut b = lo.floor() as i64;
            let end = hi.floor() as i64;
            while b <= end {
                if horizon[b.rem_euclid(BINS as i64) as usize] <= item.slope_top + 1e-4 {
                    hidden = false;
                    break;
                }
                b += 1;
            }
            if hidden {
                occluded.insert(item.key);
            }
        }
        if let Some((dmax_key, _, _)) = item.occluder {
            pending.push(Reverse((dmax_key, i)));
        }
    }
    occluded
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let hidden = compute_occlusion(&world, vec3(8.0, 22.6, 8.0), 0, 0, 6);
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
        let hidden = compute_occlusion(&world, vec3(8.0, 7.0, 8.0), 0, 0, 8);
        assert!(hidden.contains(&(6, 0)));
        assert!(!hidden.contains(&(2, 0)));
    }
}
