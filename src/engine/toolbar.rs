//! Menunun altindaki simge cubugu: kaydet, geri al / yinele, model ice
//! aktar, oyun klasoru, VS Code, oyunu baslat.
use super::icons::Icon;
use super::kit::{self, Input, Out};
use super::Cmd;
use crate::theme::flat;
use macroquad::prelude::*;

/// Cubuktaki oge; None: ayirici
pub type Tool = Option<(Icon, Cmd, bool, &'static str)>;

pub fn draw(r: Rect, tools: &[Tool], input: &Input, out: &mut Out) -> Option<Cmd> {
    draw_rectangle(r.x, r.y, r.w, r.h, flat::DOCK_BG);
    draw_rectangle(r.x, r.y + r.h - 1.0, r.w, 1.0, flat::DOCK_LINE);
    let s = r.h - 6.0;
    let mut x = r.x + 6.0;
    let mut cmd = None;
    for t in tools {
        match t {
            None => {
                kit::separator(x + 3.0, r.y, r.h);
                x += 10.0;
            }
            Some((icon, c, enabled, tip)) => {
                let br = Rect::new(x, r.y + 3.0, s, s);
                if kit::tool_button(*icon, br, input, out, *enabled, false, tip) {
                    cmd = Some(*c);
                }
                x += s + 2.0;
            }
        }
    }
    cmd
}
