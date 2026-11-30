//! 3B sahnenin cizildigi render hedefi (32-bit derinlik).
#[allow(unused_imports)]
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
