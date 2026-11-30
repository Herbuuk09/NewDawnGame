//! Chunk mesh verisi: vertex bicimi, paketlenmis geometri ve GPU tamponlari.
#[allow(unused_imports)]
use macroquad::miniquad;
#[allow(unused_imports)]
use macroquad::prelude::*;
#[allow(unused_imports)]
use super::*;

/// Chunk vertex'i: 20 bayt (macroquad'in Vertex'i 40 bayttir).
/// `tex` = [u + 128, v + 128, atlas sutunu, atlas satiri]; UV'ler tam sayidir
/// (birlestirilmis yuzde doku blok basina tekrar eder) ve -128..127 araligindadir.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChunkVertex {
    pub pos: [f32; 3],
    pub tex: [u8; 4],
    pub color: [u8; 4],
}

impl ChunkVertex {
    pub fn new(pos: [f32; 3], uv: [f32; 2], shade: u8) -> Self {
        let enc = |v: f32| (v.round() + 128.0).clamp(0.0, 255.0) as u8;
        ChunkVertex {
            pos,
            tex: [enc(uv[0]), enc(uv[1]), 0, 0],
            color: [shade, shade, shade, 255],
        }
    }
}

/// Indeksler: 65535 vertex'e kadar u16 (yarisi kadar bellek), ustu u32
pub enum Indices {
    U16(Vec<u16>),
    U32(Vec<u32>),
}

impl Indices {
    pub fn len(&self) -> usize {
        match self {
            Indices::U16(v) => v.len(),
            Indices::U32(v) => v.len(),
        }
    }
}

/// Indeks tamponunda bir aralik: `dir` yonundeki yuzler (255 = karisik)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawRange {
    pub dir: u8,
    pub start: u32,
    pub count: u32,
}

/// Arka plan iscisinin hazirladigi, GPU'ya yuklenmeye hazir chunk geometrisi
pub struct PackedGeometry {
    pub vertices: Vec<ChunkVertex>,
    pub indices: Indices,
    /// Opak yuzler, yone gore sirali
    pub opaque: Vec<DrawRange>,
    /// Su (ayri, seffaf cizilir)
    pub water: Option<DrawRange>,
}

impl PackedGeometry {
    pub fn is_empty(&self) -> bool {
        self.indices.len() == 0
    }
}

/// Bir chunk'in GPU'daki geometrisi. Arka plan iscisinin urettigi vertex'ler ilk
/// cizimden once (ana thread'de) GPU'ya yuklenir; boylece mesh uretimi ve
/// testler grafik baglami olmadan calisir.
pub struct GpuMesh {
    cpu: Option<(Vec<ChunkVertex>, Indices)>,
    pub(crate) buffers: Option<(miniquad::BufferId, miniquad::BufferId)>,
    pub vertex_count: usize,
    pub opaque: Vec<DrawRange>,
    pub water: Option<DrawRange>,
}

impl GpuMesh {
    pub fn new(geometry: PackedGeometry) -> Self {
        GpuMesh {
            vertex_count: geometry.vertices.len(),
            opaque: geometry.opaque,
            water: geometry.water,
            cpu: Some((geometry.vertices, geometry.indices)),
            buffers: None,
        }
    }

    /// Vertex'leri GPU'ya yukler ve RAM kopyasini birakir. Sadece ana thread'de.
    pub fn upload(&mut self) {
        let Some((vertices, indices)) = self.cpu.take() else {
            return;
        };
        if indices.len() == 0 {
            return;
        }
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let vb = ctx.new_buffer(
            miniquad::BufferType::VertexBuffer,
            miniquad::BufferUsage::Immutable,
            miniquad::BufferSource::slice(&vertices),
        );
        let ib = match &indices {
            Indices::U16(i) => ctx.new_buffer(
                miniquad::BufferType::IndexBuffer,
                miniquad::BufferUsage::Immutable,
                miniquad::BufferSource::slice(i),
            ),
            Indices::U32(i) => ctx.new_buffer(
                miniquad::BufferType::IndexBuffer,
                miniquad::BufferUsage::Immutable,
                miniquad::BufferSource::slice(i),
            ),
        };
        self.buffers = Some((vb, ib));
    }
}

/// Cizilecek bir aralik (ayni mesh'in araliklari arka arkaya gelir: tampon
/// bir kez baglanir)
pub struct DrawItem<'a> {
    pub mesh: &'a GpuMesh,
    pub start: u32,
    pub count: u32,
}

impl Drop for GpuMesh {
    fn drop(&mut self) {
        // Tampon sadece ana thread'de (cizimde) olusur; ayni thread'de silinir.
        if let Some((vb, ib)) = self.buffers.take() {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.delete_buffer(vb);
            ctx.delete_buffer(ib);
        }
    }
}
