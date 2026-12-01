//! Genel arayuz parcalari: dugmeler, paneller, yazi kutulari, surguler.
//! Gorunum theme.rs'ten gelir.
use super::text_input::{self, TextInput, TextStyle};
use crate::theme;
use macroquad::prelude::*;

pub fn centered_text(text: &str, y: f32, size: u16, color: Color) {
    theme::centered_shadow_text(text, screen_width() / 2.0, y, size as f32, color);
}

/// Turuncu, bordo cerceveli dugme (bkz. theme.rs)
pub fn button(label: &str, x: f32, y: f32, w: f32, h: f32, mouse: Vec2, clicked: bool) -> bool {
    let style = if matches!(label, "Oyundan Çık" | "Ana Menüye Dön") {
        theme::Style::Danger
    } else {
        theme::Style::Normal
    };
    theme::draw_button(label, x, y, w, h, mouse, clicked, style, true)
}

// ======================= DUNYA EKRANLARI STILI =======================
// Gun batimi temasi: koyu kahve paneller, altin vurgu, bordo cerceveler.

pub const UI_ACCENT: Color = theme::GOLD;
pub const UI_DANGER: Color = theme::RED;
pub const UI_EDGE: Color = Color::new(0.55, 0.32, 0.24, 1.0);
pub const UI_MUTED: Color = Color::new(0.86, 0.76, 0.68, 1.0);

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Normal,
    Accent,
    Danger,
}

pub fn hit(mouse: Vec2, x: f32, y: f32, w: f32, h: f32) -> bool {
    mouse.x >= x && mouse.x <= x + w && mouse.y >= y && mouse.y <= y + h
}

pub fn panel(x: f32, y: f32, w: f32, h: f32) {
    theme::draw_panel(x, y, w, h);
}

/// Tema dugmesi. `enabled` degilse soluk cizilir ve tiklanmaz.
pub fn ui_button(
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    mouse: Vec2,
    clicked: bool,
    tone: Tone,
    enabled: bool,
) -> bool {
    let style = match tone {
        Tone::Normal => theme::Style::Normal,
        Tone::Accent => theme::Style::Primary,
        Tone::Danger => theme::Style::Danger,
    };
    theme::draw_button(label, x, y, w, h, mouse, clicked, style, enabled)
}

/// Etiketli yazi kutusu (bkz. text_input.rs: imlec, secim, pano, sag tik
/// menusu). Kutuya tiklandiysa (sol / sag) true: odak buraya alinmali.
pub fn text_field(
    label: &str,
    input: &mut TextInput,
    placeholder: &str,
    x: f32,
    y: f32,
    w: f32,
    focused: bool,
    mouse: Vec2,
    clicked: bool,
) -> bool {
    text_area(label, input, placeholder, Rect::new(x, y, w, 46.0), focused, mouse, clicked)
}

/// Etiketli yazi kutusu, istenen boyda (cok satirli kutular icin)
pub fn text_area(
    label: &str,
    input: &mut TextInput,
    placeholder: &str,
    r: Rect,
    focused: bool,
    mouse: Vec2,
    clicked: bool,
) -> bool {
    theme::shadow_text(label, r.x, r.y - 8.0, 20.0, UI_MUTED);
    let over = hit(mouse, r.x, r.y, r.w, r.h) && !text_input::blocks_mouse(mouse);
    theme::draw_field(r.x, r.y, r.w, r.h, focused, over);
    let mut style = TextStyle::game(24.0);
    if !input.multiline {
        style.baseline = Some(30.0);
    }
    input.ui(r, &style, focused, placeholder, mouse, clicked)
}

