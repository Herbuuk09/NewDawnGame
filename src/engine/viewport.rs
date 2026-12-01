//! "Sahne" belgesi: 3B gorunum. Secime gore bir canli (olcu kupu, carpisma
//! kutusu, on yonu), bir blok ya da butun sahne (paketin bloklari arkada
//! bir sira, butun canlilar onde yan yana). Ustte kucuk gorunum cubugu,
//! sol altta eksen simgesi (X / Y / Z).
use super::icons::Icon;
use super::kit::{self, Input, Out};
use super::models::Row;
use super::tips;
use super::view3d::{self, Orbit};
use crate::mobs::models;
use crate::theme::{self, flat};
use macroquad::prelude::*;
use std::collections::HashMap;

/// Gorunumun render hedefi yuvasi
const VIEW_SLOT: usize = 0;
/// Gorunum cubugu yuksekligi
pub const BAR_H: f32 = 26.0;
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

/// Gorunumde ne var
pub enum Subject<'a> {
    Model(&'a Row),
    /// (blok kimligi, adi)
    Block(u8, String),
    Scene,
}

pub struct Viewport {
    orbit: Orbit,
    /// Kamera bu sey icin oturdu (degisince yeniden oturur)
    fitted: String,
    pub labels: bool,
    pub hitbox: bool,
    pub grid: bool,
}

impl Viewport {
    pub fn new() -> Self {
        Viewport { orbit: Orbit::new(10.0, vec3(0.0, 0.8, 0.0)), fitted: String::new(), labels: true, hitbox: true, grid: true }
    }

    /// Kamerayi yeniden oturtur (bir sonraki karede)
    pub fn reset_camera(&mut self) {
        self.fitted.clear();
    }

    pub fn draw(&mut self, r: Rect, subject: Subject, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) {
        // Gorunum cubugu
        let bar = Rect::new(r.x, r.y, r.w, BAR_H);
        draw_rectangle(bar.x, bar.y, bar.w, bar.h, flat::DOCK_BG);
        draw_rectangle(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0, flat::DOCK_LINE);
        let mut bx = bar.x + 4.0;
        let mut tool = |icon: Icon, active: bool, enabled: bool, tip: &str, out: &mut Out| {
            let br = Rect::new(bx, bar.y + 2.0, 22.0, 22.0);
            bx += 24.0;
            kit::tool_button(icon, br, input, out, enabled, active, tip)
        };
        if tool(Icon::Camera, false, true, tips::PREVIEW_RESET, out) {
            self.reset_camera();
        }
        if tool(Icon::Tag, self.labels, true, tips::PREVIEW_LABELS, out) {
            self.labels = !self.labels;
        }
        let is_model = matches!(subject, Subject::Model(_));
        if tool(Icon::Hitbox, self.hitbox && is_model, is_model, tips::VIEW_HITBOX, out) {
            self.hitbox = !self.hitbox;
        }
        if tool(Icon::Grid, self.grid, true, tips::VIEW_GRID, out) {
            self.grid = !self.grid;
        }
        let title = match &subject {
            Subject::Model(row) => format!("{} (Model)", row.name),
            Subject::Block(_, name) => format!("{name} (Blok)"),
            Subject::Scene => "Sahne".to_string(),
        };
        let tw = theme::text_width(&title, kit::FS_SMALL).min(r.w * 0.5);
        kit::text_fit(&title, bar.x + bar.w - tw - 10.0, bar.y + bar.h / 2.0, tw + 2.0, kit::FS_SMALL, flat::TEXT_MUTED);

        let vr = Rect::new(r.x, r.y + BAR_H, r.w, (r.h - BAR_H).max(16.0));
        let m = match subject {
            Subject::Model(row) => self.draw_model(vr, row, input, out, textures),
            Subject::Block(id, name) => self.draw_block(vr, id, &name, input, out, textures),
            Subject::Scene => self.draw_scene(vr, input, out, textures),
        };
        if let Some(view) = m {
            axis_gizmo(vr, view);
        }
    }

    fn fit(&mut self, key: String, dist: f32, target: Vec3, max_dist: f32) {
        if self.fitted != key {
            self.orbit = Orbit::new(dist, target);
            self.orbit.max_dist = max_dist;
            self.fitted = key;
        }
    }

