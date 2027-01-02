//! New Dawn'a ozgu zaman sistemi: "Safak Saati".
//!
//! - Bir gun 20 saattir; her saat 60 dakika. Gun Safak'ta (00:00) baslar.
//! - 00:00 - 10:00 gunduz, 10:00 - 20:00 gece.
//! - Gercek zamanda bir gun 30 dakika surer: 15 dakika gunduz, 15 dakika gece.
//!   Yani bir oyun saati = 1,5 gercek dakika, bir oyun dakikasi = 1,5 gercek saniye.
//! - Gunler sayilir: "Gun 1", "Gun 2", ...
//!
//! Gunun evreleri:
//!   19-01 Safak, 01-09 Gunduz, 09-11 Alacakaranlik, 11-19 Gece
use macroquad::prelude::*;

/// Bir gundeki saat sayisi
pub const HOURS_PER_DAY: f32 = crate::protocol::CLOCK_HOURS_PER_DAY;
/// Gunduzun bittigi / gecenin basladigi saat
pub const NIGHT_START: f32 = 10.0;
/// Yeni dunyalar sabah baslar
pub const START_HOUR: f32 = MORNING_HOUR;
/// Sabah komutunun ayarladigi saat (gunes tam dogmus)
pub const MORNING_HOUR: f32 = 1.0;
/// Gece komutunun ayarladigi saat (hava tam kararmis)
pub const NIGHT_HOUR: f32 = 11.0;

/// Zamani ilerletir; gun donerse gun sayaci artar
pub fn advance(hour: &mut f32, day: &mut u32, dt: f32) {
    // Gun suresi oyun degerlerinden (varsayilan 30 dk)
    let day_secs = crate::tuning::get().day_minutes.max(1.0) * 60.0;
    *hour += dt * HOURS_PER_DAY / day_secs;
    while *hour >= HOURS_PER_DAY {
        *hour -= HOURS_PER_DAY;
        *day = day.saturating_add(1);
    }
}

pub fn is_day(hour: f32) -> bool {
    hour.rem_euclid(HOURS_PER_DAY) < NIGHT_START
}

/// "07:05"
pub fn clock_text(hour: f32) -> String {
    let per_day = (HOURS_PER_DAY as u32) * 60;
    // Kayan nokta hatasi 06:59.999'u 06:59 gostermesin
    let total = ((hour.rem_euclid(HOURS_PER_DAY) * 60.0 + 0.001) as u32) % per_day;
    format!("{:02}:{:02}", total / 60, total % 60)
}

/// Gunun evresi: 0 safak, 1 gunduz, 2 alacakaranlik, 3 gece
pub fn phase(hour: f32) -> usize {
    let h = hour.rem_euclid(HOURS_PER_DAY);
    if !(1.0..19.0).contains(&h) {
        0
    } else if h < 9.0 {
        1
    } else if h < 11.0 {
        2
    } else {
        3
    }
}

/// Gunun evresinin adi
pub fn phase_name(hour: f32) -> &'static str {
    ["Şafak", "Gündüz", "Alacakaranlık", "Gece"][phase(hour)]
}

/// Gunes isigi: 01-09 tam (1), 11-19 gece (0); safakta ve alacakaranlikta yumusak gecis
pub fn daylight(hour: f32) -> f32 {
    let h = hour.rem_euclid(HOURS_PER_DAY);
    let t = if (1.0..=9.0).contains(&h) {
        1.0
    } else if h > 9.0 && h < 11.0 {
        1.0 - (h - 9.0) / 2.0
    } else if h >= 19.0 {
        (h - 19.0) / 2.0
    } else if h < 1.0 {
        0.5 + h / 2.0
    } else {
        0.0
    };
    t * t * (3.0 - 2.0 * t)
}

/// Gokyuzu rengi: gunduz mavi, gece lacivert, safak ve alacakaranlikta turuncu
pub fn sky_color(hour: f32) -> Color {
    let l = daylight(hour);
    let day = Color::new(0.40, 0.70, 1.0, 1.0);
    let night = Color::new(0.02, 0.03, 0.09, 1.0);
    let glow = 1.0 - (l * 2.0 - 1.0).abs(); // gecislerde 1
    Color::new(
        (night.r + (day.r - night.r) * l + glow * 0.45).min(1.0),
        (night.g + (day.g - night.g) * l + glow * 0.12).min(1.0),
        night.b + (day.b - night.b) * l - glow * 0.15,
        1.0,
    )
}

