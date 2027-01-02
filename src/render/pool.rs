//! Butun arazi mesh'lerinin ortak vertex tamponu. Mesh basina tampon olunca
//! her biri ayri bir cizim cagrisi ister (uzak gorusle 2500'e yakin) ve
//! islemci kareyi yetistiremez; tek tamponda butun liste TEK cagriyla cizilir
//! (glMultiDrawElementsBaseVertex). Surucu desteklemiyorsa (eski kart,
//! Android) havuz kurulmaz, mesh'ler eskisi gibi kendi tamponlariyla cizilir.
//!
//! Mesh'in kokenini shader, vertex'in tampondaki sirasindan bulur (`Places`:
//! her UNIT vertex'e bir deger). Cizim basina nitelikle (baseInstance) denendi:
//! komutlari ekran karti okudugu icin kare basina birkac ms kaybettirdi.
//!
//! miniquad'in onbellegi bozulmaz: nitelikler kendi VAO'muzda durur, yukleme
//! onun izlemedigi kopyalama hedefinden yapilir.
use super::{quad_indices, ChunkVertex};
use super::gles::{has_extensions, load};
use macroquad::miniquad::gl::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;

const GL_VERTEX_ARRAY_BINDING: u32 = 0x85B5;
const GL_ARRAY_BUFFER_BINDING: u32 = 0x8894;
const GL_COPY_READ: u32 = 0x8F36;
const GL_COPY_WRITE: u32 = 0x8F37;
const GL_TEXTURE_BUFFER: u32 = 0x8C2A;
/// Nitelik yerleri (render.rs `ND_AT`): konum, isik
const ATTRIBUTES: [u32; 2] = [0, 1];
/// u16 indeksle bir cizimin alabilecegi en fazla dortgen
const DRAW_QUADS: u32 = 16384;
/// Havuzda yer bu kadar vertex'lik parcalarla verilir (render.rs `PLACE`)
pub const UNIT: u32 = 64;
/// Kokenlerin bagli oldugu doku yuvasi: miniquad en fazla 12 kullanir
pub const PLACES_UNIT: u32 = 14;
/// Ilk boy (vertex; 12 bayt): 48 MB. Dolunca yarisi kadar buyur.
const FIRST: u32 = 4 << 20;

type MultiDraw = unsafe extern "system" fn(u32, *const i32, u32, *const *const c_void, i32, *const i32);
type CopyBuffer = unsafe extern "system" fn(u32, u32, isize, isize, isize);
type TextureBuffer = unsafe extern "system" fn(u32, u32, u32);

/// Bos yerler: baslangic -> uzunluk (UNIT)
#[derive(Default)]
struct Space {
    free: BTreeMap<u32, u32>,
    size: u32,
    used: u32,
}

impl Space {
    /// Sigan en kucuk bos yer
    fn take(&mut self, len: u32) -> Option<u32> {
        let (&start, &room) = self.free.iter().filter(|f| *f.1 >= len).min_by_key(|f| *f.1)?;
        self.free.remove(&start);
        if room > len {
            self.free.insert(start + len, room - len);
        }
        self.used += len;
        Some(start)
    }

    fn give(&mut self, start: u32, len: u32) {
        self.used -= len;
        self.add(start, len);
    }

    /// Bos yer ekler; komsu bosluklarla birlesir
    fn add(&mut self, mut start: u32, mut len: u32) {
        if let Some((&before, &room)) = self.free.range(..start).next_back() {
            if before + room == start {
                self.free.remove(&before);
                start = before;
                len += room;
            }
        }
        if let Some(after) = self.free.remove(&(start + len)) {
            len += after;
        }
        self.free.insert(start, len);
    }

    fn grow(&mut self, size: u32) {
        let old = std::mem::replace(&mut self.size, size);
        self.add(old, size - old);
    }
}

struct Pool {
    multi_draw: MultiDraw,
    copy: CopyBuffer,
    texture_buffer: TextureBuffer,
    space: Space,
    /// 0: bos havuz, tampon yok
    vertices: u32,
    indices: u32,
    /// Mesh kokenleri ve shader'in onlari okudugu doku
    places: u32,
    places_texture: u32,
    vao: u32,
    /// miniquad'in kendi VAO'su
    outer_vao: u32,
    edits: u32,
}

thread_local! {
    static POOL: RefCell<Option<Pool>> = const { RefCell::new(None) };
}

const NEEDED: [&str; 2] = ["GL_ARB_draw_elements_base_vertex", "GL_ARB_explicit_attrib_location"];

