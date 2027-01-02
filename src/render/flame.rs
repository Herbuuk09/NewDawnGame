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
    static MATERIAL: RefCell<Option<Option<Material>>> = const { RefCell::new(None) };
    /// Cizim su an HDR sahneye mi gidiyor (degilse alev duz renkle cizilir)
    static HDR: Cell<bool> = const { Cell::new(false) };
    /// Sahne ekranin iki kati: gokyuzune `DITHER_GLSL` deseni eklenir
    static HALVES: Cell<bool> = const { Cell::new(false) };
    /// Sahnenin kamerasi (cizim kokune gore) ve kok
    static VIEW: Cell<(Mat4, Vec3)> = const { Cell::new((Mat4::IDENTITY, Vec3::ZERO)) };
    /// Cizilen parlak seylerin ekrandaki yeri: x0, y0, x1, y1 (-1..1)
    static REGION: Cell<Option<[f32; 4]>> = const { Cell::new(None) };
}

/// Sahne cizimi baslarken `true` (hedef HDR ise), bitince `false`. `halves`:
/// bkz. SceneTarget::halves
pub fn set_hdr(on: bool, halves: bool) {
    HDR.with(|h| h.set(on));
    HALVES.with(|h| h.set(halves));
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

/// Parlak ucgenleri (kirpma uzayinda) `REGION`a katar
pub(super) fn note_region(triangles: impl Iterator<Item = [Vec4; 3]>) {
    let region = triangles.filter_map(on_screen).chain(REGION.get()).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    REGION.set(region);
}

/// `set_bright_view`in son verdigi
pub(super) fn bright_view() -> (Mat4, Vec3) {
    VIEW.get()
}

/// `set_hdr`in son verdigi: (halves, on)
pub(super) fn look() -> (bool, bool) {
    (HALVES.get(), HDR.get())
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
        let (view, rel) = VIEW.get();
        // Esik (2,2) altindaki alev yayilmaz
        let lit = |v: &macroquad::models::Vertex| v.color[0].max(v.color[1]).max(v.color[2]) as f32 * (4.0 / 255.0) > 2.19;
        note_region(batch.triangles().filter(|t| t.iter().any(lit)).map(|t| t.map(|v| view * (v.position - rel).extend(1.0))));
    }
    batch.flush();
    if material.is_some() {
        gl_use_default_material();
    }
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
