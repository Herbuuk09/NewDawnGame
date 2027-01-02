//! Chunk mesh verisi: vertex bicimi, paketlenmis geometri ve GPU tamponlari.
#[allow(unused_imports)]
use macroquad::miniquad;
#[allow(unused_imports)]
use macroquad::prelude::*;
#[allow(unused_imports)]
use super::*;

/// Vertex'teki en parlak isik: 15 seviye, ceyrek adimlarla (kose ortalamasi)
pub const VERTEX_LIGHT: u8 = 60;

/// Mesh uretimindeki vertex (sadece iscide / testlerde, GPU'ya bu gitmez):
/// dunya koordinati, `tex` = [u + 128, v + 128, `FINE_UV`, suya bakar mi] ve golge. UV'ler tam sayidir (birlestirilmis yuzde doku blok basina tekrar eder)
/// ve -128..127 araligindadir.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub tex: [u8; 4],
    pub color: [u8; 4],
    /// Isik: [gokyuzu, blok], 0..VERTEX_LIGHT (bkz. world::light)
    pub light: [u8; 2],
}

impl MeshVertex {
    pub fn new(pos: [f32; 3], uv: [f32; 2], shade: u8) -> Self {
        let enc = |v: f32| (v.round() + 128.0).clamp(0.0, 255.0) as u8;
        MeshVertex {
            pos,
            tex: [enc(uv[0]), enc(uv[1]), 0, 0],
            color: [shade, shade, shade, 255],
            // Varsayilan: acik gokyuzu (uzak / LOD arazi)
            light: [VERTEX_LIGHT, 0],
        }
    }
}

/// GPU'daki chunk vertex'i: 8 bayt (eskiden 20; surucu her tamponu RAM'de de
/// ~2 kat tuttugu icin her bayt ~3 bayt bellek demek). Dort isaretsiz 16 bit:
///  * c0 = x | golge << 11 | su << 13 | ince z'nin ust biti << 14 | ince UV << 15
///  * c1 = y | atlas sutunu << 11
///  * c2 = z | atlas satiri << 11
///  * c3 = (u + 128) | (v + 128) << 8
/// x, y, z mesh'in `origin`'ine gore YARIM blok biriminde (0..2047). Bloklarin
/// koseleri 1/2 blogun katlari; dal ve yapraklarin 1/16'lik artani `light[3]`te
/// (x | y << 3 | z << 6, z'nin ust biti c0'da). Konum BIT BIT AYNI kalir.
/// Ince UV: birim blok degil dokunun bir pikseli (1/16). Su yuzeyi y + 0.4'te
/// durur; 0.4 yarimin kati olmadigi icin y + 0.5 yazilir, shader 0.1 cikarir.
/// Golge 4 degerden biri (SHADES; yuz yonune gore sabit). Atlas izgarasi en
/// fazla 32 (bkz. atlas_grid): sutun / satir 5 bit.
/// Shader tarafi: render.rs CHUNK_VERTEX (ayni bolme / mod islemleri).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChunkVertex {
    pub packed: [u16; 4],
    /// Isik: [gokyuzu, blok, malzeme, ince konum] (isik 0..60; malzeme: `translucency`
    /// + 4 * `vary_style` + 16 * suya bakan yuz). Shader'da `light` niteligi.
    pub light: [u8; 4],
}

/// Isigi iceri geciren malzeme (subsurface scattering): 0 yok, 2 kar;
/// 3 bitki (yere vuran isigi alir).
/// Sira CHUNK_FRAGMENT'taki `lit.w` ile ayni.
pub fn translucency(block: u8) -> u8 {
    match block {
        crate::blocks::SNOW => 2,
        b if crate::blocks::is_plant(b) => 3,
        _ => 0,
    }
}

/// MeshVertex::tex[2]: UV birimi dokunun pikseli (1/16)
pub const FINE_UV: u8 = 1;
/// Konum birimi: yarim blok
pub const POS_SCALE: f32 = 2.0;
/// Yarim blogun ince parcalari (1/16 blok)
const FINE: f32 = 8.0;
/// Su yuzeyinin y + 0.5'ten asagi kaydirmasi (shader ile ayni deger)
pub const WATER_DROP: f32 = 0.1;
/// Kullanilan golgeler (bkz. world::mesh FACE_SHADE: 1.0, 0.5, 0.8, 0.65; su 1.0).
/// Sira shader'daki tabloyla ayni.
pub const SHADES: [u8; 4] = [255, 128, 204, 166];
const FIELD: u32 = 2048;

