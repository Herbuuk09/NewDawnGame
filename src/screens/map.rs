//! Harita ekrani (M): kesfedilen yerlerin kusbakisi 2B goruntusu.
//!
//! Kesfedilen chunk'lar 16x16 chunk'lik (256x256 piksel) dokulara cizilir.
//! Dokular sadece harita acikken tutulur (kapaninca birakilir: RAM yemez) ve
//! her karede birkac tane uretilir (acilista takilma olmaz).
use crate::blocks::face_color;
use crate::map::{map_region_of, ExploredMap, MAP_REGION};
use crate::theme;
use crate::world::{FastMap, FastSet};
use crate::WATER;
use crate::touch::mouse_wheel;
use macroquad::prelude::*;

/// Yakinlastirma siniri (piksel / blok)
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 8.0;
/// Bir karede en fazla bu kadar bolge dokusu uretilir
const BUILDS_PER_FRAME: usize = 6;
const REGION_PX: i32 = MAP_REGION * 16;

pub struct MapScreen {
    /// Ekranin ortasindaki dunya noktasi (x, z)
    center: Vec2,
    zoom: f32,
    /// Surukleme: (baslangic fare konumu, baslangic merkezi)
    drag: Option<(Vec2, Vec2)>,
    textures: FastMap<(i32, i32), Texture2D>,
    /// Uretilecek / yenilenecek bolgeler
    pending: FastSet<(i32, i32)>,
}

impl Default for MapScreen {
    fn default() -> Self {
        MapScreen {
            center: Vec2::ZERO,
            zoom: 2.0,
            drag: None,
            textures: FastMap::default(),
            pending: FastSet::default(),
        }
    }
}

/// Haritada bir sutunun rengi: blok rengi, kuzeyindeki sutuna gore yukseklik
/// golgesi (tepeler ve vadiler okunsun)
fn column_color(block: u8, height: u8, north: Option<u8>) -> [u8; 4] {
    let base = if block == WATER {
        Color::new(0.22, 0.42, 0.80, 1.0)
    } else {
        face_color(block, 1, 1.0, 1.0)
    };
    let shade = match north {
        Some(n) if block != WATER && n > height => 0.80,
        Some(n) if block != WATER && n < height => 1.12,
        _ => 1.0,
    };
    let c = |v: f32| ((v * shade).clamp(0.0, 1.0) * 255.0) as u8;
    [c(base.r), c(base.g), c(base.b), 255]
}

/// Bir bolgenin (16x16 chunk) harita resmi; kesfedilmeyen yer saydam
fn region_image(map: &ExploredMap, rk: (i32, i32)) -> Image {
    let size = REGION_PX as usize;
    let mut bytes = vec![0u8; size * size * 4];
    for lcz in 0..MAP_REGION {
        for lcx in 0..MAP_REGION {
            let key = (rk.0 * MAP_REGION + lcx, rk.1 * MAP_REGION + lcz);
            let Some(tile) = map.tiles.get(&key) else {
                continue;
            };
            let north_tile = map.tiles.get(&(key.0, key.1 - 1));
            for z in 0..16usize {
                for x in 0..16usize {
                    let i = z * 16 + x;
                    let north = if z > 0 {
                        Some(tile.heights[i - 16])
                    } else {
                        north_tile.map(|t| t.heights[15 * 16 + x])
                    };
                    let px = lcx as usize * 16 + x;
                    let pz = lcz as usize * 16 + z;
                    let o = (pz * size + px) * 4;
                    bytes[o..o + 4].copy_from_slice(&column_color(tile.blocks[i], tile.heights[i], north));
                }
            }
        }
    }
    Image {
        bytes,
        width: size as u16,
        height: size as u16,
    }
}

impl MapScreen {
    /// Harita acilirken: oyuncuyu ortala, butun bolgeleri uretim sirasina al
    pub fn open(&mut self, player: Vec3, map: &mut ExploredMap) {
        self.center = vec2(player.x, player.z);
        self.drag = None;
        self.pending = map.tiles.keys().map(|k| map_region_of(k.0, k.1)).collect();
        map.dirty.clear();
    }

    /// Harita kapanirken dokulari birak
    pub fn close(&mut self) {
        self.textures.clear();
        self.pending.clear();
        self.drag = None;
    }

