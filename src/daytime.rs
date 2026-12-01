//! New Dawn'a ozgu zaman sistemi: "Safak Saati".
//!
//! - Bir gun 20 saattir; her saat 60 dakika. Gun Safak'ta (00:00) baslar.
//! - 00:00 - 10:00 gunduz, 10:00 - 20:00 gece.
//! - Gercek zamanda bir gun 60 dakika surer: 30 dakika gunduz, 30 dakika gece.
//!   Yani bir oyun saati = 3 gercek dakika, bir oyun dakikasi = 3 gercek saniye.
//! - Gunler sayilir: "Gun 1", "Gun 2", ...
//!
//! Gunun evreleri:
//!   19-01 Safak, 01-09 Gunduz, 09-11 Alacakaranlik, 11-19 Gece
use macroquad::prelude::*;

/// Bir gundeki saat sayisi
pub const HOURS_PER_DAY: f32 = crate::protocol::CLOCK_HOURS_PER_DAY;
/// Gunduzun bittigi / gecenin basladigi saat
pub const NIGHT_START: f32 = 10.0;
/// Gercek saniye basina oyun saati (20 saat / 3600 sn)
#[allow(dead_code)] // varsayilan deger; oyunda tuning.rs kullanilir
pub const HOURS_PER_SECOND: f32 = HOURS_PER_DAY / 3600.0;
/// Yeni dunyalar sabah baslar
pub const START_HOUR: f32 = MORNING_HOUR;
/// Sabah komutunun ayarladigi saat (gunes tam dogmus)
pub const MORNING_HOUR: f32 = 1.0;
/// Gece komutunun ayarladigi saat (hava tam kararmis)
pub const NIGHT_HOUR: f32 = 11.0;

/// Zamani ilerletir; gun donerse gun sayaci artar
pub fn advance(hour: &mut f32, day: &mut u32, dt: f32) {
    // Gun suresi oyun degerlerinden (varsayilan 60 dk = HOURS_PER_SECOND)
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

/// Gunun evresinin adi
pub fn phase_name(hour: f32) -> &'static str {
    let h = hour.rem_euclid(HOURS_PER_DAY);
    if !(1.0..19.0).contains(&h) {
        "Şafak"
    } else if h < 9.0 {
        "Gündüz"
    } else if h < 11.0 {
        "Alacakaranlık"
    } else {
        "Gece"
    }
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
    fn thirty_minutes_day_thirty_night() {
        let (mut h, mut d) = (0.0f32, 1u32);
        // 30 gercek dakika = 10 oyun saati = gunduzun tamami
        advance(&mut h, &mut d, 30.0 * 60.0);
        assert!((h - NIGHT_START).abs() < 0.001 && d == 1);
        assert!(!is_day(h));
        // 30 dakika daha: yeni gun, safak
        advance(&mut h, &mut d, 30.0 * 60.0);
        assert!(h < 0.001 || h > 19.999);
        assert_eq!(d, 2);
        // Bir oyun dakikasi = 3 gercek saniye
        let (mut h2, mut d2) = (0.0f32, 1u32);
        advance(&mut h2, &mut d2, 3.0);
        assert_eq!(clock_text(h2), "00:01");
        assert_eq!(clock_text(19.99), "19:59");
        assert_eq!(daylight(5.0), 1.0);
        assert_eq!(daylight(15.0), 0.0);
        assert!(darkness(15.0) > darkness(5.0));
        // Eski kayit: 24 saatlik 06:00 safak, 18:00 gece baslangici
        assert!(from_24h(6.0).abs() < 0.001);
        assert!((from_24h(18.0) - NIGHT_START).abs() < 0.001);
    }
}
