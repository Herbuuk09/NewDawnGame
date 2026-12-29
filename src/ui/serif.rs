//! Tirnakli yazi (acilis hikayesi ve oyun ici gosterge): Windows'un kendi
//! fontu okunur, oyunla dagitilmaz; yoksa oyunun fontuna duser.
use macroquad::prelude::*;
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    Regular,
    Bold,
}

thread_local! {
    static FONTS: [RefCell<Option<Option<Font>>>; 2] = const { [RefCell::new(None), RefCell::new(None)] };
}

pub fn with_font<R>(weight: Weight, f: impl FnOnce(Option<&Font>) -> R) -> R {
    FONTS.with(|fonts| {
        let mut slot = fonts[weight as usize].borrow_mut();
        let font = slot.get_or_insert_with(|| {
            let files = match weight {
                Weight::Regular => ["times.ttf", "georgia.ttf"],
                Weight::Bold => ["timesbd.ttf", "georgiab.ttf"],
            };
            let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
            let system = files.iter().find_map(|n| load_ttf_font_from_bytes(&std::fs::read(dir.join(n)).ok()?).ok());
            let mut font = system.or_else(|| load_ttf_font_from_bytes(crate::theme::UI_FONT_TTF).ok())?;
            font.set_filter(FilterMode::Linear);
            Some(font)
        });
        f(font.as_ref())
    })
}

/// Yazinin genisligi (`px`: ekran pikseli)
pub fn width(s: &str, px: f32, weight: Weight) -> f32 {
    with_font(weight, |font| measure_text(s, font, px as u16, 1.0).width)
}

/// Dikeyde `cy`ye ortali beyaz yazi; arkasinda yumusak golge. `shadow`: 0..1
pub fn draw(s: &str, x: f32, cy: f32, px: f32, weight: Weight, alpha: f32, shadow: f32) {
    with_font(weight, |font| {
        let cap = measure_text("H", font, px as u16, 1.0).offset_y;
        let (x, y) = (x.round(), (cy + cap / 2.0).round());
        let put = |dx: f32, dy: f32, color: Color| {
            draw_text_ex(s, x + dx, y + dy, TextParams { font, font_size: px as u16, color, ..Default::default() });
        };
        // Bulanik golge yerine: yakin halka koyu, uzak halka soluk
        let r = (px / 28.0).max(1.0);
        for (reach, a) in [(2.0, 0.10), (1.0, 0.24)] {
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (0.7, 0.7), (-0.7, 0.7)] {
                put(dx * reach * r, (dy * reach + 0.5) * r, Color::new(0.0, 0.0, 0.0, a * shadow * alpha));
            }
        }
        put(0.0, 0.0, Color::new(1.0, 1.0, 1.0, alpha));
    });
}
