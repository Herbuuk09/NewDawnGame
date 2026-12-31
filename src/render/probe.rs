//! Agaclarin ve bloklarin arkasinda kalani ekran kartina sorma: her parca
//! arada bir cizilirken kac pikselinin gorundugu sayilir (occlusion query).
//! Hic gorunmeyen parca, goz yerinden oynayana kadar cizilmez.
use super::DrawItem;
use crate::world::FastMap;
use macroquad::prelude::*;
use std::collections::VecDeque;

/// Mesh kimligi ve indeks araligi: mesh yenilenince eski sonuc gecersiz olur
type Key = (u32, u32, u32);

/// Bu kadar kez ust uste gorunmeyen parca gizlenir
const MISSES: u8 = 2;
/// Parcalar bu kadar karede bir yeniden sayilir (yakin chunk'lar, uzak bolgeler)
pub const NEAR_EVERY: u32 = 8;
pub const FAR_EVERY: u32 = 24;
/// Bundan yakindaki (blok) hep cizilir
pub const NEAR: f32 = 32.0;
/// Goz bundan cok (blok) oynayinca sonuc gecersizdir: yakindaki bir agac uzakta
/// koca bir yer acar. Dururken nefes ve bakis bundan az oynatir.
const STILL: f32 = 0.08;
/// Sonuc bu kadar kare icinde yenilenmezse atilir
const KEEP: u32 = 600;

#[derive(Clone, Copy)]
struct Unseen {
    misses: u8,
    eye: Vec3,
    frame: u32,
}

#[derive(Default)]
pub struct Probe {
    frame: u32,
    eye: Vec3,
    /// Bu karede sayim yapilabilir mi
    on: bool,
    unseen: FastMap<Key, Unseen>,
    /// Sonucu beklenen sayimlar: kare, goz, (sorgu, parca)
    asked: VecDeque<(u32, Vec3, Vec<(u32, Key)>)>,
    /// Bosta duran sorgular
    free: Vec<u32>,
    edits: u32,
}

fn key(item: &DrawItem) -> Key {
    (item.mesh.id, item.start, item.count)
}

impl Probe {
    /// Karenin basinda: biten sayimlari okur. `edits` degisince (mesh
    /// yenilendi) sonuclar atilir. `on`: ayar acik ve suren detay gecisi yok.
    pub fn begin(&mut self, on: bool, frozen: bool, eye: Vec3, edits: u32) {
        let gl = matches!(unsafe { get_internal_gl() }.quad_context.info().backend, miniquad::Backend::OpenGl);
        self.on = on && gl && !frozen;
        if frozen {
            return;
        }
        self.frame = self.frame.wrapping_add(1);
        self.eye = eye;
        self.collect();
        if !self.on || self.edits != edits {
            self.edits = edits;
            self.unseen.clear();
            // Yoldaki sayimlar eski dunyanin: okunur ama yazilmaz
            for (_, _, list) in &mut self.asked {
                list.iter_mut().for_each(|(_, k)| *k = (0, 0, 0));
            }
        }
        if self.frame.is_multiple_of(KEEP) {
            let now = self.frame;
            self.unseen.retain(|_, u| now.wrapping_sub(u.frame) < KEEP);
        }
    }

    fn collect(&mut self) {
        use miniquad::gl::*;
        // Ekran karti iki kare geriden gelir; bitmemis sonuc islemciyi bekletirdi
        while self.asked.front().is_some_and(|(f, _, _)| self.frame.wrapping_sub(*f) >= 2) {
            let ready = self.asked.front().and_then(|(_, _, list)| list.last()).is_none_or(|&(q, _)| {
                let mut done = 0;
                unsafe { glGetQueryObjectiv(q, GL_QUERY_RESULT_AVAILABLE, &mut done) };
                done != 0
            });
            let Some((frame, eye, list)) = self.asked.pop_front_if(|_| ready) else {
                return;
            };
            for (q, k) in list {
                let mut seen = 0;
                unsafe { glGetQueryObjectiv(q, GL_QUERY_RESULT, &mut seen) };
                self.free.push(q);
                self.note(k, seen != 0, eye, frame);
            }
        }
    }

    fn note(&mut self, k: Key, seen: bool, eye: Vec3, frame: u32) {
        if seen || k.0 == 0 {
            self.unseen.remove(&k);
            return;
        }
        let u = self.unseen.entry(k).or_insert(Unseen { misses: 0, eye, frame });
        *u = Unseen { misses: u.misses.saturating_add(1), eye, frame };
    }

    /// Parca cizilmese de olur mu. `near`: goze en yakin yeri (blok)
    pub fn hidden(&self, item: &DrawItem, near: f32, eye: Vec3) -> bool {
        near > NEAR && self.unseen.get(&key(item)).is_some_and(|u| u.misses >= MISSES && u.eye.distance(eye) < STILL)
    }

    /// Bu karede sayim sirasi bu mesh'te mi (sirayla: hepsi ayni karede degil)
    pub fn turn(&self, id: u32, every: u32, near: f32) -> bool {
        self.on && near > NEAR && self.frame.wrapping_add(id).is_multiple_of(every)
    }

    /// Parca cizilmeden hemen once; `end` ile kapanir
    pub fn start(&mut self, item: &DrawItem) {
        use miniquad::gl::*;
        let q = self.free.pop().unwrap_or_else(|| {
            let mut q = 0;
            unsafe { glGenQueries(1, &mut q) };
            q
        });
        unsafe { glBeginQuery(GL_SAMPLES_PASSED, q) };
        if self.asked.back().is_none_or(|(f, _, _)| *f != self.frame) {
            self.asked.push_back((self.frame, self.eye, Vec::new()));
        }
        if let Some((_, _, list)) = self.asked.back_mut() {
            list.push((q, key(item)));
        }
    }

    pub fn end(&self) {
        unsafe { miniquad::gl::glEndQuery(GL_SAMPLES_PASSED) };
    }
}

const GL_SAMPLES_PASSED: u32 = 0x8914;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{GpuMesh, PackedGeometry};

    #[test]
    fn unseen_parts_hide_until_the_eye_moves() {
        let mesh = GpuMesh::new(PackedGeometry { vertices: Vec::new(), origin: [0.0; 3], opaque: Vec::new(), water: None, tiles: Vec::new(), light: Default::default(), specials: Default::default() });
        let item = DrawItem { mesh: &mesh, start: 6, count: 12, fade: 0.0, probe: false };
        let (mut p, eye) = (Probe::default(), vec3(5.0, 30.0, 5.0));
        p.note(key(&item), false, eye, 1);
        assert!(!p.hidden(&item, 100.0, eye), "tek sayim yetmez");
        p.note(key(&item), false, eye, 9);
        assert!(p.hidden(&item, 100.0, eye) && p.hidden(&item, 100.0, eye + Vec3::X * 0.05));
        assert!(!p.hidden(&item, 100.0, eye + Vec3::X * 0.2) && !p.hidden(&item, 10.0, eye));
        assert!(!p.hidden(&DrawItem { count: 18, ..item }, 100.0, eye), "baska aralik baska parcadir");
        p.note((mesh.id, 6, 12), true, eye, 17);
        assert!(!p.hidden(&DrawItem { mesh: &mesh, start: 6, count: 12, fade: 0.0, probe: false }, 100.0, eye));
    }
}
