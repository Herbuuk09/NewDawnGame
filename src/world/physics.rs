use super::*;

// ======================= FIZIK =======================
pub fn cell_of(p: Vec3) -> Cell {
    (
        (p.x + 0.5).floor() as i32,
        (p.y + 0.5).floor() as i32,
        (p.z + 0.5).floor() as i32,
    )
}

/// Hucreyi dolduran, carpisan blok mu (mesale, merdiven, acik kapi ve bitkilerden
/// gecilir; ince dala oyuncu carpar, bkz. box_hits)
pub fn is_solid(b: u8) -> bool {
    b != AIR && b != WATER && b != TORCH && b != LADDER && b != DOOR_OPEN && b != DOOR_TOP_OPEN && !is_plant(b) && !is_branch(b)
}

/// Nisan alinabilen (kirilabilen / kullanilabilen) blok mu
pub fn is_targetable(b: u8) -> bool {
    b != AIR && b != WATER
}

pub fn collides(world: &World, feet: Vec3) -> bool {
    // Oyuncu boyu ~1.8 blok (2 bloktan biraz kisa)
    collides_at(world, feet, 1.8)
}

/// Surunen oyuncu: bir blokluk bosluga sigar
pub fn collides_crawling(world: &World, feet: Vec3) -> bool {
    collides_at(world, feet, 0.9)
}

fn collides_at(world: &World, feet: Vec3, height: f32) -> bool {
    box_hits(world, feet + vec3(-0.3, 0.05, -0.3), feet + vec3(0.3, height, 0.3))
}

/// Hucredeki arazi basamaginin ceyrekleri (bkz. steps::mask)
fn steps_in(world: &World, c: Cell) -> u8 {
    if !super::steps::grows_at(c.0, c.2, world.seed) {
        return 0;
    }
    super::steps::mask(|x, y, z| world.get(x, y, z), |x, z| terrain_height(x, z, world.terrain()), c)
}

/// Nokta kati bir seyin icindeyse onun ustu: blokta blogun, arazi basamaginda
/// basamagin ust yuzu
pub fn solid_top(world: &World, p: Vec3) -> Option<f32> {
    let c = cell_of(p);
    if is_solid(world.get(c.0, c.1, c.2)) {
        return Some(c.1 as f32 + 0.5);
    }
    let top = c.1 as f32 - 0.5 + super::steps::HEIGHT;
    let quarter = (p.x >= c.0 as f32) as u8 + 2 * (p.z >= c.2 as f32) as u8;
    (p.y < top && steps_in(world, c) >> quarter & 1 == 1).then_some(top)
}

/// Yururken basilacak zemin: `feet`in en cok bir basamak ustunde ya da altinda.
/// Onu duvar ya da ucurumsa None.
pub fn floor_near(world: &World, feet: Vec3) -> Option<f32> {
    const PROBE: f32 = 0.04;
    let half = super::steps::HEIGHT;
    let probe = |y: f32| solid_top(world, vec3(feet.x, y, feet.z));
    if probe(feet.y + half + PROBE).is_some() {
        return None;
    }
    [half - PROBE, -PROBE, -half - PROBE].into_iter().find_map(|d| probe(feet.y + d))
}

/// Kutu hucredeki arazi basamagina giriyor mu
fn hits_step(world: &World, c: Cell, lo: Vec3, hi: Vec3) -> bool {
    if lo.y >= c.1 as f32 - 0.5 + super::steps::HEIGHT {
        return false;
    }
    let (x, z) = (c.0 as f32, c.2 as f32);
    let half = |i: i32, at: f32, lo: f32, hi: f32| if i == 0 { lo < at } else { hi > at };
    let mask = steps_in(world, c);
    (0..4).any(|i| mask >> i & 1 == 1 && half(i & 1, x, lo.x, hi.x) && half(i >> 1, z, lo.z, hi.z))
}

/// Verilen araliktaki kati kutular (blok, arazi basamagi, ince dal): en kucuk ve
/// en buyuk kose
pub fn solid_boxes(world: &World, lo: Vec3, hi: Vec3, out: &mut Vec<(Vec3, Vec3)>) {
    out.clear();
    let (a, b) = (cell_of(lo), cell_of(hi));
    for (x, y, z) in (a.0..=b.0).flat_map(|x| (a.1..=b.1).flat_map(move |y| (a.2..=b.2).map(move |z| (x, y, z)))) {
        let block = world.get(x, y, z);
        let at = vec3(x as f32, y as f32, z as f32);
        if is_solid(block) || is_branch(block) {
            let half = if is_branch(block) { branch_size(block) * 0.5 } else { Vec3::splat(0.5) };
            out.push((at - half, at + half));
            continue;
        }
        let mask = steps_in(world, (x, y, z));
        for i in (0..4).filter(|i| mask >> i & 1 == 1) {
            let lo = at + vec3((i & 1) as f32 * 0.5 - 0.5, -0.5, (i >> 1) as f32 * 0.5 - 0.5);
            out.push((lo, lo + vec3(0.5, super::steps::HEIGHT, 0.5)));
        }
    }
}