/// Havuzu kurar; surucu desteklemiyorsa false
pub fn start() -> bool {
    let (draw, copy, texture) = (load(c"glMultiDrawElementsBaseVertex"), load(c"glCopyBufferSubData"), load(c"glTexBuffer"));
    if !has_extensions(&NEEDED) || draw.is_null() || copy.is_null() || texture.is_null() {
        return false;
    }
    let (mut index_buffer, mut places_texture, mut vao, mut outer_vao) = (0u32, 0u32, 0u32, 0i32);
    unsafe {
        glGenBuffers(1, &mut index_buffer);
        glGenTextures(1, &mut places_texture);
        glGenVertexArrays(1, &mut vao);
        glGetIntegerv(GL_VERTEX_ARRAY_BINDING, &mut outer_vao);
        let indices: Vec<u16> = quad_indices(DRAW_QUADS as usize);
        glBindBuffer(GL_COPY_WRITE, index_buffer);
        glBufferData(GL_COPY_WRITE, std::mem::size_of_val(&indices[..]) as _, indices.as_ptr() as _, GL_STATIC_DRAW);
        glBindBuffer(GL_COPY_WRITE, 0);
    }
    let pool = Pool {
        multi_draw: unsafe { std::mem::transmute::<*const c_void, MultiDraw>(draw) },
        copy: unsafe { std::mem::transmute::<*const c_void, CopyBuffer>(copy) },
        texture_buffer: unsafe { std::mem::transmute::<*const c_void, TextureBuffer>(texture) },
        space: Space::default(),
        vertices: 0,
        indices: index_buffer,
        places: 0,
        places_texture,
        vao,
        outer_vao: outer_vao as u32,
        edits: 0,
    };
    POOL.with(|p| *p.borrow_mut() = Some(pool));
    true
}

/// Shader'i derlenemedi: mesh'ler kendi tamponlariyla cizilsin
pub fn stop() {
    POOL.with(|p| *p.borrow_mut() = None);
}

pub fn active() -> bool {
    POOL.with(|p| p.borrow().is_some())
}

/// Her mesh eklenince ve silinince degisir: once toplanan `Batch`lerin yerleri
/// artik baska mesh'in olabilir. Havuz yoksa None.
pub fn edits() -> Option<u32> {
    POOL.with(|p| p.borrow().as_ref().map(|p| p.edits))
}

/// Vertex'leri havuza koyar; donen sayi ilkinin sirasi. Havuz yoksa None.
pub fn put(vertices: &[ChunkVertex], origin: [f32; 3]) -> Option<u32> {
    POOL.with(|p| {
        let mut p = p.borrow_mut();
        let p = p.as_mut()?;
        let units = (vertices.len() as u32).div_ceil(UNIT);
        p.edits = p.edits.wrapping_add(1);
        let start = p.space.take(units).or_else(|| {
            p.grow(units);
            p.space.take(units)
        })?;
        let places = vec![[origin[0], origin[1], origin[2], 0.0]; units as usize];
        unsafe {
            glBindBuffer(GL_COPY_WRITE, p.vertices);
            glBufferSubData(GL_COPY_WRITE, vertex_bytes(start) as _, std::mem::size_of_val(vertices) as _, vertices.as_ptr() as _);
            glBindBuffer(GL_COPY_WRITE, p.places);
            glBufferSubData(GL_COPY_WRITE, place_bytes(start) as _, place_bytes(units) as _, places.as_ptr() as _);
            glBindBuffer(GL_COPY_WRITE, 0);
        }
        Some(start * UNIT)
    })
}

pub fn give_back(start: u32, len: u32) {
    // Oyun kapanirken havuz mesh'lerden once yok olmus olabilir
    let _ = POOL.try_with(|p| {
        if let Some(p) = p.borrow_mut().as_mut() {
            p.edits = p.edits.wrapping_add(1);
            p.space.give(start / UNIT, len.div_ceil(UNIT));
            // Dunya kapandi: ekran kartinin bellegi bosalsin
            if p.space.used == 0 {
                unsafe { glDeleteBuffers(2, [p.vertices, p.places].as_ptr()) };
                (p.vertices, p.places) = (0, 0);
                p.space = Space::default();
            }
        }
    });
}

fn vertex_bytes(units: u32) -> isize {
    units as isize * UNIT as isize * std::mem::size_of::<ChunkVertex>() as isize
}

fn place_bytes(units: u32) -> isize {
    units as isize * 16
}

impl Pool {
    fn grow(&mut self, need: u32) {
        let old = self.space.size;
        let size = (old + (old / 2).max(need)).max(FIRST / UNIT);
        let larger = |from: u32, bytes: fn(u32) -> isize| {
            let mut new = 0;
            unsafe {
                glGenBuffers(1, &mut new);
                glBindBuffer(GL_COPY_WRITE, new);
                glBufferData(GL_COPY_WRITE, bytes(size) as _, std::ptr::null(), GL_STATIC_DRAW);
                if from != 0 {
                    glBindBuffer(GL_COPY_READ, from);
                    (self.copy)(GL_COPY_READ, GL_COPY_WRITE, 0, 0, bytes(old));
                    glBindBuffer(GL_COPY_READ, 0);
                    glDeleteBuffers(1, &from);
                }
                glBindBuffer(GL_COPY_WRITE, 0);
            }
            new
        };
        (self.vertices, self.places) = (larger(self.vertices, vertex_bytes), larger(self.places, place_bytes));
        self.space.grow(size);
        self.bind_attributes();
    }

