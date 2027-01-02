//! Cercevedeki gorseller: sirayla degisir, yenisi yandan kayip belirerek
//! gelir. Sol alttaki karelerle istenen gorsele gecilir.
//!
//! Gorseller `assets/launcher/` icindedir ve exe'ye gomulur.

use crate::theme;
use macroquad::prelude::*;

const IMAGES: [&[u8]; 5] = [
    include_bytes!("../../../assets/launcher/1.png"),
    include_bytes!("../../../assets/launcher/2.png"),
    include_bytes!("../../../assets/launcher/3.png"),
    include_bytes!("../../../assets/launcher/4.png"),
    include_bytes!("../../../assets/launcher/5.png"),
];

/// Bir gorsel ekranda bu kadar kalir (sn)
const HOLD: f64 = 7.0;
/// Gecis bu kadar surer (sn)
const MOVE: f64 = 0.9;
/// Yeni gorsel cercevenin bu kadari kadar yandan gelir
const SHIFT: f32 = 0.35;

/// Hangi gorsel gorunuyor ve hangisinin ustune geliyor
#[derive(Clone, Copy, Debug, PartialEq)]
struct Show {
    now: usize,
    before: usize,
    /// 1: sagdan gelir, -1: soldan
    side: f32,
    since: f64,
}

impl Show {
    fn tick(&mut self, time: f64, count: usize) {
        if time - self.since > HOLD {
            self.go((self.now + 1) % count, 1.0, time);
        }
    }

    /// Kareye basildi: gerideki gorsel soldan gelir
    fn jump(&mut self, to: usize, time: f64) {
        if to != self.now {
            self.go(to, if to > self.now { 1.0 } else { -1.0 }, time);
        }
    }

    fn go(&mut self, to: usize, side: f32, time: f64) {
        *self = Show { now: to, before: self.now, side, since: time };
    }

    /// Gecisin neresinde: 0 basi, 1 bitti (yavaslayarak durur)
    fn progress(&self, time: f64) -> f32 {
        let t = ((time - self.since) / MOVE).clamp(0.0, 1.0) as f32;
        1.0 - (1.0 - t).powi(3)
    }
}

/// `shift` kadar yana kaymis gorselin cerceve icinde kalan parcasi: resimdeki
/// yeri ve ekrandaki yeri. Gorsel cerceveyi kaplar, tasan kenari kirpilir.
fn visible_part(image: Vec2, frame: Rect, shift: f32) -> (Rect, Rect) {
    let scale = (frame.w / image.x).max(frame.h / image.y);
    let (w, h) = (frame.w / scale, frame.h / scale);
    let (x, y) = ((image.x - w) / 2.0, (image.y - h) / 2.0);
    let cut = shift.abs().min(frame.w);
    let from = if shift < 0.0 { cut / scale } else { 0.0 };
    (Rect::new(x + from, y, w - cut / scale, h), Rect::new(frame.x + shift.max(0.0), frame.y, frame.w - cut, frame.h))
}

pub struct Slides {
    images: Vec<Texture2D>,
    show: Show,
}

impl Slides {
    pub fn new() -> Slides {
        let images = IMAGES
            .iter()
            .map(|png| {
                let t = Texture2D::from_file_with_format(png, Some(ImageFormat::Png));
                t.set_filter(FilterMode::Linear);
                t
            })
            .collect();
        // Ilk gorsel kaymadan, hazir durur
        Slides { images, show: Show { now: 0, before: 0, side: 1.0, since: get_time() - MOVE } }
    }

    fn draw_image(&self, i: usize, frame: Rect, shift: f32, alpha: f32) {
        let t = &self.images[i];
        let (src, dest) = visible_part(vec2(t.width(), t.height()), frame, shift);
        let params = DrawTextureParams { source: Some(src), dest_size: Some(vec2(dest.w, dest.h)), ..Default::default() };
        draw_texture_ex(t, dest.x, dest.y, Color::new(1.0, 1.0, 1.0, alpha), params);
    }

    /// `k`: arayuz olcegi. Kareler yalnizca `mouse` verilince tiklanir.
    pub fn draw(&mut self, frame: Rect, k: f32, mouse: Option<Vec2>, clicked: bool) {
        let time = get_time();
        self.show.tick(time, self.images.len());
        let p = self.show.progress(time);
        if p < 1.0 {
            self.draw_image(self.show.before, frame, 0.0, 1.0);
        }
        self.draw_image(self.show.now, frame, (1.0 - p) * frame.w * SHIFT * self.show.side, p);

        let (size, step) = ((14.0 * k).round(), (24.0 * k).round());
        for i in 0..self.images.len() {
            let r = Rect::new(frame.x + 18.0 * k + i as f32 * step, frame.y + frame.h - 18.0 * k - size, size, size);
            let pad = (step - size) / 2.0;
            let hit = Rect::new(r.x - pad, r.y - pad, step, step);
            let hover = mouse.is_some_and(|m| hit.contains(m));
            let color = if i == self.show.now {
                theme::GOLD
            } else if hover {
                WHITE
            } else {
                Color::new(1.0, 1.0, 1.0, 0.55)
            };
            draw_rectangle(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, Color::new(0.12, 0.05, 0.07, 0.85));
            draw_rectangle(r.x, r.y, r.w, r.h, color);
            if hover && clicked {
                self.show.jump(i, time);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_follow_each_other_and_squares_jump_to_any_of_them() {
        let mut s = Show { now: 0, before: 0, side: 1.0, since: 0.0 };
        s.tick(HOLD - 0.1, 3);
        assert_eq!(s.now, 0);
        s.tick(HOLD + 0.1, 3);
        assert_eq!((s.now, s.before, s.side), (1, 0, 1.0));
        s.jump(1, 8.0);
        assert_eq!(s.since, HOLD + 0.1, "ayni gorsel bastan baslamaz");
        s.jump(0, 9.0);
        assert_eq!((s.now, s.before, s.side, s.since), (0, 1, -1.0, 9.0));
        s.jump(2, 9.5);
        s.tick(9.6 + HOLD, 3);
        assert_eq!((s.now, s.before), (0, 2), "sondan basa doner");
        assert_eq!((s.progress(s.since), s.progress(s.since + MOVE)), (0.0, 1.0));
    }

    #[test]
    fn images_cover_the_frame_without_leaving_it() {
        let frame = Rect::new(200.0, 10.0, 1000.0, 600.0);
        for image in [vec2(1280.0, 720.0), vec2(800.0, 900.0)] {
            for shift in [0.0, 350.0, -350.0, 120.5] {
                let (src, dest) = visible_part(image, frame, shift);
                assert!(src.x >= -0.01 && src.y >= -0.01 && src.x + src.w <= image.x + 0.01 && src.y + src.h <= image.y + 0.01);
                assert!(dest.x >= frame.x && dest.x + dest.w <= frame.x + frame.w + 0.01 && dest.h == frame.h);
                assert!((src.w / src.h - dest.w / dest.h).abs() < 0.001, "oran bozulmaz");
            }
        }
    }
}