    fn draw_model(&mut self, vr: Rect, row: &Row, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) -> Option<Mat4> {
        let Some(index) = row.index else {
            draw_rectangle(vr.x, vr.y, vr.w, vr.h, flat::SCENE);
            kit::text_mid("Okunamadı", vr.x + 14.0, vr.y + 20.0, kit::FS, flat::RED_TEXT);
            return None;
        };
        let (hw, height) = row.hitbox;
        let size = row.size;
        let extent = size.max_element().max(1.0) + hw;
        self.fit(format!("m:{}", row.name), extent * 2.2 + 1.5, vec3(0.0, size.y * 0.5, 0.0), (extent * 8.0).max(20.0));
        self.orbit.handle(vr, input);
        out.tip_if(input.mouse, vr, tips::MODEL_VIEW);
        let cube_x = size.x.max(2.0 * hw) * 0.5 + 1.2;
        let grid = (size.max_element().ceil() as i32 + 3).clamp(3, 30);
        let ref_tex = crate::character::block_cube_textures(textures, crate::blocks::GRASS);
        let (show_grid, show_hit) = (self.grid, self.hitbox);
        let z0 = size.z * 0.5 + 0.1;
        let m = view3d::render(VIEW_SLOT, vr, &self.orbit, flat::SCENE, || {
            if show_grid {
                view3d::ground_grid(grid);
                ground_axes(grid as f32);
            }
            models::draw_model(index, &Mat4::IDENTITY, 0.0, 1.0);
            // 1 blokluk olcu kupu
            let c = vec3(cube_x + 0.5, 0.5, 0.0);
            if let Some(t) = ref_tex {
                crate::character::draw_block_cube_faces(c, Vec3::ONE, t, WHITE);
            } else {
                draw_cube(c, Vec3::ONE, None, Color::new(0.5, 0.5, 0.5, 1.0));
            }
            draw_cube_wires(c, Vec3::splat(1.003), Color::new(1.0, 1.0, 1.0, 0.35));
            if show_hit {
                draw_cube_wires(vec3(0.0, height / 2.0, 0.0), vec3(hw * 2.0, height, hw * 2.0), Color::new(0.35, 0.95, 0.45, 0.9));
            }
            // On yonu (+Z)
            view3d::arrow(vec3(0.0, 0.03, z0), vec3(0.0, 0.03, z0 + 1.0), Color::new(1.0, 0.35, 0.3, 1.0));
        });
        if self.labels {
            theme::begin_text_batch();
            if let Some(p) = view3d::project(&m, vec3(0.0, 0.03, z0 + 1.25), vr).filter(|p| vr.contains(*p)) {
                theme::centered_text("Ön", p.x, p.y + 6.0, kit::FS, Color::new(1.0, 0.55, 0.5, 1.0));
            }
            if let Some(p) = view3d::project(&m, vec3(cube_x + 0.5, 1.25, 0.0), vr).filter(|p| vr.contains(*p)) {
                theme::centered_text("1 blok", p.x, p.y, kit::FS_SMALL, flat::TEXT);
            }
            theme::end_text_batch();
        }
        Some(self.view_matrix())
    }

    fn draw_block(&mut self, vr: Rect, id: u8, name: &str, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) -> Option<Mat4> {
        self.fit(format!("b:{id}"), 3.6, vec3(0.0, 0.5, 0.0), 20.0);
        self.orbit.handle(vr, input);
        out.tip_if(input.mouse, vr, tips::BLOCK_VIEW);
        let tex = crate::character::block_cube_textures(textures, id);
        let show_grid = self.grid;
        let m = view3d::render(VIEW_SLOT, vr, &self.orbit, flat::SCENE, || {
            if show_grid {
                view3d::ground_grid(3);
                ground_axes(3.0);
            }
            match tex {
                Some(t) => crate::character::draw_block_cube_faces(vec3(0.0, 0.5, 0.0), Vec3::ONE, t, WHITE),
                None => draw_cube(vec3(0.0, 0.5, 0.0), Vec3::ONE, None, Color::new(0.5, 0.5, 0.5, 1.0)),
            }
        });
        if self.labels {
            if let Some(p) = view3d::project(&m, vec3(0.0, 1.3, 0.0), vr).filter(|p| vr.contains(*p)) {
                theme::centered_text(name, p.x, p.y, kit::FS, flat::TEXT_BRIGHT);
            }
        }
        Some(self.view_matrix())
    }

