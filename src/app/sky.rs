//! Gokyuzu ve ayri cizilen dunya parcalari: Gunes ve Ay, mesale ve kapi
//! (ince geometri chunk mesh'ine sigmaz), ekran kenari kararmasi (vinyet).
use super::*;
use crate::character::{block_cube_textures, clear_light_tint, set_light_tint, CubeBatch};
use crate::render::{SceneLight, SkyLight};
use crate::sight::{sight_id, Seen};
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
            scatter: strength * (0.75 - 0.2 * high),
        }
    } else {
        // Ay, aksamin son aydinligi cekilince baslar: Gunes'in ardindan
        // gok hala parlakken ikinci bir isik ve huzme cikmaz
        let strength = smooth(0.10, 0.36, -sun.y);
        SkyLight { dir: -sun, strength: strength * 0.7, color: vec3(0.66, 0.82, 1.0), scatter: strength * 0.02 }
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

/// Goz bir seyin (yapi, agac, tepe) golgesinde mi, 0..1: huzme yalnizca oradan
/// gorunur, acik alanda isigin onunu kesen bir sey yoktur
pub fn behind_cover(world: &World, dir: Vec3, eye: Vec3) -> f32 {
    let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = side.cross(dir);
    let around = [(0.0, 0.0), (1.2, 0.0), (-1.2, 0.0), (0.0, 1.2), (0.0, -1.2)];
    let lit: f32 = around.iter().map(|&(a, b)| light_visible(world, dir, eye + side * a + up * b)).sum();
    let t = ((1.0 - lit / around.len() as f32 - 0.15) / 0.55).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
fn draw_sky_dome(batch: &mut CubeBatch, camera: Vec3, hour: f32, sun: Vec3, scattering: bool) {
    const AROUND: usize = 32;
    // Ufukta sik, tepede seyrek (yuksekligin sinusu)
    const RINGS: [f32; 14] = [-1.0, -0.6, -0.25, -0.08, 0.0, 0.05, 0.1, 0.17, 0.26, 0.38, 0.52, 0.7, 0.88, 1.0];
    let direction = |ring: usize, i: usize| {
        let y = RINGS[ring];
        let flat = (1.0 - y * y).max(0.0).sqrt();
        let a = i as f32 / AROUND as f32 * TAU;
        vec3(a.cos() * flat, y, a.sin() * flat)
    };
    thread_local! {
        /// Sacilma hesabi agir: saat yarim oyun dakikasi ilerleyince yenilenir
        static COLORS: std::cell::RefCell<(f32, Vec<Color>)> = const { std::cell::RefCell::new((f32::NAN, Vec::new())) };
    }
    let colors = COLORS.with_borrow_mut(|(at, colors)| {
        if !scattering {
            *at = f32::NAN;
            return (0..RINGS.len() * AROUND).map(|n| daytime::sky_color_at(hour, direction(n / AROUND, n % AROUND), sun)).collect();
        }
        if (*at - hour).abs() < 1.0 / 120.0 {
            return colors.clone();
        }
        *at = hour;
        *colors = (0..RINGS.len() * AROUND).map(|n| daytime::sky_color_scattered(hour, direction(n / AROUND, n % AROUND), sun)).collect();
        colors.clone()
    });
    let point = |ring: usize, i: usize| {
        macroquad::models::Vertex::new2(camera + direction(ring, i) * SKY_DISTANCE, vec2(0.0, 0.0), colors[ring * AROUND + i % AROUND])
    };
    for ring in 0..RINGS.len() - 1 {
        for i in 0..AROUND {
            let (a, b, c, d) = (point(ring, i), point(ring, i + 1), point(ring + 1, i + 1), point(ring + 1, i));
            batch.tri(None, [a, b, c]);
            batch.tri(None, [a, c, d]);
        }
    }
}

/// Gokyuzunun uc rengi: uzak puslar, sis ve sudaki yansima bunlardan karisir
pub fn sky_tones(hour: f32, scattering: bool) -> crate::render::SkyTones {
    let sun = sun_direction(hour);
    let at = |dir: Vec3| {
        let dir = dir.normalize();
        let c = if scattering { daytime::sky_color_scattered(hour, dir, sun) } else { daytime::sky_color_at(hour, dir, sun) };
        vec3(c.r, c.g, c.b)
    };
    // Gece de Gunes'in yani: kaynak Ay'a gecince renkler yer degistirmez
    // (degisseydi safakta ve aksam butun pus bir anda baska renge donerdi)
    let side = vec3(sun.x, 0.0, sun.z).normalize_or_zero();
    crate::render::SkyTones { side, sun: at(side + Vec3::Y * 0.06), far: at(-side + Vec3::Y * 0.06), top: at(Vec3::Y) }
}

/// Sisin cikabildigi en yuksek yer: daglarin tepesi
const FOG_TOP: f32 = 66.0;

/// Gunun saatine gore sis: safakta yogun, sonra yakinda neredeyse hic
/// `eye`: kameranin yuksekligi; sis dagda da oyuncunun cevresinde kalir.
/// `ground`: altindaki yer; yukseklerde (kule, ucus) sis yerde kalir
pub fn fog(hour: f32, time: f32, eye: f32, ground: f32) -> crate::render::FogFrame {
    let near = |at: f32, width: f32| {
        let d = (hour - at).rem_euclid(daytime::HOURS_PER_DAY);
        let d = d.min(daytime::HOURS_PER_DAY - d) / width;
        (-d * d).exp()
    };
    let morning = 0.0085 * near(0.4, 1.3);
    // Uzaktaki sis eski egrisinde: yalnizca 40 blok kadar yol kaldigi icin iki kati
    let far = 2.0 * (0.0009 + 0.0075 * near(0.4, 1.4) + 0.003 * near(10.0, 1.2) + 0.0012 * (1.0 - daytime::daylight(hour)));
    let density = 0.00012 + morning;
    crate::render::FogFrame { density, far, base: (eye - 2.0).min(ground + 6.0).clamp(crate::blocks::SEA as f32 + 3.0, FOG_TOP), time: time % 3600.0 }
}

/// Yildiz sayisi
const STARS: u32 = 420;

/// Tekrarlanabilir rastgele sayi (0..1)
fn hash(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE35);
    ((h ^ (h >> 16)) & 0xff_ffff) as f32 / 0x100_0000 as f32
}

/// Yildizin `time` anindaki parlakligi (0..1): her biri kendi hizinda parildar
fn twinkle(star: u32, time: f32) -> f32 {
    let (rate, start) = (1.2 + 3.2 * hash(star * 7 + 3), hash(star * 7 + 4) * TAU);
    let wave = 0.5 + 0.5 * (time * rate + start).sin();
    let spark = 0.5 + 0.5 * (time * rate * 2.7 + start * 1.7).sin();
    0.35 + 0.65 * (wave * 0.7 + spark * 0.3).powf(1.5)
}

/// Gece yildizlari: gokle birlikte (Gunes'in yolu boyunca) doner, parildar;
/// ufka ve aydinliga dogru soner. Parlak olanlar arti bicimli isildar.
fn draw_stars(batch: &mut CubeBatch, camera: Vec3, hour: f32, time: f32) {
    let night = 1.0 - daytime::daylight(hour);
    if night < 0.05 {
        return;
    }
    let (sin, cos) = ((hour - 5.0) / daytime::HOURS_PER_DAY * TAU).sin_cos();
    for i in 0..STARS {
        let (z, a) = (hash(i * 7) * 2.0 - 1.0, hash(i * 7 + 1) * TAU);
        let flat = (1.0 - z * z).sqrt();
        let (x, y) = (a.cos() * flat, a.sin() * flat);
        let dir = vec3(x * cos + y * sin, y * cos - x * sin, z);
        let height = (dir.y / 0.25).clamp(0.0, 1.0);
        if height <= 0.0 {
            continue;
        }
        let big = hash(i * 7 + 2).powi(5);
        let shine = twinkle(i, time);
        let alpha = night * night * height * shine * (0.45 + 0.55 * big);
        let color = match i % 5 {
            0 => Color::new(1.0, 0.86, 0.68, alpha),
            1 | 2 => Color::new(0.72, 0.83, 1.0, alpha),
            _ => Color::new(1.0, 1.0, 1.0, alpha),
        };
        let center = camera + dir * SKY_DISTANCE;
        let right = dir.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(dir);
        let mut quad = |w: f32, h: f32, color: Color| {
            let v = |x: f32, y: f32| macroquad::models::Vertex::new2(center + right * (x * w) + up * (y * h), vec2(0.0, 0.0), color);
            batch.tri(None, [v(-1.0, -1.0), v(1.0, -1.0), v(1.0, 1.0)]);
            batch.tri(None, [v(-1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0)]);
        };
        let size = 0.55 + 0.75 * big;
        quad(size, size, color);
        if big > 0.35 {
            let ray = size * (1.5 + 2.2 * shine);
            let faint = Color { a: alpha * 0.55, ..color };
            quad(ray, size * 0.35, faint);
            quad(size * 0.35, ray, faint);
        }
    }
}

/// Bulut hucresinin eni, kalinligi, tabaninin yuksekligi (blok)
const CLOUD_CELL: f32 = 12.0;
const CLOUD_THICK: f32 = 5.0;
const CLOUD_BASE: f32 = 192.0;
/// Bulutlar bu uzaklikta tamamen biter; ruzgarin hizi (blok / gercek sn)
const CLOUD_REACH: f32 = 600.0;
const CLOUD_WIND: f32 = 0.9;

/// Hucre bu yogunluktan sonra buluttur
const CLOUD_FROM: f32 = 0.57;

/// Bulut deseninin (x, z) hucresi dolu mu
fn cloudy(x: i32, z: i32) -> bool {
    cloud_density(x, z) > CLOUD_FROM
}

/// Bulut hucresinin boyu (0 yok, 1 tam). Bulutlar uzakta saydamlasarak degil
/// kenarlarindan kuculerek biter: saydam yuz derinlige yazildigi icin
/// arkasindaki suyu ve pusu keser, orada koyu bir leke birakirdi.
fn cloud_size(density: f32, distance: f32) -> f32 {
    let far = ((distance / CLOUD_REACH - 0.6) / 0.4).clamp(0.0, 1.0);
    if far == 0.0 {
        return (density > CLOUD_FROM) as u8 as f32;
    }
    ((density - CLOUD_FROM - 0.45 * far) / 0.06 + 1.0 - far).clamp(0.0, 1.0) * (density > CLOUD_FROM) as u8 as f32
}

/// Bulut deseninin yogunlugu (0..1)
fn cloud_density(x: i32, z: i32) -> f32 {
    let corner = |x: i32, z: i32, salt: u32| hash((x as u32).wrapping_mul(374_761_393) ^ (z as u32).wrapping_mul(668_265_263) ^ salt);
    let noise = |size: f32, salt: u32| {
        let (fx, fz) = (x as f32 / size, z as f32 / size);
        let (ix, iz) = (fx.floor(), fz.floor());
        let s = |t: f32| t * t * (3.0 - 2.0 * t);
        let (tx, tz) = (s(fx - ix), s(fz - iz));
        let (ix, iz) = (ix as i32, iz as i32);
        let row = |dz: i32| corner(ix, iz + dz, salt) * (1.0 - tx) + corner(ix + 1, iz + dz, salt) * tx;
        row(0) * (1.0 - tz) + row(1) * tz
    };
    noise(7.0, 11) * 0.62 + noise(2.6, 57) * 0.38
}

/// Bulutun ortasinin yuksekligi: Gunes isini burada kesilir
const CLOUD_MIDDLE: f32 = CLOUD_BASE + CLOUD_THICK * 0.5;
/// Bulut haritasinin kenari (hucre); chunk shader'indaki 128 ile ayni
const CLOUD_MAP: i32 = 128;
/// Bulut golgesi dogrudan isigin bu kadarini keser
const CLOUD_SHADE: f32 = 0.85;

/// Ruzgarin deseni kaydirdigi tam hucre ve kalan blok. Bir oyun saati 120 sn;
/// desen uzun oyunlarda da hassas kalsin diye f64
fn cloud_drift(hours: f64) -> (i32, f32) {
    let drift = hours * 120.0 * CLOUD_WIND as f64;
    let shift = (drift / CLOUD_CELL as f64).floor();
    (shift as i64 as i32, (drift - shift * CLOUD_CELL as f64) as f32)
}

/// `p`den `dir` yonundeki isigin onunde bulut var mi (0..1, kenari yumusak).
/// Ayni formul: chunk shader'inda `cloud_light`
pub fn cloud_cover(p: Vec3, dir: Vec3, hours: f64) -> f32 {
    if p.y >= CLOUD_MIDDLE || dir.y <= 0.0 {
        return 0.0;
    }
    let (shift, slide) = cloud_drift(hours);
    let k = (CLOUD_MIDDLE - p.y) / dir.y.max(0.05);
    let (tx, tz) = ((p.x + dir.x * k - slide) / CLOUD_CELL - 0.5, (p.z + dir.z * k) / CLOUD_CELL - 0.5);
    let soft = |t: f32| {
        let t = ((t - t.floor() - 0.15) / 0.7).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (ix, iz) = (tx.floor() as i32 - shift, tz.floor() as i32);
    let at = |dx: i32, dz: i32| cloudy(ix + dx, iz + dz) as u8 as f32;
    let (fx, fz) = (soft(tx), soft(tz));
    (at(0, 0) * (1.0 - fx) + at(1, 0) * fx) * (1.0 - fz) + (at(0, 1) * (1.0 - fx) + at(1, 1) * fx) * fz
}

/// Bulut deseninin kameranin cevresindeki parcasi: chunk shader'i yere dusen
/// golgeyi buradan okur. Oyuncu ya da ruzgar 8 hucre ilerleyince yenilenir.
#[derive(Default)]
pub struct CloudMap {
    texture: Option<Texture2D>,
    corner: (i32, i32),
}

impl CloudMap {
    pub fn update(&mut self, camera: Vec3, light: &SkyLight, hours: f64) -> crate::render::CloudShade {
        let (shift, slide) = cloud_drift(hours);
        let snap = |v: i32| v.div_euclid(8) * 8 - CLOUD_MAP / 2;
        // Egik isikta golge uzaktaki buluttan gelir: harita Gunes'e dogru kayar
        let toward = light.dir * ((CLOUD_MIDDLE - camera.y).max(0.0) / light.dir.y.max(0.2) * 0.5);
        let camera = camera + vec3(toward.x, 0.0, toward.z);
        let corner = (
            snap(((camera.x - slide) / CLOUD_CELL).floor() as i32 - shift),
            snap((camera.z / CLOUD_CELL).floor() as i32),
        );
        if self.texture.is_none() || self.corner != corner {
            let px: Vec<u8> = (0..CLOUD_MAP * CLOUD_MAP)
                .flat_map(|i| [if cloudy(corner.0 + i % CLOUD_MAP, corner.1 + i / CLOUD_MAP) { 255 } else { 0 }; 4])
                .collect();
            let t = Texture2D::from_rgba8(CLOUD_MAP as u16, CLOUD_MAP as u16, &px);
            t.set_filter(FilterMode::Linear);
            self.texture = Some(t);
            self.corner = corner;
        }
        // Isik ufka yakinken bulutun altindan gelir: golge soner
        let t = ((light.dir.y - 0.12) / 0.25).clamp(0.0, 1.0);
        crate::render::CloudShade {
            texture: self.texture.as_ref().map(|t| t.raw_miniquad_id()),
            start: vec2((corner.0 + shift) as f32 * CLOUD_CELL + slide, corner.1 as f32 * CLOUD_CELL),
            cell: CLOUD_CELL,
            height: CLOUD_MIDDLE,
            strength: CLOUD_SHADE * t * t * (3.0 - 2.0 * t),
            hours,
        }
    }
}

/// Bloklu bulutlar: ruzgarla yavasca kayar, uzakta kuculup biter. Arazinin ve
/// oyuncularin ardindan cizilir (derinlige gore daglarin arkasinda kalir).
/// `hours`: dunyanin basindan beri gecen oyun saati.
pub fn draw_clouds(camera: Vec3, hour: f32, hours: f64) {
    clear_light_tint();
    let (shift, slide) = cloud_drift(hours);
    let sun = sun_direction(hour);
    let day = daytime::daylight(hour);
    let dusk = 1.0 - (sun.y.abs() / 0.4).clamp(0.0, 1.0);
    let base = vec3(0.075, 0.10, 0.165).lerp(vec3(1.0, 1.0, 1.0), day);
    let (low, high) = (CLOUD_BASE, CLOUD_BASE + CLOUD_THICK);
    let vertex = |p: Vec3, shade: f32| {
        let to = vec2(p.x - camera.x, p.z - camera.z);
        // Aksam Gunes'e bakan taraf turuncu, karsisi mor
        let side = to.normalize_or_zero().dot(vec2(sun.x, sun.z).normalize_or_zero()) * 0.5 + 0.5;
        let c = base.lerp(vec3(0.42, 0.36, 0.52).lerp(vec3(1.0, 0.62, 0.40), side), dusk * 0.75) * shade;
        // Gunes bulutun arkasindan ancak belli belirsiz secilir
        macroquad::models::Vertex::new2(p, vec2(0.0, 0.0), Color::new(c.x, c.y, c.z, 0.965))
    };
    let reach = (CLOUD_REACH / CLOUD_CELL).ceil() as i32;
    let (cx, cz) = (((camera.x - slide) / CLOUD_CELL).floor() as i32, (camera.z / CLOUD_CELL).floor() as i32);
    let size_at = |x: i32, z: i32| {
        let middle = vec2((x as f32 + 0.5) * CLOUD_CELL + slide - camera.x, (z as f32 + 0.5) * CLOUD_CELL - camera.z);
        cloud_size(cloud_density(x - shift, z), middle.length())
    };
    let mut cells: Vec<(i32, i32, f32)> = (-reach..=reach)
        .flat_map(|dz| (-reach..=reach).map(move |dx| (dx, dz)))
        .filter(|&(dx, dz)| dx * dx + dz * dz <= reach * reach)
        .map(|(dx, dz)| (dx, dz, size_at(cx + dx, cz + dz)))
        .filter(|c| c.2 > 0.0)
        .collect();
    // Yakindan uzaga: saydam yuzler ust uste binmesin
    cells.sort_by_key(|&(dx, dz, _)| dx * dx + dz * dz);
    let mut batch = CubeBatch::new();
    for (dx, dz, size) in cells {
        let (x, z) = (cx + dx, cz + dz);
        let gap = CLOUD_CELL * (1.0 - size) * 0.5;
        let (x0, z0) = (x as f32 * CLOUD_CELL + slide + gap, z as f32 * CLOUD_CELL + gap);
        let (x1, z1) = (x0 + CLOUD_CELL * size, z0 + CLOUD_CELL * size);
        let thin = CLOUD_THICK * (1.0 - size) * 0.5;
        let (low, high) = (low + thin, high - thin);
        let mut quad = |p: [Vec3; 4], shade: f32| {
            let v = p.map(|p| vertex(p, shade));
            batch.tri(None, [v[0], v[1], v[2]]);
            batch.tri(None, [v[0], v[2], v[3]]);
        };
        // Yalnizca kameraya bakan dis yuzler
        if camera.y > high {
            quad([vec3(x0, high, z0), vec3(x1, high, z0), vec3(x1, high, z1), vec3(x0, high, z1)], 1.0);
        } else if camera.y < low {
            quad([vec3(x0, low, z0), vec3(x1, low, z0), vec3(x1, low, z1), vec3(x0, low, z1)], 0.84);
        }
        let open = |ox: i32, oz: i32| size < 1.0 || size_at(x + ox, z + oz) < 1.0;
        for (px, seen) in [(x0, camera.x < x0 && open(-1, 0)), (x1, camera.x > x1 && open(1, 0))] {
            if seen {
                quad([vec3(px, low, z0), vec3(px, low, z1), vec3(px, high, z1), vec3(px, high, z0)], 0.93);
            }
        }
        for (pz, seen) in [(z0, camera.z < z0 && open(0, -1)), (z1, camera.z > z1 && open(0, 1))] {
            if seen {
                quad([vec3(x0, low, pz), vec3(x1, low, pz), vec3(x1, high, pz), vec3(x0, high, pz)], 0.89);
            }
        }
    }
    batch.flush();
}

/// Gokyuzu, Gunes ve Ay (arazinin arkasinda kalir: derinlige yazilmadan once cizilir)
pub fn draw_sky_bodies(camera: Vec3, hour: f32, time: f32, scattering: bool) {
    clear_light_tint();
    let sun = sun_direction(hour);
    unsafe {
        get_internal_gl().quad_gl.depth_test(false);
    }
    let mut batch = CubeBatch::new();
    draw_sky_dome(&mut batch, camera, hour, sun, scattering);
    batch.flush();
    draw_stars(&mut batch, camera, hour, time);
    batch.flush();
    if sun.y > -0.2 {
        let low = 1.0 - (sun.y / 0.4).clamp(0.0, 1.0);
        let rise = ((sun.y + 0.2) / 0.2).clamp(0.0, 1.0);
        // Diskin kendisi ufkun altinda soner: uzaktaki arazinin bosluklarindan
        // kizil bir isik gibi parlayip sonmesin
        let disc = ((sun.y + 0.10) / 0.08).clamp(0.0, 1.0);
        sky_halo(&mut batch, camera, sun, 0.55, Color::new(1.0, 0.95 - 0.27 * low, 0.80 - 0.42 * low, 0.55 * rise));
        batch.flush();
        // Gunes gozu alir: HDR'da bembeyaz parlar, cevresine tasar; ufukta
        // yumusar ve turuncuya doner
        let k = (1.0 - 0.45 * low) * disc;
        let glow = |a: f32| Color::new(1.0, 0.93 - 0.30 * low, 0.78 - 0.50 * low, a * k);
        sky_halo(&mut batch, camera, sun, 0.50, glow(0.26));
        sky_halo(&mut batch, camera, sun, 0.20, glow(0.85));
        sky_disc(&mut batch, camera, sun, SUN_SIZE, |v, _, _| match v {
            1 => Color::new(1.0, 0.81 - 0.20 * low, 0.28 - 0.10 * low, k),
            2 => Color::new(1.0, 1.0 - 0.22 * low, 0.64 - 0.30 * low, k),
            _ => Color::new(1.0, 1.0 - 0.12 * low, 0.88 - 0.40 * low, k),
        });
        crate::render::flush_glare(&mut batch);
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
    let open = |c: Cell| {
        let see_through = crate::world::light::opacity(world.get(c.0, c.1, c.2)).is_some();
        see_through.then(|| world.light_at(c.0, c.1, c.2))
    };
    blend_light(p, open).unwrap_or_else(|| {
        let c = cell_of(p);
        let l = world.light_at(c.0, c.1, c.2);
        (sky_of(l) as f32, block_of(l) as f32)
    })
}

/// `open`: hucrenin isigi, opaksa None. Yalnizca `p`den acik hucrelerle
/// ulasilanlar sayilir: kosenin caprazindaki dis hava iceriyi aydinlatmaz.
fn blend_light(p: Vec3, open: impl Fn(Cell) -> Option<u8>) -> Option<(f32, f32)> {
    let base = p.floor();
    let f = p - base;
    let bit = |i: usize, k: usize| i >> k & 1;
    let weight = |i: usize| (0..3).fold(1.0, |w, k| w * if bit(i, k) == 1 { f[k] } else { 1.0 - f[k] });
    let light: [Option<u8>; 8] =
        std::array::from_fn(|i| open((base.x as i32 + bit(i, 0) as i32, base.y as i32 + bit(i, 1) as i32, base.z as i32 + bit(i, 2) as i32)));
    // Noktanin kendi hucresi; o doluysa en yakin acik hucre
    let start = (0..8).filter(|&i| light[i].is_some()).max_by(|&a, &b| weight(a).total_cmp(&weight(b)))?;
    let mut reached = [false; 8];
    let mut queue = vec![start];
    while let Some(i) = queue.pop() {
        if !std::mem::replace(&mut reached[i], true) {
            queue.extend((0..3).map(|k| i ^ 1 << k).filter(|&n| light[n].is_some()));
        }
    }
    let (mut sky, mut blk, mut total) = (0.0, 0.0, 0.0);
    for i in (0..8).filter(|&i| reached[i]) {
        let (l, w) = (light[i]?, weight(i));
        sky += w * sky_of(l) as f32;
        blk += w * block_of(l) as f32;
        total += w;
    }
    (total > 0.01).then(|| (sky / total, blk / total))
}

/// Elinde mesale olan oyuncunun cevreye yaydigi isik (bkz. SceneLight::held)
pub fn held_torch(feet: Vec3, eye_height: f32, yaw: f32, time: f32) -> Vec4 {
    let flicker = 1.0 + 0.015 * (time * 9.0).sin() + 0.01 * (time * 23.0).sin();
    let front = vec3(yaw.cos(), 0.0, yaw.sin());
    (feet + vec3(0.0, eye_height * 0.85, 0.0) + front * 0.3).extend(14.0 / 15.0 * flicker)
}

/// Hucrenin isik rengi (dunya cizimleri icin)
pub fn tint_at(world: &World, light: &SceneLight, p: Vec3) -> Color {
    let (mut sky, blk) = smooth_light(world, p);
    // Suyun dibi gibi (render.rs cell_light): suda isik yavas azalir, dalan govde kararmaz
    if world.water_surface(p).is_some() {
        sky = 15.0 * (sky / 15.0).powf(0.45);
    }
    let visible = if light.shadow > 0.0 && sky > 0.0 {
        light_visible(world, light.sky.dir, p) * (1.0 - light.clouds.strength * cloud_cover(p, light.sky.dir, light.clouds.hours))
    } else {
        0.0
    };
    light.shaded(sky, blk.max(light.held_at(p)), visible)
}

/// Uzaktaki alevin boyu ve parlakligi. Alev bir ekran pikselinden kuculurse
/// piksele bir denk gelir bir gelmez, bloom da bunu kizil bir isik gibi yanip
/// sondururdu: boyu en az iki piksel kalir, parlakligi uzakta bloom'a yetmez.
fn far_flame(distance: f32) -> (f32, f32) {
    let smooth = |a: f32, b: f32| {
        let t = ((distance - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Cizim SPECIAL_CHUNKS'ta biter: oraya varmadan kuculerek kaybolur
    let end = SPECIAL_CHUNKS as f32 * 16.0;
    ((distance * 0.0028).max(0.16) * (1.0 - smooth(end - 20.0, end - 4.0)), 1.0 - 0.75 * smooth(24.0, 56.0))
}

/// Mesaleler ve kapilar (kameraya yakin chunk'lardaki)
pub(crate) fn draw_special_blocks(world: &World, textures: &HashMap<(u8, u8), Texture2D>, camera: Vec3, light: &SceneLight, seen: Seen) {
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
                let id = sight_id(0, (x as u64) << 40 ^ (z as u64 & 0xFF_FFFF) << 16 ^ y as u64);
                if !seen(id, p - vec3(0.6, 0.5, 0.6), p + 0.6) {
                    continue;
                }
                if b == TORCH {
                    set_light_tint(tint_at(world, light, p));
                    let facing = world.facing_of(x, y, z);
                    let stick = Mat4::from_translation(p) * torch_matrix(facing);
                    batch.color_cube(&stick, vec3(0.0, TORCH_STICK * 0.5, 0.0), vec3(0.125, TORCH_STICK, 0.125), Color::new(0.45, 0.30, 0.14, 1.0));
                    // Alev kendi isigini verir: boyanmaz
                    clear_light_tint();
                    let at = p + torch_flame(facing);
                    let (size, shine) = far_flame(at.distance(camera));
                    crate::render::add_flame(&mut flames, &m, at, size, shine);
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

    /// Gun donerken (20:00 -> 00:00) ve kaynak degisirken hicbir renk sicramaz
    #[test]
    fn light_and_sky_tones_never_jump() {
        let at = |h: f32| {
            let h = h.rem_euclid(daytime::HOURS_PER_DAY);
            let (l, t, f) = (sky_light(h), sky_tones(h, true), fog(h, 0.0, 30.0, 28.0));
            (l.color * l.strength, t, l.scatter, f.density + f.far)
        };
        let mut old = at(0.0);
        for i in 1..=4000 {
            let new = at(i as f32 * 0.005);
            let far = |a: Vec3, b: Vec3| (a - b).abs().max_element();
            // Ogle ve gece yarisi Gunes'in yani hizla doner ama iki yan zaten ayni renktir
            assert!(far(old.0, new.0) < 0.03 && far(old.1.sun, new.1.sun) < 0.04, "{i}");
            assert!(far(old.1.far, new.1.far) < 0.04 && far(old.1.top, new.1.top) < 0.04, "{i}");
            assert!((old.2 - new.2).abs() < 0.03 && (old.3 - new.3).abs() < 0.001, "{i}");
            old = new;
        }
        // Gunes batar batmaz Ay huzme vermez
        assert!(sky_light(10.3).strength < 0.02 && sky_light(19.7).strength < 0.02);
    }

    #[test]
    fn distant_flames_stay_wide_and_dim() {
        assert_eq!(far_flame(5.0), (0.16, 1.0));
        let (size, shine) = far_flame(70.0);
        assert!(size / 70.0 > 0.0027 && shine < 0.3);
        assert_eq!(far_flame(95.0).0, 0.0);
    }

    #[test]
    fn stars_twinkle_and_clouds_cover_part_of_the_sky() {
        for star in 0..STARS {
            let v: Vec<f32> = (0..200).map(|i| twinkle(star, i as f32 * 0.05)).collect();
            let (lo, hi) = v.iter().fold((9.0f32, 0.0f32), |(a, b), &x| (a.min(x), b.max(x)));
            assert!(lo > 0.3 && hi <= 1.0 && hi - lo > 0.3, "{star}: {lo}..{hi}");
        }
        let n = (-60..60).flat_map(|x| (-60..60).map(move |z| (x, z))).filter(|&(x, z)| cloudy(x, z)).count();
        let share = n as f32 / 14400.0;
        assert!((0.12..0.45).contains(&share), "bulut orani {share}");
        // Golge: bulutun tam altinda var, ustunde yok; ruzgarla birlikte kayar
        let hours = 3.7;
        let (shift, slide) = cloud_drift(hours);
        for (x, z) in (-20..20).flat_map(|x| (-20..20).map(move |z| (x, z))) {
            let mid = vec3((x as f32 + 0.5) * CLOUD_CELL + slide, 60.0, (z as f32 + 0.5) * CLOUD_CELL);
            assert_eq!(cloud_cover(mid, Vec3::Y, hours), cloudy(x - shift, z) as u8 as f32);
            assert_eq!(cloud_cover(mid.with_y(CLOUD_MIDDLE + 10.0), Vec3::Y, hours), 0.0);
            // Egik isikta golge, bulutun altindan isigin tersine kayar
            let dir = vec3(0.6, 0.8, 0.0);
            let under = mid.with_y(CLOUD_MIDDLE) - dir * 50.0;
            assert!((cloud_cover(under, dir, hours) - cloud_cover(mid, Vec3::Y, hours)).abs() < 0.01);
        }
    }

    #[test]
    fn corner_does_not_leak_outside_light() {
        // Kosesi bos oda: duvarlar x = 1 ve z = 1'de, (1, _, 1) disarinin havasi
        let room = |c: Cell| match (c.0 >= 1, c.2 >= 1) {
            (false, false) => Some(crate::world::light::pack(0, 0)),
            (true, true) => Some(crate::world::light::pack(15, 0)),
            _ => None,
        };
        assert_eq!(super::blend_light(vec3(0.3, 5.2, 0.3), room), Some((0.0, 0.0)));
        // Duvar yoksa isik eskisi gibi yumusak gecer
        let field = |c: Cell| Some(crate::world::light::pack(if c.0 >= 1 { 10 } else { 0 }, 0));
        let (sky, _) = super::blend_light(vec3(0.3, 5.2, 0.3), field).unwrap();
        assert!((sky - 3.0).abs() < 0.01, "{sky}");
    }

    #[test]
    fn near_fog_is_a_morning_thing() {
        let fog = |hour: f32| super::fog(hour, 0.0, 30.0, 28.0);
        assert!(fog(0.4).density > 0.007);
        for hour in [4.0, 5.0, 8.0, 10.0, 15.0] {
            assert!(fog(hour).density < 0.0002, "{hour}: {}", fog(hour).density);
            assert!(fog(hour).far > 0.0015, "uzakta hep var");
        }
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
