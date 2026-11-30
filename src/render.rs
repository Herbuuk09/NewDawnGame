//! 3B sahne cizim yardimcilari.
use macroquad::miniquad;
use macroquad::prelude::*;

mod atlas;
mod mesh;
mod target;
pub use atlas::*;
pub use mesh::*;
pub use target::*;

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
