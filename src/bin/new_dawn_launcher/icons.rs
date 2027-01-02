//! Launcher'in simgeleri: yazi tipiyle ayni dilde, kucuk piksel resimler.

use macroquad::prelude::*;

/// Kafa ve govde
pub const PERSON: &[&str] = &[
    "...#####...",
    "..#######..",
    "..#######..",
    "..#######..",
    "...#####...",
    "...........",
    "..#######..",
    ".#########.",
    "###########",
    "###########",
    "###########",
];

pub const GEAR: &[&str] = &[
    ".....###.....",
    ".##..###..##.",
    ".###########.",
    "..#########..",
    "..###...###..",
    "####.....####",
    "####.....####",
    "####.....####",
    "..###...###..",
    "..#########..",
    ".###########.",
    ".##..###..##.",
    ".....###.....",
];

pub const UP: &[&str] = &["....#....", "...###...", "..##.##..", ".##...##.", "##.....##"];
pub const DOWN: &[&str] = &["##.....##", ".##...##.", "..##.##..", "...###...", "....#...."];
pub const CLOSE: &[&str] = &["##...##", "###.###", ".#####.", "..###..", ".#####.", "###.###", "##...##"];

/// Simgeyi `center` ortali, en cok `size` genisliginde cizer. Pikseller ekran
/// pikseline oturur: kenarlari keskin kalir.
pub fn draw(icon: &[&str], center: Vec2, size: f32, color: Color) {
    let (cols, rows) = (icon[0].len(), icon.len());
    let px = (size / cols.max(rows) as f32).floor().max(1.0);
    let corner = (center - vec2(cols as f32, rows as f32) * px * 0.5).round();
    for (y, row) in icon.iter().enumerate() {
        let mut x = 0;
        for run in row.split_inclusive('.') {
            let n = run.trim_end_matches('.').len();
            if n > 0 {
                draw_rectangle(corner.x + x as f32 * px, corner.y + y as f32 * px, n as f32 * px, px, color);
            }
            x += run.len();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_rows_have_the_same_width() {
        for icon in [super::PERSON, super::GEAR, super::UP, super::DOWN, super::CLOSE] {
            assert!(icon.iter().all(|r| r.len() == icon[0].len() && r.chars().all(|c| c == '#' || c == '.')));
            // Hepsi yatayda simetriktir: biri kayarsa goze batar
            assert!(icon.iter().all(|r| r.chars().rev().eq(r.chars())), "{icon:?}");
        }
    }
}
