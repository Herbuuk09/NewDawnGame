//! Oyun ici gosterge (ust bilgi, yuvalar, cubuklar) hizli ekran kartinda her
//! karede yeniden cizilmez: gosterdigi degisince, saniyede en cok 60 kez bir
//! dokuya cizilir; kareler o dokuyu ekrana koyar.
use crate::render::portable;
use macroquad::camera::{pop_camera_state, push_camera_state};
use macroquad::miniquad::{self, BlendFactor, BlendState, BlendValue::SourceAlpha, Equation};
use macroquad::prelude::*;

/// Gosterge en sik bu aralikla (sn) yenilenir
const REDRAW: f64 = 1.0 / 60.0;
/// Gosterdigi degismese de bu aralikla (sn): doku paketi degismis olabilir
const REFRESH: f64 = 0.5;
/// Kare bundan uzunsa (sn) doku kazandirmaz: gosterge dogrudan cizilir
const SLOW_FRAME: f32 = 1.0 / 120.0;

const VERTEX: &str = "#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying highp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}";

const FRAGMENT: &str = "#version 100
precision mediump float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}";

pub struct KeptHud {
    /// Dokuya cizen ve dokuyu ekrana koyan; derlenemezse None
    inks: Option<[Material; 2]>,
    /// Doku, cizildigi an ve o anki `shown`
    sheet: Option<(RenderTarget, f64, u64)>,
}

/// Dokuda renk saydamlikla carpilmis durur: ust uste binen yari saydam
/// parcalar ekrana dogrudan cizilmis gibi karisir.
fn inks() -> Option<[Material; 2]> {
    let over = |source| Some(BlendState::new(Equation::Add, source, BlendFactor::OneMinusValue(SourceAlpha)));
    let make = |color| {
        let pipeline_params = PipelineParams { color_blend: over(color), alpha_blend: over(BlendFactor::One), ..Default::default() };
        let params = MaterialParams { pipeline_params, ..Default::default() };
        load_material(ShaderSource::Glsl { vertex: &portable(VERTEX), fragment: &portable(FRAGMENT) }, params)
            .map_err(|e| eprintln!("Gosterge shader'i derlenemedi: {e:?}"))
            .ok()
    };
    Some([make(BlendFactor::Value(SourceAlpha))?, make(BlendFactor::One)?])
}

impl KeptHud {
    pub fn new() -> Self {
        KeptHud { inks: inks(), sheet: None }
    }

    /// `draw`: gostergeyi cizer, kendi malzemesini (Material) kullanmaz.
    /// `shown`: gosterdiklerinin ozeti; None: hareketli (titreyen cubuk)
    pub fn draw(&mut self, shown: Option<u64>, draw: impl FnOnce()) {
        let Some([write, read]) = self.inks.as_ref().filter(|_| get_frame_time() < SLOW_FRAME && miniquad::window::dpi_scale() == 1.0) else {
            self.sheet = None;
            return draw();
        };
        let (size, now) = (vec2(screen_width(), screen_height()), get_time());
        let kept = self.sheet.take().filter(|k| k.0.texture.size() == size);
        let wait = |old: u64| if shown == Some(old) { REFRESH } else { REDRAW };
        let fresh = kept.as_ref().is_some_and(|(_, time, old)| now - time < wait(*old));
        let (target, time, old) = kept.unwrap_or_else(|| {
            let target = render_target(size.x as u32, size.y as u32);
            target.texture.set_filter(FilterMode::Nearest);
            (target, now, 0)
        });
        if !fresh {
            push_camera_state();
            set_camera(&Camera2D { render_target: Some(target.clone()), ..Camera2D::from_display_rect(Rect::new(0.0, 0.0, size.x, size.y)) });
            clear_background(BLANK);
            gl_use_material(write);
            draw();
            gl_use_default_material();
            pop_camera_state();
        }
        gl_use_material(read);
        // Hedefe cizilen doku alttan baslar
        draw_texture_ex(&target.texture, 0.0, 0.0, WHITE, DrawTextureParams { flip_y: true, ..Default::default() });
        gl_use_default_material();
        self.sheet = Some(if fresh { (target, time, old) } else { (target, now, shown.unwrap_or(0)) });
    }
}
