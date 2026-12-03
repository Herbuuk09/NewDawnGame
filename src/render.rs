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
// [World-RAM] 8 bayt, dort 16 bit alan (bkz. render/mesh.rs ChunkVertex):
// x | golge << 11 | su << 13, y | sutun << 11, z | satir << 11, (u+128) | (v+128) << 8
attribute vec4 position;
// Isik: x gokyuzu 0..15, y blok (mesale) 0..15
attribute vec4 light;

varying mediump vec2 uv;
varying mediump vec2 cell;
varying lowp vec4 color;

uniform mat4 Projection;
// [World-RAM] mesh kokeni (GpuMesh::origin)
uniform vec4 Origin;
// x: doku kenar payi, y: atlas hucre boyu (1 / izgara)
uniform mediump vec4 Inset;
// x: gun isigi 0..1, y: en karanlik, z: egri, w: saydamlik kesmesi
uniform mediump vec4 Light;
// rgb: mesale rengi, a: mesale gucu
uniform mediump vec4 LightColor;

void main() {
    // [World-RAM] alanlari ayir (2'nin kuvvetleriyle: tam sayi, kayipsiz)
    vec4 hi = floor(position * (1.0 / 2048.0));
    vec3 p = position.xyz - hi.xyz * 2048.0;
    float water = step(4.0, hi.x);
    float si = hi.x - 4.0 * water;
    // Konum bit bit eskisiyle ayni (yarim blok birimi); su yuzeyi y + 0.5 - 0.1 = y + 0.4
    vec3 world = Origin.xyz + p * 0.5;
    world.y -= 0.1 * water;
    gl_Position = Projection * vec4(world, 1);
    // Golge tablosu: render/mesh.rs SHADES ile ayni sira
    float shade = si < 0.5 ? 255.0 : (si < 1.5 ? 128.0 : (si < 2.5 ? 204.0 : 166.0));
    // Isik (bkz. world::light ve character::light_tint ile ayni formul)
    float sky = light.x / 15.0 * Light.x;
    float blk = light.y / 15.0 * LightColor.a;
    float l = max(sky, blk);
    float bright = Light.y + (1.0 - Light.y) * pow(l, Light.z);
    float warm = clamp((blk - sky) * 2.0, 0.0, 1.0);
    vec3 tint = mix(vec3(1.0), LightColor.rgb, warm);
    color = vec4(tint * (shade / 255.0 * bright), 1.0);
    float v8 = floor(position.w * (1.0 / 256.0));
    uv = vec2(position.w - v8 * 256.0, v8) - 128.0;
    cell = hi.yz * Inset.y;
}"#;

const CHUNK_FRAGMENT: &str = r#"#version 100
varying mediump vec2 uv;
varying mediump vec2 cell;
varying lowp vec4 color;

uniform sampler2D Texture;
uniform mediump vec4 Inset;
uniform mediump vec4 Light;

void main() {
    // Birlestirilmis (greedy) yuzlerde doku tekrar etsin: atlas icinde fract.
    // Doku kenarindan yarim piksel iceride kal: komsu doku sizmasin.
    mediump vec2 t = fract(uv) * (1.0 - 2.0 * Inset.x) + Inset.x;
    // MIPMAP (Dev-A): ATLAS_SAMPLE seviyeyi fract'siz UV'den secer (dikis
    // olmasin); tanimi atlas.rs chunk_shader_sources'ta (GLSL surumune gore).
    // Inset.z / Inset.w: mipmap'li atlasta doku yuvanin ortasinda (bkz.
    // BlockAtlas::shader_inset; mipmap kapaliyken 1 ve 0, eskisiyle ayni).
    gl_FragColor = color * ATLAS_SAMPLE(Texture, cell + (Inset.w + t * Inset.z) * Inset.y,
        uv * (Inset.z * Inset.y));
    // Cam gibi delikli dokular: saydam pikseller cizilmez (su gecisinde 0)
    if (gl_FragColor.a < Light.w) discard;
}"#;

