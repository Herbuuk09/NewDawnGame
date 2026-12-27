//! Gokyuzu ve ayri cizilen dunya parcalari: Gunes ve Ay, mesale ve kapi
//! (ince geometri chunk mesh'ine sigmaz), ekran kenari kararmasi (vinyet).
use super::*;
use crate::character::{block_cube_textures, clear_light_tint, set_light_tint, CubeBatch};
use crate::render::{SceneLight, SkyLight};
use crate::world::light::{block_of, sky_of};
use crate::world::{door_box, torch_flame, torch_matrix, TORCH_STICK};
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
    let sun = sun_direction(hour);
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
            scatter: strength * (0.5 - 0.15 * high),
        }
    } else {
        SkyLight { dir: -sun, strength: strength * 0.7, color: vec3(0.78, 0.88, 1.0), scatter: strength * 0.035 }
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

/// Gunes ve Ay'in piksel deseni (yuvarlak, basamakli kenar): 0 bos, 1 kenar,
/// 2 orta halka, 3 ic
const DISC: [&[u8; 11]; 11] = [
    b"00111111100",
    b"01122222110",
    b"11223332211",
    b"12233333221",
    b"12333333321",
    b"12333333321",
    b"12333333321",
    b"12233333221",
    b"11223332211",
    b"01122222110",
    b"00111111100",
];
/// Ay'in kraterleri (sutun, satir)
const CRATERS: [(usize, usize); 9] = [(3, 3), (4, 3), (3, 4), (7, 4), (7, 6), (6, 7), (7, 7), (4, 8), (2, 6)];

/// Gokyuzunde `dir` yonunde duran yuvarlak cisim. `color`: (deger, sutun,
/// satir) -> renk; ayni renkli yan yana pikseller tek dortgen olur.
fn sky_disc(batch: &mut CubeBatch, camera: Vec3, dir: Vec3, size: f32, color: impl Fn(u8, usize, usize) -> Color) {
    let center = camera + dir * SKY_DISTANCE;
    let right = dir.cross(Vec3::Z).normalize_or_zero() * size;
    let up = right.cross(dir).normalize_or_zero() * size;
    let at = |x: usize, y: usize| center + right * (x as f32 / 11.0 - 0.5) + up * (0.5 - y as f32 / 11.0);
    for (y, row) in DISC.iter().enumerate() {
        let mut x = 0;
        while x < 11 {
            let from = x;
            if row[x] == b'0' {
                x += 1;
                continue;
            }
            let c = color(row[x] - b'0', x, y);
            while x < 11 && row[x] != b'0' && color(row[x] - b'0', x, y) == c {
                x += 1;
            }
            let v = |p: Vec3| macroquad::models::Vertex::new2(p, vec2(0.0, 0.0), c);
            let (a, b, d, e) = (at(from, y + 1), at(x, y + 1), at(x, y), at(from, y));
            batch.tri(None, [v(a), v(b), v(d)]);
            batch.tri(None, [v(a), v(d), v(e)]);
        }
    }
}

/// `dir` yonundeki cismin cevresinde, tam ona ortali yumusak hale.
/// `reach`: yaricap (radyan), `color.a`: merkezdeki guc
fn sky_halo(batch: &mut CubeBatch, camera: Vec3, dir: Vec3, reach: f32, color: Color) {
    const AROUND: usize = 28;
    const RINGS: usize = 9;
    let right = dir.cross(Vec3::Z).normalize_or_zero();
    let up = right.cross(dir).normalize_or_zero();
    let point = |ring: usize, i: usize| {
        let k = ring as f32 / RINGS as f32;
        let (sin, cos) = (k * reach).sin_cos();
        let (y, x) = (i as f32 / AROUND as f32 * TAU).sin_cos();
        let at = camera + (dir * cos + (right * x + up * y) * sin) * SKY_DISTANCE;
        macroquad::models::Vertex::new2(at, vec2(0.0, 0.0), Color { a: color.a * (1.0 - k).powi(3), ..color })
    };
    for ring in 0..RINGS {
        for i in 0..AROUND {
            let (a, b, c, d) = (point(ring, i), point(ring, i + 1), point(ring + 1, i + 1), point(ring + 1, i));
            batch.tri(None, [a, b, c]);
            batch.tri(None, [a, c, d]);
        }
    }
}

/// Gokyuzu kubbesi: her yonun kendi rengi (bkz. daytime::sky_color_at)
fn draw_sky_dome(batch: &mut CubeBatch, camera: Vec3, hour: f32, sun: Vec3) {
    const AROUND: usize = 32;
    // Ufukta sik, tepede seyrek (yuksekligin sinusu)
    const RINGS: [f32; 14] = [-1.0, -0.6, -0.25, -0.08, 0.0, 0.05, 0.1, 0.17, 0.26, 0.38, 0.52, 0.7, 0.88, 1.0];
    let point = |ring: usize, i: usize| {
        let y = RINGS[ring];
        let flat = (1.0 - y * y).max(0.0).sqrt();
        let a = i as f32 / AROUND as f32 * TAU;
        let dir = vec3(a.cos() * flat, y, a.sin() * flat);
        macroquad::models::Vertex::new2(camera + dir * SKY_DISTANCE, vec2(0.0, 0.0), daytime::sky_color_at(hour, dir, sun))
    };
    for ring in 0..RINGS.len() - 1 {
        for i in 0..AROUND {
            let (a, b, c, d) = (point(ring, i), point(ring, i + 1), point(ring + 1, i + 1), point(ring + 1, i));
            batch.tri(None, [a, b, c]);
            batch.tri(None, [a, c, d]);
        }
    }
}

/// Gokyuzu, Gunes ve Ay (arazinin arkasinda kalir: derinlige yazilmadan once cizilir)
pub fn draw_sky_bodies(camera: Vec3, hour: f32) {
    clear_light_tint();
    let sun = sun_direction(hour);
    unsafe {
        get_internal_gl().quad_gl.depth_test(false);
    }
    let mut batch = CubeBatch::new();
    draw_sky_dome(&mut batch, camera, hour, sun);
    batch.flush();
    if sun.y > -0.2 {
        let low = 1.0 - (sun.y / 0.4).clamp(0.0, 1.0);
        let rise = ((sun.y + 0.2) / 0.2).clamp(0.0, 1.0);
        sky_halo(&mut batch, camera, sun, 0.55, Color::new(1.0, 0.95 - 0.27 * low, 0.80 - 0.42 * low, 0.55 * rise));
        sky_disc(&mut batch, camera, sun, SUN_SIZE, |v, _, _| match v {
            1 => Color::from_rgba(255, 207, 71, 255),
            2 => Color::from_rgba(255, 255, 164, 255),
            _ => Color::from_rgba(255, 255, 224, 255),
        });
    }
    let moon = -sun;
    if moon.y > -0.2 {
        // Gece goz karanliga alisir: Ay soluk cizilir ki deseni beyaza patlamasin
        let rise = ((moon.y + 0.2) / 0.2).clamp(0.0, 1.0);
        let dark = 1.0 - daytime::daylight(hour);
        sky_halo(&mut batch, camera, moon, 0.4, Color::new(0.30, 0.38, 0.58, 0.35 * rise * dark));
        let k = 0.36 + 0.58 * daytime::daylight(hour);
        let tone = |r: f32, g: f32, b: f32| Color::new(r / 255.0 * k, g / 255.0 * k, b / 255.0 * k, 1.0);
        sky_disc(&mut batch, camera, moon, MOON_SIZE, |v, x, y| match v {
            1 => tone(140.0, 156.0, 194.0),
            _ if CRATERS.contains(&(x, y)) => tone(162.0, 174.0, 202.0),
            2 => tone(206.0, 214.0, 232.0),
            _ => tone(240.0, 244.0, 252.0),
        });
    }
    batch.flush();
    unsafe {
        get_internal_gl().quad_gl.depth_test(true);
    }
}

/// `p`deki isik (gokyuzu, blok; 0..15): cevredeki sekiz hucrenin yumusak
/// ortalamasi, yurudukce basamak basamak degismez. Opak hucreler sayilmaz.
pub fn smooth_light(world: &World, p: Vec3) -> (f32, f32) {
    let base = p.floor();
    let f = p - base;
    let (mut sky, mut blk, mut total) = (0.0, 0.0, 0.0);
    for i in 0..8 {
        let o = [i & 1, i >> 1 & 1, i >> 2];
        let w = (0..3).fold(1.0, |w, k| w * if o[k] == 1 { f[k] } else { 1.0 - f[k] });
        let c = (base.x as i32 + o[0], base.y as i32 + o[1], base.z as i32 + o[2]);
        if w > 0.0 && crate::world::light::opacity(world.get(c.0, c.1, c.2)).is_some() {
            let l = world.light_at(c.0, c.1, c.2);
            sky += w * sky_of(l) as f32;
            blk += w * block_of(l) as f32;
            total += w;
        }
    }
    if total > 0.01 {
        return (sky / total, blk / total);
    }
    let c = cell_of(p);
    let l = world.light_at(c.0, c.1, c.2);
    (sky_of(l) as f32, block_of(l) as f32)
}

/// Elinde mesale olan oyuncunun cevreye yaydigi isik (bkz. SceneLight::held)
pub fn held_torch(feet: Vec3, eye_height: f32, yaw: f32, time: f32) -> Vec4 {
    let flicker = 1.0 + 0.015 * (time * 9.0).sin() + 0.01 * (time * 23.0).sin();
    let front = vec3(yaw.cos(), 0.0, yaw.sin());
    (feet + vec3(0.0, eye_height * 0.85, 0.0) + front * 0.3).extend(14.0 / 15.0 * flicker)
}

/// Hucrenin isik rengi (dunya cizimleri icin)
pub fn tint_at(world: &World, light: &SceneLight, p: Vec3) -> Color {
    let (sky, blk) = smooth_light(world, p);
    let visible = if light.shadow > 0.0 && sky > 0.0 { light_visible(world, light.sky.dir, p) } else { 0.0 };
    light.shaded(sky, blk.max(light.held_at(p)), visible)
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
                    let facing = world.facing_of(x, y, z);
                    let stick = Mat4::from_translation(p) * torch_matrix(facing);
                    batch.color_cube(&stick, vec3(0.0, TORCH_STICK * 0.5, 0.0), vec3(0.125, TORCH_STICK, 0.125), Color::new(0.45, 0.30, 0.14, 1.0));
                    // Alev kendi isigini verir: boyanmaz
                    clear_light_tint();
                    crate::render::add_flame(&mut flames, &m, p + torch_flame(facing), 0.16);
                } else if is_door(b) {
                    set_light_tint(tint_at(world, light, p));
                    let (center, size) = door_box(b, world.facing_of(x, y, z));
                    let center = p + center;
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
                let to = vec3(x as f32, y as f32 + 0.14, z as f32) - eye;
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
        let at = vec3(cell.0 as f32, cell.1 as f32, cell.2 as f32) + torch_flame(world.facing_of(cell.0, cell.1, cell.2));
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
