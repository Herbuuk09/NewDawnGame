//! Esya yuvalari: hizli erisim cubugu ve envanter ekrani ayni cizimi kullanir.
//! Katman katman cizilir (kutular, kupler, esyalar, yazilar): doku yuva basina
//! degil katman basina degisir. macroquad her doku degisiminde ayri bir cizim
//! cagrisi ve hic geri vermedigi bir GPU tamponu acar (bkz. main.rs).
use super::icons::{draw_cube_icons, draw_durability, draw_item_icon, is_cube_icon};
use super::pixel_art::{Pen, Style};
use super::serif::{self, Weight};
use crate::render::BlockAtlas;
use crate::survival::Stack;
use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct SlotView {
    pub x: f32,
    pub y: f32,
    pub stack: Option<Stack>,
    pub style: Style,
    /// Soluk esya (yapilamayan tarif, elindekinin konamayacagi yuva)
    pub dim: bool,
    /// Yuvanin icinde altta yazan tus
    pub key: Option<&'static str>,
}

impl SlotView {
    pub fn new(at: Vec2, stack: Option<Stack>) -> Self {
        SlotView { x: at.x, y: at.y, stack, style: Style::Slot, dim: false, key: None }
    }

    /// (sol, ust, boy): simgenin yeri
    fn icon(&self, size: f32) -> (f32, f32, f32) {
        let n = (size * if self.key.is_some() { 0.53 } else { 0.6 }).round();
        let pad = ((size - n) / 2.0).round();
        (self.x + pad, self.y + if self.key.is_some() { (size * 0.09).round() } else { pad }, n)
    }
}

pub(super) fn draw_slots(pen: Pen, atlas: &BlockAtlas, size: f32, slots: &[SlotView]) {
    for s in slots {
        pen.draw_box(s.style, Rect::new(s.x, s.y, size, size));
    }
    draw_stacks(atlas, size, slots);
}

/// Yuvalarin yalnizca icleri (farenin tuttugu yigin da boyle cizilir)
pub(super) fn draw_stacks(atlas: &BlockAtlas, size: f32, slots: &[SlotView]) {
    let alpha = |s: &SlotView| if s.dim { 0.38 } else { 1.0 };
    let items = || slots.iter().filter_map(|s| Some((s, s.stack?)));
    let cubes = items().filter(|(_, st)| is_cube_icon(st.id)).map(|(s, st)| {
        let (x, y, n) = s.icon(size);
        (st.id, Rect::new(x, y, n, n), alpha(s))
    });
    draw_cube_icons(atlas, cubes);
    for (s, st) in items().filter(|(_, st)| !is_cube_icon(st.id)) {
        let (x, y, n) = s.icon(size);
        draw_item_icon(st.id, x, y, n, alpha(s));
    }
    for (s, st) in items() {
        let (x, y, n) = s.icon(size);
        draw_durability(st, x, y + n + 1.0, n, (size * 0.055).max(2.0).round());
    }
    for s in slots {
        let Some(key) = s.key else { continue };
        let px = (size * 0.28).max(11.0);
        let x = s.x + (size - serif::width(key, px, Weight::Regular)) / 2.0;
        let a = if s.style == Style::SlotSelected { 1.0 } else { 0.87 };
        serif::draw(key, x, s.y + size * 0.765, px, Weight::Regular, Color::new(1.0, 1.0, 1.0, a), 1.0);
    }
    for (s, st) in items().filter(|(_, st)| st.count > 1) {
        let (count, px) = (st.count.to_string(), (size * 0.28).max(12.0));
        let x = s.x + size * 0.91 - serif::width(&count, px, Weight::Bold);
        let y = s.y + size * if s.key.is_some() { 0.21 } else { 0.79 };
        serif::draw(&count, x, y, px, Weight::Bold, Color::new(1.0, 1.0, 1.0, alpha(s)), 1.0);
    }
}
