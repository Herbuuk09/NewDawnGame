//! Oyun ici gosterge (HUD): nisangah, ust bilgi (biyom + saat), hizli erisim
//! cubugu, can ve enerji cubuklari, kirma ilerlemesi, hasar / olum ekrani.
use super::icons::draw_mic_icon;
use super::pixel_art::{top_icon, BarKind, Pen, Sprite, Style};
use super::serif::{self, Weight};
use super::slots::{draw_slots, SlotView};
use super::widgets::{button, centered_text};
use crate::render::BlockAtlas;
use crate::survival::{Inventory, AIR_BUBBLES, HOTBAR_GROUPS, HOTBAR_SLOTS, MAX_ENERGY, MAX_HEALTH};
use crate::theme;
use crate::world::block_name;
use macroquad::prelude::*;

/// "x" seklinde nisangah
pub fn draw_crosshair() {
    let cx = screen_width() / 2.0;
    let cy = screen_height() / 2.0;
    if theme::draw_skin_centered("crosshair", cx, cy) {
        return;
    }
    let len = 8.0f32;
    // Iki capraz cizgi: once koyu kontur, sonra beyaz
    for (width, color) in [(4.5, Color::new(0.0, 0.0, 0.0, 0.75)), (2.0, WHITE)] {
        for sy in [1.0f32, -1.0] {
            draw_line(
                cx - len,
                cy - sy * len,
                cx + len,
                cy + sy * len,
                width,
                color,
            );
        }
    }
}

/// Gostergenin yerlesimi. Olculer 900 piksel yuksek ekrana gore verilir,
/// ekranla birlikte buyuyup kuculur.
#[derive(Clone, Copy)]
struct Layout {
    k: f32,
    pen: Pen,
    x0: f32,
    /// Yuvalarin ustu ve boyu
    y: f32,
    slot: f32,
    gap: f32,
    /// Gruplar (alet / blok / diger) arasindaki bosluk
    group_gap: f32,
}

impl Layout {
    fn new(w: f32, h: f32) -> Self {
        // Dar pencerede yuvalar ekrana sigar
        let k = (h / 900.0).min(w / 1150.0).max(0.4);
        let pen = Pen::new(k);
        let px = |v: f32| (v * k).round();
        let (slot, gap, group_gap) = (pen.snap(72.0 * k), px(8.0), px(36.0));
        let total = HOTBAR_SLOTS as f32 * slot + (HOTBAR_SLOTS - 3) as f32 * gap + 2.0 * group_gap;
        Layout { k, pen, x0: ((w - total) / 2.0).round(), y: (h - slot - px(24.0)).round(), slot, gap, group_gap }
    }

    fn screen() -> Self {
        Self::new(screen_width(), screen_height())
    }

    fn slot_x(&self, slot: usize) -> f32 {
        let g = group_of(slot);
        self.x0 + slot as f32 * self.slot + (slot - g) as f32 * self.gap + g as f32 * self.group_gap
    }

    /// Yuva grubunun sol ve sag kenari
    fn group_edges(&self, group: usize) -> (f32, f32) {
        let (a, b) = HOTBAR_GROUPS[group];
        (self.slot_x(a), self.slot_x(b - 1) + self.slot)
    }

    /// Can ve enerji cubuklarinin ustu
    fn bars_y(&self) -> f32 {
        (self.y - 40.0 * self.k).round()
    }

    /// Cubuk (0 can, 1 enerji) ve simgesinin ortasi. Ikisi blok grubunun
    /// genisligini paylasir; simgeler dis kenarlarda durur.
    fn stat(&self, index: usize) -> (Vec2, Rect) {
        let (left, right) = self.group_edges(1);
        // Simge 20 cizim pikseli genis; cubuk tam ortasinin altindan cikar
        let (icon, gap, h) = (ICON_HALF * self.pen.p, (12.0 * self.k).round(), self.pen.snap(28.0 * self.k));
        let half = ((right - left - gap) / 2.0).floor();
        // Kutu piksel katina yuvarlanir: tasmasin diye asagi
        let w = ((half - icon) / self.pen.p).floor() * self.pen.p;
        let (y, mid) = (self.bars_y(), self.bars_y() + h / 2.0);
        if index == 0 {
            (vec2(left + ICON_HALF * self.pen.p, mid), Rect::new(left + icon, y, w, h))
        } else {
            (vec2(right - ICON_HALF * self.pen.p, mid), Rect::new(right - icon - w, y, w, h))
        }
    }