/// Gokyuzunun `dir` yonundeki rengi (`sun`: Gunes'in yonu). Gunes ufka
/// yakinken onun tarafi turuncu, karsi (Ay) tarafi mavimsi gece; arada
/// mora calan yumusak gecis.
pub fn sky_color_at(hour: f32, dir: Vec3, sun: Vec3) -> Color {
    let smooth = |a: f32, b: f32, v: f32| {
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let up = dir.y.max(0.0);
    let low = (1.0 - up).powi(3);
    // Gunes'in bulundugu yan: 1 tam o taraf, 0 karsi taraf
    let side = vec2(dir.x, dir.z).dot(vec2(sun.x, sun.z).normalize_or_zero()) * 0.5 + 0.5;
    let dusk = 1.0 - smooth(0.08, 0.42, sun.y.abs());
    // Alacakaranlikta Ay tarafi once kararir, Gunes tarafi sonra
    let l = (daylight(hour) + dusk * (side - 0.70) * 0.62).clamp(0.0, 1.0);
    let night = vec3(0.012, 0.020, 0.065).lerp(vec3(0.030, 0.048, 0.125), low);
    let day = vec3(0.27, 0.56, 0.95).lerp(vec3(0.56, 0.79, 1.0), low);
    let mut c = night.lerp(day, l);
    // Ay tarafinda ufka dogru lacivert aydinlik
    c += vec3(0.03, 0.07, 0.17) * dusk * (1.0 - side) * (0.4 + 0.6 * low);
    // Gunes tarafi: ufukta turuncu, yukari ve yanlara dogru pembe / mor
    let warm = dusk * smooth(0.35, 1.0, side);
    c = c.lerp(vec3(0.62, 0.34, 0.50), dusk * smooth(0.2, 0.75, side) * low * 0.55);
    c = c.lerp(vec3(1.0, 0.50, 0.18), warm * (1.0 - up).powi(6) * 0.92);
    Color::new(c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), 1.0)
}

/// Atmosferde tek sacilma: Rayleigh (mavi gok, kizil aksam) + Mie (Gunes'in
/// cevresindeki ak pus). `dir` yonunde gorunen isik (ekran uzayi).
fn scattered(dir: Vec3, sun: Vec3) -> Vec3 {
    const GROUND: f32 = 6_360.0;
    const TOP: f32 = 6_420.0;
    const RAYLEIGH: Vec3 = Vec3::new(5.8e-3, 13.5e-3, 33.1e-3);
    const MIE: f32 = 5.0e-3;
    const STEPS: usize = 14;
    const SUN_STEPS: usize = 6;
    // Kureden cikisa kadar yol; yere carpiyorsa None
    let leave = |p: Vec3, d: Vec3| {
        let b = p.dot(d);
        let ground = b * b - p.length_squared() + GROUND * GROUND;
        if b < 0.0 && ground > 0.0 {
            return None;
        }
        Some(-b + (b * b - p.length_squared() + TOP * TOP).max(0.0).sqrt())
    };
    let air = |p: Vec3| {
        let h = (p.length() - GROUND).max(0.0);
        vec2((-h / 8.0).exp(), (-h / 1.2).exp())
    };
    let eye = vec3(0.0, GROUND + 0.3, 0.0);
    let dir = vec3(dir.x, dir.y.max(0.012), dir.z).normalize();
    let far = leave(eye, dir).unwrap_or(0.0);
    let (mut depth, mut rayleigh, mut mie) = (Vec2::ZERO, Vec3::ZERO, Vec3::ZERO);
    for i in 0..STEPS {
        // Yakinda sik: hava yere yakin yogun
        let edge = |i: usize| far * (i as f32 / STEPS as f32).powi(2);
        let step = edge(i + 1) - edge(i);
        let p = eye + dir * (edge(i) + step * 0.5);
        let here = air(p) * step;
        depth += here;
        let Some(out) = leave(p, sun) else { continue };
        let ds = out / SUN_STEPS as f32;
        let through = (0..SUN_STEPS).fold(Vec2::ZERO, |sum, k| sum + air(p + sun * (ds * (k as f32 + 0.5))) * ds);
        let all = depth + through;
        let left = (-(RAYLEIGH * all.x + Vec3::splat(MIE * 1.1 * all.y))).to_array().map(f32::exp);
        rayleigh += Vec3::from(left) * here.x;
        mie += Vec3::from(left) * here.y;
    }
    let c = dir.dot(sun);
    let phase = 0.0597 * (1.0 + c * c);
    let g = 0.76f32;
    let haze = 0.1194 * (1.0 - g * g) * (1.0 + c * c) / ((2.0 + g * g) * (1.0 + g * g - 2.0 * g * c).powf(1.5));
    let light = (rayleigh * RAYLEIGH * phase + mie * MIE * haze) * 17.0;
    Vec3::from(light.to_array().map(|v| (1.0 - (-v).exp()).max(0.0).powf(1.0 / 2.2)))
}

