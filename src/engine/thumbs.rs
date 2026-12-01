//! Varlik gorunumunun 3B kucuk resimleri (bloklar ve canlilar). Hepsi bir
//! kez, yan yana tek bir serit render hedefine dik izdusumle cizilir: her
//! nesne kameranin sag ekseni boyunca kendi hucresine konur. Seritten her
//! kutucuga ayni dokudan parca kopyalanir (tek cizim cagrisi). Paket ya da
//! modeller degisince yeniden cizilir.
use crate::mobs::models;
use macroquad::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Hucre boyu (piksel)
const CELL: u32 = 96;
/// Bir seritte en fazla hucre (doku genisligi <= 4096)
const PER_STRIP: usize = 42;
/// Hucrenin dunya boyu
const CELL_WORLD: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Thumb {
    Block(u8),
    Model(u8),
}

/// Kamera yonu (hedeften goze): onden sagdan, yukaridan
fn eye_dir() -> Vec3 {
    let (yaw, pitch) = (0.65f32, 0.50f32);
    vec3(pitch.cos() * yaw.sin(), pitch.sin(), pitch.cos() * yaw.cos())
}

/// Hucre `k`nin (n hucreli seritte) dunya merkezi: kameranin sag ekseninde
pub fn cell_center(k: usize, n: usize) -> Vec3 {
    let forward = -eye_dir();
    let right = forward.cross(Vec3::Y).normalize();
    right * ((k as f32 - (n as f32 - 1.0) / 2.0) * CELL_WORLD)
}

/// Seritlere bolme: (serit, seritteki sira, seritteki hucre sayisi)
pub fn place(i: usize, total: usize) -> (usize, usize, usize) {
    let strip = i / PER_STRIP;
    let n = (total - strip * PER_STRIP).min(PER_STRIP);
    (strip, i % PER_STRIP, n)
}

pub struct Thumbs {
    strips: Vec<RenderTarget>,
    index: HashMap<Thumb, usize>,
    /// En son hangi liste, hangi kayit ve hangi paket uretimi icin cizildi
    drawn: Option<(Vec<Thumb>, Arc<Vec<models::ModelDef>>, u64)>,
}

impl Thumbs {
    pub fn new() -> Self {
        Thumbs { strips: Vec::new(), index: HashMap::new(), drawn: None }
    }

    /// Liste / kayit / paket degistiyse yeniden cizer. `pack_gen`: paket
    /// dokulari her yuklendiginde artan sayi.
    pub fn ensure(&mut self, items: &[Thumb], pack_gen: u64, textures: &HashMap<(u8, u8), Texture2D>) {
        let reg = models::registry();
        if let Some((list, r, g)) = &self.drawn {
            if list.as_slice() == items && Arc::ptr_eq(r, &reg) && *g == pack_gen {
                return;
            }
        }
        self.render(items, &reg, textures);
        self.drawn = Some((items.to_vec(), reg, pack_gen));
    }

    fn render(&mut self, items: &[Thumb], reg: &[models::ModelDef], textures: &HashMap<(u8, u8), Texture2D>) {
        self.index = items.iter().enumerate().map(|(i, t)| (*t, i)).collect();
        let strips = items.len().div_ceil(PER_STRIP);
        self.strips.truncate(strips);
        crate::theme::flush_text_batch();
        for s in 0..strips {
            let n = (items.len() - s * PER_STRIP).min(PER_STRIP);
            let (w, h) = (n as u32 * CELL, CELL);
            let reuse = self.strips.get(s).is_some_and(|rt| rt.texture.width() as u32 == w);
            if !reuse {
                let rt = render_target_ex(w, h, RenderTargetParams { sample_count: 1, depth: true });
                rt.texture.set_filter(FilterMode::Linear);
                if s < self.strips.len() {
                    self.strips[s] = rt;
                } else {
                    self.strips.push(rt);
                }
            }
            let rt = self.strips[s].clone();
            set_camera(&Camera3D {
                position: eye_dir() * 50.0,
                target: Vec3::ZERO,
                up: Vec3::Y,
                fovy: CELL_WORLD,
                aspect: Some(n as f32),
                projection: Projection::Orthographics,
                render_target: Some(rt),
                z_near: 1.0,
                z_far: 100.0,
                ..Default::default()
            });
            clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
            for (k, item) in items[s * PER_STRIP..s * PER_STRIP + n].iter().enumerate() {
                let c = cell_center(k, n);
                match *item {
                    Thumb::Block(id) => {
                        if let Some(t) = crate::character::block_cube_textures(textures, id) {
                            crate::character::draw_block_cube_faces(c, Vec3::splat(1.05), t, WHITE);
                        }
                    }
                    Thumb::Model(i) => {
                        let Some(def) = reg.get(i as usize) else {
                            continue;
                        };
                        let mid = (def.min + def.max) * 0.5;
                        let diag = (def.max - def.min).length().max(0.05);
                        let scale = 1.75 / diag;
                        let m = Mat4::from_translation(c) * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-mid);
                        models::draw_model(i, &m, 0.0, 1.0);
                    }
                }
            }
        }
        set_default_camera();
    }

    /// Kucuk resmi (x, y)'deki `s` boyundaki kareye cizer; yoksa false
    pub fn draw(&self, t: Thumb, x: f32, y: f32, s: f32) -> bool {
        let Some(&i) = self.index.get(&t) else {
            return false;
        };
        let (strip, k, _) = place(i, self.index.len());
        let Some(rt) = self.strips.get(strip) else {
            return false;
        };
        draw_texture_ex(
            &rt.texture,
            x,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(s, s)),
                source: Some(Rect::new((k as u32 * CELL) as f32, 0.0, CELL as f32, CELL as f32)),
                flip_y: true,
                ..Default::default()
            },
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_thumb_cells_are_spread_along_the_view() {
        let n = 5;
        let forward = -eye_dir();
        for k in 0..n {
            // Hucreler kameraya ayni uzaklikta (dik izdusumde ayni gorunur)
            assert!(cell_center(k, n).dot(forward).abs() < 1e-4);
        }
        // Komsu hucreler tam bir hucre aralikli, orta hucre merkezde
        assert!((cell_center(1, n) - cell_center(0, n)).length() - CELL_WORLD < 1e-4);
        assert!(cell_center(2, n).length() < 1e-4);
        assert!(cell_center(0, 1).length() < 1e-4);
    }

    #[test]
    fn engine_thumb_strips_split() {
        assert_eq!(place(0, 10), (0, 0, 10));
        assert_eq!(place(PER_STRIP + 3, PER_STRIP + 5), (1, 3, 5));
        assert_eq!(place(PER_STRIP - 1, PER_STRIP * 2), (0, PER_STRIP - 1, PER_STRIP));
        assert!(PER_STRIP as u32 * CELL <= 4096);
    }
}