    pub fn draw(&mut self, map: &mut ExploredMap, player: Vec3, yaw: f32, mouse: Vec2) {
        let (sw, sh) = (screen_width(), screen_height());
        let mid = vec2(sw * 0.5, sh * 0.5);
        self.handle_input(mouse, mid, player);

        // Acikken kesfedilen yerler de gelsin; yakindan uzaga birkac doku uret
        self.pending.extend(map.dirty.drain());
        if !self.pending.is_empty() {
            let center_region = vec2(self.center.x / (REGION_PX as f32), self.center.y / (REGION_PX as f32));
            let mut order: Vec<(i32, i32)> = self.pending.iter().copied().collect();
            order.sort_by(|a, b| {
                let da = vec2(a.0 as f32, a.1 as f32).distance_squared(center_region);
                let db = vec2(b.0 as f32, b.1 as f32).distance_squared(center_region);
                da.total_cmp(&db)
            });
            for rk in order.into_iter().take(BUILDS_PER_FRAME) {
                self.pending.remove(&rk);
                let image = region_image(map, rk);
                match self.textures.get(&rk) {
                    Some(tex) => tex.update(&image),
                    None => {
                        let tex = Texture2D::from_image(&image);
                        tex.set_filter(FilterMode::Nearest);
                        self.textures.insert(rk, tex);
                    }
                }
            }
        }

        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.04, 0.05, 0.08, 0.92));
        // Dunya (x, z) -> ekran. Bloklar tam sayi koordinata ortali (x-0.5..x+0.5).
        let to_screen = |wx: f32, wz: f32| mid + (vec2(wx, wz) - self.center) * self.zoom;
        let side = REGION_PX as f32 * self.zoom;
        for (&(rx, rz), tex) in &self.textures {
            let p = to_screen((rx * REGION_PX) as f32 - 0.5, (rz * REGION_PX) as f32 - 0.5);
            if p.x > sw || p.y > sh || p.x + side < 0.0 || p.y + side < 0.0 {
                continue;
            }
            draw_texture_ex(
                tex,
                p.x,
                p.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(side, side)),
                    ..Default::default()
                },
            );
        }

        // Oyuncu: bakis yonunu gosteren ok
        let pp = to_screen(player.x, player.z);
        let dir = vec2(yaw.cos(), yaw.sin());
        let rot = |v: Vec2, a: f32| vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos());
        let tip = pp + dir * 11.0;
        let left = pp + rot(dir, 2.5) * 8.0;
        let right = pp + rot(dir, -2.5) * 8.0;
        draw_triangle(tip, left, right, WHITE);
        draw_triangle_lines(tip, left, right, 2.0, BLACK);

        // Bilgiler
        theme::centered_shadow_text("HARİTA", sw / 2.0, 44.0, 36.0, theme::GOLD);
        let cursor = self.center + (mouse - mid) / self.zoom;
        let info = format!(
            "X: {}   Z: {}   |   Keşfedilen: {} chunk",
            cursor.x.round() as i32,
            cursor.y.round() as i32,
            map.tiles.len()
        );
        theme::centered_shadow_text(&info, sw / 2.0, 72.0, 18.0, WHITE);
        if map.tiles.is_empty() {
            theme::centered_shadow_text("Henüz keşfedilen yer yok", sw / 2.0, sh / 2.0 + 40.0, 22.0, WHITE);
        }
    }

    fn handle_input(&mut self, mouse: Vec2, mid: Vec2, player: Vec3) {
        // Imlecin altindaki nokta sabit kalarak yakinlastir
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            let before = self.center + (mouse - mid) / self.zoom;
            let factor = if wheel > 0.0 { 1.25 } else { 0.8 };
            self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            self.center = before - (mouse - mid) / self.zoom;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            self.drag = Some((mouse, self.center));
        }
        if !is_mouse_button_down(MouseButton::Left) {
            self.drag = None;
        }
        if let Some((start, start_center)) = self.drag {
            self.center = start_center - (mouse - start) / self.zoom;
        }
        if is_key_pressed(KeyCode::Space) {
            self.center = vec2(player.x, player.z);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_show_slopes_and_unexplored_is_transparent() {
        let flat = column_color(crate::GRASS, 30, Some(30));
        let rising = column_color(crate::GRASS, 30, Some(34)); // kuzeyi yuksek: golge
        let falling = column_color(crate::GRASS, 30, Some(26));
        assert!(rising[1] < flat[1] && falling[1] > flat[1]);
        let mut map = ExploredMap::default();
        let img = region_image(&map, (0, 0));
        assert!(img.bytes.iter().all(|&b| b == 0));
        map.tiles.insert(
            (0, 0),
            crate::map::MapTile {
                blocks: [crate::SAND; 256],
                heights: [20; 256],
            },
        );
        let img = region_image(&map, (0, 0));
        assert_eq!(img.bytes[3], 255, "kesfedilen chunk opak");
        assert_eq!(img.bytes[(16 * 4) + 3], 0, "komsu kesfedilmemis chunk saydam");
    }
}