/// Kutu kati bir bloga, arazi basamagina ya da ince bir dala giriyor mu
fn box_hits(world: &World, lo: Vec3, hi: Vec3) -> bool {
    let (a, b) = (cell_of(lo), cell_of(hi));
    (a.1..=b.1).any(|y| {
        (a.2..=b.2).any(|z| {
            (a.0..=b.0).any(|x| {
                let block = world.get(x, y, z);
                is_solid(block)
                    || is_branch(block) && {
                        let half = branch_size(block) * 0.5;
                        let at = vec3(x as f32, y as f32, z as f32);
                        lo.cmplt(at + half).all() && hi.cmpgt(at - half).all()
                    }
                    || hits_step(world, (x, y, z), lo, hi)
            })
        })
    })
}

/// Dalin govdeden uca uzanan cubugunun boyutu
fn branch_size(b: u8) -> Vec3 {
    let ((x, z), _) = branch_dir(b).unwrap_or_default();
    vec3(if x != 0 { 1.0 } else { BRANCH_THICK }, BRANCH_THICK, if z != 0 { 1.0 } else { BRANCH_THICK })
}

/// `feet`ten asagi `down` blok inerken ayagin basacagi dalin ustu
pub fn branch_floor(world: &World, feet: Vec3, down: f32) -> Option<f32> {
    let (a, b) = (cell_of(feet - vec3(0.3, down, 0.3)), cell_of(feet + vec3(0.3, 0.0, 0.3)));
    (a.1..=b.1).rev().find_map(|y| {
        let top = y as f32 + BRANCH_THICK * 0.5;
        let hit = |x: i32, z: i32| {
            let block = world.get(x, y, z);
            let half = branch_size(block) * 0.5 + Vec3::splat(0.3);
            is_branch(block) && (feet.x - x as f32).abs() < half.x && (feet.z - z as f32).abs() < half.z
        };
        (top <= feet.y + 0.051 && top >= feet.y - down && (a.2..=b.2).any(|z| (a.0..=b.0).any(|x| hit(x, z)))).then_some(top)
    })
}

/// Govdenin ortasindan basilan zemine yatay yol (egilirken kenar kontrolu):
/// ortanin alti doluysa sifir, govdenin altinda hic zemin yoksa None
pub fn overhang(world: &World, feet: Vec3) -> Option<Vec3> {
    let mut boxes = Vec::new();
    solid_boxes(world, feet - vec3(0.3, 0.25, 0.3), feet + vec3(0.3, 0.0, 0.3), &mut boxes);
    let ways = boxes.iter().filter(|(lo, hi)| lo.y < feet.y - 0.01 && hi.y > feet.y - 0.25 && hi.y < feet.y + 0.05);
    ways.map(|(lo, hi)| (feet.clamp(*lo, *hi) - feet) * vec3(1.0, 0.0, 1.0))
        .filter(|d| d.abs().max_element() < 0.3)
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
}

/// Yan yonun birim vektoru (2 +X, 3 -X, 4 +Z, 5 -Z)
pub fn side_vec(dir: usize) -> Vec3 {
    match dir {
        2 => Vec3::X,
        3 => -Vec3::X,
        4 => Vec3::Z,
        _ => -Vec3::Z,
    }
}

/// Mesalenin saklanan yonu: 0 yerde, 1..=4 duvarda (duvarin tarafi SIDES[yon - 1])
const SIDES: [usize; 4] = [4, 2, 5, 3];

/// Duvardaki mesaleden duvara dogru birim vektor (yerdeyse None)
pub fn torch_wall(facing: u8) -> Option<Vec3> {
    SIDES.get((facing as usize).checked_sub(1)?).map(|&d| side_vec(d))
}

/// Mesaleyi tasiyan blogun mesaleye gore yeri
pub fn torch_support(facing: u8) -> Cell {
    torch_wall(facing).map_or((0, -1, 0), |n| (n.x as i32, 0, n.z as i32))
}

