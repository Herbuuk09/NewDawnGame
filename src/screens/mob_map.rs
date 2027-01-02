//! Gizli canli haritasi (F8): canlilarin yasadigi duz renkli 2B arazi ve
//! ustlerinde birer daire. Daireler canlinin kendi kaydindan okunur.
//!
//! Zemin, arazi uretiminden baska bir is parcaciginda boyanir: uzaklastikca
//! seyrek orneklenir (bir piksel 1, 2, 4... blok).
use crate::blocks::{SAND, SNOW, STONE};
use crate::mobs::{Life, MobKind, Mobs, MAP_RADIUS};
use crate::theme;
use crate::world::{map_surface, FastMap, Terrain};
use crate::WATER;
use crate::touch::mouse_wheel;
use macroquad::prelude::*;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Yakinlastirma siniri (piksel / blok)
const MIN_ZOOM: f32 = 0.03;
const MAX_ZOOM: f32 = 10.0;
/// Zemin karesinin kenari (piksel)
const TILE: i32 = 128;
/// Bellekte tutulan en fazla kare
const MAX_TILES: usize = 400;

/// Kare: (piksel basina blok, x, z)
type TileKey = (i32, i32, i32);

struct Painter {
    ask: Sender<TileKey>,
    ready: Receiver<(TileKey, Vec<u8>)>,
}

pub struct MobMapScreen {
    pub open: bool,
    center: Vec2,
    zoom: f32,
    /// Surukleme: (baslangic fare konumu, baslangic merkezi)
    drag: Option<(Vec2, Vec2)>,
    /// None: istendi, boyaniyor
    tiles: FastMap<TileKey, Option<Texture2D>>,
    painter: Option<Painter>,
}

impl Default for MobMapScreen {
    fn default() -> Self {
        MobMapScreen { open: false, center: Vec2::ZERO, zoom: 1.0, drag: None, tiles: FastMap::default(), painter: None }
    }
}

fn ground_color(block: u8) -> [u8; 4] {
    match block {
        WATER => [52, 92, 158, 255],
        SAND => [204, 188, 128, 255],
        STONE => [122, 124, 130, 255],
        SNOW => [226, 232, 240, 255],
        _ => [84, 138, 72, 255],
    }
}

fn mob_color(kind: MobKind) -> Color {
    match kind {
        MobKind::Cow => Color::new(0.45, 0.24, 0.12, 1.0),
        MobKind::Sheep => Color::new(0.97, 0.95, 0.90, 1.0),
        MobKind::Zombie => Color::new(0.85, 0.12, 0.12, 1.0),
        MobKind::Custom(_) => Color::new(0.62, 0.30, 0.85, 1.0),
    }
}

fn mob_name(kind: MobKind) -> String {
    match kind {
        MobKind::Cow => "İnek".to_string(),
        MobKind::Sheep => "Koyun".to_string(),
        MobKind::Zombie => "Zombi".to_string(),
        MobKind::Custom(i) => crate::mobs::models::registry().get(i as usize).map_or(String::new(), |m| m.name.clone()),
    }
}

fn paint((step, tx, tz): TileKey, terrain: Terrain) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((TILE * TILE * 4) as usize);
    for z in 0..TILE {
        for x in 0..TILE {
            bytes.extend(ground_color(map_surface((tx * TILE + x) * step, (tz * TILE + z) * step, terrain, step)));
        }
    }
    bytes
}

/// Bir piksele dusen blok sayisi: ekran pikselinden ince boyanmaz
fn step_for(zoom: f32) -> i32 {
    ((1.0 / zoom).ceil() as u32).next_power_of_two() as i32
}

impl MobMapScreen {
    pub fn show(&mut self, player: Vec3, terrain: Terrain) {
        self.open = true;
        self.center = vec2(player.x, player.z);
        // Butun harita yaricapi ekrana sigar
        self.zoom = screen_height() / (MAP_RADIUS * 2.2);
        self.drag = None;
        let (ask, jobs) = channel::<TileKey>();
        let (done, ready) = channel();
        std::thread::spawn(move || {
            // Ekran kapaninca kanal kapanir, is parcacigi biter
            while let Ok(key) = jobs.recv() {
                if done.send((key, paint(key, terrain))).is_err() {
                    break;
                }
            }
        });
        self.painter = Some(Painter { ask, ready });
    }

    pub fn close(&mut self) {
        self.open = false;
        self.painter = None;
        self.tiles.clear();
        self.drag = None;
    }