/// `sky_color_at` + atmosfer sacilmasi: Gunes yukseldikce hesaplanan gok
/// karisir; alacakaranlikta turuncu, gece eski renk kalir
pub fn sky_color_scattered(hour: f32, dir: Vec3, sun: Vec3) -> Color {
    let base = sky_color_at(hour, dir, sun);
    let t = ((sun.y + 0.10) / 0.60).clamp(0.0, 1.0);
    if t == 0.0 {
        return base;
    }
    let c = vec3(base.r, base.g, base.b).lerp(scattered(dir, sun), 0.45 * t * t * (3.0 - 2.0 * t));
    Color::new(c.x, c.y, c.z, 1.0)
}

/// Dunyanin uzerine cizilen gece karartmasi (0 gunduz, ~0.6 gece yarisi)
pub fn darkness(hour: f32) -> f32 {
    (1.0 - daylight(hour)) * 0.6
}

/// Eski kayitlardaki 24 saatlik saati (06:00 = safak) Safak Saati'ne cevirir
pub fn from_24h(hour24: f32) -> f32 {
    ((hour24 - 6.0).rem_euclid(24.0) / 24.0 * HOURS_PER_DAY).rem_euclid(HOURS_PER_DAY)
}

/// Sohbet mesaji bir zaman komutuysa argumanini doner:
/// "/time set morning" ve "./time set night" -> Some("morning") / Some("night")
pub fn time_command(message: &str) -> Option<&str> {
    let m = message.trim();
    let m = m.strip_prefix("./").or_else(|| m.strip_prefix('/'))?;
    let mut parts = m.split_whitespace();
    if !parts.next()?.eq_ignore_ascii_case("time") {
        return None;
    }
    match parts.next() {
        Some(s) if s.eq_ignore_ascii_case("set") => Some(parts.next().unwrap_or("")),
        _ => Some(""),
    }
}

