//! En alttaki durum cubugu: solda son mesaj ("Hazır"), ortada varlik
//! sayisi, sagda etkin paket.
use super::kit;
use crate::theme::{self, flat};
use macroquad::prelude::*;

/// "N varlık (k seçili)"
pub fn count_text(total: usize, selected: usize) -> String {
    format!("{total} varlık ({selected} seçili)")
}

pub fn draw(r: Rect, message: &str, error: bool, middle: &str, right: &str) {
    let bg = if error { Color::new(0.45, 0.16, 0.16, 1.0) } else { flat::SECTION };
    draw_rectangle(r.x, r.y, r.w, r.h, bg);
    theme::begin_text_batch();
    let mid = r.y + r.h / 2.0;
    let mw = theme::text_width(middle, kit::FS_SMALL);
    let mx = (r.x + r.w * 0.5 - mw / 2.0).max(r.x + 200.0);
    let rw = theme::text_width(right, kit::FS_SMALL);
    let rx = r.x + r.w - rw - 10.0;
    kit::text_fit(message, r.x + 8.0, mid, mx - r.x - 24.0, kit::FS_SMALL, flat::TEXT_BRIGHT);
    if rx > mx + mw + 20.0 {
        kit::text_mid(middle, mx, mid, kit::FS_SMALL, flat::TEXT_BRIGHT);
        kit::text_mid(right, rx, mid, kit::FS_SMALL, flat::TEXT_BRIGHT);
    } else if r.x + r.w - 10.0 > mx + mw {
        kit::text_mid(middle, mx, mid, kit::FS_SMALL, flat::TEXT_BRIGHT);
    }
    theme::end_text_batch();
}

#[cfg(test)]
mod tests {
    #[test]
    fn engine_status_counts() {
        assert_eq!(super::count_text(20, 0), "20 varlık (0 seçili)");
        assert!(crate::theme::renderable(&super::count_text(3, 1)));
    }
}
