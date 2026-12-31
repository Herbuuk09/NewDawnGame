//! Su yuzunun GPU dokulari: akinti (blok basina bir piksel) ve halkalar (blok
//! basina 4 x 4). Hesap world/water.rs icindedir; burada yalnizca yuklenir.
//! Chunk shader'i (render.rs) pikselli dalgayi ve engel kopugunu bunlardan cizer.
use crate::world::water::FIELD;
use crate::world::World;
use macroquad::miniquad;
use macroquad::prelude::*;

/// Bu karenin suyu (shader'a gider)
#[derive(Clone, Copy, Debug)]
pub struct WaterFrame {
    pub flow: miniquad::TextureId,
    pub ripple: miniquad::TextureId,
    /// Dalganin saati (sn; bkz. world::water::wave)
    pub time: f32,
}

#[derive(Default)]
pub struct WaterMaps {
    textures: Option<(miniquad::TextureId, miniquad::TextureId)>,
    world: Option<u32>,
}

impl WaterMaps {
    /// Biten hesap varsa dokulara yukler
    pub fn update(&mut self, world: &mut World) -> WaterFrame {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let (flow, ripple) = *self.textures.get_or_insert_with(|| {
            let mut make = || {
                ctx.new_render_texture(miniquad::TextureParams {
                    width: FIELD as u32,
                    height: FIELD as u32,
                    wrap: miniquad::TextureWrap::Repeat,
                    min_filter: miniquad::FilterMode::Linear,
                    mag_filter: miniquad::FilterMode::Linear,
                    ..Default::default()
                })
            };
            (make(), make())
        });
        let mut upload = |id, pixels: &[u8]| ctx.texture_update_part(id, 0, 0, FIELD as i32, FIELD as i32, pixels);
        // Yeni dunya eskisinin akintisini gostermesin
        if self.world != Some(world.id) {
            self.world = Some(world.id);
            let still = [128u8, 128, 0, 0].repeat(FIELD * FIELD);
            upload(flow, &still);
            // Sirtin duzu 128: 0 kalirsa ilk halkaya kadar yakindaki dalga silinir
            upload(ripple, &[128u8; 4].repeat(FIELD * FIELD));
        }
        if let Some(p) = world.water.flow_pixels.take() {
            upload(flow, &p);
        }
        if let Some(p) = world.water.ripple_pixels.take() {
            upload(ripple, &p);
        }
        WaterFrame { flow, ripple, time: world.water.time }
    }
}
