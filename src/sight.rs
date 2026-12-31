//! Kucuk seylerin (canli, ceset, yerdeki esya, mesale, kapi) kameradan gorunup
//! gorunmedigi: gorus alaninda mi ve araya dolu blok giriyor mu. Magaradaki
//! mesale ya da tepenin arkasindaki ceset bosuna cizilmez.
use crate::blocks::{AIR, LEAVES};
use crate::render::Frustum;
use crate::world::{cell_of, idx, is_cube, shows_behind, FastMap, World};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};

/// Gorunenin ve gizlenenin sonucu bu kadar saniye kullanilir: gorunen erken
/// kaybolmaz, gizlenen koseden cikinca hemen belirir
const KEEP_SEEN: f64 = 0.25;
const KEEP_HIDDEN: f64 = 0.03;
/// Kutu yanlardan ve ustten bu kadar buyuk sayilir (blok): cikmadan az once
/// cizilsin. Alttan buyumez: zeminin icindeki nokta hep kapali cikar.
const GROW: f32 = 0.4;
/// Isinlarin arasi (blok): bir blokluk delikten gorunen kacmaz
const GAP: f32 = 0.8;
/// Bir karede isinlarin gezebilecegi hucre; asilirsa kalani gorunur sayilir
const BUDGET: u32 = 40_000;

/// `seen(kimlik, en kucuk kose, en buyuk kose)`
pub type Seen<'a> = &'a dyn Fn(u64, Vec3, Vec3) -> bool;

/// Kimlikler tur basina ayri araliktadir (canli ve ceset ayni sayiyi alabilir)
pub fn sight_id(kind: u8, id: u64) -> u64 {
    id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ kind as u64
}

#[derive(Default)]
pub struct Sight {
    known: RefCell<FastMap<u64, (bool, f64)>>,
    left: Cell<u32>,
}

impl Sight {
    /// Yeni kare: eskiyen sonuclari atar
    pub fn begin(&self, now: f64) {
        self.known.borrow_mut().retain(|_, (_, until)| *until > now);
        self.left.set(BUDGET);
    }

    /// Kutu cizilmeli mi. `frustum` / `walls` None ise o eleme kapalidir.
    pub fn sees(&self, id: u64, (lo, hi): (Vec3, Vec3), eye: Vec3, frustum: Option<&Frustum>, walls: Option<&World>, now: f64) -> bool {
        if frustum.is_some_and(|f| !f.aabb_visible(lo, hi)) {
            return false;
        }
        let Some(world) = walls else { return true };
        if let Some(&(seen, _)) = self.known.borrow().get(&id) {
            return seen;
        }
        let mut left = self.left.get();
        if left == 0 {
            return true;
        }
        let seen = open_line(world, eye, lo + vec3(-GROW, 0.05, -GROW), hi + GROW, &mut left);
        self.left.set(left);
        self.known.borrow_mut().insert(id, (seen, now + if seen { KEEP_SEEN } else { KEEP_HIDDEN }));
        seen
    }
}

/// Gozden kutunun herhangi bir yerine dolu bloga carpmadan gidiliyor mu
fn open_line(world: &World, eye: Vec3, lo: Vec3, hi: Vec3, left: &mut u32) -> bool {
    let size = hi - lo;
    let n = (size / GAP).ceil().clamp(Vec3::ONE, Vec3::splat(6.0)).as_ivec3();
    let at = |i: i32, n: i32| i as f32 / n as f32;
    // Once orta: cogu acikta duran sey tek isinla biter
    std::iter::once(lo + size * 0.5)
        .chain((0..=n.y).rev().flat_map(|y| (0..=n.z).flat_map(move |z| (0..=n.x).map(move |x| lo + size * vec3(at(x, n.x), at(y, n.y), at(z, n.z))))))
        .any(|p| !blocked(world, eye, p, left))
}