impl ChunkVertex {
    /// Uretim vertex'ini `origin`'e gore paketler; `cell` = atlas (sutun, satir)
    pub fn encode(v: &MeshVertex, origin: [f32; 3], water: bool, cell: [u8; 2]) -> Self {
        let lift = if water { WATER_DROP } else { 0.0 };
        let q = |p: f32, o: f32| -> u32 {
            let u = (p - o) * (POS_SCALE * FINE);
            let r = u.round();
            debug_assert!((u - r).abs() < 0.01 && r >= 0.0 && r < FIELD as f32 * FINE, "vertex paketlenemedi: {p} (koken {o})");
            (r.max(0.0) as u32).min(FIELD * FINE as u32 - 1)
        };
        let shade = SHADES.iter().position(|&s| s == v.color[0]);
        debug_assert!(shade.is_some(), "bilinmeyen golge {}", v.color[0]);
        let shade = shade.unwrap_or(0) as u32;
        debug_assert!(cell[0] < 32 && cell[1] < 32, "atlas hucresi 5 bite sigmiyor");
        let (col, row) = ((cell[0] & 31) as u32, (cell[1] & 31) as u32);
        let [(x, fx), (y, fy), (z, fz)] = [
            q(v.pos[0], origin[0]),
            q(v.pos[1] + lift, origin[1]),
            q(v.pos[2], origin[2]),
        ]
        .map(|p| (p / FINE as u32, p % FINE as u32));
        let fine_uv = (v.tex[2] == FINE_UV) as u32;
        ChunkVertex {
            light: [v.light[0].min(VERTEX_LIGHT), v.light[1].min(VERTEX_LIGHT), (v.tex[3] != 0) as u8 * 16, (fx | fy << 3 | (fz & 3) << 6) as u8],
            packed: [
                (x | shade << 11 | (water as u32) << 13 | (fz >> 2) << 14 | fine_uv << 15) as u16,
                (y | col << 11) as u16,
                (z | row << 11) as u16,
                (v.tex[0] as u32 | (v.tex[1] as u32) << 8) as u16,
            ],
        }
    }

    fn water(&self) -> bool {
        self.packed[0] >> 13 & 1 == 1
    }

    /// Shader'in hesapladigi dunya koordinati (testler ve sinir kutusu icin;
    /// render.rs CHUNK_VERTEX ile ayni islem sirasi)
    pub fn decode_pos(&self, origin: [f32; 3]) -> [f32; 3] {
        let water = if self.water() { 1.0 } else { 0.0 };
        let l = self.light[3] as u32;
        let fine = [l % 8, l / 8 % 8, l / 64 + (self.packed[0] as u32 >> 14 & 1) * 4];
        let p = |i: usize| (self.packed[i] as u32 % FIELD) as f32 * (1.0 / POS_SCALE) + fine[i] as f32 / 16.0;
        [origin[0] + p(0), (origin[1] + p(1)) - WATER_DROP * water, origin[2] + p(2)]
    }

    #[cfg(test)]
    pub fn shade(&self) -> u8 {
        SHADES[(self.packed[0] >> 11 & 3) as usize]
    }

    /// Eski bicimdeki doku baytlari: [u + 128, v + 128, atlas sutunu, atlas satiri]
    #[cfg(test)]
    pub fn tex(&self) -> [u8; 4] {
        let [_, c1, c2, c3] = self.packed;
        [(c3 & 255) as u8, (c3 >> 8) as u8, (c1 >> 11) as u8, (c2 >> 11) as u8]
    }
}

/// Mesh'in koordinat kokeni: en kucuk x / z'nin 16'lik izgaradaki kosesi, y = -16
/// (ofsetler isaretsiz: alt yuzler y = -0.5'te; 16'nin kati: kok + ofset f32'de tam)
pub fn mesh_origin<'a>(vertices: impl Iterator<Item = &'a MeshVertex>) -> [f32; 3] {
    let (mut mx, mut mz) = (f32::MAX, f32::MAX);
    for v in vertices {
        mx = mx.min(v.pos[0]);
        mz = mz.min(v.pos[2]);
    }
    if mx == f32::MAX {
        return [0.0; 3];
    }
    [(mx / 16.0).floor() * 16.0, -16.0, (mz / 16.0).floor() * 16.0]
}

/// Butun chunk geometrisi dortgenlerden olusur ve her dortgenin indeksleri ayni
/// kaliptadir: (b, b+1, b+2, b, b+2, b+3), b = 4 * dortgen. Bu yuzden mesh basina
/// indeks tamponu tutulmaz: butun mesh'ler tek bir ORTAK indeks tamponunu
/// paylasir (GPU belleginin ~%13'u; surucu her tamponu RAM'de de ~2 kat tutar).
pub const QUAD_INDICES: [u32; 6] = [0, 1, 2, 0, 2, 3];

