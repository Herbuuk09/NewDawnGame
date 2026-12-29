//! Menu ekranlari. Her ekran kendi durumunu tutar ve ana donguye yapilacak
//! isi bir eylem (Action) olarak bildirir.
use crate::ui::TextInput;

pub mod admin;
pub mod main_menu;
pub mod map;
pub mod mob_map;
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

/// `name_char_allowed` yazi kutusu suzgeci olarak
pub fn name_filter(c: char) -> Option<char> {
    name_char_allowed(c).then_some(c)
}

/// Ad kutusu (dunya adi, paket adi, arama): tek satir, ad karakterleri
pub fn name_input(max_chars: usize, text: &str) -> TextInput {
    TextInput::new(max_chars).with_filter(name_filter).with_text(text)
}
