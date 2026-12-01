//! Sekillerle cizilen kucuk simgeler (arac cubugu, hiyerarsi, gorunum
//! cubugu). Font gerektirmez; her boyda keskin.
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Save,
    Undo,
    Redo,
    Import,
    Folder,
    Code,
    Play,
    Cube,
    Image,
    Window,
    Info,
    Sliders,
    Creature,
    List,
    Camera,
    Tag,
    Grid,
    Hitbox,
    Plus,
    Close,
    Pack,
}

const BLUE: Color = Color::new(0.35, 0.62, 0.92, 1.0);
const GREEN: Color = Color::new(0.36, 0.80, 0.36, 1.0);
const YELLOW: Color = Color::new(0.93, 0.78, 0.36, 1.0);

fn line(a: Vec2, b: Vec2, t: f32, c: Color) {
    draw_line(a.x, a.y, b.x, b.y, t, c);
}

/// `icon`u (x, y)'deki `s` boyundaki kareye cizer. `c`: ana renk (soluk
/// simgeler icin gri verilir); bazi simgeler kendi rengini kullanir.
pub fn draw(icon: Icon, x: f32, y: f32, s: f32, c: Color, enabled: bool) {
    let k = s / 16.0;
    let p = |px: f32, py: f32| vec2(x + px * k, y + py * k);
    let t = (1.3 * k).max(1.0);
    let tint = |col: Color| if enabled { col } else { Color::new(0.45, 0.45, 0.45, 1.0) };
    match icon {
        Icon::Save => {
            let b = tint(BLUE);
            draw_rectangle(x + 2.0 * k, y + 2.0 * k, 12.0 * k, 12.0 * k, b);
            draw_rectangle(x + 4.5 * k, y + 2.0 * k, 7.0 * k, 4.5 * k, tint(Color::new(0.85, 0.88, 0.92, 1.0)));
            draw_rectangle(x + 4.0 * k, y + 9.0 * k, 8.0 * k, 5.0 * k, tint(Color::new(0.18, 0.30, 0.45, 1.0)));
        }
        Icon::Undo | Icon::Redo => {
            let col = tint(BLUE);
            let flip = icon == Icon::Redo;
            let fx = |v: Vec2| if flip { vec2(2.0 * x + s - v.x, v.y) } else { v };
            // Yay ve ok ucu
            let n = 10;
            let (cx, cy, r) = (8.5, 9.0, 4.8);
            let mut prev = fx(p(cx + r * (200f32.to_radians()).cos(), cy + r * (200f32.to_radians()).sin()));
            for i in 1..=n {
                let a = (200.0 + 200.0 * i as f32 / n as f32).to_radians();
                let q = fx(p(cx + r * a.cos(), cy + r * a.sin()));
                line(prev, q, t * 1.2, col);
                prev = q;
            }
            let tip = fx(p(2.5, 7.5));
            draw_triangle(tip, fx(p(6.5, 4.5)), fx(p(6.5, 11.0)), col);
        }
        Icon::Import => {
            let col = tint(GREEN);
            line(p(8.0, 1.5), p(8.0, 9.0), t * 1.4, col);
            draw_triangle(p(4.0, 7.0), p(12.0, 7.0), p(8.0, 11.5), col);
            let g = tint(c);
            line(p(2.0, 10.0), p(2.0, 14.5), t, g);
            line(p(2.0, 14.5), p(14.0, 14.5), t, g);
            line(p(14.0, 14.5), p(14.0, 10.0), t, g);
        }
        Icon::Folder | Icon::Pack => {
            let col = tint(YELLOW);
            draw_rectangle(x + 1.5 * k, y + 3.0 * k, 6.0 * k, 3.0 * k, col);
            draw_rectangle(x + 1.5 * k, y + 5.0 * k, 13.0 * k, 9.0 * k, col);
            draw_rectangle(x + 1.5 * k, y + 7.0 * k, 13.0 * k, 1.0 * k, Color::new(0.0, 0.0, 0.0, 0.18));
            if icon == Icon::Pack {
                draw_rectangle(x + 6.0 * k, y + 9.0 * k, 4.0 * k, 3.0 * k, tint(Color::new(0.55, 0.40, 0.15, 1.0)));
            }
        }
        Icon::Code => {
            let col = tint(Color::new(0.25, 0.60, 0.95, 1.0));
            line(p(6.0, 3.5), p(2.0, 8.0), t * 1.4, col);
            line(p(2.0, 8.0), p(6.0, 12.5), t * 1.4, col);
            line(p(10.0, 3.5), p(14.0, 8.0), t * 1.4, col);
            line(p(14.0, 8.0), p(10.0, 12.5), t * 1.4, col);
        }
        Icon::Play => {
            draw_triangle(p(4.0, 2.5), p(4.0, 13.5), p(13.5, 8.0), tint(GREEN));
        }
        Icon::Cube => {
            let top = tint(Color::new(0.45, 0.75, 0.40, 1.0));
            let left = tint(Color::new(0.55, 0.40, 0.25, 1.0));
            let right = tint(Color::new(0.42, 0.30, 0.18, 1.0));
            let (a, b, cc, d) = (p(8.0, 1.5), p(14.5, 4.8), p(8.0, 8.1), p(1.5, 4.8));
            draw_triangle(a, b, cc, top);
            draw_triangle(a, cc, d, top);
            let (e, f, g) = (p(1.5, 11.5), p(8.0, 14.8), p(14.5, 11.5));
            draw_triangle(d, cc, f, left);
            draw_triangle(d, f, e, left);
            draw_triangle(cc, b, g, right);
            draw_triangle(cc, g, f, right);
        }
        Icon::Image => {
            let g = tint(c);
            draw_rectangle_lines(x + 1.5 * k, y + 2.5 * k, 13.0 * k, 11.0 * k, t, g);
            draw_triangle(p(3.0, 12.0), p(7.0, 6.5), p(10.5, 12.0), tint(GREEN));
            draw_triangle(p(8.0, 12.0), p(10.5, 8.5), p(13.0, 12.0), tint(Color::new(0.25, 0.6, 0.3, 1.0)));
            draw_circle(x + 11.0 * k, y + 5.5 * k, 1.4 * k, tint(YELLOW));
        }
        Icon::Window => {
            let g = tint(c);
            draw_rectangle_lines(x + 1.5 * k, y + 2.5 * k, 13.0 * k, 11.0 * k, t, g);
            draw_rectangle(x + 1.5 * k, y + 2.5 * k, 13.0 * k, 3.0 * k, tint(BLUE));
            draw_rectangle(x + 4.0 * k, y + 8.0 * k, 5.0 * k, 3.0 * k, g);
        }
        Icon::Info => {
            let col = tint(BLUE);
            draw_circle(x + 8.0 * k, y + 8.0 * k, 6.5 * k, col);
            draw_rectangle(x + 7.2 * k, y + 7.0 * k, 1.6 * k, 5.0 * k, WHITE);
            draw_rectangle(x + 7.2 * k, y + 4.0 * k, 1.6 * k, 1.6 * k, WHITE);
        }
        Icon::Sliders => {
            let g = tint(c);
            for (i, kx) in [(0.0, 5.0), (1.0, 10.5), (2.0, 7.0)] {
                let yy = 3.5 + i * 4.5;
                line(p(2.0, yy), p(14.0, yy), t, g);
                draw_rectangle(x + (kx - 1.5) * k, y + (yy - 2.0) * k, 3.0 * k, 4.0 * k, tint(BLUE));
            }
        }
        Icon::Creature => {
            let col = tint(Color::new(0.95, 0.85, 0.70, 1.0));
            // Govde, bas, bacaklar (kucuk hayvan)
            draw_rectangle(x + 3.0 * k, y + 6.0 * k, 9.0 * k, 5.0 * k, col);
            draw_rectangle(x + 10.0 * k, y + 3.0 * k, 4.5 * k, 4.5 * k, col);
            for lx in [3.5, 6.0, 8.5, 10.5] {
                draw_rectangle(x + lx * k, y + 11.0 * k, 1.5 * k, 3.0 * k, col);
            }
            draw_rectangle(x + 12.5 * k, y + 4.2 * k, 1.0 * k, 1.0 * k, Color::new(0.1, 0.1, 0.1, 1.0));
        }
        Icon::List => {
            let g = tint(c);
            for i in 0..4 {
                let yy = 3.0 + i as f32 * 3.4;
                draw_rectangle(x + 2.0 * k, y + (yy - 0.8) * k, 1.8 * k, 1.8 * k, tint(BLUE));
                line(p(5.5, yy), p(14.0, yy), t, g);
            }
        }
        Icon::Camera => {
            let g = tint(c);
            draw_rectangle(x + 1.5 * k, y + 5.0 * k, 10.0 * k, 7.5 * k, g);
            draw_triangle(p(11.5, 8.7), p(15.0, 5.5), p(15.0, 12.0), g);
            draw_circle(x + 5.0 * k, y + 3.6 * k, 1.7 * k, g);
            draw_circle(x + 8.8 * k, y + 3.6 * k, 1.7 * k, g);
        }
        Icon::Tag => {
            let g = tint(c);
            draw_triangle(p(1.5, 8.0), p(5.5, 3.5), p(5.5, 12.5), g);
            draw_rectangle(x + 5.5 * k, y + 3.5 * k, 9.0 * k, 9.0 * k, g);
            draw_circle(x + 5.0 * k, y + 8.0 * k, 1.2 * k, Color::new(0.15, 0.15, 0.15, 1.0));
        }
        Icon::Grid => {
            let g = tint(c);
            for i in 0..4 {
                let v = 2.0 + i as f32 * 4.0;
                line(p(v, 2.0), p(v, 14.0), t * 0.8, g);
                line(p(2.0, v), p(14.0, v), t * 0.8, g);
            }
        }
        Icon::Hitbox => {
            let col = tint(Color::new(0.35, 0.95, 0.45, 1.0));
            draw_rectangle_lines(x + 2.0 * k, y + 4.5 * k, 9.0 * k, 9.5 * k, t, col);
            line(p(2.0, 4.5), p(5.0, 1.8), t, col);
            line(p(11.0, 4.5), p(14.0, 1.8), t, col);
            line(p(5.0, 1.8), p(14.0, 1.8), t, col);
            line(p(14.0, 1.8), p(14.0, 11.3), t, col);
            line(p(11.0, 14.0), p(14.0, 11.3), t, col);
        }
        Icon::Plus => {
            let col = tint(c);
            draw_rectangle(x + 7.0 * k, y + 2.0 * k, 2.2 * k, 12.0 * k, col);
            draw_rectangle(x + 2.0 * k, y + 7.0 * k, 12.0 * k, 2.2 * k, col);
        }
        Icon::Close => {
            let col = tint(c);
            line(p(4.0, 4.0), p(12.0, 12.0), t * 1.2, col);
            line(p(12.0, 4.0), p(4.0, 12.0), t * 1.2, col);
        }
    }
}

