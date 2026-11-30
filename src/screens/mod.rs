//! Menu ekranlari. Her ekran kendi durumunu tutar ve ana donguye yapilacak
//! isi bir eylem (Action) olarak bildirir.
use macroquad::prelude::*;

pub mod main_menu;
pub mod map;
pub mod mods;
pub mod multiplayer;
pub mod pause;
pub mod settings;
pub mod world_create;
pub mod world_select;

/// Eski yol (`screens::worlds::X`) calismaya devam etsin diye
pub mod worlds {
    pub use super::world_create::{WorldCreateAction, WorldCreateScreen};
    pub use super::world_select::{WorldList, WorldSelectAction, WorldSelectScreen};
}

/// Ad kutularina (dunya adi vb.) yazilabilen karakter: harf / rakam (Turkce
/// harfler dahil, font cizebiliyorsa) ve birkac isaret.
pub fn name_char_allowed(c: char) -> bool {
    (c.is_alphanumeric() && crate::theme::has_glyph(c)) || "-_ .!'()".contains(c)
}

/// Yazi kutusu duzenleme: izinli karakterleri ekler, Backspace basili
/// tutulunca tekrar tekrar siler.
pub fn edit_text(text: &mut String, typed: &[char], max_len: usize, repeat: &mut f32, dt: f32) {
    for c in typed {
        if name_char_allowed(*c) && text.chars().count() < max_len {
            text.push(*c);
        }
    }
    if is_key_pressed(KeyCode::Backspace) {
        text.pop();
        *repeat = 0.4;
    } else if is_key_down(KeyCode::Backspace) {
        *repeat -= dt;
        if *repeat <= 0.0 {
            text.pop();
            *repeat = 0.05;
        }
    }
}
