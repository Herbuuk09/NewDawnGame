//! Gokyuzunun cizimi: kubbe, yildizlar, Gunes ve Ay. Geometri kendi tamponunda
//! durur ve saniyede 30 kez yenilenir; her karede yalnizca kameraya tasinir.
use super::flame::{bright_view, look, note_region};
use super::gles::portable;
use macroquad::miniquad::{self, RenderPass, *};
use macroquad::prelude::{get_internal_gl, get_time, vec2, Color, Mat4, Vec2, Vec3};

/// Yenilenme araligi (sn): Gunes bu surede pikselin onda biri kadar kayar,
/// yildizlarin parildamasi da akici kalir
const REBUILD: f64 = 1.0 / 30.0;
/// Saat bu kadar (oyun saati) atlarsa beklenmez
const JUMP: f32 = 0.005;

/// Gokyuzu en uzak derinlikte durur: arazinin orttugu yer hic boyanmaz.
/// `glows`: 1 ise isik olarak eklenir (Gunes ve haleleri)
const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute float glows;
attribute vec4 tint;
varying lowp vec4 color;
varying highp float glow;
uniform mat4 Projection;
void main() {
    gl_Position = (Projection * vec4(position, 1.0)).xyww;
    color = tint / 255.0;
    glow = glows;
}"#;

const FRAGMENT: &str = r#"#version 100
precision highp float;
varying lowp vec4 color;
varying highp float glow;
// Desen eklenir, HDR sahne
uniform vec2 Look;
//DITHER
void main() {
    if (glow * Look.y < 0.5) {
        gl_FragColor = vec4(dither(color.rgb, Look.x) * color.a, color.a);
    } else {
        // Basamak, altindaki gokyuzuyle toplaminin parlakligina goredir (0.5..1)
        vec3 rough = dither(vec3(0.5), Look.x) - 0.5;
        gl_FragColor = vec4(color.rgb * 4.0 * color.a + rough * min(color.a * 50.0, 1.0), 0.0);
    }
}"#;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SkyVertex {
    /// Kameraya gore
    pub at: Vec3,
    glows: f32,
    color: [u8; 4],
}

impl SkyVertex {
    pub fn new(at: Vec3, color: Color, glows: bool) -> Self {
        SkyVertex { at, glows: glows as u8 as f32, color: color.into() }
    }

    /// Ekrana ekledigi isik
    fn light(&self) -> f32 {
        let c = self.color;
        c[0].max(c[1]).max(c[2]) as f32 * c[3] as f32 * (self.glows * 4.0 / (255.0 * 255.0))
    }
}

#[derive(Default)]
pub struct SkyShape {
    vertices: Vec<SkyVertex>,
    indices: Vec<u16>,
}

impl SkyShape {
    pub fn quad(&mut self, v: [SkyVertex; 4]) {
        let base = self.vertices.len() as u16;
        self.vertices.extend(v);
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }

    /// Halka halka dizilmis koselerin arasini orer (halka basina `around` + 1)
    pub fn grid(&mut self, points: impl Iterator<Item = SkyVertex>, around: u16) {
        let base = self.vertices.len() as u16;
        self.vertices.extend(points);
        let rings = (self.vertices.len() as u16 - base) / (around + 1);
        for ring in 0..rings.saturating_sub(1) {
            for i in 0..around {
                let a = base + ring * (around + 1) + i;
                let d = a + around + 1;
                self.indices.extend([a, a + 1, d + 1, a, d + 1, d]);
            }
        }
    }

