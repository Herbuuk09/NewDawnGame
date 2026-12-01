//! Sag paneldeki renk secimi. Basit mod (varsayilan): fareyle surukleyerek
//! secilen renk alani (doygunluk x parlaklik) + ton seridi, secili / onceki
//! renk, son kullanilanlar ve hazir palet. "Detaylı" acikken ek olarak
//! R G B, H S V ve saydamlik surguleri.
//!
//! Yerlesim saf fonksiyonlarla hesaplanir (`right_layout`, `color_layout`):
//! her pencere boyunda panelin icinde kalir; sigmazsa renk bolumu kirpilir
//! ve tekerlekle kaydirilir.
use super::color;
use super::*;
use macroquad::models::{draw_mesh, Mesh, Vertex};

/// Surukleme kimlikleri (`slider_drag`; 0..=6 detayli surguler)
pub(super) const DRAG_FIELD: usize = 7;
pub(super) const DRAG_HUE: usize = 8;

/// Renk bolumu basligi ("Renk" + "Detaylı" dugmesi)
const HEAD_H: f32 = 34.0;
const TOGGLE_W: f32 = 100.0;
const HUE_H: f32 = 18.0;
const SWATCH: f32 = 46.0;
const SLIDER_H: f32 = 22.0;
const SLIDER_ROWS: usize = 7;
const GAP: f32 = 8.0;
const FIELD_MIN: f32 = 64.0;
const PREVIEW_MIN: f32 = 80.0;
/// Onizleme altindaki dugme satiri
pub(super) const TOOLS_H: f32 = 64.0;

/// Renk bolumunun parcalari (icerik koordinatlarinda; kaydirma yok)
#[derive(Clone, Copy, Debug)]
pub(super) struct ColorLayout {
    pub toggle: Rect,
    pub field: Rect,
    pub hue: Rect,
    /// Ust yarisi secili, alt yarisi onceki renk
    pub swatch: Rect,
    /// Son kullanilanlar: sol ust, hucre, sutun
    pub recent: (Vec2, f32, usize),
    /// Hazir palet: sol ust, hucre, sutun
    pub palette: (Vec2, f32, usize),
    /// Detayli surgulerin ilk satiri (None: basit mod)
    pub sliders: Option<f32>,
    /// Toplam yukseklik
    pub height: f32,
}

/// Renk alaninin en buyuk yuksekligi (genislige gore)
fn field_max(w: f32) -> f32 {
    (w * 0.62).clamp(FIELD_MIN, 180.0)
}

/// `x`,`y`: icerigin sol ustu, `w`: genislik, `field_h`: renk alani boyu
pub(super) fn color_layout(x: f32, y: f32, w: f32, field_h: f32, detailed: bool) -> ColorLayout {
    let tw = TOGGLE_W.min(w * 0.5);
    let toggle = Rect::new(x + w - tw, y + 3.0, tw, HEAD_H - 6.0);
    let mut cy = y + HEAD_H + 4.0;
    let field = Rect::new(x, cy, w, field_h);
    cy += field_h + 6.0;
    let hue = Rect::new(x, cy, w, HUE_H);
    cy += HUE_H + GAP;
    let swatch = Rect::new(x, cy, SWATCH, SWATCH);
    let rcell = SWATCH / 2.0;
    let rx = x + SWATCH + GAP;
    let rcols = (((w - SWATCH - GAP) / rcell).floor() as usize).clamp(1, RECENT_MAX.div_ceil(2));
    let recent = (vec2(rx, cy), rcell, rcols);
    cy += SWATCH + GAP;
    let n = color::PALETTE.len();
    let pcols = if w / 12.0 >= 18.0 {
        12
    } else if w / 8.0 >= 18.0 {
        8
    } else {
        6
    };
    let pcell = w / pcols as f32;
    let palette = (vec2(x, cy), pcell, pcols);
    cy += n.div_ceil(pcols) as f32 * pcell;
    let sliders = detailed.then(|| {
        cy += GAP;
        let sy = cy;
        cy += SLIDER_ROWS as f32 * SLIDER_H;
        sy
    });
    ColorLayout { toggle, field, hue, swatch, recent, palette, sliders, height: cy - y }
}

