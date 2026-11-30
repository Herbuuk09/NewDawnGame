//! Arayuz: genel parcalar (widgets), oyun ici gosterge (hud), envanter ekrani
//! (inventory) ve ortak simgeler (icons).
mod hud;
mod icons;
mod inventory;
#[cfg(test)]
mod skin_gen;
mod widgets;

pub use hud::*;
pub use icons::{clear_mod_icons, draw_speaking_icon};
pub use inventory::*;
pub use widgets::*;
