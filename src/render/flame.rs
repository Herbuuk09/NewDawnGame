//! Alev (mesale): HDR sahnede 1'den parlak cizilir. Son islem (postfx) yalnizca
//! bu parlakligi "bloom" olarak yayar; gunesli kar ya da yaprak etkilenmez.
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
    static SKY_MATERIAL: RefCell<Option<Option<Material>>> = const { RefCell::new(None) };
    static MATERIAL: RefCell<Option<Option<Material>>> = const { RefCell::new(None) };
    /// Cizim su an HDR sahneye mi gidiyor (degilse alev duz renkle cizilir)
    static HDR: Cell<bool> = const { Cell::new(false) };
    static DRAWN: Cell<bool> = const { Cell::new(false) };
}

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

/// Son sorudan beri HDR alev cizildi mi (yoksa bloom gecisleri atlanir)
pub fn take_drawn() -> bool {
    DRAWN.with(|d| d.replace(false))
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
        DRAWN.with(|d| d.set(true));
    }
    batch.flush();
    if material.is_some() {
        gl_use_default_material();
    }
}

/// Gunes: gozu alacak kadar parlak, saydamligi olan, derinlige yazmayan cizim
/// (bloom'da alev gibi yayilir). HDR yoksa duz renkle cizilir.
pub fn flush_glare(batch: &mut CubeBatch) {
    let material = HDR.with(|h| h.get()).then(sky_material).flatten();
    if let Some(m) = &material {
        gl_use_material(m);
        DRAWN.with(|d| d.set(true));
    }
    batch.flush();
    if material.is_some() {
        gl_use_default_material();
    }
}

fn sky_material() -> Option<Material> {
    use miniquad::{BlendFactor, BlendState, BlendValue, Equation};
    SKY_MATERIAL.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| {
                load_material(
                    ShaderSource::Glsl { vertex: VERTEX, fragment: GLARE_FRAGMENT },
                    MaterialParams {
                        pipeline_params: PipelineParams {
                            depth_test: miniquad::Comparison::Always,
                            depth_write: false,
                            color_blend: Some(BlendState::new(
                                Equation::Add,
                                BlendFactor::Value(BlendValue::SourceAlpha),
                                BlendFactor::One,
                            )),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
                .map_err(|e| eprintln!("Gunes shader'i derlenemedi: {e:?}"))
                .ok()
            })
            .clone()
    })
}

fn material() -> Option<Material> {
    MATERIAL.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| {
                load_material(
                    ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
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