#[repr(C)]
struct ChunkUniforms {
    projection: Mat4,
    inset: Vec4,
    /// [World-RAM] mesh kokeni
    origin: Vec4,
    light: Vec4,
    light_color: Vec4,
}

/// Sahnenin isik ayarlari (her kare; bkz. app/draw.rs)
#[derive(Clone, Copy, Debug)]
pub struct SceneLight {
    /// Gun isigi (gokyuzu isiginin carpani) 0..1; gece ay isigi kadar
    pub daylight: f32,
    /// En karanlik (isiksiz yerin parlakligi)
    pub min: f32,
    /// Parlaklik egrisi (1 dogrusal; buyudukce karanlik koyulasir)
    pub curve: f32,
    /// Mesale isiginin rengi
    pub torch_color: [f32; 3],
    /// Mesale isiginin gucu
    pub torch: f32,
}

impl SceneLight {
    /// Isik seviyelerinden parlaklik ve renk (shader ile ayni formul): hayvan,
    /// oyuncu, esya, mesale / kapi gibi ayri cizilenler icin
    pub fn tint(&self, sky: u8, block: u8) -> Color {
        let s = sky as f32 / 15.0 * self.daylight;
        let b = block as f32 / 15.0 * self.torch;
        let l = s.max(b);
        let bright = self.min + (1.0 - self.min) * l.powf(self.curve);
        let warm = ((b - s) * 2.0).clamp(0.0, 1.0);
        let mix = |c: f32| 1.0 + (c - 1.0) * warm;
        Color::new(
            mix(self.torch_color[0]) * bright,
            mix(self.torch_color[1]) * bright,
            mix(self.torch_color[2]) * bright,
            1.0,
        )
    }
}

impl Default for SceneLight {
    fn default() -> Self {
        SceneLight { daylight: 1.0, min: 0.08, curve: 1.6, torch_color: [1.0, 0.86, 0.62], torch: 1.0 }
    }
}

/// Chunk mesh'lerini kendi pipeline'i ile, macroquad'in toplu cizicisini
/// atlayarak dogrudan sahne hedefine cizer.
pub struct ChunkRenderer {
    opaque: miniquad::Pipeline,
    /// Su: seffaf, derinlik yazmaz (arkasindaki esyalar gorunsun)
    water: miniquad::Pipeline,
    /// MIPMAP (Dev-A): shader seviyeyi surekli UV'den secebiliyor mu
    pub mip_ok: bool,
    /// Shader'daki `Origin` uniform'unun yeri: mesh basina sadece o yuklenir
    /// (-1: bulunamadi, butun uniform'lar yuklenir)
    origin_loc: i32,
}

