//! Oyun ici gosterge (HUD): nisangah, ust bilgi (biyom + saat), hizli erisim
//! cubugu, can cubugu, kirma ilerlemesi, hasar / olum ekrani.
use super::icons::{
    draw_cube_icons, draw_durability, draw_hunger_icon, draw_item_glyph, draw_mic_icon, draw_stack_count,
    is_cube_icon, GLYPH_PAD,
};
use super::hud_art::{self, Art};
use super::serif::{self, Weight};
use super::widgets::{button, centered_text};
use crate::render::BlockAtlas;
use crate::survival::{Inventory, Stack, HOTBAR_GROUPS, HOTBAR_SLOTS, MAX_FOOD, MAX_HEALTH};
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
        let px = |v: f32| (v * k).round();
        let (slot, gap, group_gap) = (px(72.0), px(8.0), px(36.0));
        let total = HOTBAR_SLOTS as f32 * slot + (HOTBAR_SLOTS - 3) as f32 * gap + 2.0 * group_gap;
        Layout { k, x0: ((w - total) / 2.0).round(), y: (h - slot - px(24.0)).round(), slot, gap, group_gap }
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

    fn icon(&self) -> f32 {
        (64.0 * self.k).round()
    }

    /// Ust bilginin ustu
    fn top(&self) -> f32 {
        (38.0 * self.k).round()
    }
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
    let sky = Art::Sky(crate::daytime::phase(hour));
    hud_art::draw(l.slot, icon, [(Art::World, x, y), (sky, x2, y)].into_iter());
    for (s, at) in [(biome, x), (clock.as_str(), x2)] {
        serif::draw(s, at + icon + pad, y + icon / 2.0, fs, Weight::Regular, 1.0, 0.8);
    }
}

// ---------------------------------------------------------------- hizli erisim cubugu
/// Yuvalarin tuslari (bkz. app/gameplay.rs HOTBAR_KEYS)
const KEY_LABELS: [&str; HOTBAR_SLOTS] = ["Z", "X", "C", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

pub(super) fn group_of(slot: usize) -> usize {
    HOTBAR_GROUPS
        .iter()
        .position(|&(a, b)| slot >= a && slot < b)
        .unwrap_or(0)
}

/// Envanter ekranindaki hizli erisim satiri: her grup bordo cerceveli ayri bir kutu
pub(super) fn draw_slot_group(
    inventory: &Inventory,
    selected: Option<usize>,
    slot_x: impl Fn(usize) -> f32,
    y: f32,
    size: f32,
    hover: Option<usize>,
) {
    for &(a, b) in HOTBAR_GROUPS.iter() {
        let gx = slot_x(a) - 4.0;
        let gw = slot_x(b - 1) + size + 4.0 - gx;
        if !theme::draw_skin("hotbar_group", gx, y - 4.0, gw, size + 8.0) {
            draw_rectangle(gx, y - 4.0, gw, size + 8.0, theme::MAROON);
            draw_rectangle(
                gx + 2.0,
                y - 2.0,
                gw - 4.0,
                size + 4.0,
                Color::new(0.12, 0.08, 0.09, 0.80),
            );
        }
    }
    let slots: Vec<(f32, f32, Option<Stack>)> =
        (0..HOTBAR_SLOTS).map(|i| (slot_x(i), y, inventory.slots[i])).collect();
    draw_slots_layered(
        &slots,
        size,
        |_, x, y| {
            if !theme::draw_skin("hotbar_slot", x, y, size, size) {
                draw_rectangle(x, y, size, size, Color::new(0.30, 0.20, 0.18, 0.55));
                draw_rectangle_lines(x, y, size, size, 1.0, Color::new(0.75, 0.50, 0.32, 0.55));
            }
        },
        |i, x, y| {
            if hover == Some(i) {
                draw_slot_hover(x, y, size);
            }
            if selected == Some(i)
                && !theme::draw_skin("hotbar_selected", x - 3.0, y - 3.0, size + 6.0, size + 6.0)
            {
                draw_rectangle_lines(x - 3.0, y - 3.0, size + 6.0, size + 6.0, 4.0, theme::GOLD);
                draw_rectangle_lines(x - 1.0, y - 1.0, size + 2.0, size + 2.0, 1.0, WHITE);
            }
        },
    );
    // Yuva numaralari en ustte (hepsi tek font cizimi)
    for (i, &(x, y, _)) in slots.iter().enumerate() {
        theme::text(KEY_LABELS[i], x + 4.0, y + 13.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.55));
    }
}