/// Sag panelin yerlesimi
#[derive(Clone, Copy, Debug)]
pub(super) struct RightLayout {
    pub preview: Rect,
    /// Dugme satirinin ustu
    pub tools_y: f32,
    /// Renk bolumunun gorunen alani
    pub color_view: Rect,
    pub field_h: f32,
    /// Renk bolumunun tam yuksekligi (gorunenden buyukse kaydirilir)
    pub content_h: f32,
}

pub(super) fn right_layout(r: Rect, detailed: bool) -> RightLayout {
    let x = r.x + 14.0;
    let w = r.w - 28.0;
    let prev_top = r.y + 38.0;
    let bottom = r.y + r.h - 10.0;
    let fixed = color_layout(x, 0.0, w, 0.0, detailed).height;
    // Onizleme + dugme satiri + renk bolumune kalan
    let avail = bottom - prev_top - (8.0 + TOOLS_H + 6.0);
    let fmax = field_max(w);
    let mut fh = fmax;
    let mut size = avail - fixed - fh;
    if size < PREVIEW_MIN {
        fh = (avail - fixed - PREVIEW_MIN).clamp(FIELD_MIN, fmax);
        size = avail - fixed - fh;
    }
    let size = size.min(w).max(PREVIEW_MIN.min(w));
    let preview = Rect::new(x + (w - size) / 2.0, prev_top, size, size);
    let tools_y = preview.y + preview.h + 8.0;
    let top = tools_y + TOOLS_H + 6.0;
    let color_view = Rect::new(x, top.min(bottom), w, (bottom - top).max(0.0));
    RightLayout { preview, tools_y, color_view, field_h: fh, content_h: fixed + fh }
}

/// Renk alanindaki noktadan (doygunluk, parlaklik); alan disi kenara sabitlenir
pub(super) fn field_pick(field: Rect, m: Vec2) -> (f32, f32) {
    let s = ((m.x - field.x) / field.w.max(1.0)).clamp(0.0, 1.0);
    let v = 1.0 - ((m.y - field.y) / field.h.max(1.0)).clamp(0.0, 1.0);
    (s, v)
}

/// (doygunluk, parlaklik) -> renk alanindaki nokta
pub(super) fn field_point(field: Rect, s: f32, v: f32) -> Vec2 {
    vec2(field.x + s.clamp(0.0, 1.0) * field.w, field.y + (1.0 - v.clamp(0.0, 1.0)) * field.h)
}

/// Ton seridindeki noktadan ton (0..360)
pub(super) fn hue_pick(strip: Rect, m: Vec2) -> f32 {
    ((m.x - strip.x) / strip.w.max(1.0)).clamp(0.0, 1.0) * 360.0
}

fn vertex(x: f32, y: f32, c: Color) -> Vertex {
    Vertex::new2(vec3(x, y, 0.0), Vec2::ZERO, c)
}