/// "morning" / "night" (Turkce: sabah / gece) ya da "7" / "7:30" (0..19 saat)
pub fn parse_time_arg(arg: &str) -> Option<f32> {
    // Turkce harfli yazimlar da kabul edilir (gündüz, şafak)
    match arg.to_lowercase().as_str() {
        "morning" | "sabah" | "day" | "gunduz" | "gündüz" => return Some(MORNING_HOUR),
        "night" | "gece" => return Some(NIGHT_HOUR),
        "dawn" | "safak" | "şafak" => return Some(0.0),
        _ => {}
    }
    let (h, m) = match arg.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None => (arg.parse::<u32>().ok()?, 0),
    };
    ((h as f32) < HOURS_PER_DAY && m < 60).then(|| h as f32 + m as f32 / 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scattered_sky_is_blue_at_noon_and_red_at_sunset() {
        let sun = |hour: f32| {
            let a = (hour - 5.0) / HOURS_PER_DAY * std::f32::consts::TAU;
            vec3(a.sin(), a.cos(), 0.18).normalize()
        };
        let noon = sky_color_scattered(5.0, Vec3::Z, sun(5.0));
        let top = sky_color_scattered(3.0, Vec3::Y, sun(3.0));
        assert!(top.b > top.r * 1.4 && top.b > 0.5, "{top:?}");
        assert!(noon.b >= noon.r && noon.g > 0.5, "ufuk {noon:?}");
        let low = sky_color_scattered(9.8, vec3(1.0, 0.03, 0.0).normalize(), sun(9.8));
        assert!(low.r > low.b * 1.4, "{low:?}");
        for h in 0..200 {
            for d in [Vec3::Y, Vec3::X, -Vec3::X, -Vec3::Y, vec3(0.3, 0.2, 0.9).normalize()] {
                let c = sky_color_scattered(h as f32 * 0.1, d, sun(h as f32 * 0.1));
                assert!([c.r, c.g, c.b].iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)), "{h} {d}: {c:?}");
            }
        }
        // Gece eski renk kalir
        assert_eq!(sky_color_scattered(15.0, Vec3::Y, sun(15.0)), sky_color_at(15.0, Vec3::Y, sun(15.0)));
    }

    #[test]
    fn dusk_is_orange_at_the_sun_and_blue_at_the_moon() {
        for hour in [9.6, 10.0, 10.4, 19.8, 0.2] {
            let a = (hour - 5.0) / HOURS_PER_DAY * std::f32::consts::TAU;
            let sun = vec3(a.sin(), a.cos(), 0.18).normalize();
            let s = sky_color_at(hour, vec3(sun.x.signum(), 0.02, 0.0).normalize(), sun);
            let m = sky_color_at(hour, vec3(-sun.x.signum(), 0.02, 0.0).normalize(), sun);
            assert!(s.r > s.b * 1.8 && s.r > 0.6, "{hour}: Gunes tarafi {s:?}");
            assert!(m.b > m.r * 1.3 && m.b < 0.65, "{hour}: Ay tarafi {m:?}");
        }
        // Oglen her yer mavi
        let c = sky_color_at(5.0, Vec3::X, vec3(0.0, 1.0, 0.18).normalize());
        assert!(c.b > c.r && c.b > 0.9);
    }

    #[test]
    fn time_commands() {
        assert_eq!(time_command("/time set morning"), Some("morning"));
        assert_eq!(time_command("./time set night"), Some("night"));
        assert_eq!(time_command("/TIME SET Night"), Some("Night"));
        assert_eq!(time_command("/time"), Some(""));
        assert_eq!(time_command("merhaba"), None);
        assert_eq!(time_command("/gamemode god"), None);
        assert_eq!(parse_time_arg("morning"), Some(MORNING_HOUR));
        assert_eq!(parse_time_arg("Night"), Some(NIGHT_HOUR));
        assert_eq!(parse_time_arg("7:30"), Some(7.5));
        assert_eq!(parse_time_arg("20"), None); // gunde 20 saat var: 00..19
        assert_eq!(parse_time_arg(""), None);
        assert!(is_day(MORNING_HOUR) && !is_day(NIGHT_HOUR));
        assert_eq!(phase_name(MORNING_HOUR), "Gündüz");
        assert_eq!(phase_name(NIGHT_HOUR), "Gece");
    }

    #[test]
    fn fifteen_minutes_day_fifteen_night() {
        let (mut h, mut d) = (0.0f32, 1u32);
        // 15 gercek dakika = 10 oyun saati = gunduzun tamami
        advance(&mut h, &mut d, 15.0 * 60.0);
        assert!((h - NIGHT_START).abs() < 0.001 && d == 1);
        assert!(!is_day(h));
        // 15 dakika daha: yeni gun, safak
        advance(&mut h, &mut d, 15.0 * 60.0);
        assert!(h < 0.001 || h > 19.999);
        assert_eq!(d, 2);
        // Bir oyun dakikasi = 1,5 gercek saniye
        let (mut h2, mut d2) = (0.0f32, 1u32);
        advance(&mut h2, &mut d2, 1.5);
        assert_eq!(clock_text(h2), "00:01");
        // Dedicated sunucunun saati ayni hizda
        assert_eq!(crate::tuning::Tuning::default().day_minutes * 60.0, crate::protocol::CLOCK_DAY_SECS);
        assert_eq!(clock_text(19.99), "19:59");
        assert_eq!(daylight(5.0), 1.0);
        assert_eq!(daylight(15.0), 0.0);
        assert!(darkness(15.0) > darkness(5.0));
        // Eski kayit: 24 saatlik 06:00 safak, 18:00 gece baslangici
        assert!(from_24h(6.0).abs() < 0.001);
        assert!((from_24h(18.0) - NIGHT_START).abs() < 0.001);
    }
}
