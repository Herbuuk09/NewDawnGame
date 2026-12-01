//! Ust menu cubugu (Dosya, Duzen, Gorunum, Araclar, Yardim) ve acilir
//! listeleri. Secilen komut Engine'e doner.
use super::kit::{self, Input, Out};
use super::Cmd;
use crate::theme::{self, flat};
use macroquad::prelude::*;

/// Menu satiri; `cmd` None ise ayirici
pub struct Item {
    pub label: &'static str,
    pub shortcut: &'static str,
    pub cmd: Option<Cmd>,
    pub enabled: bool,
    /// Ac / kapa satiri (isaretli mi)
    pub checked: Option<bool>,
    pub tip: &'static str,
}

impl Item {
    pub fn new(label: &'static str, shortcut: &'static str, cmd: Cmd, enabled: bool, tip: &'static str) -> Item {
        Item { label, shortcut, cmd: Some(cmd), enabled, checked: None, tip }
    }

    pub fn check(label: &'static str, cmd: Cmd, on: bool, tip: &'static str) -> Item {
        Item { label, shortcut: "", cmd: Some(cmd), enabled: true, checked: Some(on), tip }
    }

    pub fn sep() -> Item {
        Item { label: "", shortcut: "", cmd: None, enabled: false, checked: None, tip: "" }
    }
}

pub struct Menu {
    pub title: &'static str,
    pub items: Vec<Item>,
}

const ITEM_H: f32 = 22.0;
const SEP_H: f32 = 7.0;

/// Basliklarin x konumlari ve genislikleri
fn title_spots(r: Rect, menus: &[Menu]) -> Vec<Rect> {
    let mut x = r.x + 4.0;
    menus
        .iter()
        .map(|m| {
            let w = theme::text_width(m.title, kit::FS) + 18.0;
            let t = Rect::new(x, r.y + 1.0, w, r.h - 2.0);
            x += w;
            t
        })
        .collect()
}

fn dropdown_rect(title: Rect, menu: &Menu) -> Rect {
    let lw = menu.items.iter().map(|i| theme::text_width(i.label, kit::FS)).fold(0.0f32, f32::max);
    let sw = menu.items.iter().map(|i| theme::text_width(i.shortcut, kit::FS_SMALL)).fold(0.0f32, f32::max);
    let w = (lw + sw + 70.0).max(190.0);
    let h: f32 = menu.items.iter().map(|i| if i.cmd.is_some() { ITEM_H } else { SEP_H }).sum::<f32>() + 6.0;
    Rect::new(title.x, title.y + title.h + 1.0, w, h)
}

pub struct MenuBar {
    pub open: Option<usize>,
}

impl MenuBar {
    pub fn new() -> Self {
        MenuBar { open: None }
    }

    /// Menu cubugu (basliklar). Acilir liste `draw_dropdown` ile en son cizilir.
    pub fn draw_bar(&mut self, r: Rect, menus: &[Menu], right_text: &str, input: &Input) {
        draw_rectangle(r.x, r.y, r.w, r.h, flat::DOCK_BG);
        let spots = title_spots(r, menus);
        theme::begin_text_batch();
        for (i, (m, t)) in menus.iter().zip(&spots).enumerate() {
            let over = input.over(*t);
            if self.open == Some(i) {
                draw_rectangle(t.x, t.y, t.w, t.h + 2.0, flat::DOCK_PANEL);
                draw_rectangle_lines(t.x, t.y, t.w, t.h + 2.0, 1.0, flat::DOCK_LINE);
            } else if over {
                draw_rectangle(t.x, t.y, t.w, t.h, flat::DOCK_HOVER);
            }
            kit::text_mid(m.title, t.x + 9.0, t.y + t.h / 2.0, kit::FS, flat::TEXT_BRIGHT);
            if over && input.clicked {
                self.open = if self.open == Some(i) { None } else { Some(i) };
            } else if over && self.open.is_some() {
                self.open = Some(i);
            }
        }
        let rw = theme::text_width(right_text, kit::FS_SMALL);
        let last = spots.last().map_or(r.x, |t| t.x + t.w);
        if r.x + r.w - rw - 12.0 > last + 20.0 {
            kit::text_mid(right_text, r.x + r.w - rw - 12.0, r.y + r.h / 2.0, kit::FS_SMALL, flat::TEXT_MUTED);
        }
        theme::end_text_batch();
    }

    /// Acik menunun listesi; secilen komut
    pub fn draw_dropdown(&mut self, r: Rect, menus: &[Menu], input: &Input, out: &mut Out) -> Option<Cmd> {
        let spots = title_spots(r, menus);
        let over_any = spots.iter().any(|t| input.over(*t));
        let mut cmd = None;
        let Some(open) = self.open.filter(|&i| i < menus.len()) else {
            return None;
        };
        let menu = &menus[open];
        let dr = dropdown_rect(spots[open], menu);
        draw_rectangle(dr.x + 3.0, dr.y + 3.0, dr.w, dr.h, Color::new(0.0, 0.0, 0.0, 0.35));
        draw_rectangle(dr.x, dr.y, dr.w, dr.h, flat::DOCK_LINE);
        draw_rectangle(dr.x + 1.0, dr.y + 1.0, dr.w - 2.0, dr.h - 2.0, flat::DOCK_PANEL);
        theme::begin_text_batch();
        let mut y = dr.y + 3.0;
        for item in &menu.items {
            let Some(c) = item.cmd else {
                draw_rectangle(dr.x + 8.0, y + SEP_H / 2.0, dr.w - 16.0, 1.0, flat::DOCK_LINE);
                y += SEP_H;
                continue;
            };
            let ir = Rect::new(dr.x + 2.0, y, dr.w - 4.0, ITEM_H);
            let over = input.over(ir);
            if over && item.enabled {
                draw_rectangle(ir.x, ir.y, ir.w, ir.h, flat::DOCK_SELECT);
            }
            let tc = if item.enabled { flat::TEXT_BRIGHT } else { Color::new(0.47, 0.47, 0.47, 1.0) };
            if let Some(on) = item.checked {
                super::icons::checkbox(ir.x + 6.0, ir.y + 4.0, 14.0, on, true);
            }
            kit::text_mid(item.label, ir.x + 28.0, ir.y + ir.h / 2.0, kit::FS, tc);
            if !item.shortcut.is_empty() {
                let w = theme::text_width(item.shortcut, kit::FS_SMALL);
                kit::text_mid(item.shortcut, ir.x + ir.w - w - 10.0, ir.y + ir.h / 2.0, kit::FS_SMALL, flat::TEXT_MUTED);
            }
            if over && !item.tip.is_empty() {
                out.tip = Some(item.tip.to_string());
            }
            if over && input.clicked && item.enabled {
                cmd = Some(c);
            }
            y += ITEM_H;
        }
        theme::end_text_batch();
        let outside = !input.over(dr) && !over_any;
        if cmd.is_some() || (input.clicked && outside) || is_key_pressed(KeyCode::Escape) {
            self.open = None;
        }
        cmd
    }
}
