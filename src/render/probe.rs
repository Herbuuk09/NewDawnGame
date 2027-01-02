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
/// Cevabi belli olan mesh bu kadar sirada bir yeniden sayilir (KEEP dolmadan).
/// Sayim, cizimi parcalara boler: dahili ekran kartinda arazinin suresinin altida biri
const RECHECK: u32 = 16;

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
    /// Mesh basina gorunmeyen parcalar (araliga gore sirali): cizim her parca
    /// icin degil mesh basina bir kez arar
    unseen: FastMap<u32, UnseenList>,
    /// Son verilen liste surumu
    version: u32,
    /// Goz son karelerde yerinde mi (oynarken sonuclar ise yaramadan eskir)
    steady: bool,
    past: [Vec3; 3],
    /// Mesh basina: sayimin basladigi goz yeri ve kac kez sayildigi
    settled: FastMap<u32, (Vec3, u8)>,
    /// Sonucu beklenen sayimlar: kare, goz, (sorgu, parca)
    asked: VecDeque<(u32, Vec3, Vec<(u32, Key)>)>,
    /// Bosta duran sorgular
    free: Vec<u32>,
    edits: u32,
}

#[derive(Default)]
struct UnseenList {
    /// Degistikce yenilenir (0 kullanilmaz)
    version: u32,
    parts: Vec<((u32, u32), Unseen)>,
}

#[derive(Clone, Copy)]
pub struct UnseenParts<'a> {
    /// Listenin surumu; 0: gorunmeyen parca yok
    pub version: u32,
    parts: &'a [((u32, u32), Unseen)],
}

impl UnseenParts<'_> {
    /// Bu gozden gizlenen parcasi olabilir mi
    pub fn near(&self, eye: Vec3) -> bool {
        self.parts.iter().any(|(_, u)| u.misses >= MISSES && u.eye.distance(eye) < STILL)
    }

    /// Parca cizilmese de olur mu
    pub fn hide(&self, item: &DrawItem, eye: Vec3) -> bool {
        !self.parts.is_empty() && self.parts.binary_search_by_key(&(item.start, item.count), |p| p.0).is_ok_and(|i| {
            let u = &self.parts[i].1;
            u.misses >= MISSES && u.eye.distance(eye) < STILL
        })
    }
}

fn next(version: u32) -> u32 {
    version.wrapping_add(1).max(1)
}

fn key(item: &DrawItem) -> Key {
    (item.mesh.id, item.start, item.count)
}

impl Probe {
    /// Karenin basinda: biten sayimlari okur. `edits` degisince (mesh
    /// yenilendi) sonuclar atilir. `on`: ayar acik ve suren detay gecisi yok.
    pub fn begin(&mut self, on: bool, frozen: bool, eye: Vec3, edits: u32) {
        let gl = matches!(unsafe { get_internal_gl() }.quad_context.info().backend, miniquad::Backend::OpenGl);
        // OpenGL ES'te piksel sayan sorgu yok
        self.on = on && gl && !frozen && !cfg!(target_os = "android");
        if frozen {
            return;
        }
        self.frame = self.frame.wrapping_add(1);
        self.eye = eye;
        // Cevap uc karede gelir
        let before = std::mem::replace(&mut self.past[self.frame as usize % 3], eye);
        self.steady = eye.distance(before) < STILL * 0.5;
        self.collect();
        if !self.on || self.edits != edits {
            self.edits = edits;
            self.unseen.clear();
            self.settled.clear();
            // Yoldaki sayimlar eski dunyanin: okunur ama yazilmaz
            for (_, _, list) in &mut self.asked {
                list.iter_mut().for_each(|(_, k)| *k = (0, 0, 0));
            }
        }
        if self.frame.is_multiple_of(KEEP) {
            let now = self.frame;
            self.unseen.retain(|_, list| {
                let before = list.parts.len();
                list.parts.retain(|(_, u)| now.wrapping_sub(u.frame) < KEEP);
                if list.parts.len() != before {
                    self.version = next(self.version);
                    list.version = self.version;
                }
                !list.parts.is_empty()
            });
            self.settled.retain(|_, s| s.0.distance(eye) < STILL);
        }
    }

