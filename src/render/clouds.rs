//! Bloklu bulutlarin cizimi. Desen kameranin hucresi ya da ruzgarin kaymasi
//! degisince (12 blokta ya da 13 saniyede bir) bir kez ekran kartina yuklenir;
//! hucrelerin boyunu, gorunen yuzlerini ve rengini vertex shader'i hesaplar.
use super::gles::portable;
use macroquad::miniquad::{self, RenderPass, *};
use macroquad::prelude::*;

/// Bulut hucresinin eni, kalinligi, tabaninin yuksekligi (blok)
pub const CLOUD_CELL: f32 = 12.0;
pub const CLOUD_THICK: f32 = 5.0;
pub const CLOUD_BASE: f32 = 192.0;
/// Bulutlar bu uzaklikta tamamen biter
const CLOUD_REACH: f32 = 600.0;
/// Hucre bu yogunluktan sonra buluttur
pub const CLOUD_FROM: f32 = 0.57;

/// Bulut hucresinin boyu (0 yok, 1 tam). Bulutlar uzakta saydamlasarak degil
/// kenarlarindan kuculerek biter: saydam yuz derinlige yazildigi icin
/// arkasindaki suyu ve pusu keser, orada koyu bir leke birakirdi.
/// Ayni formul: shader'daki `size_of`
fn cloud_size(density: f32, distance: f32) -> f32 {
    let far = ((distance / CLOUD_REACH - 0.6) / 0.4).clamp(0.0, 1.0);
    if far == 0.0 {
        return (density > CLOUD_FROM) as u8 as f32;
    }
    ((density - CLOUD_FROM - 0.45 * far) / 0.06 + 1.0 - far).clamp(0.0, 1.0) * (density > CLOUD_FROM) as u8 as f32
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CloudVertex {
    /// Kameranin hucresine gore hucre (x, z), kose bitleri (x1 y2 z4), yuz
    at: [f32; 4],
    /// Hucrenin ve yuzun baktigi komsunun yogunlugu
    density: [f32; 2],
}

/// Yuzler (ust, alt, -x, +x, -z, +z) ve koseleri
const FACES: [[u8; 4]; 6] = [[2, 3, 7, 6], [0, 1, 5, 4], [0, 4, 6, 2], [1, 5, 7, 3], [0, 1, 3, 2], [4, 5, 7, 6]];
const NEXT: [(i32, i32); 6] = [(0, 0), (0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)];

/// `density`: kameranin hucresine gore (x, z) hucresinin yogunlugu
fn build(density: impl Fn(i32, i32) -> f32) -> (Vec<CloudVertex>, Vec<u32>) {
    let reach = (CLOUD_REACH / CLOUD_CELL).ceil() as i32;
    let wide = reach * 2 + 3;
    let all: Vec<f32> = (0..wide * wide).map(|i| density(i % wide - reach - 1, i / wide - reach - 1)).collect();
    let density = |x: i32, z: i32| all[((z + reach + 1) * wide + x + reach + 1) as usize];
    let mut cells: Vec<(i32, i32)> = (-reach..=reach).flat_map(|z| (-reach..=reach).map(move |x| (x, z))).filter(|&(x, z)| x * x + z * z <= reach * reach).collect();
    // Yakindan uzaga: saydam yuzler ust uste binmesin
    cells.sort_by_key(|&(x, z)| x * x + z * z);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (x, z) in cells {
        let own = density(x, z);
        // Kamera kendi hucresinde gezerken uzaklik en cok 17 blok degisir
        let distance = vec2(x as f32, z as f32).length() * CLOUD_CELL;
        if cloud_size(own, (distance - 17.0).max(0.0)) <= 0.0 {
            continue;
        }
        for (face, corners) in FACES.iter().enumerate() {
            let beside = density(x + NEXT[face].0, z + NEXT[face].1);
            // Iki yani da hep tam boy: yuz hic gorunmez
            if face > 1 && cloud_size(own, distance + 17.0) >= 1.0 && cloud_size(beside, distance + 29.0) >= 1.0 {
                continue;
            }
            let first = vertices.len() as u32;
            vertices.extend(corners.map(|k| CloudVertex { at: [x as f32, z as f32, k as f32, face as f32], density: [own, beside] }));
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
    }
    (vertices, indices)
}

const VERTEX: &str = r#"#version 100
attribute vec4 at;
attribute vec2 density;
varying highp vec4 color;
uniform mat4 Projection;
uniform vec4 Place; // kameranin hucresinin kosesi (x, z), bulutun alti, ustu
uniform vec4 Eye;
uniform vec4 Base;  // rgb; w: alacakaranlik
uniform vec4 Side;  // Gunes'in yani (x, z)

float size_of(float d, vec2 cell) {
    float far = clamp((length(Place.xy + (cell + 0.5) * CELL - Eye.xz) / REACH - 0.6) / 0.4, 0.0, 1.0);
    float on = d > FROM ? 1.0 : 0.0;
    return far == 0.0 ? on : clamp((d - FROM - 0.45 * far) / 0.06 + 1.0 - far, 0.0, 1.0) * on;
}

void main() {
    float size = size_of(density.x, at.xy);
    float gap = CELL * 0.5 * (1.0 - size);
    float thin = (Place.w - Place.z) * 0.5 * (1.0 - size);
    vec2 lo = Place.xy + at.xy * CELL + gap;
    vec2 hi = Place.xy + (at.xy + 1.0) * CELL - gap;
    float low = Place.z + thin;
    float high = Place.w - thin;
    vec3 k = vec3(mod(at.z, 2.0), mod(floor(at.z * 0.5), 2.0), floor(at.z * 0.25));
    vec3 p = mix(vec3(lo.x, low, lo.y), vec3(hi.x, high, hi.y), k);
    // Yalnizca kameraya bakan dis yuzler
    float face = at.w;
    float shade = face < 0.5 ? 1.0 : face < 1.5 ? 0.84 : face < 3.5 ? 0.93 : 0.89;
    vec2 beside = vec2(0.0);
    bool seen;
    if (face < 0.5) seen = Eye.y > high;
    else if (face < 1.5) seen = Eye.y < low;
    else if (face < 2.5) { seen = Eye.x < lo.x; beside.x = -1.0; }
    else if (face < 3.5) { seen = Eye.x > hi.x; beside.x = 1.0; }
    else if (face < 4.5) { seen = Eye.z < lo.y; beside.y = -1.0; }
    else { seen = Eye.z > hi.y; beside.y = 1.0; }
    if (face > 1.5 && size >= 1.0 && size_of(density.y, at.xy + beside) >= 1.0) seen = false;
    // Aksam Gunes'e bakan taraf turuncu, karsisi mor
    vec2 to = p.xz - Eye.xz;
    float away = length(to);
    float side = (away > 0.0 ? dot(to / away, Side.xy) : 0.0) * 0.5 + 0.5;
    vec3 c = mix(Base.rgb, mix(vec3(0.42, 0.36, 0.52), vec3(1.0, 0.62, 0.40), side), Base.w) * shade;
    // Gunes bulutun arkasindan ancak belli belirsiz secilir
    color = vec4(c, 0.965);
    gl_Position = size > 0.0 && seen ? Projection * vec4(p, 1.0) : vec4(2.0, 2.0, 2.0, 1.0);
}"#;

const FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec4 color;
void main() {
    gl_FragColor = color;
}"#;

#[repr(C)]
struct CloudUniforms {
    projection: Mat4,
    place: Vec4,
    eye: Vec4,
    base: Vec4,
    side: Vec4,
}

/// Bulutlarin bu kareki gorunusu
pub struct CloudLook {
    /// Desenin kameranin altindaki hucresi: degisince yeniden kurulur
    pub cell: (i32, i32),
    /// O hucrenin kosesi (x, z)
    pub corner: Vec2,
    pub color: Vec3,
    /// Alacakaranlik (0..1) ve Gunes'in yatay yonu
    pub dusk: f32,
    pub side: Vec2,
}

pub struct Clouds {
    pipeline: Option<Pipeline>,
    mesh: Option<((i32, i32), Bindings, i32)>,
}

impl Clouds {
    pub fn new() -> Self {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let meta = ShaderMeta {
            images: Vec::new(),
            uniforms: UniformBlockLayout {
                uniforms: [("Projection", UniformType::Mat4), ("Place", UniformType::Float4), ("Eye", UniformType::Float4), ("Base", UniformType::Float4), ("Side", UniformType::Float4)]
                    .map(|(name, kind)| UniformDesc::new(name, kind))
                    .to_vec(),
            },
        };
        let sizes = format!("#version 100\n#define CELL {CLOUD_CELL:?}\n#define REACH {CLOUD_REACH:?}\n#define FROM {CLOUD_FROM:?}");
        let vertex = VERTEX.replace("#version 100", &sizes);
        let pipeline = ctx
            .new_shader(miniquad::ShaderSource::Glsl { vertex: &portable(&vertex), fragment: &portable(FRAGMENT) }, meta)
            .map_err(|e| eprintln!("Bulut shader'i derlenemedi: {e}"))
            .ok()
            .map(|shader| {
                ctx.new_pipeline(
                    &[BufferLayout::default()],
                    &[VertexAttribute::new("at", VertexFormat::Float4), VertexAttribute::new("density", VertexFormat::Float2)],
                    shader,
                    PipelineParams {
                        depth_test: Comparison::LessOrEqual,
                        depth_write: true,
                        color_blend: Some(BlendState::new(
                            Equation::Add,
                            BlendFactor::Value(BlendValue::SourceAlpha),
                            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                        )),
                        ..Default::default()
                    },
                )
            });
        Clouds { pipeline, mesh: None }
    }

    /// Arazinin ve oyuncularin ardindan cizilir (derinlige gore daglarin
    /// arkasinda kalir). `view`: matris, cizim koku, goz (dunyada); `density`:
    /// desenin bir hucresinin yogunlugu
    pub fn draw(&mut self, target: (Option<RenderPass>, (u32, u32)), (matrix, rel, eye): (Mat4, Vec3, Vec3), look: &CloudLook, density: impl Fn(i32, i32) -> f32) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let ctx = gl.quad_context;
        if self.mesh.as_ref().is_none_or(|m| m.0 != look.cell) {
            if let Some((_, old, _)) = self.mesh.take() {
                ctx.delete_buffer(old.vertex_buffers[0]);
                ctx.delete_buffer(old.index_buffer);
            }
            let (vertices, indices) = build(|x, z| density(look.cell.0 + x, look.cell.1 + z));
            let bindings = Bindings {
                vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&vertices))],
                index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&indices)),
                images: Vec::new(),
            };
            self.mesh = Some((look.cell, bindings, indices.len() as i32));
        }
        let Some((_, bindings, count)) = self.mesh.as_ref().filter(|m| m.2 > 0) else {
            return;
        };
        let (pass, (width, height)) = target;
        match pass {
            Some(p) => ctx.begin_pass(Some(p), PassAction::Nothing),
            None => ctx.begin_default_pass(PassAction::Nothing),
        }
        ctx.apply_viewport(0, 0, width as i32, height as i32);
        ctx.apply_pipeline(pipeline);
        ctx.apply_scissor_rect(0, 0, width as i32, height as i32);
        ctx.apply_bindings(bindings);
        ctx.apply_uniforms(UniformsSource::table(&CloudUniforms {
            projection: matrix,
            place: vec4(look.corner.x - rel.x, look.corner.y - rel.z, CLOUD_BASE - rel.y, CLOUD_BASE + CLOUD_THICK - rel.y),
            eye: (eye - rel).extend(0.0),
            base: look.color.extend(look.dusk),
            side: look.side.extend(0.0).extend(0.0),
        }));
        ctx.draw(0, *count, 1);
        ctx.end_render_pass();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_faces_that_can_be_seen_are_built() {
        // Tek bulut: alti yuz. Yan yana iki bulut: aradaki iki yuz yok
        let one = build(|x, z| ((x, z) == (3, 2)) as u8 as f32);
        assert_eq!((one.0.len(), one.1.len()), (24, 36));
        let two = build(|x, z| ((x, z) == (3, 2) || (x, z) == (4, 2)) as u8 as f32);
        assert_eq!(two.0.len(), 40);
        assert!(two.1.iter().all(|&i| i < 40));
        assert!(build(|_, _| 0.5).0.is_empty());
    }

    #[test]
    fn clouds_shrink_to_nothing_far_away() {
        assert_eq!((cloud_size(0.6, 100.0), cloud_size(0.5, 100.0)), (1.0, 0.0));
        assert_eq!(cloud_size(0.9, CLOUD_REACH), 0.0);
        assert!(cloud_size(0.7, 420.0) >= cloud_size(0.7, 500.0));
    }
}