/// Isin yolda butun yuzu kaplayan, arkasini gostermeyen bir bloga carpiyor mu.
/// Goz bir blogun icindeyse ya da blok verisi yoksa carpmaz sayilir.
fn blocked(world: &World, from: Vec3, to: Vec3, left: &mut u32) -> bool {
    let d = to - from;
    let mut cell = IVec3::from(cell_of(from));
    let end = IVec3::from(cell_of(to));
    let step = d.signum().as_ivec3();
    let side = |c: i32, s: i32, o: f32, d: f32| if d == 0.0 { f32::INFINITY } else { (c as f32 + 0.5 * s as f32 - o) / d };
    let mut next = vec3(side(cell.x, step.x, from.x, d.x), side(cell.y, step.y, from.y, d.y), side(cell.z, step.z, from.z, d.z));
    let each = vec3(1.0 / d.x.abs(), 1.0 / d.y.abs(), 1.0 / d.z.abs());
    let mut chunk = ((i32::MIN, 0), None);
    let mut wall = |c: IVec3| {
        let key = (c.x.div_euclid(16), c.z.div_euclid(16));
        if chunk.0 != key {
            chunk = (key, world.chunks.get(&key));
        }
        let b = chunk.1.filter(|_| c.y >= 0).and_then(|ch| ch.blocks.get(idx(c.x.rem_euclid(16), c.y, c.z.rem_euclid(16))));
        let b = b.copied().unwrap_or(AIR);
        is_cube(b) && !shows_behind(b) && b != LEAVES
    };
    if wall(cell) {
        return false;
    }
    while cell != end && *left > 0 {
        *left -= 1;
        let t = next.min_element();
        if t > 1.0 {
            return false;
        }
        if t == next.x {
            cell.x += step.x;
            next.x += each.x;
        } else if t == next.y {
            cell.y += step.y;
            next.y += each.y;
        } else {
            cell.z += step.z;
            next.z += each.z;
        }
        // Son hucre de sayilir: kutunun payi duvarin icine tasabilir
        if wall(cell) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::STONE;

    fn room() -> World {
        let mut world = World::new(3);
        world.accept_generated(0, 0, crate::world::gen_chunk_data(0, 0, 3.into()).blocks);
        for (x, y, z) in (0..16 * 16 * 80).map(|i| (i % 16, i / 256, i / 16 % 16)) {
            world.set(x, y, z, if y <= 20 { STONE } else { AIR });
        }
        world
    }

    fn sees(world: &World, eye: Vec3, at: Vec3) -> bool {
        let sight = Sight::default();
        sight.begin(0.0);
        sight.sees(1, (at - 0.3, at + 0.3), eye, None, Some(world), 0.0)
    }

    #[test]
    fn hidden_only_when_no_line_is_open() {
        let mut world = room();
        let eye = vec3(3.0, 22.1, 8.0);
        let far = vec3(13.0, 21.0, 8.0);
        assert!(sees(&world, eye, far), "acik alan");
        // Yerin altindaki oda
        world.set(13, 10, 8, AIR);
        assert!(!sees(&world, eye, vec3(13.0, 10.0, 8.0)), "madendeki mesale");
        // Butun genislikte duvar, sonra tek blokluk delik
        for (y, z) in (21..40).flat_map(|y| (0..16).map(move |z| (y, z))) {
            world.set(8, y, z, STONE);
        }
        assert!(!sees(&world, eye, far), "duvarin arkasi");
        world.set(8, 21, 8, AIR);
        assert!(sees(&world, eye, far), "delikten gorunur");
        world.set(8, 21, 8, crate::blocks::GLASS);
        assert!(sees(&world, eye, far), "camdan gorunur");
    }

    #[test]
    fn unloaded_chunks_and_solid_eyes_hide_nothing() {
        let world = room();
        assert!(sees(&world, vec3(3.0, 5.0, 8.0), vec3(13.0, 5.0, 8.0)), "goz blogun icinde");
        assert!(sees(&world, vec3(-90.0, 5.0, 8.0), vec3(-60.0, 5.0, 8.0)), "blok verisi yok");
    }
}