/// `at`e konan mesalenin yonu: nisan alinan `hit` blogunun yanina, o olmazsa
/// yere, o da olmazsa yandaki bir duvara. Tutunacak yer yoksa None.
pub fn torch_mount(world: &World, at: Cell, hit: Cell) -> Option<u8> {
    mount(world, at, hit, 0)
}

/// `at`e konan merdivenin yonu: mesaleninki gibi, ama yalniz duvara
pub fn ladder_mount(world: &World, at: Cell, hit: Cell) -> Option<u8> {
    mount(world, at, hit, 1)
}

/// `at`in tutunacagi yon, `first`..=4 arasinda (0 yer, 1..=4 duvarlar)
fn mount(world: &World, at: Cell, hit: Cell, first: u8) -> Option<u8> {
    let holds = |f: u8| {
        let s = torch_support(f);
        is_solid(world.get(at.0 + s.0, at.1 + s.1, at.2 + s.2))
    };
    let aimed = (1..=4).find(|&f| {
        let s = torch_support(f);
        (at.0 + s.0, at.1 + s.1, at.2 + s.2) == hit
    });
    aimed.filter(|&f| holds(f)).or_else(|| (first..=4).find(|&f| holds(f)))
}

/// `feet`te ayaklari olan biri merdivende mi
pub fn on_ladder(world: &World, feet: Vec3) -> bool {
    let c = cell_of(feet);
    world.get(c.0, c.1, c.2) == LADDER
}

/// Mesale cubugunun boyu ve alevin cubuk dibinden yuksekligi
pub const TORCH_STICK: f32 = 0.6;
const TORCH_FLAME: f32 = 0.64;

/// Mesale cubugunun dibi (blok merkezine gore); +Y cubuk boyunca
pub fn torch_matrix(facing: u8) -> Mat4 {
    match torch_wall(facing) {
        None => Mat4::from_translation(vec3(0.0, -0.5, 0.0)),
        Some(n) => {
            Mat4::from_translation(n * 0.45 + vec3(0.0, -0.22, 0.0)) * Mat4::from_axis_angle(Vec3::Y.cross(-n), 0.42)
        }
    }
}

/// Alevin blok merkezine gore yeri
pub fn torch_flame(facing: u8) -> Vec3 {
    torch_matrix(facing).transform_point3(vec3(0.0, TORCH_FLAME, 0.0))
}

/// Kapi kanadinin (merkez, boy) kutusu, blok merkezine gore. Kapali: on yuzde
/// (koyana bakan kenar); acik: yan kenara yatar.
pub fn door_box(b: u8, facing: u8) -> (Vec3, Vec3) {
    let rot = facing as usize;
    let n = side_vec(SIDES[(rot + crate::blocks::is_door_open(b) as usize) % 4]);
    let thick = 3.0 / 16.0;
    (n * (0.5 - thick / 2.0), Vec3::ONE - n.abs() * (1.0 - thick))
}

/// Dal cubugunun kalinligi
pub const BRANCH_THICK: f32 = 0.375;

/// Uzun otun boyu: kendi hucresinden tasar (bkz. raycast)
const TALL_GRASS_HEIGHT: f32 = 1.6;

/// Blogun nisan alinan ve cercevelenen (merkez, boy) kutusu, blok merkezine gore
pub fn block_box(world: &World, c: Cell) -> (Vec3, Vec3) {
    let b = world.get(c.0, c.1, c.2);
    if b == TORCH {
        return match torch_wall(world.facing_of(c.0, c.1, c.2)) {
            None => (vec3(0.0, -0.13, 0.0), vec3(0.18, 0.74, 0.18)),
            Some(n) => (n * 0.29 + vec3(0.0, 0.11, 0.0), Vec3::splat(0.18) + n.abs() * 0.24 + Vec3::Y * 0.52),
        };
    }
    if b == LADDER {
        let n = torch_wall(world.facing_of(c.0, c.1, c.2)).unwrap_or(Vec3::Z);
        return (n * 0.375, vec3(0.75, 1.0, 0.75) - n.abs() * 0.625);
    }
    if is_plant(b) {
        let height = match b {
            SHORT_GRASS => 0.6,
            TALL_GRASS => TALL_GRASS_HEIGHT,
            _ => 0.3 + 0.2 * (b - WHEAT_YOUNG) as f32,
        };
        return (vec3(0.0, height * 0.5 - 0.5, 0.0), vec3(0.8, height, 0.8));
    }
    if is_branch(b) {
        return (Vec3::ZERO, branch_size(b));
    }
    if is_door(b) {
        return door_box(b, world.facing_of(c.0, c.1, c.2));
    }
    (Vec3::ZERO, Vec3::ONE)
}

