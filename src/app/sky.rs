//! Gokyuzu ve ayri cizilen dunya parcalari: Gunes ve Ay, mesale ve kapi
//! (ince geometri chunk mesh'ine sigmaz), ekran kenari kararmasi (vinyet).
use super::*;
use crate::character::{block_cube_textures, clear_light_tint, set_light_tint, CubeBatch};
use crate::render::{SceneLight, SkyLight};
use crate::world::light::{block_of, sky_of};
use std::f32::consts::TAU;

/// Gunes / Ay'in kameraya uzakligi (gorunen boy buna gore)
const SKY_DISTANCE: f32 = 400.0;
const SUN_SIZE: f32 = 46.0;
const MOON_SIZE: f32 = 34.0;
/// Mesale / kapi bu kadar chunk yakinsa cizilir
const SPECIAL_CHUNKS: i32 = 6;

/// Gunesin gokteki yonu: oglen (saat 5) tepede, dogu (-X) safak, bati (+X) aksam
pub fn sun_direction(hour: f32) -> Vec3 {
    let a = (hour - 5.0) / daytime::HOURS_PER_DAY * TAU;
    vec3(a.sin(), a.cos(), 0.18).normalize()
}

/// Golge ve huzmelerin kaynagi: gunduz Gunes, gece Ay. Ufukta gucu 0'a iner,
/// kaynak o sirada degisir (golge ziplamaz).
pub fn sky_light(hour: f32) -> SkyLight {
    // Yon 0.1 derecelik adimlarla: golge kenarlari her karede kipirdamaz
    let step = daytime::HOURS_PER_DAY / 3600.0;
    let sun = sun_direction((hour / step).round() * step);
    let smooth = |a: f32, b: f32, v: f32| {
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let strength = smooth(0.03, 0.2, sun.y.abs());
    if sun.y >= 0.0 {
        let high = smooth(0.05, 0.55, sun.y);
        SkyLight {
            dir: sun,
            strength,
            color: vec3(1.0, 0.66, 0.38).lerp(vec3(1.0, 0.97, 0.9), high),
            scatter: strength * (0.9 - 0.45 * high),
        }
    } else {
        SkyLight { dir: -sun, strength: strength * 0.7, color: vec3(0.78, 0.88, 1.0), scatter: strength * 0.05 }
    }
}

/// `p`den isiga dogru yol acik mi (0, 0.5, 1): golge haritasini okumayan
/// varliklar (hayvan, oyuncu, esya) icin
fn light_visible(world: &World, dir: Vec3, p: Vec3) -> f32 {
    let open = |from: Vec3| {
        (1..48).all(|i| {
            let c = cell_of(from + dir * (i as f32 * 0.7));
            let b = world.get(c.0, c.1, c.2);
            !is_solid(b) || b == GLASS
        })
    };
    (open(p) as u8 + open(p + vec3(0.3, 0.45, 0.3)) as u8) as f32 * 0.5
}

/// Kameraya bakan kare (dunya ekseninde `dir` yonunde, `size` kenar)
fn sky_square(batch: &mut CubeBatch, camera: Vec3, dir: Vec3, size: f32, color: Color) {
    let center = camera + dir * SKY_DISTANCE;
    let right = dir.cross(Vec3::Z).normalize_or_zero() * (size / 2.0);
    let up = right.cross(dir).normalize_or_zero() * (size / 2.0);
    let v = |p: Vec3| macroquad::models::Vertex::new2(p, vec2(0.0, 0.0), color);
    let (a, b, c, d) = (center - right - up, center + right - up, center + right + up, center - right + up);
    batch.tri(None, [v(a), v(b), v(c)]);
    batch.tri(None, [v(a), v(c), v(d)]);
}

/// Gunes ve Ay (arazinin arkasinda kalir: derinlige yazilmadan once cizilir)
pub fn draw_sky_bodies(camera: Vec3, hour: f32) {
    clear_light_tint();
    let sun = sun_direction(hour);
    let mut batch = CubeBatch::new();
    unsafe {
        get_internal_gl().quad_gl.depth_test(false);
    }
    if sun.y > -0.2 {
        sky_square(&mut batch, camera, sun, SUN_SIZE * 1.6, Color::new(1.0, 0.85, 0.45, 0.18));
        sky_square(&mut batch, camera, sun, SUN_SIZE, Color::new(1.0, 0.93, 0.62, 1.0));
    }
    let moon = -sun;
    if moon.y > -0.2 {
        sky_square(&mut batch, camera, moon, MOON_SIZE, Color::new(0.86, 0.88, 0.92, 1.0));
        // Ay lekeleri
        let right = moon.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(moon).normalize_or_zero();
        for (dx, dy, s) in [(-0.2, 0.15, 0.28), (0.22, -0.1, 0.22), (0.05, -0.28, 0.16)] {
            let off = (right * dx + up * dy) * MOON_SIZE / SKY_DISTANCE;
            sky_square(&mut batch, camera, (moon + off).normalize(), MOON_SIZE * s, Color::new(0.70, 0.72, 0.78, 1.0));
        }
    }
    batch.flush();
    unsafe {
        get_internal_gl().quad_gl.depth_test(true);
    }
}

/// Hucrenin isik rengi (dunya cizimleri icin)
pub fn tint_at(world: &World, light: &SceneLight, p: Vec3) -> Color {
    let c = cell_of(p);
    let l = world.light_at(c.0, c.1, c.2);
    let visible = if light.shadow > 0.0 && sky_of(l) > 0 { light_visible(world, light.sky.dir, p) } else { 0.0 };
    light.shaded(sky_of(l), block_of(l), visible)
}

/// Yan yonun birim vektoru (2 +X, 3 -X, 4 +Z, 5 -Z)
fn dir_vec(dir: usize) -> Vec3 {
    match dir {
        2 => Vec3::X,
        3 => -Vec3::X,
        4 => Vec3::Z,
        _ => -Vec3::Z,
    }
}

/// Mesaleler ve kapilar (kameraya yakin chunk'lardaki)
pub fn draw_special_blocks(world: &World, textures: &HashMap<(u8, u8), Texture2D>, camera: Vec3, light: &SceneLight) {
    let (ccx, ccz) = ((camera.x / 16.0).floor() as i32, (camera.z / 16.0).floor() as i32);
    let mut batch = CubeBatch::new();
    let mut flames = CubeBatch::new();
    let m = Mat4::IDENTITY;
    for dz in -SPECIAL_CHUNKS..=SPECIAL_CHUNKS {
        for dx in -SPECIAL_CHUNKS..=SPECIAL_CHUNKS {
            let Some(chunk) = world.chunks.get(&(ccx + dx, ccz + dz)) else {
                continue;
            };
            for &(x, y, z) in &chunk.specials {
                let b = world.get(x, y, z);
                let p = vec3(x as f32, y as f32, z as f32);
                if b == TORCH {
                    set_light_tint(tint_at(world, light, p));
                    batch.color_cube(&m, p + vec3(0.0, -0.2, 0.0), vec3(0.125, 0.6, 0.125), Color::new(0.45, 0.30, 0.14, 1.0));
                    // Alev kendi isigini verir: boyanmaz
                    clear_light_tint();
                    crate::render::add_flame(&mut flames, &m, p + FLAME_OFFSET, 0.16);
                } else if is_door(b) {
                    set_light_tint(tint_at(world, light, p));
                    // Kapali: on yuzde (koyana bakan kenar); acik: yan kenara yatar
                    let rot = world.facing_of(x, y, z) as usize;
                    let cycle = [4usize, 2, 5, 3];
                    let front = cycle[rot % 4];
                    let side = if is_door_open(b) { cycle[(rot + 1) % 4] } else { front };
                    let n = dir_vec(side);
                    let thick = 3.0 / 16.0;
                    let center = p + n * (0.5 - thick / 2.0);
                    let size = vec3(
                        if n.x != 0.0 { thick } else { 1.0 },
                        1.0,
                        if n.z != 0.0 { thick } else { 1.0 },
                    );
                    match block_cube_textures(textures, b) {
                        Some(t) => batch.block_cube(&m, center, size, t, WHITE),
                        None => batch.color_cube(&m, center, size, face_color(b, 0, 1.0, 1.0)),
                    }
                }
            }
        }
    }
    batch.flush();
    clear_light_tint();
    crate::render::flush_flames(&mut flames);
}

/// Alevin blok merkezine gore yeri
const FLAME_OFFSET: Vec3 = vec3(0.0, 0.14, 0.0);
/// Mesale halesinin gorundugu en uzak mesafe (blok)
const GLOW_DISTANCE: f32 = 56.0;

/// Mesale halelerinin gorunurlugu (0..1): arkada kalan mesalenin halesi bir
/// anda degil yumusakca kaybolur
pub type FlameFade = HashMap<(i32, i32, i32), f32>;

/// Kameradan gorunen mesaleler: konum `rel`e gore, w = halenin gucu (hafif titrer)
pub fn visible_flames(world: &World, fade: &mut FlameFade, eye: Vec3, front: Vec3, rel: Vec3, time: f32, dt: f32) -> Vec<Vec4> {
    let (ccx, ccz) = ((eye.x / 16.0).floor() as i32, (eye.z / 16.0).floor() as i32);
    let mut near: Vec<(f32, (i32, i32, i32))> = Vec::new();
    for dz in -SPECIAL_CHUNKS..=SPECIAL_CHUNKS {
        for dx in -SPECIAL_CHUNKS..=SPECIAL_CHUNKS {
            let Some(chunk) = world.chunks.get(&(ccx + dx, ccz + dz)) else {
                continue;
            };
            for &(x, y, z) in &chunk.specials {
                let to = vec3(x as f32, y as f32, z as f32) + FLAME_OFFSET - eye;
                let d = to.length();
                if d < GLOW_DISTANCE && (d < 4.0 || to.dot(front) > 0.0) && world.get(x, y, z) == TORCH {
                    near.push((d, (x, y, z)));
                }
            }
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(crate::render::MAX_FLAMES);
    let step = dt * 7.0;
    fade.retain(|c, v| {
        if !near.iter().any(|n| n.1 == *c) {
            *v -= step;
        }
        *v > 0.0
    });
    let mut out = Vec::with_capacity(near.len());
    for (d, cell) in near {
        let at = vec3(cell.0 as f32, cell.1 as f32, cell.2 as f32) + FLAME_OFFSET;
        let v = fade.entry(cell).or_insert(0.0);
        *v = (*v + if flame_seen(world, eye, at) { step } else { -step }).clamp(0.0, 1.0);
        if *v <= 0.0 {
            continue;
        }
        let h = (cell.0 * 7 + cell.1 * 13 + cell.2 * 29).rem_euclid(100) as f32;
        let flicker = 1.0 + 0.07 * (time * 9.0 + h).sin() + 0.05 * (time * 23.0 + h * 2.3).sin();
        let far = ((GLOW_DISTANCE - d) / 16.0).clamp(0.0, 1.0);
        out.push((at - rel).extend(*v * flicker * far));
    }
    out
}

/// Goz ile alev arasinda isigi kesen blok yok mu
fn flame_seen(world: &World, eye: Vec3, flame: Vec3) -> bool {
    let to = flame - eye;
    let steps = (to.length() / 0.25).ceil().max(1.0) as i32;
    (1..steps).all(|i| {
        let c = cell_of(eye + to * (i as f32 / steps as f32));
        let b = world.get(c.0, c.1, c.2);
        !is_solid(b) || b == GLASS
    })
}

thread_local! {
    /// Vinyet dokusu (bir kez uretilir)
    static VIGNETTE: std::cell::RefCell<Option<Texture2D>> = const { std::cell::RefCell::new(None) };
}

/// Ekran kenarlarini karartir. `percent` 0..100 (ayarlardaki vinyet)
pub fn draw_vignette(percent: f32) {
    if percent <= 0.5 {
        return;
    }
    let tex = VIGNETTE.with(|v| {
        v.borrow_mut()
            .get_or_insert_with(|| {
                const S: u16 = 128;
                let mut img = Image::gen_image_color(S, S, Color::new(0.0, 0.0, 0.0, 0.0));
                for y in 0..S as u32 {
                    for x in 0..S as u32 {
                        let dx = (x as f32 + 0.5) / S as f32 * 2.0 - 1.0;
                        let dy = (y as f32 + 0.5) / S as f32 * 2.0 - 1.0;
                        // Ortasi acik, kenara dogru yumusak kararir
                        let d = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
                        let a = ((d - 0.35) / 0.65).clamp(0.0, 1.0);
                        img.set_pixel(x, y, Color::new(0.0, 0.0, 0.0, a * a));
                    }
                }
                let t = Texture2D::from_image(&img);
                t.set_filter(FilterMode::Linear);
                t
            })
            .clone()
    });
    let alpha = (percent / 100.0).clamp(0.0, 1.0) * 0.95;
    draw_texture_ex(
        &tex,
        0.0,
        0.0,
        Color::new(1.0, 1.0, 1.0, alpha),
        DrawTextureParams { dest_size: Some(vec2(screen_width(), screen_height())), ..Default::default() },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_light_stays_above_horizon_and_fades_there() {
        for i in 0..400 {
            let l = sky_light(i as f32 * 0.05);
            assert!(l.dir.y >= -0.001 && (l.dir.length() - 1.0).abs() < 0.001);
            assert!(l.dir.y > 0.04 || l.strength < 0.05, "ufukta golge soner");
        }
        assert!(sky_light(5.0).strength > 0.99 && sky_light(15.0).strength > 0.5);
    }

    #[test]
    fn sun_is_overhead_at_noon_and_below_at_midnight() {
        assert!(sun_direction(5.0).y > 0.9, "oglen tepede");
        assert!(sun_direction(15.0).y < -0.9, "gece yarisi altta");
        // Safak ve aksam ufka yakin, ters yonlerde
        let (dawn, dusk) = (sun_direction(0.0), sun_direction(10.0));
        assert!(dawn.y.abs() < 0.2 && dusk.y.abs() < 0.2);
        assert!(dawn.x < 0.0 && dusk.x > 0.0);
    }
}