/// `quads` dortgenlik ortak indeks dizisi
pub fn quad_indices<T: TryFrom<u32>>(quads: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(quads * 6);
    for q in 0..quads as u32 {
        for k in QUAD_INDICES {
            out.push(T::try_from(4 * q + k).ok().expect("indeks tasti"));
        }
    }
    out
}

/// u16 ortak tamponun karsiladigi en fazla dortgen (65536 vertex)
const U16_QUADS: usize = (u16::MAX as usize + 1) / 4;

/// Ortak indeks tamponu. Son mesh'i silinince tampon da silinir (ana thread).
struct SharedIndices {
    id: miniquad::BufferId,
    quads: usize,
}

impl Drop for SharedIndices {
    fn drop(&mut self) {
        unsafe { get_internal_gl() }.quad_context.delete_buffer(self.id);
    }
}

thread_local! {
    /// (u16 tampon, u32 tampon). Zayif referans: mesh kalmayinca tampon silinir.
    static SHARED: std::cell::RefCell<(std::sync::Weak<SharedIndices>, std::sync::Weak<SharedIndices>)> =
        const { std::cell::RefCell::new((std::sync::Weak::new(), std::sync::Weak::new())) };
}

/// `vertex_count` vertex'lik mesh'i karsilayan ortak indeks tamponu. 65536
/// vertex'e kadar u16 (sabit 192 KB), ustunde u32 (gerektikce 2'nin kuvveti
/// boyunda buyur; eski boy, onu kullanan mesh'ler silinene kadar yasar).
fn shared_indices(vertex_count: usize) -> std::sync::Arc<SharedIndices> {
    let quads = vertex_count.div_ceil(4);
    SHARED.with(|cell| {
        let mut slots = cell.borrow_mut();
        let wide = quads > U16_QUADS;
        let slot = if wide { &mut slots.1 } else { &mut slots.0 };
        if let Some(ib) = slot.upgrade() {
            if ib.quads >= quads {
                return ib;
            }
        }
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let (id, size) = if wide {
            let size = quads.next_power_of_two();
            let data: Vec<u32> = quad_indices(size);
            let id = ctx.new_buffer(
                miniquad::BufferType::IndexBuffer,
                miniquad::BufferUsage::Immutable,
                miniquad::BufferSource::slice(&data),
            );
            (id, size)
        } else {
            let data: Vec<u16> = quad_indices(U16_QUADS);
            let id = ctx.new_buffer(
                miniquad::BufferType::IndexBuffer,
                miniquad::BufferUsage::Immutable,
                miniquad::BufferSource::slice(&data),
            );
            (id, U16_QUADS)
        };
        let ib = std::sync::Arc::new(SharedIndices { id, quads: size });
        *slot = std::sync::Arc::downgrade(&ib);
        ib
    })
}

/// Indeks tamponunda bir aralik: `dir` yonundeki yuzler (255 = karisik).
/// Indeks birimindedir (dortgen basina 6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawRange {
    pub dir: u8,
    pub start: u32,
    pub count: u32,
    /// Delikli doku ya da bitki (bkz. render.rs ChunkPass::Cut)
    pub cut: bool,
}

/// Uzak bolgenin indeks tamponunda bir parcasi: `tiles` dokundugu karelerin
/// bitleri (bkz. world::cull REGION_TILES). Hicbir karesi gorunmeyen cizilmez.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileRange {
    pub tiles: u64,
    pub start: u32,
    pub count: u32,
    pub water: bool,
}

/// Arka plan iscisinin hazirladigi, GPU'ya yuklenmeye hazir chunk geometrisi.
/// Vertex'ler dortgen dortgen (4'erli) sirali; indeksler ortak (bkz. QUAD_INDICES).
pub struct PackedGeometry {
    pub vertices: Vec<ChunkVertex>,
    /// Vertex konumlarinin koku (bkz. ChunkVertex)
    pub origin: [f32; 3],
    /// Merkez chunk'in isigi (tam detayda; bkz. world::MeshOutput::light)
    pub light: Vec<u8>,
    /// Ayri cizilen bloklar (mesale, kapi): dunya konumlari
    pub specials: Vec<(i32, i32, i32)>,
    /// Opak yuzler, yone gore sirali
    pub opaque: Vec<DrawRange>,
    /// Su (ayri, seffaf cizilir)
    pub water: Option<DrawRange>,
    /// Suyun kapladigi kutu (dunyadaki yeri)
    pub water_box: Option<[Vec3; 2]>,
    /// Uzak bolgede kareler (chunk'ta bos)
    pub tiles: Vec<TileRange>,
}