/// Isin, blogun kendi kutusuna degiyor mu (ince bloklar hucreyi doldurmaz)
fn hits_box(world: &World, c: Cell, eye: Vec3, dir: Vec3) -> bool {
    let (center, size) = block_box(world, c);
    if size == Vec3::ONE {
        return true;
    }
    let o = eye - vec3(c.0 as f32, c.1 as f32, c.2 as f32) - center;
    let (mut near, mut far) = (0.0f32, REACH);
    for k in 0..3 {
        let h = size[k] * 0.5;
        if dir[k].abs() < 1e-6 {
            if o[k].abs() > h {
                return false;
            }
            continue;
        }
        let (a, b) = ((-h - o[k]) / dir[k], (h - o[k]) / dir[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    near <= far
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
        if is_targetable(world.get(cell.0, cell.1, cell.2)) && hits_box(world, cell, eye, dir) {
            return Some((cell, prev));
        }
        // Uzun otun tasan ucuna da nisan alinir
        let below = (cell.0, cell.1 - 1, cell.2);
        if world.get(below.0, below.1, below.2) == TALL_GRASS && hits_box(world, below, eye, dir) {
            return Some((below, cell));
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
    fn torch_hangs_on_walls_and_is_aimed_by_its_own_shape() {
        let mut world = World::new(1);
        let mut blocks = gen_chunk_data(0, 0, 1.into()).blocks;
        blocks.iter_mut().for_each(|b| *b = AIR);
        world.accept_generated(0, 0, blocks);
        world.set(5, 30, 5, STONE);
        // Duvarin dort yanina: her biri kendi duvarina tutunur
        for (at, d) in [((6, 30, 5), (-1, 0, 0)), ((4, 30, 5), (1, 0, 0)), ((5, 30, 6), (0, 0, -1)), ((5, 30, 4), (0, 0, 1))] {
            let f = torch_mount(&world, at, (5, 30, 5)).unwrap();
            assert!((1..=4).contains(&f));
            assert_eq!(torch_support(f), d);
            // Alev duvardan uzaga ve yukari egik
            let flame = torch_flame(f);
            assert!(flame.y > 0.2 && flame.dot(torch_wall(f).unwrap()) < 0.4);
        }
        assert_eq!(torch_mount(&world, (5, 31, 5), (5, 30, 5)), Some(0));
        assert_eq!(torch_mount(&world, (9, 30, 9), (9, 31, 9)), None);
        // Yerdeki mesale: govdesine bakinca secilir, bos kosesinden gecilir
        world.set(5, 31, 5, TORCH);
        world.set(8, 31, 5, STONE);
        assert_eq!(raycast(&world, vec3(3.0, 31.0, 5.0), Vec3::X).unwrap().0, (5, 31, 5));
        assert_eq!(raycast(&world, vec3(3.0, 31.0, 5.35), Vec3::X).unwrap().0, (8, 31, 5));
    }

    #[test]
    fn ladder_needs_a_wall() {
        let mut world = World::new(1);
        world.accept_generated(0, 0, vec![AIR; gen_chunk_data(0, 0, 1.into()).blocks.len()]);
        world.set(5, 30, 5, STONE);
        assert_eq!(ladder_mount(&world, (5, 31, 5), (5, 30, 5)), None, "yere konmaz");
        let facing = ladder_mount(&world, (4, 30, 5), (5, 30, 5)).unwrap();
        assert_eq!(torch_support(facing), (1, 0, 0));
        world.set(4, 30, 5, LADDER);
        world.set_facing(4, 30, 5, facing);
        // Ondeki ince kutuya nisan alinir, hucrenin bos yanindan gecilir
        assert_eq!(raycast(&world, vec3(2.0, 30.0, 5.0), Vec3::X).unwrap().0, (4, 30, 5));
        assert!(raycast(&world, vec3(4.0, 30.0, 2.0), Vec3::Z).is_none());
        assert!(on_ladder(&world, vec3(4.0, 29.6, 5.0)));
    }

    #[test]
    fn raycast_hits_ground_and_returns_face_neighbor() {
        let seed = 4321;
        let mut world = World::new(seed);
        for cz in -1..=1 {
            for cx in -1..=1 {
                world.accept_generated(cx, cz, gen_chunk_data(cx, cz, seed.into()).blocks);
            }
        }
        let h = terrain_height(3, 3, seed.into());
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
