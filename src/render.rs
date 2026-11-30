//! 3B sahne cizim yardimcilari.
use macroquad::miniquad;
use macroquad::prelude::*;

/// 3B sahnenin cizildigi kendi render hedefimiz.
///
/// macroquad'in `render_target_ex(depth: true)` fonksiyonu 16-bit derinlik
/// tamponu olusturur. Kamera near=0.01 ile 16-bit derinlik, ~100 bloktan sonra
/// derinlik testini cokertir: uzaktaki arazi titrer, ust uste biner, kaybolur.
/// Burada 32-bit derinlik kullaniyoruz ve sahneyi her zaman bu hedefe ciziyoruz.
pub struct SceneTarget {
    pass: Option<miniquad::RenderPass>,
    texture: Option<Texture2D>,
    size: (u32, u32),
}

impl SceneTarget {
    pub fn new() -> Self {
        SceneTarget {
            pass: None,
            texture: None,
            size: (0, 0),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn texture(&self) -> Option<&Texture2D> {
        self.texture.as_ref()
    }

    /// Kare basinda (hicbir sey cizilmeden once) cagrilmali.
    pub fn ensure(&mut self, width: u32, height: u32) {
        if self.pass.is_some() && self.size == (width, height) {
            return;
        }
        let gl = unsafe { get_internal_gl() };
        if let Some(pass) = self.pass.take() {
            // Bagli renk ve derinlik dokularini da siler.
            gl.quad_context.delete_render_pass(pass);
        }
        // 32-bit derinligi desteklemeyen surucude 16-bit'e dus (siyah ekran olmasin).
        for (attempt, format) in [
            miniquad::TextureFormat::Depth32,
            miniquad::TextureFormat::Depth,
        ]
        .into_iter()
        .enumerate()
        {
            let color = gl.quad_context.new_render_texture(miniquad::TextureParams {
                width,
                height,
                min_filter: miniquad::FilterMode::Linear,
                mag_filter: miniquad::FilterMode::Linear,
                ..Default::default()
            });
            let depth = gl.quad_context.new_render_texture(miniquad::TextureParams {
                width,
                height,
                format,
                ..Default::default()
            });
            let pass = gl.quad_context.new_render_pass(color, Some(depth));
            let complete = match gl.quad_context.info().backend {
                miniquad::Backend::OpenGl => {
                    gl.quad_context
                        .begin_pass(Some(pass), miniquad::PassAction::Nothing);
                    let status = unsafe {
                        miniquad::gl::glCheckFramebufferStatus(miniquad::gl::GL_FRAMEBUFFER)
                    };
                    gl.quad_context.end_render_pass();
                    status == miniquad::gl::GL_FRAMEBUFFER_COMPLETE
                }
                _ => true,
            };
            if complete || attempt == 1 {
                self.pass = Some(pass);
                self.texture = Some(Texture2D::from_miniquad_texture(color));
                self.size = (width, height);
                return;
            }
            gl.quad_context.delete_render_pass(pass);
        }
    }

    /// `set_camera` SONRASI cagrilir: sonraki cizimler bu hedefe gider.
    pub fn bind(&self) {
        if let Some(pass) = self.pass {
            unsafe { get_internal_gl() }.quad_gl.render_pass(Some(pass));
        }
    }

    pub fn pass(&self) -> Option<miniquad::RenderPass> {
        self.pass
    }
}

// ======================= BLOK DOKU ATLASI =======================
// Tum blok dokulari (blok x 6 yuz) tek bir buyuk dokuda toplanir. Boylece
// bir chunk'in butun yuzleri tek seferde cizilebilir (eskiden doku basina ayri
// cizim: ~18 bin draw call/kare). Hangi dokunun atlasta nerede oldugu sabittir;
// resource pack degisince sadece atlasin pikselleri degisir, mesh'ler degil.
// Yuz = mesh'in dunya yonu (0 ust, 1 alt, 2 +X, 3 -X, 4 +Z, 5 -Z); hangi yone
// acinimin hangi hucresi geldigi resource_packs::block_net'te.

/// Bir blogun atlastaki doku sayisi (her dunya yonu icin bir)
pub const ATLAS_FACES: usize = crate::resource_packs::DIR_COUNT;

/// Atlas izgarasi: grid x grid dokuluk yer. Oyunun kendi bloklarina 16x16
/// yeter (42 blok); modlar blok ekledikce 32x32'ye cikar. Son kare hep beyaz.
pub fn atlas_grid() -> usize {
    let slots = crate::mods::registry().atlas_blocks().len() * ATLAS_FACES + 1;
    if slots <= 64 {
        8
    } else if slots <= 256 {
        16
    } else {
        32
    }
}

/// (blok, yuz) -> atlastaki doku numarasi (sira mod kaydindan gelir)
pub fn atlas_slot(key: (u8, u8)) -> Option<usize> {
    let block = crate::mods::registry().atlas_index(key.0)?;
    Some(block * ATLAS_FACES + (key.1 as usize).min(ATLAS_FACES - 1))
}

/// Atlastaki dokunun izgara hucresi (sutun, satir). Vertex'e 2 bayt olarak
/// yazilir; shader hucre boyuyla carpar. Doku bulunamazsa son (beyaz) kare.
pub fn atlas_cell(key: (u8, u8)) -> [u8; 2] {
    let grid = atlas_grid();
    let slot = atlas_slot(key).unwrap_or(grid * grid - 1);
    [(slot % grid) as u8, (slot / grid) as u8]
}

/// Atlas dokusu, bir dokunun piksel boyu (yarim piksel kenar payi icin) ve
/// izgara boyu (shader'da hucre -> doku koordinati)
pub struct BlockAtlas {
    pub texture: Texture2D,
    pub tile_px: u32,
    pub grid: usize,
}

impl BlockAtlas {
    /// Paket resimlerinden atlas kurar. Farkli boyuttaki dokular en buyuk
    /// boya (en fazla 256) en-yakin-komsu ile olceklenir.
    pub fn build(images: &[((u8, u8), Image)]) -> BlockAtlas {
        let grid = atlas_grid();
        // Buyuk izgarada doku boyu sinirlanir: atlas en fazla 4096 piksel olsun
        let max_tile = (4096 / grid as u32).min(256);
        let tile = images
            .iter()
            .map(|(_, img)| img.width.max(img.height) as u32)
            .max()
            .unwrap_or(16)
            .clamp(16, max_tile);
        let size = tile * grid as u32;
        let mut atlas = Image::gen_image_color(size as u16, size as u16, WHITE);
        for (key, img) in images {
            let Some(slot) = atlas_slot(*key) else {
                continue;
            };
            if img.width == 0 || img.height == 0 {
                continue;
            }
            let ox = (slot % grid) as u32 * tile;
            let oy = (slot / grid) as u32 * tile;
            for y in 0..tile {
                for x in 0..tile {
                    let sx = x * img.width as u32 / tile;
                    let sy = y * img.height as u32 / tile;
                    atlas.set_pixel(ox + x, oy + y, img.get_pixel(sx, sy));
                }
            }
        }
        let texture = Texture2D::from_image(&atlas);
        texture.set_filter(FilterMode::Nearest);
        BlockAtlas {
            texture,
            tile_px: tile,
            grid,
        }
    }
}

// ======================= GPU'DA KALAN CHUNK MESH'LERI =======================
// Her chunk'in TUM geometrisi (6 yon + su) tek bir vertex/indeks tamponu
// ciftindedir; yonler ve su bu tamponda ayri araliklardir. Boylece:
//  * cizimde chunk basina tek "tampon bagla" (pahali olan bu) yapilir, gorunen
//    yonler araliklarla cizilir,
//  * suruculer onbinlerce kucuk tampon tutmaz (her tamponun RAM'de sabit yuku var).
// Yuklenen mesh'in RAM kopyasi birakilir.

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
    buffers: Option<(miniquad::BufferId, miniquad::BufferId)>,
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

const CHUNK_VERTEX: &str = r#"#version 100
attribute vec3 position;
// (u + 128, v + 128, atlas sutunu, atlas satiri)
attribute vec4 tex;
attribute vec4 color0;

varying mediump vec2 uv;
varying mediump vec2 cell;
varying lowp vec4 color;

uniform mat4 Projection;
// x: doku kenar payi, y: atlas hucre boyu (1 / izgara)
uniform mediump vec4 Inset;

void main() {
    gl_Position = Projection * vec4(position, 1);
    color = color0 / 255.0;
    uv = tex.xy - 128.0;
    cell = tex.zw * Inset.y;
}"#;

const CHUNK_FRAGMENT: &str = r#"#version 100
varying mediump vec2 uv;
varying mediump vec2 cell;
varying lowp vec4 color;

uniform sampler2D Texture;
uniform mediump vec4 Inset;

void main() {
    // Birlestirilmis (greedy) yuzlerde doku tekrar etsin: atlas icinde fract.
    // Doku kenarindan yarim piksel iceride kal: komsu doku sizmasin.
    mediump vec2 t = fract(uv) * (1.0 - 2.0 * Inset.x) + Inset.x;
    gl_FragColor = color * texture2D(Texture, cell + t * Inset.y);
}"#;

#[repr(C)]
struct ChunkUniforms {
    projection: Mat4,
    inset: Vec4,
}

/// Chunk mesh'lerini kendi pipeline'i ile, macroquad'in toplu cizicisini
/// atlayarak dogrudan sahne hedefine cizer.
pub struct ChunkRenderer {
    opaque: miniquad::Pipeline,
    /// Su: seffaf, derinlik yazmaz (arkasindaki esyalar gorunsun)
    water: miniquad::Pipeline,
}

impl ChunkRenderer {
    pub fn new() -> Self {
        use miniquad::*;
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl {
                    vertex: CHUNK_VERTEX,
                    fragment: CHUNK_FRAGMENT,
                },
                ShaderMeta {
                    images: vec!["Texture".to_string()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("Projection", UniformType::Mat4),
                            UniformDesc::new("Inset", UniformType::Float4),
                        ],
                    },
                },
            )
            .unwrap_or_else(|e| panic!("chunk shader derlenemedi: {e}"));
        // ChunkVertex ile ayni sira ve boyut (20 bayt)
        let attributes = [
            VertexAttribute::new("position", VertexFormat::Float3),
            VertexAttribute::new("tex", VertexFormat::Byte4),
            VertexAttribute::new("color0", VertexFormat::Byte4),
        ];
        let blend = Some(BlendState::new(
            Equation::Add,
            BlendFactor::Value(BlendValue::SourceAlpha),
            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
        ));
        // Opak bloklar karistirma yapmaz: butun blok dokulari tam opak (sadece su
        // yari saydam ve onun kendi pipeline'i var). Karistirma her pikselde
        // hedefi okuyup yazmak demek; dahili ekran kartlarinda bant genisligi yer.
        let opaque_params = PipelineParams {
            depth_test: Comparison::LessOrEqual,
            depth_write: true,
            color_blend: None,
            ..Default::default()
        };
        let opaque = ctx.new_pipeline(&[BufferLayout::default()], &attributes, shader, opaque_params);
        // DIKKAT: miniquad 0.4'te `depth_write: false` derinlik TESTINI de kapatir
        // (glDisable(GL_DEPTH_TEST)); su o zaman daglarin onune cizilir. Bu yuzden
        // su pipeline'i da depth_write: true ile kurulur, derinlik yazmayi ise
        // `draw` icinde glDepthMask ile elle kapatiriz.
        let water_params = PipelineParams {
            color_blend: blend,
            ..opaque_params
        };
        let water = ctx.new_pipeline(&[BufferLayout::default()], &attributes, shader, water_params);
        ChunkRenderer { opaque, water }
    }