    /// Bloom'un baslayabildigi yeri (Gunes ve ic halesi) orten iki ucgen.
    /// Haleler ust uste eklenir: sonuk kenarlari gokyuzuyle birlikte esigi
    /// (postfx.rs BRIGHT) asmaz.
    fn bright(&self) -> Option<[[Vec3; 3]; 2]> {
        let lit: Vec<Vec3> = self.vertices.iter().filter(|v| v.light() > BRIGHT_LEAST).map(|v| v.at).collect();
        let middle = lit.iter().sum::<Vec3>().try_normalize()?;
        // Parlak kosenin komsusu sonuk olabilir, aradaki yer yine parlaktir
        let reach = lit.iter().map(|p| (*p / p.dot(middle) - middle).length()).fold(0.0, f32::max) + 0.03;
        let right = middle.any_orthonormal_vector() * reach;
        let up = middle.cross(right);
        let [a, b, c, d] = [-right - up, right - up, right + up, up - right].map(|p| (middle + p) * lit[0].length());
        Some([[a, b, c], [a, c, d]])
    }
}

/// Dis hale (renk x saydamlik x 4) tek basina bunu ancak asar, esigi asamaz
const BRIGHT_LEAST: f32 = 1.05;

#[repr(C)]
struct SkyUniforms {
    projection: Mat4,
    look: Vec2,
}

struct Built {
    time: f64,
    hour: f32,
    scattering: bool,
    bindings: Bindings,
    /// Tamponlarin sigdirdigi kose ve indeks
    room: (usize, usize),
    /// Kubbenin ve otekilerin indeks sayisi
    counts: [i32; 2],
    bright: Option<[[Vec3; 3]; 2]>,
}

pub struct SkyMesh {
    /// Kubbe (butunuyle opak) ve otekiler
    pipelines: Option<[Pipeline; 2]>,
    built: Option<Built>,
}

impl SkyMesh {
    pub fn new() -> Self {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let meta = ShaderMeta {
            images: Vec::new(),
            uniforms: UniformBlockLayout { uniforms: vec![UniformDesc::new("Projection", UniformType::Mat4), UniformDesc::new("Look", UniformType::Float2)] },
        };
        let fragment = FRAGMENT.replace("//DITHER", super::DITHER_GLSL);
        let pipelines = ctx
            .new_shader(miniquad::ShaderSource::Glsl { vertex: &portable(VERTEX), fragment: &portable(&fragment) }, meta)
            .map_err(|e| eprintln!("Gokyuzu shader'i derlenemedi: {e}"))
            .ok()
            .map(|shader| {
                let over = BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::OneMinusValue(BlendValue::SourceAlpha));
                [None, Some(over)].map(|color_blend| {
                    ctx.new_pipeline(
                        &[BufferLayout::default()],
                        &[VertexAttribute::new("position", VertexFormat::Float3), VertexAttribute::new("glows", VertexFormat::Float1), VertexAttribute::new("tint", VertexFormat::Byte4)],
                        shader,
                        PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, color_blend, ..Default::default() },
                    )
                })
            });
        SkyMesh { pipelines, built: None }
    }

    /// Opak araziden SONRA cizilir: arazinin orttugu piksel boyanmaz.
    /// Arkasindaki gokyuzuyle karisan her sey (bulut, su) bundan sonradir.
    /// `build`: kubbe ve otekiler (kameraya gore), saat ilerledikce sorulur.
    pub fn draw(&mut self, (pass, (width, height)): (Option<RenderPass>, (u32, u32)), eye: Vec3, hour: f32, scattering: bool, build: impl FnOnce() -> [SkyShape; 2]) {
        let Some(pipelines) = &self.pipelines else {
            return;
        };
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let ctx = gl.quad_context;
        let now = get_time();
        if self.built.as_ref().is_none_or(|b| now - b.time >= REBUILD || (b.hour - hour).abs() > JUMP || b.scattering != scattering) {
            self.built = Some(upload(ctx, self.built.take(), build(), (now, hour, scattering)));
        }
        let Some(b) = &self.built else {
            return;
        };
        let (view, rel) = bright_view();
        let view = view * Mat4::from_translation(eye - rel);
        note_region(b.bright.iter().flatten().map(|t| t.map(|p| view * p.extend(1.0))));
        match pass {
            Some(p) => ctx.begin_pass(Some(p), PassAction::Nothing),
            None => ctx.begin_default_pass(PassAction::Nothing),
        }
        ctx.apply_viewport(0, 0, width as i32, height as i32);
        ctx.apply_scissor_rect(0, 0, width as i32, height as i32);
        let (halves, hdr) = look();
        let uniforms = SkyUniforms { projection: view, look: vec2(halves as u8 as f32, hdr as u8 as f32) };
        // miniquad derinlige yazmayan hatta derinlik testini de kapatir: hat
        // yazar, yazma burada durdurulur
        unsafe { gl::glDepthMask(0) };
        for (i, pipeline) in pipelines.iter().enumerate().filter(|(i, _)| b.counts[*i] > 0) {
            ctx.apply_pipeline(pipeline);
            ctx.apply_bindings(&b.bindings);
            ctx.apply_uniforms(UniformsSource::table(&uniforms));
            ctx.draw(if i == 0 { 0 } else { b.counts[0] }, b.counts[i], 1);
        }
        unsafe { gl::glDepthMask(1) };
        ctx.end_render_pass();
    }
}