    /// Nefes kabarciklari: ilk kabarcigin ortasi ve adim
    fn bubbles(&self) -> (f32, f32) {
        let (left, right) = self.group_edges(2);
        let step = (right - left) / AIR_BUBBLES as f32;
        (left + step / 2.0, step)
    }

    fn icon(&self) -> f32 {
        (64.0 * self.k).round()
    }

    /// Ust bilginin ustu
    fn top(&self) -> f32 {
        (38.0 * self.k).round()
    }
}

/// Noktadaki hizli erisim yuvasi (dokunmatik)
pub fn hotbar_slot_at(p: Vec2, w: f32, h: f32) -> Option<usize> {
    let l = Layout::new(w, h);
    (0..HOTBAR_SLOTS).find(|&i| Rect::new(l.slot_x(i), l.y, l.slot, l.slot).contains(p))
}

/// Sohbetin alt kenari: hizli erisim cubugunun iki yuva ustu
pub fn chat_bottom() -> f32 {
    let l = Layout::screen();
    l.y - 2.0 * l.slot
}

/// Ust bilginin alt kenari
pub fn top_hud_bottom() -> f32 {
    let l = Layout::screen();
    l.top() + l.icon()
}

/// Ekranin ustunde (arka plansiz): biyom adi, gun ve saat
pub fn draw_top_hud(biome: &str, hour: f32, day: u32) {
    let l = Layout::screen();
    let clock = format!("Gün {}  ({})", day, crate::daytime::clock_text(hour));
    let (icon, fs, pad) = (l.icon(), 31.0 * l.k, 13.0 * l.k);
    let (bw, cw) = (serif::width(biome, fs, Weight::Regular), serif::width(&clock, fs, Weight::Regular));
    let y = l.top();
    let x = ((screen_width() - (icon * 2.0 + pad * 2.0 + bw + cw + 44.0 * l.k)) / 2.0).round();
    let x2 = (x + icon + pad + bw + 44.0 * l.k).round();
    for (index, x) in [(0, x), (1 + crate::daytime::phase(hour), x2)] {
        top_icon(index, x, y, icon);
    }
    for (s, at) in [(biome, x), (clock.as_str(), x2)] {
        serif::draw(s, at + icon + pad, y + icon / 2.0, fs, Weight::Regular, WHITE, 0.8);
    }
}

