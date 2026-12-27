//! 3B karakterin arayuz icinde cizimi (envanter onizlemesi, ana menu): kendi
//! derinlikli render hedefine cizilir, sonra 2B arayuze resim olarak konur.
use crate::character::{draw_character, draw_held_item, Look, Pose};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::mem::ManuallyDrop;

/// Netlik icin render hedefi ekrandaki alanin bu kati cozunurlukte
const SUPERSAMPLE: f32 = 2.0;
/// Render hedefinin en buyuk kenari (piksel)
const MAX_SIDE: f32 = 2048.0;

thread_local! {
    /// Render hedefi yeniden kullanilir; boyut degisince eskisi silinir.
    /// Program kapanirken bilerek silinmez (ManuallyDrop): macroquad baglami
    /// yokken Drop calisip cokmesin.
    static TARGET: std::cell::RefCell<Option<(ManuallyDrop<RenderTarget>, (u32, u32))>> =
        const { std::cell::RefCell::new(None) };
}

fn portrait_target(w: u32, h: u32) -> RenderTarget {
    TARGET.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some((rt, size)) = slot.as_ref() {
            if *size == (w, h) {
                return RenderTarget::clone(rt);
            }
        }
        if let Some((old, _)) = slot.take() {
            drop(ManuallyDrop::into_inner(old));
        }
        let rt = render_target_ex(w, h, RenderTargetParams { sample_count: 1, depth: true });
        rt.texture.set_filter(FilterMode::Linear);
        *slot = Some((ManuallyDrop::new(rt.clone()), (w, h)));
        rt
    })
}

/// Modelin onunden (+Z) karsiya bakan kamera
#[derive(Clone, Copy)]
pub struct PortraitCamera {
    pub distance: f32,
    pub center_y: f32,
    pub fov_deg: f32,
}

impl PortraitCamera {
    fn camera(&self, aspect: f32, target: Option<RenderTarget>) -> Camera3D {
        Camera3D {
            position: vec3(0.0, self.center_y, self.distance),
            target: vec3(0.0, self.center_y, 0.0),
            up: Vec3::Y,
            fovy: self.fov_deg.to_radians(),
            aspect: Some(aspect),
            render_target: target,
            z_near: 0.5,
            z_far: 20.0,
            ..Default::default()
        }
    }

    /// Modelin ekseninde `height` yuksekligindeki noktanin ekrandaki yeri
    pub fn project(&self, area: Rect, height: f32) -> Vec2 {
        let clip = self.camera(area.w / area.h, None).matrix() * vec4(0.0, height, 0.0, 1.0);
        let ndc = clip.truncate() / clip.w.max(1e-4);
        vec2(area.x + (ndc.x * 0.5 + 0.5) * area.w, area.y + (0.5 - ndc.y * 0.5) * area.h)
    }
}

/// Oyuncu modelini (elindeki `pose.held` ile) `area` alanina cizer; sonra 2B
/// arayuz kamerasina doner.
pub fn draw_portrait(area: Rect, view: PortraitCamera, pose: &Pose, textures: &HashMap<(u8, u8), Texture2D>) {
    let scale = SUPERSAMPLE.min(MAX_SIDE / area.w.max(area.h).max(1.0));
    let tw = (area.w * scale).round().max(1.0) as u32;
    let th = (area.h * scale).round().max(1.0) as u32;
    let target = portrait_target(tw, th);
    // set_camera onceki 2B cizimleri hedefe (ekrana) bosaltir; sonra temizlik
    // sadece bu hedefin renk + derinligini siler.
    set_camera(&view.camera(tw as f32 / th as f32, Some(target.clone())));
    clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
    let hand = draw_character(Vec3::ZERO, pose, &Look::local(), 1.0);
    if let Some(id) = pose.held {
        draw_held_item(hand, id, textures);
    }
    // 2B arayuze geri don (derinlik testi ve hedef burada kapanir)
    set_default_camera();
    draw_texture_ex(
        &target.texture,
        area.x,
        area.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(area.w, area.h)),
            flip_y: true,
            ..Default::default()
        },
    );
}