/// Iki parcayi ayni tamponlara yazar; eskileri sigiyorsa yeniden kullanir
fn upload(ctx: &mut dyn RenderingBackend, old: Option<Built>, [mut dome, mut bodies]: [SkyShape; 2], (time, hour, scattering): (f64, f32, bool)) -> Built {
    let bright = bodies.bright();
    let (base, counts) = (dome.vertices.len() as u16, [dome.indices.len() as i32, bodies.indices.len() as i32]);
    dome.vertices.append(&mut bodies.vertices);
    dome.indices.extend(bodies.indices.iter().map(|i| base + i));
    let need = (dome.vertices.len(), dome.indices.len());
    let (bindings, room) = match old {
        Some(b) if b.room.0 >= need.0 && b.room.1 >= need.1 => (b.bindings, b.room),
        old => {
            if let Some(b) = old {
                ctx.delete_buffer(b.bindings.vertex_buffers[0]);
                ctx.delete_buffer(b.bindings.index_buffer);
            }
            let room = (need.0 * 3 / 2, need.1 * 3 / 2);
            let bindings = Bindings {
                vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Stream, BufferSource::empty::<SkyVertex>(room.0))],
                index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Stream, BufferSource::empty::<u16>(room.1)),
                images: Vec::new(),
            };
            (bindings, room)
        }
    };
    ctx.buffer_update(bindings.vertex_buffers[0], BufferSource::slice(&dome.vertices));
    ctx.buffer_update(bindings.index_buffer, BufferSource::slice(&dome.indices));
    Built { time, hour, scattering, bindings, room, counts, bright }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_are_joined_and_the_bright_part_is_covered() {
        let ring = |r: f32, a: f32| {
            (0..=4).map(move |i| {
                let (y, x) = (i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
                SkyVertex::new(Vec3::new(x * r, y * r, 400.0), Color::new(1.0, 1.0, 1.0, a), true)
            })
        };
        let mut s = SkyShape::default();
        s.grid(ring(40.0, 1.0).chain(ring(80.0, 0.2)), 4);
        assert_eq!((s.vertices.len(), s.indices.len()), (10, 4 * 6));
        assert!(s.indices.iter().all(|&i| i < 10));
        let Some(cover) = s.bright() else {
            panic!("ic halka parlak");
        };
        let wide = cover.iter().flatten().map(|p| (p.truncate() / p.z).length()).fold(0.0, f32::max);
        // Dis halka da katilsa 0.32 olurdu (ilk kose iki kez sayilir: orta azicik kayar)
        assert!((0.1..0.25).contains(&wide), "yalnizca ic halka: {wide}");
        assert!(SkyShape::default().bright().is_none());
    }
}