    pub fn draw(&mut self, mobs: &Mobs, players: &[Vec3], yaw: f32, mouse: Vec2) {
        let (sw, sh) = (screen_width(), screen_height());
        let mid = vec2(sw, sh) * 0.5;
        let Some(&player) = players.first() else {
            return;
        };
        self.handle_input(mouse, mid, player);
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.07, 0.08, 0.10, 1.0));
        self.draw_ground(mid);
        let (center, zoom) = (self.center, self.zoom);
        let to_screen = |p: Vec3| mid + (vec2(p.x, p.z) - center) * zoom;

        let ring = |p: Vec3, r: f32, color: Color| {
            let s = to_screen(p);
            draw_poly_lines(s.x, s.y, 96, r * zoom, 0.0, 2.0, color);
        };
        for p in players {
            ring(*p, MAP_RADIUS, Color::new(1.0, 1.0, 1.0, 0.45));
            ring(*p, mobs.active_radius, theme::GOLD);
        }

        let size = (zoom * 0.8).clamp(2.5, 11.0);
        let mut counts = [0usize; 3];
        let mut pointed: Option<(f32, crate::mobs::Dot)> = None;
        for dot in mobs.dots(players) {
            counts[dot.life as usize] += 1;
            let s = to_screen(dot.pos);
            if s.x < -size || s.y < -size || s.x > sw + size || s.y > sh + size {
                continue;
            }
            // Bedeni olan altin halkali, islenmeyen soluk
            let mut color = mob_color(dot.kind);
            let edge = if dot.life == Life::Physical { theme::GOLD } else { BLACK };
            if dot.life == Life::Paused {
                color.a = 0.45;
            } else {
                draw_poly(s.x, s.y, 12, size + 1.5, 0.0, edge);
            }
            draw_poly(s.x, s.y, 12, size, 0.0, color);
            let d = s.distance(mouse);
            if d <= size + 3.0 && pointed.as_ref().is_none_or(|(best, _)| d < *best) {
                pointed = Some((d, dot));
            }
        }

        // Oyuncu: bakis yonunu gosteren ok
        let p = to_screen(player);
        let at = |turn: f32, len: f32| p + Vec2::from_angle(yaw + turn) * len;
        draw_triangle(at(0.0, 12.0), at(2.5, 9.0), at(-2.5, 9.0), WHITE);
        draw_triangle_lines(at(0.0, 12.0), at(2.5, 9.0), at(-2.5, 9.0), 2.0, BLACK);

        draw_rectangle(0.0, 0.0, sw, 88.0, Color::new(0.0, 0.0, 0.0, 0.6));
        theme::centered_shadow_text("CANLI HARİTASI", sw / 2.0, 44.0, 36.0, theme::GOLD);
        let info = format!("Fiziksel: {}   |   Haritada: {}   |   Uzakta: {}", counts[0], counts[1], counts[2]);
        theme::centered_shadow_text(&info, sw / 2.0, 72.0, 18.0, WHITE);
        if let Some((_, dot)) = pointed {
            let life = match dot.life {
                Life::Physical => "fiziksel",
                Life::Mapped => "haritada",
                Life::Paused => "uzakta",
            };
            let far = dot.pos.distance(player).round() as i32;
            let text = format!("{} ({})   {} blok", mob_name(dot.kind), life, far);
            let w = theme::text_width(&text, 18.0);
            let x = (mouse.x + 16.0).min(sw - w - 20.0);
            draw_rectangle(x - 8.0, mouse.y + 8.0, w + 16.0, 28.0, Color::new(0.0, 0.0, 0.0, 0.8));
            theme::shadow_text(&text, x, mouse.y + 28.0, 18.0, WHITE);
        }
    }

    fn draw_ground(&mut self, mid: Vec2) {
        let Some(painter) = &self.painter else {
            return;
        };
        while let Ok((key, bytes)) = painter.ready.try_recv() {
            let tex = Texture2D::from_rgba8(TILE as u16, TILE as u16, &bytes);
            tex.set_filter(FilterMode::Nearest);
            self.tiles.insert(key, Some(tex));
        }
        let step = step_for(self.zoom);
        let side = (TILE * step) as f32;
        let lo = ((self.center - mid / self.zoom) / side).floor();
        let hi = ((self.center + mid / self.zoom) / side).floor();
        if self.tiles.len() > MAX_TILES {
            // Boyanmakta olanlar kalir: yoksa ayni kare yeniden istenir
            self.tiles.retain(|k, t| k.0 == step && t.is_some() || t.is_none());
        }
        let mut wanted = Vec::new();
        for tz in lo.y as i32..=hi.y as i32 {
            for tx in lo.x as i32..=hi.x as i32 {
                let key = (step, tx, tz);
                match self.tiles.get(&key) {
                    Some(Some(tex)) => {
                        let p = mid + (vec2(tx as f32, tz as f32) * side - Vec2::splat(0.5) - self.center) * self.zoom;
                        let size = Some(Vec2::splat(side * self.zoom));
                        draw_texture_ex(tex, p.x, p.y, WHITE, DrawTextureParams { dest_size: size, ..Default::default() });
                    }
                    Some(None) => {}
                    None => wanted.push(key),
                }
            }
        }
        // Ortadakiler once
        let middle = self.center / side - Vec2::splat(0.5);
        let far = |k: &TileKey| vec2(k.1 as f32, k.2 as f32).distance_squared(middle);
        wanted.sort_by(|a, b| far(a).total_cmp(&far(b)));
        for key in wanted {
            self.tiles.insert(key, None);
            let _ = painter.ask.send(key);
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
    fn ground_is_flat_colours_and_never_finer_than_the_screen() {
        for zoom in [0.03, 0.2, 0.9, 1.0, 6.0] {
            let step = step_for(zoom);
            assert!(step as f32 * zoom >= 1.0 - 1e-3 && (step == 1 || step as f32 * zoom < 2.01), "{zoom} {step}");
        }
        let bytes = paint((32, 0, 0), 9.into());
        assert_eq!(bytes.len(), (TILE * TILE * 4) as usize);
        let colors: std::collections::HashSet<[u8; 4]> = bytes.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
        assert!((2..=5).contains(&colors.len()), "{}", colors.len());
    }
}