    fn draw_scene(&mut self, vr: Rect, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) -> Option<Mat4> {
        // Bloklar (paketteki sirayla) ve canlilar
        let mut ids: Vec<u8> = textures.keys().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        let reg = models::registry();
        let block_x = row_centers(&vec![1.0; ids.len()], BLOCK_GAP);
        let widths: Vec<f32> = reg.iter().map(|m| (m.max.x - m.min.x).max(0.3)).collect();
        let model_x = row_centers(&widths, MODEL_GAP);
        let span = block_x.last().map_or(0.0, |x| x * 2.0 + 1.0).max(model_x.last().map_or(0.0, |x| x * 2.0 + 2.0));
        let tallest = reg.iter().map(|m| m.max.y - m.min.y).fold(1.0f32, f32::max);
        self.fit(
            format!("s:{}:{}", ids.len(), reg.len()),
            (span * 0.75 + tallest * 1.5 + 4.0).clamp(5.0, 70.0),
            vec3(0.0, tallest * 0.35, -0.6),
            120.0,
        );
        self.orbit.handle(vr, input);
        out.tip_if(input.mouse, vr, tips::PREVIEW_VIEW);
        let grid = ((span / 2.0).ceil() as i32 + 3).clamp(4, 60);
        let show_grid = self.grid;
        let m = view3d::render(VIEW_SLOT, vr, &self.orbit, flat::SCENE, || {
            if show_grid {
                view3d::ground_grid(grid);
                ground_axes(grid as f32);
            }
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
        if self.labels {
            theme::begin_text_batch();
            let label = |p: Vec3, s: &str, size: f32, c: Color| {
                if let Some(q) = view3d::project(&m, p, vr) {
                    if crate::ui::hit(q, vr.x + 20.0, vr.y + 14.0, vr.w - 40.0, vr.h - 20.0) {
                        theme::centered_text(s, q.x, q.y, size, c);
                    }
                }
            };
            for (k, id) in ids.iter().enumerate() {
                label(vec3(block_x[k], 1.35, BLOCK_ROW_Z), crate::blocks::block_name(*id), kit::FS_SMALL, flat::TEXT);
            }
            for (k, def) in reg.iter().enumerate() {
                label(vec3(model_x[k], def.max.y - def.min.y + 0.35, 0.0), &def.name, kit::FS, flat::TEXT_BRIGHT);
            }
            theme::end_text_batch();
        }
        Some(self.view_matrix())
    }

    /// Kameranin gorus matrisi (eksen simgesi icin)
    fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.orbit.eye(), self.orbit.target, Vec3::Y)
    }
}

/// Yerde X (kirmizi) ve Z (mavi) eksen cizgileri
fn ground_axes(h: f32) {
    let y = 0.002;
    draw_line_3d(vec3(-h, y, 0.0), vec3(h, y, 0.0), Color::new(0.85, 0.30, 0.30, 0.75));
    draw_line_3d(vec3(0.0, y, -h), vec3(0.0, y, h), Color::new(0.30, 0.50, 0.95, 0.75));
}

/// Eksen yonlerinin ekrandaki hali: (eksen, ekranda yon, derinlik)
pub fn gizmo_axes(view: &Mat4) -> [(usize, Vec2, f32); 3] {
    let mut out = [(0, Vec2::ZERO, 0.0); 3];
    for (i, a) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
        let v = view.transform_vector3(a);
        out[i] = (i, vec2(v.x, -v.y), v.z);
    }
    // Uzaktaki once cizilsin (derinligi kucuk olan arkada)
    out.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Sol altta X / Y / Z eksen simgesi
fn axis_gizmo(vr: Rect, view: Mat4) {
    if vr.w < 120.0 || vr.h < 120.0 {
        return;
    }
    let c = vec2(vr.x + 38.0, vr.y + vr.h - 38.0);
    let colors = [Color::new(0.90, 0.30, 0.30, 1.0), Color::new(0.40, 0.85, 0.35, 1.0), Color::new(0.35, 0.55, 0.95, 1.0)];
    let names = ["X", "Y", "Z"];
    for (i, d, _) in gizmo_axes(&view) {
        let tip = c + d * 24.0;
        draw_line(c.x, c.y, tip.x, tip.y, 2.0, colors[i]);
        draw_circle(tip.x, tip.y, 2.5, colors[i]);
        let lp = c + d * 33.0;
        theme::text(names[i], lp.x - 4.0, lp.y + 5.0, kit::FS_SMALL, colors[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_rows_are_centered_and_do_not_overlap() {
        let c = row_centers(&[1.0, 2.0, 1.0], 1.0);
        assert_eq!(c.len(), 3);
        // Toplam 6: -3..3
        assert!((c[0] + 2.5).abs() < 1e-5 && c[1].abs() < 1e-5 && (c[2] - 2.5).abs() < 1e-5, "{c:?}");
        assert!(row_centers(&[], 1.0).is_empty());
        assert_eq!(row_centers(&[3.0], 1.0), vec![0.0]);
    }

    #[test]
    fn engine_gizmo_front_view() {
        // Kamera +Z'de, hedefe bakiyor: X saga, Y yukari, Z bize dogru (en onde)
        let view = Mat4::look_at_rh(vec3(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        let axes = gizmo_axes(&view);
        let get = |i: usize| axes.iter().find(|a| a.0 == i).unwrap();
        assert!(get(0).1.x > 0.9);
        assert!(get(1).1.y < -0.9);
        assert!(get(2).1.length() < 1e-4);
        assert_eq!(axes[2].0, 2, "Z en son (onde) cizilir");
    }
}