pub fn progress_bar(x: f32, y: f32, w: f32, h: f32, t: f32) {
    let t = t.clamp(0.0, 1.0);
    if !theme::draw_skin("progress", x - 3.0, y - 3.0, w + 6.0, h + 6.0) {
        draw_rectangle(x - 3.0, y - 3.0, w + 6.0, h + 6.0, theme::MAROON);
        draw_rectangle(x, y, w, h, Color::new(0.10, 0.06, 0.07, 1.0));
    }
    let fill = (w * t).max(0.0);
    if fill > 0.0 && !theme::draw_skin("progress_fill", x, y, fill, h) {
        draw_rectangle(x, y, fill, h, theme::ORANGE);
        draw_rectangle(x, y, fill, h * 0.35, Color::new(1.0, 0.85, 0.55, 0.5));
    }
    // Hareketli parlama: bar donmus gibi gorunmesin
    let shine = ((get_time() * 0.8).fract() as f32) * w;
    if shine < fill {
        let sw = (40.0f32).min(fill - shine);
        draw_rectangle(x + shine, y, sw, h, Color::new(1.0, 1.0, 1.0, 0.18));
    }
    // Blok blok gorunum
    let seg = 20.0;
    let mut sx = x + seg;
    while sx < x + fill {
        draw_line(sx, y, sx, y + h, 2.0, Color::new(0.0, 0.0, 0.0, 0.25));
        sx += seg;
    }
}

/// Logosu (ekran goruntusu) olmayan dunyalar icin seed'den uretilmis desen
pub fn draw_world_logo_fallback(x: f32, y: f32, w: f32, h: f32, seed: u32) {
    draw_rectangle(x, y, w, h, Color::new(0.45, 0.68, 0.92, 1.0));
    let cols = 12;
    let bw = w / cols as f32;
    let mut s = seed | 1;
    for i in 0..cols {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        let ground = 3 + (s % 3) as i32;
        let rows = (h / bw).ceil() as i32;
        for r in 0..ground.min(rows) {
            let by = y + h - (r + 1) as f32 * bw;
            let c = if r == ground - 1 {
                Color::new(0.30, 0.62, 0.28, 1.0)
            } else if r >= ground - 2 {
                Color::new(0.50, 0.35, 0.22, 1.0)
            } else {
                Color::new(0.48, 0.48, 0.50, 1.0)
            };
            draw_rectangle(x + i as f32 * bw, by.max(y), bw + 0.5, bw, c);
        }
    }
    draw_rectangle_lines(x, y, w, h, 1.0, UI_EDGE);
}

// ======================= IPUCU KUTUSU (TOOLTIP) =======================
/// Ipucu kutusunun en fazla genisligi (kenar boslugu dahil)
pub const TOOLTIP_MAX_W: f32 = 360.0;
const TOOLTIP_FONT: f32 = 18.0;
const TOOLTIP_PAD: f32 = 12.0;
const TOOLTIP_LINE_H: f32 = 22.0;
/// Ekran kenarina en az bu kadar bosluk kalir
const TOOLTIP_MARGIN: f32 = 6.0;
/// Kutunun imlecten uzakligi (imlecin altini kapatmasin)
const TOOLTIP_CURSOR_GAP: Vec2 = Vec2::new(16.0, 22.0);

/// Ipucu kutusunun yerlesimi: ekrandaki dikdortgen ve satirlari
#[derive(Debug, Clone, PartialEq)]
pub struct TooltipLayout {
    pub rect: Rect,
    pub lines: Vec<String>,
}