    /// Mesh'leri sahne hedefine hemen cizer. `clear_background`'dan SONRA,
    /// macroquad ile cizilen diger 3B seylerden (esyalar, oyuncular) ONCE
    /// cagrilmali: onlar karenin sonunda ayni derinlik tamponuyla cizilir.
    pub fn draw(
        &self,
        pass: Option<miniquad::RenderPass>,
        size: (u32, u32),
        view_proj: Mat4,
        atlas: &BlockAtlas,
        opaque: &[DrawItem],
        water: &[DrawItem],
    ) {
        let mut gl = unsafe { get_internal_gl() };
        // Daha once siraya alinmis macroquad cizimleri once islensin
        gl.flush();
        let ctx = gl.quad_context;
        match pass {
            Some(p) => ctx.begin_pass(Some(p), miniquad::PassAction::Nothing),
            None => ctx.begin_default_pass(miniquad::PassAction::Nothing),
        }
        ctx.apply_viewport(0, 0, size.0 as i32, size.1 as i32);
        ctx.apply_scissor_rect(0, 0, size.0 as i32, size.1 as i32);
        let uniforms = ChunkUniforms {
            projection: view_proj,
            inset: vec4(
                0.5 / atlas.tile_px.max(1) as f32,
                1.0 / atlas.grid.max(1) as f32,
                0.0,
                0.0,
            ),
        };
        let tex = atlas.texture.raw_miniquad_id();
        let is_gl = matches!(ctx.info().backend, miniquad::Backend::OpenGl);
        for (is_water, pipeline, items) in
            [(false, &self.opaque, opaque), (true, &self.water, water)]
        {
            if items.is_empty() {
                continue;
            }
            ctx.apply_pipeline(pipeline);
            // Su: derinlik testi acik (arazinin arkasinda kalsin), ama derinlige
            // yazmaz (arkasindaki esyalar/oyuncular suyun icinden gorunsun).
            if is_water && is_gl {
                unsafe { miniquad::gl::glDepthMask(0) };
            }
            ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            // Ayni mesh'in araliklari arka arkaya: tampon sadece degisince baglanir
            let mut bound: Option<(miniquad::BufferId, miniquad::BufferId)> = None;
            for item in items {
                let Some(buffers) = item.mesh.buffers else {
                    continue;
                };
                if bound != Some(buffers) {
                    ctx.apply_bindings_from_slice(&[buffers.0], buffers.1, &[tex]);
                    bound = Some(buffers);
                }
                ctx.draw(item.start as i32, item.count as i32, 1);
            }
            if is_water && is_gl {
                // Geri ac: yoksa sonraki karede derinlik tamponu temizlenmez
                unsafe { miniquad::gl::glDepthMask(1) };
            }
        }
        ctx.end_render_pass();
    }
}