/// Acilir / kapanir ok (agac ve bolum basliklari): kapaliyken saga, acikken asagi
pub fn arrow(cx: f32, cy: f32, open: bool, c: Color) {
    if open {
        draw_triangle(vec2(cx - 4.0, cy - 2.0), vec2(cx + 4.0, cy - 2.0), vec2(cx, cy + 3.0), c);
    } else {
        draw_triangle(vec2(cx - 2.0, cy - 4.0), vec2(cx - 2.0, cy + 4.0), vec2(cx + 3.0, cy), c);
    }
}

/// Onay kutusu
pub fn checkbox(x: f32, y: f32, s: f32, on: bool, enabled: bool) {
    draw_rectangle(x, y, s, s, crate::theme::flat::DOCK_LINE);
    draw_rectangle(x + 1.0, y + 1.0, s - 2.0, s - 2.0, crate::theme::flat::DOCK_FIELD);
    if on {
        let c = if enabled { Color::new(0.85, 0.88, 0.92, 1.0) } else { Color::new(0.5, 0.5, 0.5, 1.0) };
        let k = s / 14.0;
        draw_line(x + 3.0 * k, y + 7.5 * k, x + 6.0 * k, y + 10.5 * k, 1.8 * k, c);
        draw_line(x + 6.0 * k, y + 10.5 * k, x + 11.0 * k, y + 3.5 * k, 1.8 * k, c);
    }
}