impl PackedGeometry {
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }
}

/// Uzak bolgenin gorunen karelerinden cikan parcalari. Ayni kareler gorundukce
/// her karede bastan toplanmaz: uzakta yuzlerce bolge, binlerce parca var.
#[derive(Default)]
pub struct Picked {
    pub tiles: u64,
    /// Gorunmeyen parca listesinin surumu ve goz (bkz. probe.rs; 0: liste yok)
    pub unseen: u32,
    pub eye: Vec3,
    /// (baslangic, uzunluk, su mu)
    pub ranges: Vec<(u32, u32, bool)>,
}

/// Bir chunk'in GPU'daki geometrisi. Arka plan iscisinin urettigi vertex'ler ilk
/// cizimden once (ana thread'de) GPU'ya yuklenir; boylece mesh uretimi ve
/// testler grafik baglami olmadan calisir.
pub struct GpuMesh {
    /// Her mesh'te baska (bkz. probe.rs); 0 kullanilmaz
    pub id: u32,
    cpu: Option<Vec<ChunkVertex>>,
    /// Ortak havuzdaki ilk vertex'i (bkz. pool.rs)
    pub(crate) pooled: Option<u32>,
    /// Havuz yoksa kendi tamponu ve ortak indeks tamponu
    pub(crate) buffers: Option<(miniquad::BufferId, miniquad::BufferId)>,
    /// Ortak indeks tamponunu canli tutar
    shared: Option<std::sync::Arc<SharedIndices>>,
    pub vertex_count: usize,
    /// Vertex konumlarinin koku: cizimde shader'a `Origin` olarak verilir
    pub origin: [f32; 3],
    pub opaque: Vec<DrawRange>,
    pub water: Option<DrawRange>,
    /// Suyun kapladigi kutu (dunyadaki yeri)
    pub water_box: Option<[Vec3; 2]>,
    pub tiles: Vec<TileRange>,
    /// Son karede cizilen parcalari (bkz. `Picked`)
    pub picked: std::cell::RefCell<Picked>,
    /// Delikli yuzu var mi; golge dusuren yuzu var mi
    pub cut: bool,
    pub casts: bool,
}

impl GpuMesh {
    pub fn new(geometry: PackedGeometry) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        GpuMesh {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            vertex_count: geometry.vertices.len(),
            origin: geometry.origin,
            cut: geometry.opaque.iter().any(|r| r.cut),
            casts: geometry.opaque.iter().any(|r| r.dir < crate::world::PLANT_DIR),
            opaque: geometry.opaque,
            water: geometry.water,
            water_box: geometry.water_box,
            tiles: geometry.tiles,
            picked: Default::default(),
            cpu: Some(geometry.vertices),
            pooled: None,
            buffers: None,
            shared: None,
        }
    }

    /// Vertex'leri GPU'ya yukler ve RAM kopyasini birakir. Sadece ana thread'de.
    pub fn upload(&mut self) {
        let Some(vertices) = self.cpu.take() else {
            return;
        };
        if vertices.is_empty() {
            return;
        }
        self.pooled = pool::put(&vertices, self.origin);
        if self.pooled.is_some() {
            return;
        }
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let vb = ctx.new_buffer(
            miniquad::BufferType::VertexBuffer,
            miniquad::BufferUsage::Immutable,
            miniquad::BufferSource::slice(&vertices),
        );
        let ib = shared_indices(vertices.len());
        self.buffers = Some((vb, ib.id));
        self.shared = Some(ib);
    }
}

/// Cizilecek bir aralik (ayni mesh'in araliklari arka arkaya gelir: tampon
/// bir kez baglanir)
pub struct DrawItem<'a> {
    pub mesh: &'a GpuMesh,
    pub start: u32,
    pub count: u32,
    /// Detay gecisi (bkz. world/fade.rs): 0 opak, yoksa saydamlik 0..1
    pub fade: f32,
    /// Cizilirken gorunen pikselleri sayilir (bkz. probe.rs)
    pub probe: bool,
    /// Delikli ya da bitki: `ChunkPass::Cut` ile cizilir
    pub cut: bool,
}

impl Drop for GpuMesh {
    fn drop(&mut self) {
        // Tampon sadece ana thread'de (cizimde) olusur; ayni thread'de silinir.
        // Ortak indeks tamponu `shared` ile birlikte (son kullanici gidince) silinir.
        if let Some(first) = self.pooled.take() {
            pool::give_back(first, self.vertex_count as u32);
        }
        if let Some((vb, _)) = self.buffers.take() {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.delete_buffer(vb);
        }
    }
}