/// Gercek frustum culling: kamera matrisinden 6 duzlem.
/// Eski kod sadece kameranin tam arkasindaki ~50 derecelik koniyi atiyordu,
/// yani ekrandisi chunk'larin neredeyse hepsi yine ciziliyordu.
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    pub fn from_matrix(m: Mat4) -> Self {
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let mut planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 + r2, r3 - r2];
        for p in &mut planes {
            let len = p.truncate().length();
            if len > 0.0 {
                *p /= len;
            }
        }
        Frustum { planes }
    }

    pub fn aabb_visible(&self, min: Vec3, max: Vec3) -> bool {
        for p in &self.planes {
            let v = vec3(
                if p.x >= 0.0 { max.x } else { min.x },
                if p.y >= 0.0 { max.y } else { min.y },
                if p.z >= 0.0 { max.z } else { min.z },
            );
            if p.x * v.x + p.y * v.y + p.z * v.z + p.w < -1.0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_keeps_front_and_drops_back() {
        // Camera3D::matrix ile ayni formul (pencere olmadan test edilebilsin)
        let matrix = Mat4::perspective_rh_gl(45f32.to_radians(), 16.0 / 9.0, 0.1, 4000.0)
            * Mat4::look_at_rh(vec3(0.0, 30.0, 0.0), vec3(1.0, 30.0, 0.0), Vec3::Y);
        let f = Frustum::from_matrix(matrix);
        let chunk =
            |x: f32, z: f32| f.aabb_visible(vec3(x, 0.0, z), vec3(x + 16.0, 40.0, z + 16.0));
        assert!(chunk(100.0, -8.0)); // tam onde
        assert!(chunk(1500.0, 300.0)); // uzakta, gorus acisi icinde
        assert!(!chunk(-200.0, -8.0)); // arkada
        assert!(!chunk(50.0, 400.0)); // yanda, gorus disinda
        assert!(chunk(-8.0, -8.0)); // kameranin icinde oldugu chunk
    }
}