/// Yuvalari katman katman cizer: once butun zeminler (`bg`), sonra butun
/// simgeler, sonra butun adetler, en son ustteki isaretler (`over`: uzerine
/// gelme / secili cerceve). Yuvalar ust uste binmedigi icin goruntu yuva yuva
/// cizmekle birebir ayni; ama doku (arayuz atlasi / sekil / font) yuva basina
/// degil katman basina degisir. macroquad her doku degisiminde ayri bir cizim
/// cagrisi ve hic geri vermedigi bir GPU tamponu acar (bkz. main.rs).
pub(super) fn draw_slots_layered(
    slots: &[(f32, f32, Option<Stack>)],
    size: f32,
    bg: impl Fn(usize, f32, f32),
    over: impl Fn(usize, f32, f32),
) {
    for (i, &(x, y, _)) in slots.iter().enumerate() {
        bg(i, x, y);
    }
    for &(x, y, stack) in slots {
        if let Some(s) = stack {
            draw_item_glyph(s.id, x, y, size);
        }
    }
    for &(x, y, stack) in slots {
        draw_stack_count(stack, x, y, size);
    }
    for (i, &(x, y, _)) in slots.iter().enumerate() {
        over(i, x, y);
    }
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
/// adet sag ustte. Katman katman cizilir (bkz. draw_slots_layered).
pub fn draw_hotbar(inventory: &Inventory, atlas: &BlockAtlas, selected: usize, name_timer: f32) {
    let l = Layout::screen();
    let (k, y) = (l.k, l.y);
    hud_art::draw(
        l.slot,
        l.icon(),
        (0..HOTBAR_SLOTS).map(|i| (if i == selected { Art::SelectedSlot } else { Art::Slot }, l.slot_x(i), y)),
    );
    let items = || (0..HOTBAR_SLOTS).filter_map(|i| Some((inventory.slots[i]?, l.slot_x(i))));
    let icon = (38.0 * k).round();
    let (dx, dy) = (((l.slot - icon) / 2.0).round(), (6.0 * k).round());
    draw_cube_icons(atlas, icon, items().filter(|(s, _)| is_cube_icon(s.id)).map(|(s, x)| (s.id, x + dx, y + dy)));
    for (s, x) in items().filter(|(s, _)| !is_cube_icon(s.id)) {
        // draw_item_glyph kutunun kenarinda pay birakir
        let grow = icon * GLYPH_PAD / (1.0 - 2.0 * GLYPH_PAD);
        draw_item_glyph(s.id, x + dx - grow, y + dy - grow, icon + 2.0 * grow);
    }
    for (s, x) in items() {
        draw_durability(s, x + dx, y + dy + icon + 1.0, icon, (4.0 * k).max(2.0));
    }
    for (i, key) in KEY_LABELS.iter().enumerate() {
        let px = 20.0 * k;
        let x = l.slot_x(i) + (l.slot - serif::width(key, px, Weight::Regular)) / 2.0;
        serif::draw(key, x, y + l.slot - 17.0 * k, px, Weight::Regular, if i == selected { 1.0 } else { 0.87 }, 1.0);
    }
    for (s, x) in items().filter(|(s, _)| s.count > 1) {
        let (count, px) = (s.count.to_string(), 21.0 * k);
        let x = x + l.slot - 7.0 * k - serif::width(&count, px, Weight::Bold);
        serif::draw(&count, x, y + 15.0 * k, px, Weight::Bold, 1.0, 1.0);
    }
    // Secilen esyanin ismi, can cubugunun ustunde belirir ve sonra kaybolur
    if let Some(id) = inventory.selected_block(selected).filter(|_| name_timer > 0.0) {
        let (label, px) = (block_name(id), 28.0 * k);
        let x = (screen_width() - serif::width(label, px, Weight::Regular)) / 2.0;
        serif::draw(label, x, y - 10.0 - HEALTH_BAR_H - 18.0 * k, px, Weight::Regular, name_timer.min(1.0), 1.0);
    }
}

/// Tokluk simgesinin kutusu (piksel)
pub const HUD_ICON_BOX: f32 = 22.0;
/// Iki simgenin sol kenarlari arasi
pub const HUD_ICON_STEP: f32 = 40.0;

/// Simge satiri: grubun [gx0, gx1] araligina ortali `count` simge, ustu
/// `frame_top` olan grup cercevesinin 6 px ustunde. (ilk simgenin x'i, y, kutu, adim)
pub fn icon_row_layout(gx0: f32, gx1: f32, frame_top: f32, count: i32) -> (f32, f32, f32, f32) {
    let n = count.max(1) as f32;
    // Cok simge olursa grubun genisligine sigsin
    let step = HUD_ICON_STEP.min((gx1 - gx0 - HUD_ICON_BOX) / (n - 1.0).max(1.0));
    let row_w = step * (n - 1.0) + HUD_ICON_BOX;
    let x0 = (gx0 + gx1) / 2.0 - row_w / 2.0;
    let y = frame_top - 6.0 - HUD_ICON_BOX;
    (x0.round(), y, HUD_ICON_BOX, step)
}

/// Can cubugunun yuksekligi
const HEALTH_BAR_H: f32 = 22.0;

/// Can cubugu: dolgu can kadar, icinde "10/10". `flash` hasar alinca
/// cerceveyi beyaz yakar; `text` None ise "can / en fazla" yazilir.
pub(super) fn draw_health_box(x: f32, y: f32, w: f32, h: f32, hp: i32, flash: bool, text: Option<&str>) {
    if !theme::draw_skin("health_bar", x, y, w, h) {
        draw_rectangle(x, y, w, h, theme::MAROON);
        draw_rectangle(x + 3.0, y + 3.0, w - 6.0, h - 6.0, Color::new(0.16, 0.05, 0.05, 1.0));
    }
    let fill = (w - 6.0) * (hp as f32 / MAX_HEALTH as f32).clamp(0.0, 1.0);
    if fill > 0.0 && !theme::draw_skin("health_fill", x + 3.0, y + 3.0, fill, h - 6.0) {
        draw_rectangle(x + 3.0, y + 3.0, fill, h - 6.0, Color::new(0.80, 0.13, 0.13, 1.0));
        draw_rectangle(x + 3.0, y + 3.0, fill, (h - 6.0) / 3.0, Color::new(1.0, 0.55, 0.45, 0.45));
    }
    if flash {
        draw_rectangle_lines(x, y, w, h, 6.0, WHITE);
    }
    let own = format!("{}/{}", hp.max(0), MAX_HEALTH);
    let label = text.unwrap_or(&own);
    let tw = theme::text_width(label, 18.0);
    theme::shadow_text(label, (x + (w - tw) / 2.0).round(), y + h / 2.0 + 6.0, 18.0, WHITE);
}

/// Can cubugu: orta (blok) grubunun ustunde, onunla ayni genislikte.
pub fn draw_health_bar(hp: i32, flash: f32) {
    let l = Layout::screen();
    let (hotbar_y, (gx0, gx1)) = (l.y, l.group_edges(1));
    let blink = flash > 0.0 && ((flash * 20.0) as i32) % 2 == 0;
    // Can azalinca cubuk hafifce titrer
    let shake = if hp <= crate::survival::HEALTH_STEP { ((get_time() * 30.0).sin() * 1.5) as f32 } else { 0.0 };
    draw_health_box(gx0, hotbar_y - 10.0 - HEALTH_BAR_H + shake, gx1 - gx0, HEALTH_BAR_H, hp, blink, None);
}

/// Tokluk simge sayisi (her simge 2 puan)
pub const HUNGER_ICONS: i32 = MAX_FOOD / 2;

/// Tokluk satirinin yerlesimi: can cubuguyla ayni yukseklikte, sag grubun
/// (HOTBAR_GROUPS[2]) ustunde ve ortasinda
fn hunger_row_layout() -> (f32, f32, f32, f32) {
    let l = Layout::screen();
    let (gx0, gx1) = l.group_edges(2);
    icon_row_layout(gx0, gx1, l.y - 4.0, HUNGER_ICONS)
}

/// `i`. simgenin dolulugu: 0 bos, 1 yarim, 2 dolu
pub fn hunger_icon_fill(food: i32, i: i32) -> u8 {
    (food - i * 2).clamp(0, 2) as u8
}

/// Tokluk satiri. Tokluk 0'da simgeler titrer. `eating` (0..1) yerken
/// dolacak simge ilerledikce hafifce buyur.
pub fn draw_hunger_bar(food: i32, eating: Option<f32>) {
    let (x0, y, bx, step) = hunger_row_layout();
    let starving = food <= 0;
    let next = (food / 2).clamp(0, HUNGER_ICONS - 1);
    for i in 0..HUNGER_ICONS {
        let x = x0 + i as f32 * step;
        let shake = if starving {
            ((get_time() * 30.0 + i as f64 * 1.7).sin() * 1.5) as f32
        } else {
            0.0
        };
        let grow = match eating {
            Some(p) if i == next => bx * 0.25 * p.clamp(0.0, 1.0),
            _ => 0.0,
        };
        let s = bx + grow;
        draw_hunger_icon(x - grow / 2.0, y + shake - grow / 2.0, s, hunger_icon_fill(food, i));
    }
}

/// Nefes satiri (kafa suyun altindayken): tokluk satirinin ustunde,
/// `full` dolu kabarcik (AIR_BUBBLES uzerinden)
pub fn draw_air_bar(full: i32) {
    let (x0, y, bx, step) = hunger_row_layout();
    let y = y - bx - 4.0;
    for i in 0..crate::survival::AIR_BUBBLES {
        let cx = x0 + i as f32 * step + bx / 2.0;
        let cy = y + bx / 2.0;
        let r = bx * 0.36;
        if i < full {
            draw_circle(cx, cy, r + 1.5, theme::MAROON);
            draw_circle(cx, cy, r, Color::new(0.45, 0.72, 0.95, 1.0));
            draw_circle(cx - r * 0.35, cy - r * 0.35, r * 0.28, Color::new(1.0, 1.0, 1.0, 0.8));
        } else {
            draw_circle_lines(cx, cy, r, 1.5, Color::new(0.45, 0.72, 0.95, 0.35));
        }
    }
}

/// Fare ustundeki yuvanin ortusu
pub(super) fn draw_slot_hover(x: f32, y: f32, size: f32) {
    if !theme::draw_skin("slot_hover", x, y, size, size) {
        draw_rectangle(x, y, size, size, Color::new(1.0, 1.0, 1.0, 0.18));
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
    fn hunger_row_fits_over_right_group() {
        let l = Layout::new(1280.0, 720.0);
        let (rx0, rx1) = l.group_edges(2);
        let (fx, fy, fb, fstep) = icon_row_layout(rx0, rx1, 600.0, HUNGER_ICONS);
        assert!(fy + fb <= 600.0);
        assert!(fx >= rx0 - 1.0 && fx + fstep * (HUNGER_ICONS - 1) as f32 + fb <= rx1 + 1.0);
        assert!(fstep >= fb * 0.9, "simgeler ust uste binmez");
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

    #[test]
    fn hunger_icons_two_points_each_with_halves() {
        assert_eq!(HUNGER_ICONS, 5);
        let fills = |food: i32| (0..HUNGER_ICONS).map(|i| hunger_icon_fill(food, i)).collect::<Vec<_>>();
        assert_eq!(fills(MAX_FOOD), vec![2, 2, 2, 2, 2]);
        assert_eq!(fills(7), vec![2, 2, 2, 1, 0]);
        assert_eq!(fills(1), vec![1, 0, 0, 0, 0]);
        assert_eq!(fills(0), vec![0, 0, 0, 0, 0]);
    }
}