// ---------------------------------------------------------------- hizli erisim cubugu
/// Yuvalarin tuslari (bkz. app/gameplay.rs HOTBAR_KEYS)
pub(super) const KEY_LABELS: [&str; HOTBAR_SLOTS] = ["Z", "X", "C", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

pub(super) fn group_of(slot: usize) -> usize {
    HOTBAR_GROUPS
        .iter()
        .position(|&(a, b)| slot >= a && slot < b)
        .unwrap_or(0)
}

/// Mikrofon acikken hizli erisim cubugunun sagindaki simge. `speaking`:
/// su an ses gidiyor (parlak); degilse soluk.
pub fn draw_mic_indicator(speaking: bool) {
    let l = Layout::screen();
    let s = 34.0;
    let x = l.slot_x(HOTBAR_SLOTS - 1) + l.slot + 18.0;
    let y = l.y + (l.slot - s) / 2.0;
    let color = if speaking {
        Color::new(0.45, 0.95, 0.45, 1.0)
    } else {
        Color::new(0.92, 0.90, 0.85, 0.75)
    };
    draw_mic_icon(x, y, s, color);
}

/// Hizli erisim cubugu: ayri ayri, saydam yuvalar. Tus yuvanin icinde altta,
/// adet sag ustte.
pub fn draw_hotbar(inventory: &Inventory, atlas: &BlockAtlas, selected: usize, name_timer: f32) {
    let l = Layout::screen();
    let slots: Vec<SlotView> = (0..HOTBAR_SLOTS)
        .map(|i| SlotView {
            style: if i == selected { Style::SlotSelected } else { Style::Slot },
            key: Some(KEY_LABELS[i]),
            ..SlotView::new(vec2(l.slot_x(i), l.y), inventory.slots[i])
        })
        .collect();
    draw_slots(l.pen, atlas, l.slot, &slots);
    // Secilen esyanin ismi, cubuklarin ustunde belirir ve sonra kaybolur
    if let Some(id) = inventory.selected_block(selected).filter(|_| name_timer > 0.0) {
        let (label, px) = (block_name(id), 28.0 * l.k);
        let x = (screen_width() - serif::width(label, px, Weight::Regular)) / 2.0;
        let color = Color::new(1.0, 1.0, 1.0, name_timer.min(1.0));
        serif::draw(label, x, l.bars_y() - 20.0 * l.k, px, Weight::Regular, color, 1.0);
    }
}

/// Dusuk canda ya da enerji bitince cubugun titremesi
fn shake(on: bool) -> f32 {
    if on { ((get_time() * 30.0).sin() * 1.5) as f32 } else { 0.0 }
}

/// Can ve enerji simgelerinin yari eni (cizim pikseli)
const ICON_HALF: f32 = 10.0;

/// Icinde "8/10" yazan can / enerji cubugu. Bir ucu simgesinin altindadir
/// (canda sol, enerjide sag): deger ve yazi gorunen kisma gore yerlesir.
pub(super) fn draw_stat_bar(pen: Pen, kind: BarKind, r: Rect, value: f32, max: i32, label: Option<&str>, flash: bool) {
    let (part, hidden) = (value / max as f32, ICON_HALF * pen.p);
    let cover = hidden / r.w;
    let (fill, shift) = match kind {
        BarKind::Health if part > 0.0 => (cover + (1.0 - cover) * part, hidden),
        BarKind::Energy if part < 1.0 => ((1.0 - cover) * part, 0.0),
        BarKind::Health => (0.0, hidden),
        BarKind::Energy => (1.0, 0.0),
    };
    pen.bar(kind, r, fill, flash);
    let own = format!("{}/{}", value.ceil().max(0.0), max);
    let (text, px) = (label.unwrap_or(&own), (r.h * 0.65).max(11.0));
    let x = r.x + shift + (r.w - hidden - serif::width(text, px, Weight::Bold)) / 2.0;
    serif::draw(text, x, r.y + r.h / 2.0, px, Weight::Bold, WHITE, 1.0);
}

/// Can cubugu: blok grubunun ustunde sol yari, kalbi solunda
pub fn draw_health_bar(hp: i32, flash: f32) {
    let l = Layout::screen();
    let blink = flash > 0.0 && ((flash * 20.0) as i32) % 2 == 0;
    let (icon, mut bar) = l.stat(0);
    let dy = shake(hp <= crate::survival::HEALTH_STEP);
    bar.y += dy;
    draw_stat_bar(l.pen, BarKind::Health, bar, hp as f32, MAX_HEALTH, None, blink);
    l.pen.sprite(Sprite::Heart, icon.x, icon.y + dy, WHITE);
}

/// Enerji cubugu: sag yari, simsegi saginda
pub fn draw_energy_bar(energy: f32) {
    let l = Layout::screen();
    let (icon, mut bar) = l.stat(1);
    let dy = shake(energy <= 0.0);
    bar.y += dy;
    draw_stat_bar(l.pen, BarKind::Energy, bar, energy, MAX_ENERGY, None, false);
    l.pen.sprite(Sprite::Bolt, icon.x, icon.y + dy, WHITE);
}

/// Aclik simgesinin hali: 0 tok, 1 normal, 2 ac, 3 cok ac
fn hunger_level(food: i32) -> usize {
    match food {
        8.. => 0,
        4..=7 => 1,
        1..=3 => 2,
        _ => 3,
    }
}

/// Sag ustte, biyom ve saatin hizasinda aclik simgesi
pub fn draw_hunger_icon(food: i32) {
    let l = Layout::screen();
    let size = l.icon();
    top_icon(5 + hunger_level(food), screen_width() - size - l.top(), l.top(), size);
}

/// Nefes satiri (kafa suyun altindayken): sag grubun ustunde, cubuklarin
/// hizasinda. `full`: dolu kabarcik (AIR_BUBBLES uzerinden)
pub fn draw_air_bar(full: i32) {
    let l = Layout::screen();
    let (x0, step) = l.bubbles();
    let (cy, r) = (l.stat(0).0.y, 9.0 * l.k);
    for i in 0..AIR_BUBBLES {
        let cx = x0 + i as f32 * step;
        if i < full {
            draw_circle(cx, cy, r + 1.5, Color::new(0.04, 0.05, 0.08, 0.9));
            draw_circle(cx, cy, r, Color::new(0.45, 0.72, 0.95, 1.0));
            draw_circle(cx - r * 0.35, cy - r * 0.35, r * 0.28, Color::new(1.0, 1.0, 1.0, 0.8));
        } else {
            draw_circle_lines(cx, cy, r, 1.5, Color::new(0.45, 0.72, 0.95, 0.35));
        }
    }
}

/// Blok kirma ilerlemesi (nisangahin altinda)
pub fn draw_break_progress(progress: f32) {
    let w = 60.0;
    let x = screen_width() / 2.0 - w / 2.0;
    let y = screen_height() / 2.0 + 22.0;
    draw_rectangle(
        x - 1.0,
        y - 1.0,
        w + 2.0,
        7.0,
        Color::new(0.0, 0.0, 0.0, 0.6),
    );
    draw_rectangle(x, y, w * progress.clamp(0.0, 1.0), 5.0, WHITE);
}

/// Hasar alinca kirmizi parlama, olunce ekran
pub fn draw_hurt_overlay(flash: f32) {
    if flash > 0.0 {
        draw_rectangle(
            0.0,
            0.0,
            screen_width(),
            screen_height(),
            Color::new(0.8, 0.0, 0.0, (flash * 0.7).min(0.35)),
        );
    }
}

/// "Oldun" ekrani. Yeniden dog'a basildiysa true doner.
pub fn draw_death_screen(mouse: Vec2, clicked: bool) -> bool {
    draw_rectangle(
        0.0,
        0.0,
        screen_width(),
        screen_height(),
        Color::new(0.45, 0.0, 0.0, 0.55),
    );
    centered_text("ÖLDÜN!", screen_height() / 2.0 - 70.0, 72, WHITE);
    centered_text(
        "Eşyaların cesedinde.",
        screen_height() / 2.0 - 25.0,
        24,
        Color::new(1.0, 0.85, 0.85, 1.0),
    );
    let bw = 320.0;
    button(
        "Yeniden Doğ",
        (screen_width() - bw) / 2.0,
        screen_height() / 2.0 + 10.0,
        bw,
        56.0,
        mouse,
        clicked,
    )
}

// ---------------------------------------------------------------- F3 bilgi ekrani
/// F3 ekraninda gosterilen degerler
pub struct DebugInfo {
    pub fps: i32,
    pub frame_ms: f32,
    pub pos: Vec3,
    pub process_ram_mb: u64,
    pub physical_memory_percent: u32,
    pub gpu_percent: Option<f32>,
    pub worker_threads: usize,
    pub generation_ms: f32,
    pub mesh_ms: f32,
    pub main_chunk_ms: f32,
    pub jobs_in_flight: usize,
    pub loaded_chunks: usize,
    pub full_chunks: usize,
    pub stored_chunks: usize,
    pub render: crate::scene::RenderStats,
}

pub fn draw_debug_overlay(d: &DebugInfo) {
    let r = &d.render;
    let gpu = d
        .gpu_percent
        .map(|v| format!("{:.1}%", v))
        .unwrap_or_else(|| "N/A".to_string());
    let lines = [
        format!("New Dawn {}", theme::game_version()),
        format!("FPS: {}", d.fps),
        format!("XYZ: {:.0} {:.0} {:.0}", d.pos.x, d.pos.y, d.pos.z),
        format!("Oyun RAM: {} MB", d.process_ram_mb),
        format!("Fiziksel bellek: {}%", d.physical_memory_percent),
        format!("GPU kullanımı: {}", gpu),
        format!("Frametime: {:.2} ms", d.frame_ms),
        format!(
            "Üretim/Mesh (arka plan, {} thread): {:.1} / {:.1} ms",
            d.worker_threads, d.generation_ms, d.mesh_ms
        ),
        format!(
            "Ana thread chunk: {:.2} ms  Bekleyen iş: {}",
            d.main_chunk_ms, d.jobs_in_flight
        ),
        format!(
            "Render chunk: {} / Yüklü: {} (tam: {}, değişik: {})",
            r.chunks, d.loaded_chunks, d.full_chunks, d.stored_chunks
        ),
        format!("LOD 0: {}  LOD 1: {}", r.lod_counts[0], r.lod_counts[1]),
        format!("LOD 2: {}  LOD 3: {}", r.lod_counts[2], r.lod_counts[3]),
        format!("Draw call: {}  Vertex: {}", r.draw_calls, r.vertices),
        format!("Triangle: {}", r.triangles),
    ];
    draw_rectangle(
        8.0,
        8.0,
        620.0,
        18.0 + lines.len() as f32 * 26.0,
        Color::new(0.0, 0.0, 0.0, 0.72),
    );
    for (i, line) in lines.iter().enumerate() {
        let size = if i == 0 { 22.0 } else { 20.0 };
        theme::text(line, 20.0, 34.0 + i as f32 * 26.0, size, WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_bars_stay_over_the_block_slots() {
        for (w, h) in [(800.0, 600.0), (1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0), (2560.0, 1440.0)] {
            let l = Layout::new(w, h);
            let (left, right) = l.group_edges(1);
            let ((heart, health), (bolt, energy)) = (l.stat(0), l.stat(1));
            let reach = 10.0 * l.pen.p; // simgeler 20 piksel genis
            assert!(heart.x - reach >= left - 1.0 && bolt.x + reach <= right + 1.0, "{w}x{h}");
            assert!((health.x - heart.x).abs() < 1.0 && (energy.right() - bolt.x).abs() < 1.0, "{w}x{h}");
            assert!(health.right() < energy.x && health.bottom() < l.y, "{w}x{h}");
            assert!((health.w - energy.w).abs() < 0.1);
        }
    }

    #[test]
    fn hunger_levels_follow_food() {
        assert_eq!([10, 8, 7, 4, 3, 1, 0].map(hunger_level), [0, 0, 1, 1, 2, 2, 3]);
    }

    #[test]
    fn hotbar_fits_every_window() {
        for (w, h) in [(800.0, 600.0), (1024.0, 768.0), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (3440.0, 1440.0)] {
            let l = Layout::new(w, h);
            let last = l.group_edges(2).1;
            assert!(l.x0 >= 0.0 && last <= w && l.y + l.slot < h, "{w}x{h}");
            assert!((l.x0 - (w - last)).abs() <= 1.0, "{w}x{h} ortali");
            assert!((1..HOTBAR_SLOTS).all(|i| l.slot_x(i) - l.slot_x(i - 1) > l.slot), "{w}x{h}");
        }
    }
}
