//! Alev (mesale): HDR sahnede 1'den parlak cizilir. Son islem (postfx) yalnizca
//! bu parlakligi "bloom" olarak yayar; gunesli kar ya da yaprak etkilenmez.
use super::portable;
use crate::character::CubeBatch;
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec4 color0;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
}"#;

// 4.0: postfx'teki BRIGHT esiginin (2..3) ustunde
const FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
void main() {
    gl_FragColor = vec4(color.rgb * 4.0, 1.0);
}"#;

thread_local! {
    static SKY: RefCell<Option<Option<[Material; 3]>>> = const { RefCell::new(None) };
    static MATERIAL: RefCell<Option<Option<Material>>> = const { RefCell::new(None) };
    /// Cizim su an HDR sahneye mi gidiyor (degilse alev duz renkle cizilir)
    static HDR: Cell<bool> = const { Cell::new(false) };
    /// Sahnenin kamerasi (cizim kokune gore) ve kok
    static VIEW: Cell<(Mat4, Vec3)> = const { Cell::new((Mat4::IDENTITY, Vec3::ZERO)) };
    /// Cizilen parlak seylerin ekrandaki yeri: x0, y0, x1, y1 (-1..1)
    static REGION: Cell<Option<[f32; 4]>> = const { Cell::new(None) };
}

/// Gokyuzu en uzak derinlikte durur: arazinin orttugu yer hic boyanmaz
const SKY_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec4 color0;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = (Projection * Model * vec4(position, 1.0)).xyww;
    color = color0 / 255.0;
}"#;

const SKY_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
void main() {
    gl_FragColor = color;
}"#;

const GLARE_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
void main() {
    gl_FragColor = vec4(color.rgb * 4.0, color.a);
}"#;

/// Sahne cizimi baslarken `true` (hedef HDR ise), bitince `false`
pub fn set_hdr(on: bool) {
    HDR.with(|h| h.set(on));
}

/// Parlak seylerin ekrandaki yeri bu kamerayla bulunur; `rel`: cizim koku
pub fn set_bright_view(view: Mat4, rel: Vec3) {
    VIEW.with(|v| v.set((view, rel)));
}

/// Son sorudan beri cizilen parlakligin ekrandaki yeri; None: gorunmuyor,
/// bloom gecisleri atlanir
pub(super) fn take_region() -> Option<[f32; 4]> {
    REGION.with(|r| r.take())
}

/// Biriktiricideki parlak ucgenleri `REGION`a katar. `least`: bundan az isik
/// (renk x saydamlik x 4) bloom esigini (2,2) asamaz.
fn note_region(batch: &CubeBatch, least: f32) {
    let (view, rel) = VIEW.with(|v| v.get());
    let mut region = REGION.with(|r| r.get());
    for t in batch.triangles() {
        let light = |v: &macroquad::models::Vertex| {
            let c = v.color;
            c[0].max(c[1]).max(c[2]) as f32 * c[3] as f32 * (4.0 / (255.0 * 255.0))
        };
        if t.iter().all(|v| light(v) <= least) {
            continue;
        }
        let Some(a) = on_screen(t.map(|v| view * (v.position - rel).extend(1.0))) else {
            continue;
        };
        region = Some(region.map_or(a, |o| [o[0].min(a[0]), o[1].min(a[1]), o[2].max(a[2]), o[3].max(a[3])]));
    }
    REGION.with(|r| r.set(region));
}

/// Ucgenin ekrandaki dortgeni (-1..1); ekranin disindaysa None
fn on_screen(p: [Vec4; 3]) -> Option<[f32; 4]> {
    let out = |side: fn(&Vec4) -> f32| p.iter().all(|p| side(p) < 0.0);
    if out(|p| p.w) || out(|p| p.w + p.x) || out(|p| p.w - p.x) || out(|p| p.w + p.y) || out(|p| p.w - p.y) {
        return None;
    }
    // Kameranin yanindan gecen ucgen her yere dusebilir
    if p.iter().any(|p| p.w < 1e-4) {
        return Some([-1.0, -1.0, 1.0, 1.0]);
    }
    let p = p.map(|p| (p.truncate().truncate() / p.w).clamp(Vec2::NEG_ONE, Vec2::ONE));
    let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
    Some([lo.x, lo.y, hi.x, hi.y])
}