impl ChunkRenderer {
    pub fn new() -> Self {
        use miniquad::*;
        let ctx = unsafe { get_internal_gl() }.quad_context;
        // MIPMAP (Dev-A): GLSL surumune gore aday shader'lar (atlas.rs);
        // hicbiri turev desteklemezse mipmap kapali kalir (mip_ok = false).
        let (shader, mip_ok) = new_chunk_shader(ctx, CHUNK_VERTEX, CHUNK_FRAGMENT, || ShaderMeta {
            images: vec!["Texture".to_string()],
            uniforms: UniformBlockLayout {
                uniforms: vec![
                    UniformDesc::new("Projection", UniformType::Mat4),
                    UniformDesc::new("Inset", UniformType::Float4),
                    UniformDesc::new("Origin", UniformType::Float4), // [World-RAM]
                    UniformDesc::new("Light", UniformType::Float4),
                    UniformDesc::new("LightColor", UniformType::Float4),
                ],
            },
        })
        .unwrap_or_else(|e| panic!("chunk shader derlenemedi: {e}"));
        // [World-RAM] ChunkVertex ile ayni boyut (8 bayt)
        let attributes = [
            VertexAttribute::new("position", VertexFormat::Short4),
            VertexAttribute::new("light", VertexFormat::Byte4),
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

        // Origin uniform'unun yeri bir kez (acilista) sorulur
        ctx.apply_pipeline(&opaque);
        let mut program = 0i32;
        unsafe { gl::glGetIntegerv(GL_CURRENT_PROGRAM, &mut program) };
        let origin_loc = if program > 0 {
            unsafe { gl::glGetUniformLocation(program as u32, c"Origin".as_ptr() as *const _) }
        } else {
            -1
        };
        ChunkRenderer {
            opaque,
            water,
            mip_ok,
            origin_loc,
        }
    }

    /// Mesh'leri sahne hedefine hemen cizer. `view_proj` cizim kokune
    /// (`rel`) gore kameradir: mesh kokleri `rel` cikarilarak yuklenir, boylece
    /// uzak koordinatlarda (100 bin, milyon) da GPU kucuk sayilarla calisir
    /// (32 bit kayan noktada titreme / ic ice gecme olmaz). `clear_background`'dan SONRA,
    /// macroquad ile cizilen diger 3B seylerden (esyalar, oyuncular) ONCE
    /// cagrilmali: onlar karenin sonunda ayni derinlik tamponuyla cizilir.
    pub fn draw(
        &self,
        pass: Option<miniquad::RenderPass>,
        size: (u32, u32),
        view_proj: Mat4,
        rel: Vec3,
        atlas: &BlockAtlas,
        opaque: &[DrawItem],
        water: &[DrawItem],
        light: &SceneLight,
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
        let mut uniforms = ChunkUniforms {
            origin: Vec4::ZERO, // [World-RAM] mesh basina (asagida)
            projection: view_proj,
            // MIPMAP (Dev-A): z/w = dokunun yuvadaki boyu / kenar boslugu
            inset: atlas.shader_inset(),
            light: vec4(light.daylight, light.min, light.curve, 0.5),
            light_color: vec4(light.torch_color[0], light.torch_color[1], light.torch_color[2], light.torch),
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
            // Saydamlik kesmesi: opakta delikli doku (cam), suda yok
            uniforms.light.w = if is_water { 0.0 } else { 0.5 };
            ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            // Ayni mesh'in araliklari arka arkaya: tampon sadece degisince baglanir.
            // NOT: mesh basina kendi VAO'su (glBindVertexArray) denendi; NVIDIA
            // surucusunde attribute'lari yeniden baglamaktan YAVAS cikti.
            let mut rest = items;
            while let Some(first) = rest.first() {
                // Ayni mesh'in arka arkaya gelen araliklari bir grup
                let n = rest.iter().take_while(|i| std::ptr::eq(i.mesh, first.mesh)).count();
                let (group, tail) = rest.split_at(n);
                rest = tail;
                let Some(buffers) = first.mesh.buffers else {
                    continue;
                };
                ctx.apply_bindings_from_slice(&[buffers.0], buffers.1, &[tex]);
                // [World-RAM] vertex konumlari mesh kokune gore
                // Kokler tam sayi (16'nin katlari), `rel` de tam sayi: fark kayipsiz
                let o = [first.mesh.origin[0] - rel.x, first.mesh.origin[1] - rel.y, first.mesh.origin[2] - rel.z];
                if self.origin_loc >= 0 && is_gl {
                    // Ayni program bagli: sadece Origin (matris ve Inset degismez)
                    unsafe { miniquad::gl::glUniform4f(self.origin_loc, o[0], o[1], o[2], 0.0) };
                } else {
                    uniforms.origin = vec4(o[0], o[1], o[2], 0.0);
                    ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                }
                // NOT: glMultiDrawElements (grup basina tek cagri) denendi; NVIDIA'da
                // islemci suresi azalmadi, sadece bekleme yer degistirdi.
                for item in group {
                    ctx.draw(item.start as i32, item.count as i32, 1);
                }
            }
            if is_water && is_gl {
                // Geri ac: yoksa sonraki karede derinlik tamponu temizlenmez
                unsafe { miniquad::gl::glDepthMask(1) };
            }
        }
        ctx.end_render_pass();
    }
}

const GL_CURRENT_PROGRAM: u32 = 0x8B8D;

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