/// Doygunluk (saga) x parlaklik (yukari) alani, `h` tonunda
fn draw_sv_field(r: Rect, h: f32) {
    const N: usize = 10;
    let mut vertices = Vec::with_capacity((N + 1) * (N + 1));
    for j in 0..=N {
        for i in 0..=N {
            let (s, v) = (i as f32 / N as f32, 1.0 - j as f32 / N as f32);
            let p = field_point(r, s, v);
            vertices.push(vertex(p.x, p.y, rgba_color(color::hsv_to_rgb(h, s, v, 255))));
        }
    }
    let mut indices = Vec::with_capacity(N * N * 6);
    for j in 0..N {
        for i in 0..N {
            let a = (j * (N + 1) + i) as u16;
            let b = a + (N + 1) as u16;
            indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
        }
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

/// Ton seridi (soldan saga 0..360)
fn draw_hue_strip(r: Rect) {
    let mut vertices = Vec::with_capacity(14);
    for k in 0..=6 {
        let t = k as f32 / 6.0;
        let c = rgba_color(color::hsv_to_rgb(t * 360.0, 1.0, 1.0, 255));
        let x = r.x + t * r.w;
        vertices.push(vertex(x, r.y, c));
        vertices.push(vertex(x, r.y + r.h, c));
    }
    let mut indices = Vec::with_capacity(36);
    for k in 0..6u16 {
        let a = k * 2;
        indices.extend_from_slice(&[a, a + 2, a + 3, a, a + 3, a + 1]);
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

fn swatch_checker(r: Rect, s: f32) {
    checker(r, vec2(r.x, r.y), s, theme::tone(Color::new(0.8, 0.8, 0.82, 1.0)), theme::tone(Color::new(0.6, 0.6, 0.63, 1.0)));
}

impl TexEditor {
    /// Renk bolumu: `rl.color_view` icinde, gerekirse kaydirilir
    pub(super) fn draw_color(&mut self, r: Rect, rl: &RightLayout, m: Vec2, click: bool, tip: &mut Option<String>) {
        let view = rl.color_view;
        if view.h <= 1.0 {
            return;
        }
        let over = view.contains(m);
        // Kaydirma
        let max_scroll = (rl.content_h - view.h).max(0.0);
        if over && max_scroll > 0.0 && self.slider_drag.is_none() {
            let wheel = mouse_wheel().1;
            if wheel != 0.0 {
                self.color_scroll -= wheel.signum() * 40.0;
            }
        }
        self.color_scroll = self.color_scroll.clamp(0.0, max_scroll);
        let cl = color_layout(view.x, view.y - self.color_scroll, view.w, rl.field_h, self.color_detail);
        // Gorunen alan disinda fare hicbir seye degmez
        let far = vec2(-1.0e5, -1.0e5);
        let mv = if over { m } else { far };
        let down = is_mouse_button_down(MouseButton::Left);
        if click && over {
            self.pick_start = Some(self.color);
        }
        // Panel kenarlari arasinda kirp (secili dugme cercevesi ve isaretler sigsin)
        let clip_rect = Rect::new(r.x + 4.0, view.y, r.w - 8.0, view.h);
        clip(Some(clip_rect));

        // ---- Baslik + Detayli
        let head_y = cl.toggle.y - 3.0;
        section_label("Renk", view.x, head_y + 22.0);
        let t = cl.toggle;
        if theme::draw_tab_button("Detaylı", t.x, t.y, t.w, t.h, mv, click, self.color_detail) {
            self.color_detail = !self.color_detail;
        }
        if t.contains(mv) {
            *tip = Some("Detaylı renk ayarlarını (kırmızı / yeşil / mavi, ton / doygunluk / parlaklık ve saydamlık sürgüleri) göster ya da gizle.".into());
        }

        // ---- Renk alani (doygunluk x parlaklik)
        let h = self.hsv.0;
        let f = cl.field;
        draw_rectangle(f.x - 1.0, f.y - 1.0, f.w + 2.0, f.h + 2.0, theme::tone(theme::MAROON));
        draw_sv_field(f, h);
        if click && f.contains(mv) {
            self.slider_drag = Some(DRAG_FIELD);
        }
        if self.slider_drag == Some(DRAG_FIELD) && down {
            let (ns, nv) = field_pick(f, m);
            self.pick_hsv(h, ns, nv);
        }
        let p = field_point(f, self.hsv.1, self.hsv.2);
        draw_circle_lines(p.x, p.y, 6.5, 2.0, theme::tone(Color::new(0.0, 0.0, 0.0, 0.85)));
        draw_circle_lines(p.x, p.y, 5.0, 1.5, WHITE);
        if f.contains(mv) && self.slider_drag.is_none() {
            *tip = Some(format!(
                "Renk alanı: tıkla ya da basılı tutup sürükle. Sağa doğru canlı, yukarı doğru parlak. Seçili renk {}",
                color::hex(self.color)
            ));
        }

        // ---- Ton seridi
        let hs = cl.hue;
        draw_rectangle(hs.x - 1.0, hs.y - 1.0, hs.w + 2.0, hs.h + 2.0, theme::tone(theme::MAROON));
        draw_hue_strip(hs);
        if click && hs.contains(mv) {
            self.slider_drag = Some(DRAG_HUE);
        }
        if self.slider_drag == Some(DRAG_HUE) && down {
            let nh = hue_pick(hs, m);
            let (_, s2, v2) = self.hsv;
            // Gri / siyah secildiyse ton degisince renk gorunsun
            let (s2, v2) = if s2 < 0.05 || v2 < 0.05 { (1.0, 1.0) } else { (s2, v2) };
            self.pick_hsv(nh, s2, v2);
        }
        let kx = hs.x + self.hsv.0 / 360.0 * hs.w;
        draw_rectangle(kx - 3.0, hs.y - 3.0, 6.0, hs.h + 6.0, theme::tone(theme::MAROON));
        draw_rectangle(kx - 1.5, hs.y - 1.0, 3.0, hs.h + 2.0, WHITE);
        if hs.contains(mv) && self.slider_drag.is_none() {
            *tip = Some("Ton: tıkla ya da sürükleyerek renk tonunu seç.".into());
        }

        // ---- Secili / onceki renk
        let sw = cl.swatch;
        let half = sw.h / 2.0;
        let cur = Rect::new(sw.x, sw.y, sw.w, half);
        let prev = Rect::new(sw.x, sw.y + half, sw.w, sw.h - half);
        swatch_checker(sw, 6.0);
        draw_rectangle(cur.x, cur.y, cur.w, cur.h, rgba_color(self.color));
        draw_rectangle(prev.x, prev.y, prev.w, prev.h, rgba_color(self.color_prev));
        draw_rectangle_lines(sw.x, sw.y, sw.w, sw.h, 2.0, theme::tone(theme::MAROON));
        if cur.contains(mv) {
            *tip = Some(format!("Seçili renk {}", color::hex(self.color)));
        } else if prev.contains(mv) {
            *tip = Some(format!("Önceki renk {}: tıkla, geri dön.", color::hex(self.color_prev)));
            if click {
                self.set_color(self.color_prev);
            }
        }

        // ---- Son kullanilanlar (iki satir)
        let (ro, rc, rcols) = cl.recent;
        let rs = rc - 2.0;
        for (i, c) in self.recent.clone().iter().enumerate() {
            let (col, row) = (i % rcols, i / rcols);
            if row >= 2 {
                break;
            }
            let b = Rect::new(ro.x + col as f32 * rc, ro.y + row as f32 * rc, rs, rs);
            swatch_checker(b, 5.5);
            draw_rectangle(b.x, b.y, b.w, b.h, rgba_color(*c));
            draw_rectangle_lines(b.x, b.y, b.w, b.h, 1.0, theme::tone(Color::new(0.0, 0.0, 0.0, 0.6)));
            if b.contains(mv) {
                *tip = Some(format!("Son kullanılan renk {}", color::hex(*c)));
                if click {
                    self.set_color(*c);
                }
            }
        }

        // ---- Hazir palet
        let (po, pc, pcols) = cl.palette;
        for (i, c) in color::PALETTE.iter().enumerate() {
            let (col, row) = ((i % pcols) as f32, (i / pcols) as f32);
            let b = Rect::new(po.x + col * pc, po.y + row * pc, pc - 3.0, pc - 3.0);
            draw_rectangle(b.x, b.y, b.w, b.h, rgba_color(*c));
            let sel = *c == self.color;
            draw_rectangle_lines(b.x, b.y, b.w, b.h, if sel { 2.0 } else { 1.0 }, if sel { WHITE } else { theme::tone(Color::new(0.0, 0.0, 0.0, 0.6)) });
            if b.contains(mv) {
                *tip = Some(color::hex(*c));
                if click {
                    self.set_color(*c);
                }
            }
        }

        // ---- Detayli: surguler
        if let Some(sy) = cl.sliders {
            self.draw_sliders(view.x, sy, view.w, mv, tip);
        }

        clip(None);
        // Kaydirma cubugu (icerik sigmiyorsa)
        if max_scroll > 0.0 {
            let bx = r.x + r.w - 9.0;
            draw_rectangle(bx, view.y, 4.0, view.h, theme::tone(Color::new(0.0, 0.0, 0.0, 0.35)));
            let th = (view.h * view.h / rl.content_h).max(20.0).min(view.h);
            let ty = view.y + (view.h - th) * (self.color_scroll / max_scroll);
            draw_rectangle(bx, ty, 4.0, th, theme::tone(Color::new(0.85, 0.75, 0.55, 0.8)));
        }

        // Onceki renk: bu tiklama / surukleme baslamadan onceki renk
        if let Some(c0) = self.pick_start {
            if self.color != c0 {
                self.color_prev = c0;
            }
            if !down {
                self.pick_start = None;
            }
        }
    }

    /// Basit modda alandan / tondan secim: saydamlik korunur, tamamen saydam
    /// renk opak olur (yoksa secilen renk gorunmez)
    fn pick_hsv(&mut self, h: f32, s: f32, v: f32) {
        let a = if self.color[3] == 0 { 255 } else { self.color[3] };
        self.hsv = (h, s, v);
        self.color = color::hsv_to_rgb(h, s, v, a);
    }

    /// Detayli mod: R G B, H S V, A surguleri
    fn draw_sliders(&mut self, x: f32, y: f32, w: f32, m: Vec2, tip: &mut Option<String>) {
        let (h, s, v) = self.hsv;
        let c = self.color;
        let rows: [(&str, &str, f32); SLIDER_ROWS] = [
            ("R", "Kırmızı", c[0] as f32 / 255.0),
            ("G", "Yeşil", c[1] as f32 / 255.0),
            ("B", "Mavi", c[2] as f32 / 255.0),
            ("H", "Ton", h / 360.0),
            ("S", "Doygunluk", s),
            ("V", "Parlaklık", v),
            ("A", "Saydamlık: 0 tamamen saydam, 255 tamamen opak.", c[3] as f32 / 255.0),
        ];
        for (i, (label, help, t)) in rows.iter().enumerate() {
            let sy = y + i as f32 * SLIDER_H;
            let grad = |k: f32| -> Color {
                let k = k.clamp(0.0, 1.0);
                match i {
                    0 => rgba_color([(k * 255.0) as u8, c[1], c[2], 255]),
                    1 => rgba_color([c[0], (k * 255.0) as u8, c[2], 255]),
                    2 => rgba_color([c[0], c[1], (k * 255.0) as u8, 255]),
                    3 => rgba_color(color::hsv_to_rgb(k * 360.0, 1.0, 1.0, 255)),
                    4 => rgba_color(color::hsv_to_rgb(h, k, v.max(0.2), 255)),
                    5 => rgba_color(color::hsv_to_rgb(h, s, k, 255)),
                    _ => rgba_color([c[0], c[1], c[2], (k * 255.0) as u8]),
                }
            };
            let value = match i {
                3 => format!("{}", h.round() as i32),
                4 | 5 => format!("{}", (t * 100.0).round() as i32),
                _ => format!("{}", (t * 255.0).round() as i32),
            };
            if let Some(nt) = self.color_slider(i, label, &value, x, sy, w, SLIDER_H - 4.0, *t, m, grad) {
                let b = (nt * 255.0).round() as u8;
                match i {
                    0..=2 => {
                        let mut nc = self.color;
                        nc[i] = b;
                        self.set_color(nc);
                    }
                    3..=5 => {
                        let (mut h2, mut s2, mut v2) = self.hsv;
                        match i {
                            3 => h2 = nt * 360.0,
                            4 => s2 = nt,
                            _ => v2 = nt,
                        }
                        self.hsv = (h2, s2, v2);
                        self.color = color::hsv_to_rgb(h2, s2, v2, self.color[3]);
                    }
                    _ => self.color[3] = b,
                }
            }
            if hit(m, x, sy, w, SLIDER_H) && self.slider_drag.is_none() {
                *tip = Some((*help).into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(a: Rect, b: Rect) -> bool {
        a.x >= b.x - 0.01 && a.y >= b.y - 0.01 && a.x + a.w <= b.x + b.w + 0.01 && a.y + a.h <= b.y + b.h + 0.01
    }

    #[test]
    fn field_maps_to_hsv_and_back() {
        let f = Rect::new(10.0, 20.0, 200.0, 100.0);
        assert_eq!(field_pick(f, vec2(10.0, 20.0)), (0.0, 1.0));
        assert_eq!(field_pick(f, vec2(210.0, 120.0)), (1.0, 0.0));
        // Alan disina tasan surukleme kenara sabitlenir
        assert_eq!(field_pick(f, vec2(-500.0, 900.0)), (0.0, 0.0));
        assert_eq!(field_pick(f, vec2(900.0, -900.0)), (1.0, 1.0));
        for (s, v) in [(0.25, 0.75), (0.5, 0.5), (0.9, 0.1)] {
            let p = field_point(f, s, v);
            let (s2, v2) = field_pick(f, p);
            assert!((s - s2).abs() < 1e-5 && (v - v2).abs() < 1e-5);
        }
        let strip = Rect::new(0.0, 0.0, 360.0, 18.0);
        assert_eq!(hue_pick(strip, vec2(120.0, 5.0)), 120.0);
        assert_eq!(hue_pick(strip, vec2(-40.0, 5.0)), 0.0);
        assert_eq!(hue_pick(strip, vec2(1000.0, 5.0)), 360.0);
        // Sag ust kose: tonun saf hali
        let (s, v) = field_pick(f, vec2(210.0, 20.0));
        assert_eq!(color::hsv_to_rgb(120.0, s, v, 255), [0, 255, 0, 255]);
    }

    #[test]
    fn color_section_stays_in_panel() {
        let sizes = [(560.0, 400.0), (650.0, 590.0), (700.0, 450.0), (900.0, 600.0), (1024.0, 640.0), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0)];
        for (sw, sh) in sizes {
            for detailed in [false, true] {
                let l = Layout::within(Rect::new(0.0, 0.0, sw, sh));
                let r = l.right;
                let rl = right_layout(r, detailed);
                let ctx = format!("{sw}x{sh} detayli={detailed}");
                assert!(inside(rl.preview, r), "{ctx}: onizleme");
                assert!(inside(rl.color_view, r), "{ctx}: renk bolumu");
                assert!(rl.field_h >= FIELD_MIN, "{ctx}");
                let cl = color_layout(rl.color_view.x, 0.0, rl.color_view.w, rl.field_h, detailed);
                assert!((cl.height - rl.content_h).abs() < 0.01, "{ctx}");
                // Yatayda her parca genislige sigar
                let band = Rect::new(rl.color_view.x, -1.0, rl.color_view.w, cl.height + 2.0);
                for part in [cl.toggle, cl.field, cl.hue, cl.swatch] {
                    assert!(inside(part, band), "{ctx}: {part:?}");
                }
                let (ro, rc, rcols) = cl.recent;
                assert!(ro.x + rcols as f32 * rc <= band.x + band.w + 0.01, "{ctx}: son renkler");
                let (po, pc, pcols) = cl.palette;
                assert!(po.x + pcols as f32 * pc <= band.x + band.w + 0.01, "{ctx}: palet");
                assert!(pc >= 18.0, "{ctx}: palet hucresi");
                assert_eq!(cl.sliders.is_some(), detailed);
            }
        }
        // Yaygin boyda basit mod kaydirmasiz sigar
        for (sw, sh) in [(900.0, 600.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            let rl = right_layout(Layout::within(Rect::new(0.0, 0.0, sw, sh)).right, false);
            assert!(rl.content_h <= rl.color_view.h + 0.01, "{sw}x{sh}: {rl:?}");
        }
        let rl = right_layout(Layout::within(Rect::new(0.0, 0.0, 1920.0, 1080.0)).right, true);
        assert!(rl.content_h <= rl.color_view.h + 0.01, "1920x1080 detayli: {rl:?}");
    }
}
