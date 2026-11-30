//! Renk donusumleri (RGB <-> HSV) ve hazir palet.
use super::canvas::Rgba;

/// Hazir renkler: kullanicinin yuz renkleri, griler ve dogal tonlar
pub const PALETTE: [Rgba; 24] = [
    [0, 0, 0, 255],
    [64, 64, 64, 255],
    [128, 128, 128, 255],
    [192, 192, 192, 255],
    [255, 255, 255, 255],
    [255, 128, 128, 255],
    [150, 20, 20, 255],
    [230, 60, 50, 255],
    [245, 140, 40, 255],
    [250, 230, 40, 255],
    [40, 190, 60, 255],
    [30, 110, 40, 255],
    [95, 160, 60, 255],
    [128, 192, 255, 255],
    [60, 120, 220, 255],
    [30, 40, 150, 255],
    [150, 80, 200, 255],
    [240, 140, 200, 255],
    [120, 85, 50, 255],
    [80, 55, 35, 255],
    [200, 160, 100, 255],
    [220, 205, 140, 255],
    [110, 110, 115, 255],
    [40, 40, 45, 255],
];

/// RGB (0..255) -> HSV (h 0..360, s ve v 0..1)
pub fn rgb_to_hsv(c: Rgba) -> (f32, f32, f32) {
    let [r, g, b] = [c[0], c[1], c[2]].map(|v| v as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    (h, s, max)
}

/// HSV -> RGB; `a` alfa
pub fn hsv_to_rgb(h: f32, s: f32, v: f32, a: u8) -> Rgba {
    let h = h.rem_euclid(360.0);
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to(r), to(g), to(b), a]
}

/// "#RRGGBBAA" (alfa tam ise "#RRGGBB")
pub fn hex(c: Rgba) -> String {
    if c[3] == 255 {
        format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2], c[3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        for c in PALETTE {
            let (h, s, v) = rgb_to_hsv(c);
            assert_eq!(hsv_to_rgb(h, s, v, c[3]), c, "{c:?}");
        }
        assert_eq!(rgb_to_hsv([255, 0, 0, 255]), (0.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0, 255), [0, 255, 0, 255]);
        assert_eq!(hsv_to_rgb(240.0, 1.0, 0.5, 7), [0, 0, 128, 7]);
        assert_eq!(hex([255, 0, 16, 255]), "#FF0010");
        assert_eq!(hex([1, 2, 3, 4]), "#01020304");
    }
}