/// Metni `max_w` genisligine sigacak satirlara boler. `measure` bir yazinin
/// piksel genisligini verir. Tek basina sigmayan uzun kelimeler harf harf
/// bolunur; `\n` yeni paragraf baslatir.
pub fn wrap_text(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", line, word)
            };
            if measure(&candidate) <= max_w {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if measure(word) <= max_w {
                line = word.to_string();
                continue;
            }
            // Kelime tek satira sigmiyor: harf harf bol
            for ch in word.chars() {
                let mut next = line.clone();
                next.push(ch);
                if !line.is_empty() && measure(&next) > max_w {
                    lines.push(std::mem::take(&mut line));
                    line.push(ch);
                } else {
                    line = next;
                }
            }
        }
        lines.push(line);
    }
    // Sondaki bos paragraflar kutuyu bosuna uzatmasin
    while lines.len() > 1 && lines.last().map_or(false, |l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// Ipucu kutusunun yeri: imlecin sag altina; ekrandan tasacaksa soluna /
/// ustune gecer, yine de tasarsa ekrana kistirilir.
pub fn tooltip_layout(text: &str, mouse: Vec2, screen: Vec2, measure: impl Fn(&str) -> f32) -> TooltipLayout {
    let box_max = TOOLTIP_MAX_W.min(screen.x - TOOLTIP_MARGIN * 2.0);
    let inner_max = (box_max - TOOLTIP_PAD * 2.0).max(1.0);
    let lines = wrap_text(text, inner_max, &measure);
    let text_w = lines.iter().map(|l| measure(l)).fold(0.0f32, f32::max).min(inner_max);
    let w = text_w + TOOLTIP_PAD * 2.0;
    let h = lines.len() as f32 * TOOLTIP_LINE_H + TOOLTIP_PAD * 2.0 - 4.0;
    let mut x = mouse.x + TOOLTIP_CURSOR_GAP.x;
    if x + w > screen.x - TOOLTIP_MARGIN {
        x = mouse.x - TOOLTIP_CURSOR_GAP.x - w;
    }
    let mut y = mouse.y + TOOLTIP_CURSOR_GAP.y;
    if y + h > screen.y - TOOLTIP_MARGIN {
        y = mouse.y - 8.0 - h;
    }
    let clamp = |v: f32, size: f32, limit: f32| v.min(limit - TOOLTIP_MARGIN - size).max(TOOLTIP_MARGIN);
    TooltipLayout {
        rect: Rect::new(clamp(x, w, screen.x), clamp(y, h, screen.y), w, h),
        lines,
    }
}

/// Imlecin yaninda tema panelinde ipucu kutusu. Her seyin ustunde gorunmesi
/// icin ekranin EN SONUNDA cizilmeli.
pub fn tooltip(text: &str, mouse: Vec2) {
    let measure = |s: &str| theme::text_width(s, TOOLTIP_FONT);
    let layout = tooltip_layout(text, mouse, vec2(screen_width(), screen_height()), measure);
    let r = layout.rect;
    theme::draw_panel_keyed("tooltip", r.x, r.y, r.w, r.h);
    for (i, line) in layout.lines.iter().enumerate() {
        let baseline = r.y + TOOLTIP_PAD + (i as f32 + 1.0) * TOOLTIP_LINE_H - 7.0;
        theme::text(line, r.x + TOOLTIP_PAD, baseline, TOOLTIP_FONT, theme::CREAM);
    }
}

pub fn slider(
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    min: f32,
    max: f32,
    value: &mut f32,
    mouse: Vec2,
    dragging: &mut bool,
) -> bool {
    let h = 62.0;
    let hit = mouse.x >= x && mouse.x <= x + w && mouse.y >= y && mouse.y <= y + h;
    if hit && is_mouse_button_pressed(MouseButton::Left) {
        *dragging = true;
    }
    if !is_mouse_button_down(MouseButton::Left) {
        *dragging = false;
    }
    let old = *value;
    if *dragging {
        *value = min + (max - min) * ((mouse.x - x) / w).clamp(0.0, 1.0);
    }
    if !theme::draw_skin("slider", x, y, w, h) {
        draw_rectangle(x, y, w, h, theme::MAROON);
        draw_rectangle(x + 3.0, y + 3.0, w - 6.0, h - 6.0, theme::ORANGE_DARK);
        draw_rectangle(x + 3.0, y + 3.0, w - 6.0, h - 10.0, theme::ORANGE);
        draw_rectangle_lines(x + 6.0, y + 6.0, w - 12.0, h - 13.0, 2.0, theme::CREAM);
    }
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let (tx, ty, tw) = (x + 14.0, y + 37.0, w - 28.0);
    if !theme::draw_skin("slider_track", tx, ty, tw, 8.0) {
        draw_rectangle(tx, ty, tw, 8.0, theme::MAROON);
    }
    if t > 0.0 && !theme::draw_skin("slider_fill", tx, ty, tw * t, 8.0) {
        draw_rectangle(tx, ty, tw * t, 8.0, theme::GOLD);
    }
    let kx = tx + tw * t;
    if !theme::draw_skin("slider_knob", kx - 7.0, y + 31.0, 14.0, 20.0) {
        draw_rectangle(kx - 7.0, y + 31.0, 14.0, 20.0, theme::MAROON);
        draw_rectangle(kx - 4.0, y + 34.0, 8.0, 14.0, WHITE);
    }
    let value_text = if label == "FPS sınırı" && *value >= 240.5 {
        "Sınırsız".to_string()
    } else {
        format!("{}", (*value).round() as i32)
    };
    theme::shadow_text(
        &format!("{}: {}", label, value_text),
        x + 14.0,
        y + 26.0,
        24.0,
        WHITE,
    );
    (*value - old).abs() > 0.01
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sabit genislikli sahte font: her harf 9 piksel
    fn mono(s: &str) -> f32 {
        s.chars().count() as f32 * 9.0
    }

    fn inside(r: Rect, screen: Vec2) -> bool {
        r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= screen.x && r.y + r.h <= screen.y
    }

    #[test]
    fn wrap_keeps_every_line_within_width() {
        let text = "Etrafinda tam detayli cizilen chunk yaricapi. Yuksek deger daha uzagi gosterir.";
        let lines = wrap_text(text, 120.0, mono);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| mono(l) <= 120.0), "{:?}", lines);
        assert_eq!(lines.join(" "), text);
    }

    #[test]
    fn wrap_breaks_long_words() {
        let word = "a".repeat(100);
        let lines = wrap_text(&format!("kisa {} son", word), 90.0, mono);
        assert!(lines.iter().all(|l| mono(l) <= 90.0), "{:?}", lines);
        assert_eq!(lines.concat().replace(' ', ""), format!("kisa{}son", word));
    }

    #[test]
    fn wrap_handles_newlines_and_empty_text() {
        assert_eq!(wrap_text("bir\niki", 500.0, mono), vec!["bir", "iki"]);
        assert_eq!(wrap_text("", 500.0, mono), vec![String::new()]);
    }

    #[test]
    fn tooltip_stays_on_screen_everywhere() {
        let text = "Kare hizini monitorun yenileme hizina esitler, ekran yirtilmasini onler. \
                    Degisiklik oyun yeniden baslatilinca uygulanir. cokuzunbirkelimeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
        for screen in [vec2(1280.0, 720.0), vec2(800.0, 600.0), vec2(320.0, 240.0)] {
            for mx in [0.0, 10.0, screen.x / 2.0, screen.x - 5.0, screen.x] {
                for my in [0.0, 10.0, screen.y / 2.0, screen.y - 5.0, screen.y] {
                    let l = tooltip_layout(text, vec2(mx, my), screen, mono);
                    assert!(inside(l.rect, screen), "{:?} {:?} {:?}", screen, (mx, my), l.rect);
                    assert!(l.rect.w <= TOOLTIP_MAX_W);
                    let inner = l.rect.w - TOOLTIP_PAD * 2.0;
                    assert!(l.lines.iter().all(|s| mono(s) <= inner + 0.01));
                }
            }
        }
    }

    #[test]
    fn tooltip_flips_left_and_up_near_edges() {
        let screen = vec2(1280.0, 720.0);
        let free = tooltip_layout("kisa ipucu", vec2(100.0, 100.0), screen, mono);
        assert!(free.rect.x > 100.0 && free.rect.y > 100.0);
        let corner = tooltip_layout("kisa ipucu", vec2(1270.0, 710.0), screen, mono);
        assert!(corner.rect.x + corner.rect.w < 1270.0);
        assert!(corner.rect.y + corner.rect.h < 710.0);
    }
}