    /// Tampon degisince: nitelikler ve kokenler yenisinden okunsun
    fn bind_attributes(&self) {
        let [position, light] = ATTRIBUTES;
        unsafe {
            let mut array = 0;
            glGetIntegerv(GL_ARRAY_BUFFER_BINDING, &mut array);
            glBindVertexArray(self.vao);
            glBindBuffer(GL_ARRAY_BUFFER, self.vertices);
            let stride = std::mem::size_of::<ChunkVertex>() as i32;
            glVertexAttribPointer(position, 4, GL_UNSIGNED_SHORT, 0, stride, std::ptr::null());
            glVertexAttribPointer(light, 4, GL_UNSIGNED_BYTE, 0, stride, std::mem::offset_of!(ChunkVertex, light) as *const _);
            ATTRIBUTES.iter().for_each(|&a| glEnableVertexAttribArray(a));
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, self.indices);
            glBindVertexArray(self.outer_vao);
            glBindBuffer(GL_ARRAY_BUFFER, array as u32);
            glActiveTexture(GL_TEXTURE0 + PLACES_UNIT);
            glBindTexture(GL_TEXTURE_BUFFER, self.places_texture);
            (self.texture_buffer)(GL_TEXTURE_BUFFER, GL_RGBA32F, self.places);
            glActiveTexture(GL_TEXTURE0);
        }
    }
}

/// Tek cagriyla cizilecek araliklar, sirayla
#[derive(Default)]
pub struct Batch {
    counts: Vec<i32>,
    bases: Vec<i32>,
    /// Kendi basina cizilen araliklar (bkz. probe.rs): (ilk cizim, cizim sayisi, kimligi)
    alone: Vec<(usize, usize, usize)>,
}

impl Batch {
    /// `first`: mesh'in havuzdaki ilk vertex'i; aralik indeks biriminde.
    /// `alone`: bu aralik ayri cizilir, oncesi ve sonrasi `draw`a bildirilir
    pub fn range(&mut self, first: u32, start: u32, count: u32, alone: Option<usize>) {
        let from = self.counts.len();
        let (mut quad, end) = (start / 6, (start + count) / 6);
        while quad < end {
            let n = (end - quad).min(DRAW_QUADS);
            self.counts.push(n as i32 * 6);
            self.bases.push((first + quad * 4) as i32);
            quad += n;
        }
        if let Some(id) = alone {
            self.alone.push((from, self.counts.len() - from, id));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// Ayni araliklar, hicbiri ayri cizilmeden: sonraki karelerde yine cizilsin
    pub fn kept(mut self) -> Self {
        self.alone.clear();
        self
    }

    /// Bagli shader'la cizer. `watch(kimlik, basliyor mu)`: ayri cizilen
    /// araligin oncesinde ve sonrasinda
    pub fn draw(&self, mut watch: impl FnMut(usize, bool)) {
        if self.counts.is_empty() {
            return;
        }
        POOL.with(|p| {
            let p = p.borrow();
            let Some(p) = p.as_ref().filter(|p| p.vertices != 0) else {
                return;
            };
            // Butun cizimler ortak indekslerin basindan okur
            let offsets = vec![std::ptr::null::<c_void>(); self.counts.len()];
            let run = |from: usize, n: usize| {
                if n > 0 {
                    unsafe { (p.multi_draw)(GL_TRIANGLES, self.counts[from..].as_ptr(), GL_UNSIGNED_SHORT, offsets.as_ptr(), n as i32, self.bases[from..].as_ptr()) };
                }
            };
            unsafe { glBindVertexArray(p.vao) };
            let mut next = 0;
            for &(from, n, id) in &self.alone {
                run(next, from - next);
                watch(id, true);
                run(from, n);
                watch(id, false);
                next = from + n;
            }
            run(next, self.counts.len() - next);
            unsafe { glBindVertexArray(p.outer_vao) };
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freed_space_merges_and_is_reused() {
        let mut s = Space::default();
        assert_eq!(s.take(10), None);
        s.grow(100);
        let (a, b, c) = (s.take(40).unwrap(), s.take(20).unwrap(), s.take(40).unwrap());
        assert!(s.take(4).is_none() && s.used == 100);
        s.give(a, 40);
        s.give(c, 40);
        assert_eq!(s.free.len(), 2);
        s.give(b, 20);
        assert_eq!((s.free.len(), s.free[&0], s.used), (1, 100, 0), "komsu bosluklar birlesir");
        let held = s.take(90).unwrap();
        s.grow(150);
        assert_eq!(s.free[&90], 60, "buyuyen kisim sondaki boslukla birlesir");
        assert_eq!((held, s.take(60)), (0, Some(90)));
    }

    #[test]
    fn long_ranges_split_into_u16_draws() {
        let mut b = Batch::default();
        b.range(0, 0, 12, None);
        b.range(1024, 60, (DRAW_QUADS + 5) * 6, Some(7));
        assert_eq!(b.counts, [12, DRAW_QUADS as i32 * 6, 30]);
        assert_eq!(b.bases, [0, 1064, 1064 + DRAW_QUADS as i32 * 4]);
        assert_eq!(b.alone, [(1, 2, 7)]);
    }
}
