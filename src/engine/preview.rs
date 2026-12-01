//! Onizleme sekmesi: etkin paketin bloklari (arkada bir sira) ve butun canli
//! modelleri (onde yan yana) tek 3B sahnede. Her karede kayittan ve yuklu
//! dokulardan cizilir: paket / modeller degisince kendiliginden yenilenir.
use super::kit::{Input, Out};
use super::tips;
use super::view3d::{self, Orbit};
use crate::mobs::models;
use crate::theme;
use crate::ui::{hit, panel};
use macroquad::prelude::*;
use std::collections::HashMap;

const VIEW_SLOT: usize = 1;
/// Bloklar arasi aralik
const BLOCK_GAP: f32 = 0.6;
/// Canlilar arasi aralik
const MODEL_GAP: f32 = 1.0;
const BLOCK_ROW_Z: f32 = -2.5;

/// Siradaki nesnelerin ortalari: genislikler ve aralikla, sira 0'da ortalanir
pub fn row_centers(widths: &[f32], gap: f32) -> Vec<f32> {
    let total: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    let mut x = -total / 2.0;
    widths
        .iter()
        .map(|w| {
            let c = x + w / 2.0;
            x += w + gap;
            c
        })
        .collect()
}

pub struct ScenePreview {
    orbit: Orbit,
    /// Kamera bu sahne genisligine gore oturdu (degisince yeniden oturur)
    fitted_for: Option<(usize, usize)>,
    labels: bool,
}

impl ScenePreview {
    pub fn new() -> Self {
        ScenePreview { orbit: Orbit::new(10.0, vec3(0.0, 0.8, 0.0)), fitted_for: None, labels: true }
    }

    pub fn draw(&mut self, area: Rect, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) {
        let top = Rect::new(area.x, area.y, area.w, 64.0);
        panel(top.x, top.y, top.w, top.h);
        theme::shadow_text("Önizleme", top.x + 18.0, top.y + 42.0, 30.0, theme::GOLD);
        let (bh, by) = (40.0, top.y + 11.0);
        let r = Rect::new(top.x + top.w - 14.0 - 170.0, by, 170.0, bh);
        let label = if self.labels { "Adlar: Açık" } else { "Adlar: Kapalı" };
        if super::kit::button(label, r, input, out, theme::Style::Normal, true, tips::PREVIEW_LABELS) {
            self.labels = !self.labels;
        }
        let r2 = Rect::new(r.x - 10.0 - 170.0, by, 170.0, bh);
        let reset = super::kit::button("Kamerayı sıfırla", r2, input, out, theme::Style::Normal, true, tips::PREVIEW_RESET);

        let body = Rect::new(area.x, top.y + top.h + 12.0, area.w, area.h - top.h - 12.0);
        panel(body.x, body.y, body.w, body.h);
        let vr = Rect::new(body.x + 12.0, body.y + 12.0, body.w - 24.0, body.h - 24.0);

        // Sahne: bloklar (paketteki sirayla) ve canlilar
        let mut ids: Vec<u8> = textures.keys().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        let reg = models::registry();
        let block_x = row_centers(&vec![1.0; ids.len()], BLOCK_GAP);
        let widths: Vec<f32> = reg.iter().map(|m| (m.max.x - m.min.x).max(0.3)).collect();
        let model_x = row_centers(&widths, MODEL_GAP);
        let span = block_x.last().map_or(0.0, |x| x * 2.0 + 1.0).max(model_x.last().map_or(0.0, |x| x * 2.0 + 2.0));
        let tallest = reg.iter().map(|m| m.max.y - m.min.y).fold(1.0f32, f32::max);
        let key = (ids.len(), reg.len());
        if reset || self.fitted_for != Some(key) {
            self.orbit = Orbit::new((span * 0.75 + tallest * 1.5 + 4.0).clamp(5.0, 70.0), vec3(0.0, tallest * 0.35, -0.6));
            self.orbit.max_dist = 120.0;
            self.fitted_for = Some(key);
        }
        self.orbit.handle(vr, input);
        out.tip_if(input.mouse, vr, tips::PREVIEW_VIEW);
        let grid = ((span / 2.0).ceil() as i32 + 3).clamp(4, 60);
        let m = view3d::render(VIEW_SLOT, vr, &self.orbit, theme::flat::SCENE, || {
            view3d::ground_grid(grid);
            for (k, id) in ids.iter().enumerate() {
                if let Some(t) = crate::character::block_cube_textures(textures, *id) {
                    crate::character::draw_block_cube_faces(vec3(block_x[k], 0.5, BLOCK_ROW_Z), Vec3::ONE, t, WHITE);
                }
            }
            for (k, _) in reg.iter().enumerate() {
                let mat = Mat4::from_translation(vec3(model_x[k], 0.0, 0.0));
                models::draw_model(k as u8, &mat, 0.0, 1.0);
            }
        });
        if !self.labels {
            return;
        }
        theme::begin_text_batch();
        let label = |p: Vec3, s: &str, size: f32, c: Color| {
            if let Some(q) = view3d::project(&m, p, vr) {
                if hit(q, vr.x + 20.0, vr.y + 14.0, vr.w - 40.0, vr.h - 20.0) {
                    theme::centered_shadow_text(s, q.x, q.y, size, c);
                }
            }
        };
        for (k, id) in ids.iter().enumerate() {
            label(vec3(block_x[k], 1.35, BLOCK_ROW_Z), crate::blocks::block_name(*id), 16.0, theme::tone(theme::CREAM));
        }
        for (k, def) in reg.iter().enumerate() {
            label(vec3(model_x[k], def.max.y - def.min.y + 0.35, 0.0), &def.name, 18.0, theme::tone(theme::GOLD));
        }
        theme::end_text_batch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_centered_and_do_not_overlap() {
        let c = row_centers(&[1.0, 2.0, 1.0], 1.0);
        assert_eq!(c.len(), 3);
        // Toplam 6: -3..3
        assert!((c[0] + 2.5).abs() < 1e-5 && c[1].abs() < 1e-5 && (c[2] - 2.5).abs() < 1e-5, "{c:?}");
        assert!(row_centers(&[], 1.0).is_empty());
        assert_eq!(row_centers(&[3.0], 1.0), vec![0.0]);
    }
}