/// Mesale alevi: distaki turuncu ve icteki acik kup. `at` alevin merkezi,
/// `shine`: parlaklik (1 tam; 0,5'in altinda bloom'a yetmez)
pub fn add_flame(batch: &mut CubeBatch, m: &Mat4, at: Vec3, size: f32, shine: f32) {
    batch.color_cube(m, at, Vec3::splat(size), Color::new(shine, 0.80 * shine, 0.30 * shine, 1.0));
    batch.color_cube(m, at + vec3(0.0, size * 0.19, 0.0), Vec3::splat(size * 0.7), Color::new(shine, 0.97 * shine, 0.75 * shine, 1.0));
}

/// `add_flame` ile doldurulan biriktiriciyi cizer (HDR sahnede parlak)
pub fn flush_flames(batch: &mut CubeBatch) {
    let material = HDR.with(|h| h.get()).then(material).flatten();
    if let Some(m) = &material {
        gl_use_material(m);
        note_region(batch, 2.19);
    }
    batch.flush();
    if material.is_some() {
        gl_use_default_material();
    }
}

/// Gokyuzunun katmanlari
#[derive(Clone, Copy, PartialEq)]
pub enum SkyLayer {
    /// Kubbe: butunuyle opak
    Dome,
    /// Yildizlar, hale, Ay: saydam
    Soft,
    /// Gunesin dis halesi ve kendisi: gozu alacak kadar parlak (HDR yoksa duz
    /// renk). `Halo` tek basina bloom esigini asamaz
    Halo,
    Glare,
}

/// Gokyuzu `draw` ile, opak araziden SONRA cizilir: arazinin orttugu piksel
/// boyanmaz. Arkasindaki gokyuzuyle karisan her sey (bulut, su) bundan sonradir.
pub fn draw_sky(draw: impl FnOnce()) {
    let flush = || unsafe { get_internal_gl() }.flush();
    // miniquad derinlige yazmayan hatta derinlik testini de kapatir: hat yazar,
    // yazma burada durdurulur
    flush();
    unsafe { miniquad::gl::glDepthMask(0) };
    draw();
    flush();
    unsafe { miniquad::gl::glDepthMask(1) };
}

pub fn flush_sky(batch: &mut CubeBatch, layer: SkyLayer) {
    let hdr = HDR.with(|h| h.get());
    let Some(materials) = sky_materials() else {
        return batch.flush();
    };
    let material = match layer {
        SkyLayer::Dome => &materials[0],
        SkyLayer::Halo | SkyLayer::Glare if hdr => &materials[2],
        _ => &materials[1],
    };
    if hdr && layer == SkyLayer::Glare {
        // Haleler ust uste eklenir: sonuk kenarlari gokyuzuyle birlikte esigi asmaz
        note_region(batch, 0.5);
    }
    gl_use_material(material);
    batch.flush();
    gl_use_default_material();
}

fn sky_materials() -> Option<[Material; 3]> {
    use miniquad::{BlendFactor, BlendState, BlendValue::SourceAlpha, Equation};
    let make = |fragment: &str, over: Option<BlendFactor>| {
        load_material(
            ShaderSource::Glsl { vertex: &portable(SKY_VERTEX), fragment: &portable(fragment) },
            MaterialParams {
                pipeline_params: PipelineParams {
                    depth_test: miniquad::Comparison::LessOrEqual,
                    depth_write: true,
                    color_blend: over.map(|over| BlendState::new(Equation::Add, BlendFactor::Value(SourceAlpha), over)),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .map_err(|e| eprintln!("Gokyuzu shader'i derlenemedi: {e:?}"))
        .ok()
    };
    SKY.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| {
                Some([
                    make(SKY_FRAGMENT, None)?,
                    make(SKY_FRAGMENT, Some(BlendFactor::OneMinusValue(SourceAlpha)))?,
                    make(GLARE_FRAGMENT, Some(BlendFactor::One))?,
                ])
            })
            .clone()
    })
}

fn material() -> Option<Material> {
    MATERIAL.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| {
                load_material(
                    ShaderSource::Glsl { vertex: &portable(VERTEX), fragment: &portable(FRAGMENT) },
                    MaterialParams {
                        pipeline_params: PipelineParams {
                            depth_test: miniquad::Comparison::LessOrEqual,
                            depth_write: true,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
                .map_err(|e| eprintln!("Alev shader'i derlenemedi: {e:?}"))
                .ok()
            })
            .clone()
    })
}
