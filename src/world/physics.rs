use super::*;

// ======================= FIZIK =======================
pub fn cell_of(p: Vec3) -> Cell {
    (
        (p.x + 0.5).floor() as i32,
        (p.y + 0.5).floor() as i32,
        (p.z + 0.5).floor() as i32,
    )
}

/// Carpisan blok mu (mesale ve acik kapidan gecilir)
pub fn is_solid(b: u8) -> bool {
    b != AIR && b != WATER && b != TORCH && b != DOOR_OPEN && b != DOOR_TOP_OPEN
}

/// Nisan alinabilen (kirilabilen / kullanilabilen) blok mu
pub fn is_targetable(b: u8) -> bool {
    b != AIR && b != WATER
}

pub fn collides(world: &World, feet: Vec3) -> bool {
    // Oyuncu boyu ~1.8 blok (2 bloktan biraz kisa)
    collides_at(world, feet, &[0.05, 0.9, 1.8])
}

/// Surunen oyuncu: bir blokluk bosluga sigar
pub fn collides_crawling(world: &World, feet: Vec3) -> bool {
    collides_at(world, feet, &[0.05, 0.9])
}

fn collides_at(world: &World, feet: Vec3, heights: &[f32]) -> bool {
    for dx in [-0.3f32, 0.3] {
        for dz in [-0.3f32, 0.3] {
            for &dy in heights {
                let c = cell_of(vec3(feet.x + dx, feet.y + dy, feet.z + dz));
                if is_solid(world.get(c.0, c.1, c.2)) {
                    return true;
                }
            }
        }
    }
    false
}

// Ayagin altinda (herhangi bir kosede) zemin var mi? (egilirken kenar kontrolu)
pub fn has_support(world: &World, feet: Vec3) -> bool {
    for dx in [-0.3f32, 0.3] {
        for dz in [-0.3f32, 0.3] {
            let c = cell_of(vec3(feet.x + dx, feet.y - 0.25, feet.z + dz));
            if is_solid(world.get(c.0, c.1, c.2)) {
                return true;
            }
        }
    }
    false
}

/// Oyuncunun ulasabildigi en uzak mesafe (blok)
pub const REACH: f32 = 6.0;

/// Bakilan blok ve onun bakilan yuzundeki komsu hucre (blok koyulacak yer).
/// Hucre hucre ilerleyen DDA (Amanatides-Woo): isinin gectigi her hucreye tam
/// bir kez bakar (~10 sorgu). Eskiden 0.02'lik adimlarla ~300 sorgu yapiliyordu
/// ve kose gecislerinde "onceki hucre" capraz cikabiliyordu (blok capraza
/// konuyordu); burada komsu hucre her zaman bir yuz komsusudur.
pub fn raycast(world: &World, eye: Vec3, dir: Vec3) -> Option<(Cell, Cell)> {
    let dir = dir.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }
    // Bloklar tam sayi koordinata ortali: hucre sinirlari x.5'te
    let origin = eye + Vec3::splat(0.5);
    let mut cell = cell_of(eye);
    let mut prev = cell;
    let step = |d: f32| if d > 0.0 { 1 } else { -1 };
    let (sx, sy, sz) = (step(dir.x), step(dir.y), step(dir.z));
    // Bir sonraki sinira kalan isin mesafesi ve bir hucre boyunca ilerleme
    let first = |o: f32, c: i32, d: f32| {
        if d == 0.0 {
            f32::INFINITY
        } else {
            let edge = if d > 0.0 { (c + 1) as f32 } else { c as f32 };
            (edge - o) / d
        }
    };
    let delta = |d: f32| if d == 0.0 { f32::INFINITY } else { (1.0 / d).abs() };
    let mut t_max = vec3(
        first(origin.x, cell.0, dir.x),
        first(origin.y, cell.1, dir.y),
        first(origin.z, cell.2, dir.z),
    );
    let t_delta = vec3(delta(dir.x), delta(dir.y), delta(dir.z));
    let mut t = 0.0;
    while t <= REACH {
        if is_targetable(world.get(cell.0, cell.1, cell.2)) {
            return Some((cell, prev));
        }
        prev = cell;
        if t_max.x < t_max.y && t_max.x < t_max.z {
            t = t_max.x;
            t_max.x += t_delta.x;
            cell.0 += sx;
        } else if t_max.y < t_max.z {
            t = t_max.y;
            t_max.y += t_delta.y;
            cell.1 += sy;
        } else {
            t = t_max.z;
            t_max.z += t_delta.z;
            cell.2 += sz;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raycast_hits_ground_and_returns_face_neighbor() {
        let seed = 4321;
        let mut world = World::new(seed);
        for cz in -1..=1 {
            for cx in -1..=1 {
                world.accept_generated(cx, cz, gen_chunk_data(cx, cz, seed).blocks);
            }
        }
        let h = terrain_height(3, 3, seed);
        let eye = vec3(3.0, h as f32 + 2.0, 3.0);
        // Dumduz asagi: tam alttaki blok, komsu hucre onun ustu
        let (hit, prev) = raycast(&world, eye, vec3(0.0, -1.0, 0.0)).unwrap();
        assert_eq!(hit, (3, h, 3));
        assert_eq!(prev, (3, h + 1, 3));
        // Egik bakislarda da komsu hucre her zaman bir YUZ komsusu
        for (dx, dz) in [(0.7, 0.3), (-0.5, 0.9), (0.33, -0.66), (1.0, 1.0)] {
            if let Some((hit, prev)) = raycast(&world, eye, vec3(dx, -0.8, dz)) {
                let d = (hit.0 - prev.0).abs() + (hit.1 - prev.1).abs() + (hit.2 - prev.2).abs();
                assert_eq!(d, 1, "capraz komsu: {:?} {:?}", hit, prev);
            }
        }
        // Gokyuzune bakinca bir sey bulunmaz
        assert!(raycast(&world, eye, vec3(0.0, 1.0, 0.0)).is_none());
    }
}