    fn collect(&mut self) {
        use miniquad::gl::*;
        // Sonuc sormak islemciye surucuyu bekletir: birkac karenin cevabi birlikte alinir
        if !self.frame.is_multiple_of(4) {
            return;
        }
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
        let (id, range) = (k.0, (k.1, k.2));
        if id == 0 || seen && !self.unseen.contains_key(&id) {
            return;
        }
        self.version = next(self.version);
        let list = self.unseen.entry(id).or_default();
        list.version = self.version;
        let list = &mut list.parts;
        match list.binary_search_by_key(&range, |p| p.0) {
            Ok(i) if seen => drop(list.remove(i)),
            Ok(i) => list[i].1 = Unseen { misses: list[i].1.misses.saturating_add(1), eye, frame },
            Err(_) if seen => {}
            Err(i) => list.insert(i, (range, Unseen { misses: 1, eye, frame })),
        }
    }

    /// Mesh'in gorunmeyen parcalari. `near`: goze en yakin yeri (blok)
    pub fn unseen(&self, id: u32, near: f32) -> UnseenParts<'_> {
        self.unseen.get(&id).filter(|l| near > NEAR && !l.parts.is_empty()).map_or(UnseenParts { version: 0, parts: &[] }, |l| UnseenParts { version: l.version, parts: &l.parts })
    }

    /// Bu karede sayim sirasi bu mesh'te mi (sirayla: hepsi ayni karede degil)
    pub fn turn(&self, id: u32, every: u32, near: f32) -> bool {
        self.on && self.steady && near > NEAR && self.frame.wrapping_add(id).is_multiple_of(every)
    }

    /// Sirasi gelen opak mesh yine de sayilsin mi: goz yerindeyken gizlenmeye
    /// yetecek kadar sayilinca cevap degismez
    pub fn unsettled(&mut self, id: u32, every: u32) -> bool {
        let round = self.frame.wrapping_add(id) / every;
        let (eye, s) = (self.eye, self.settled.entry(id).or_insert((self.eye, 0)));
        if s.0.distance(eye) > STILL * 0.5 {
            *s = (eye, 0);
        }
        if s.1 > MISSES && !round.is_multiple_of(RECHECK) {
            return false;
        }
        s.1 = s.1.saturating_add(1);
        true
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
        let mesh = GpuMesh::new(PackedGeometry { vertices: Vec::new(), origin: [0.0; 3], opaque: Vec::new(), water: None, tiles: Vec::new(), light: Default::default(), specials: Default::default(), water_box: None });
        let item = DrawItem { mesh: &mesh, start: 6, count: 12, fade: 0.0, probe: false, cut: false };
        let (mut p, eye) = (Probe::default(), vec3(5.0, 30.0, 5.0));
        p.note(key(&item), false, eye, 1);
        assert!(!p.unseen(mesh.id, 100.0).hide(&item, eye), "tek sayim yetmez");
        p.note(key(&item), false, eye, 9);
        assert!(p.unseen(mesh.id, 100.0).hide(&item, eye) && p.unseen(mesh.id, 100.0).hide(&item, eye + Vec3::X * 0.05));
        assert!(!p.unseen(mesh.id, 100.0).hide(&item, eye + Vec3::X * 0.2) && !p.unseen(mesh.id, 10.0).hide(&item, eye));
        assert!(!p.unseen(mesh.id, 100.0).hide(&DrawItem { count: 18, ..item }, eye), "baska aralik baska parcadir");
        p.note((mesh.id, 6, 12), true, eye, 17);
        assert!(!p.unseen(mesh.id, 100.0).hide(&DrawItem { mesh: &mesh, start: 6, count: 12, fade: 0.0, probe: false, cut: false }, eye));
    }
}
