//! Oyun ici gosterge (HUD): nisangah, ust bilgi (biyom + saat), hizli erisim
//! cubugu, kalpler, kirma ilerlemesi, hasar / olum ekrani.
use super::icons::{
    draw_globe_icon, draw_heart_sized, draw_hunger_icon, draw_item_glyph, draw_mic_icon, draw_stack_count,
    HEART_SIZE,
};
use super::widgets::{button, centered_text, UI_MUTED};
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

/// Gunduz gunes, gece ay simgesi
fn draw_sky_icon(x: f32, y: f32, s: f32, day: bool) {
    let c = vec2(x + s / 2.0, y + s / 2.0);
    let r = s * 0.36;
    if day {
        let ray = Color::new(1.0, 0.80, 0.25, 1.0);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let (dx, dy) = (a.cos(), a.sin());
            draw_line(
                c.x + dx * r * 1.15,
                c.y + dy * r * 1.15,
                c.x + dx * r * 1.45,
                c.y + dy * r * 1.45,
                2.5,
                ray,
            );
        }
        draw_circle(c.x, c.y, r + 1.5, theme::MAROON);
        draw_circle(c.x, c.y, r, Color::new(1.0, 0.86, 0.30, 1.0));
        draw_circle(
            c.x - r * 0.3,
            c.y - r * 0.3,
            r * 0.35,
            Color::new(1.0, 0.97, 0.75, 1.0),
        );
    } else {
        // Hilal: ay dairesinden kaydirilmis bir daire cikarilir (arka plan olmadan,
        // satir satir cizilir)
        let (ox, oy, orad) = (c.x + r * 0.45, c.y - r * 0.25, r * 0.85);
        let crescent = |rad: f32, color: Color| {
            let mut yy = c.y - rad;
            while yy < c.y + rad {
                let dy = yy + 0.5 - c.y;
                let half = (rad * rad - dy * dy).max(0.0).sqrt();
                let (a, b) = (c.x - half, c.x + half);
                let ody = yy + 0.5 - oy;
                if ody.abs() < orad {
                    let oh = (orad * orad - ody * ody).sqrt();
                    let (oa, ob) = (ox - oh, ox + oh);
                    if oa > a {
                        draw_rectangle(a, yy, (oa.min(b) - a).max(0.0), 1.0, color);
                    }
                    if ob < b {
                        draw_rectangle(ob.max(a), yy, (b - ob.max(a)).max(0.0), 1.0, color);
                    }
                } else {
                    draw_rectangle(a, yy, b - a, 1.0, color);
                }
                yy += 1.0;
            }
        };
        crescent(r + 1.5, theme::MAROON);
        crescent(r, Color::new(0.95, 0.94, 0.82, 1.0));
    }
}

/// Ekranin ustunde (arka plansiz): biyom adi ve Safak Saati
/// "Gun 3  07:30  Gunduz"
pub fn draw_top_hud(biome: &str, hour: f32, day: u32) {
    let clock = format!("Gün {}  {}", day, crate::daytime::clock_text(hour));
    let phase = crate::daytime::phase_name(hour);
    let icon = 26.0;
    let fs = 22.0;
    let small = 17.0;
    let bw = theme::text_width(biome, fs);
    let cw = theme::text_width(&clock, fs);
    let pw = theme::text_width(phase, small);
    let w1 = icon + 8.0 + bw;
    let w2 = icon + 8.0 + cw + 10.0 + pw;
    let gap = 36.0;
    let x = (screen_width() - (w1 + w2 + gap)) / 2.0;
    let y = 12.0;
    let h = 30.0;
    let x2 = x + w1 + gap;
    // Once iki simge, sonra yazilar: ust uste binmezler; sekil / font gecisi
    // (ayri cizim cagrisi) dort yerine iki kez olur
    draw_globe_icon(x, y + (h - icon) / 2.0, icon);
    draw_sky_icon(x2, y + (h - icon) / 2.0, icon, crate::daytime::is_day(hour));
    theme::shadow_text(biome, x + icon + 8.0, y + 22.0, fs, WHITE);
    theme::shadow_text(&clock, x2 + icon + 8.0, y + 22.0, fs, theme::GOLD);
    theme::shadow_text(
        phase,
        x2 + icon + 8.0 + cw + 10.0,
        y + 21.0,
        small,
        UI_MUTED,
    );
}

// ---------------------------------------------------------------- hizli erisim cubugu
const HOTBAR_SLOT: f32 = 48.0;
const HOTBAR_GAP: f32 = 4.0;
/// Gruplar (alet / blok / diger) arasindaki bosluk
pub(super) const HOTBAR_GROUP_GAP: f32 = 16.0;

pub(super) fn group_of(slot: usize) -> usize {
    HOTBAR_GROUPS
        .iter()
        .position(|&(a, b)| slot >= a && slot < b)
        .unwrap_or(0)
}

/// Cubugun sol ust kosesi (yuvalarin baslangici)
fn hotbar_origin() -> (f32, f32) {
    let total = HOTBAR_SLOTS as f32 * HOTBAR_SLOT
        + (HOTBAR_SLOTS - 3) as f32 * HOTBAR_GAP
        + 2.0 * HOTBAR_GROUP_GAP;
    (
        (screen_width() - total) / 2.0,
        screen_height() - HOTBAR_SLOT - 34.0,
    )
}

fn hotbar_slot_x(slot: usize) -> f32 {
    let (x0, _) = hotbar_origin();
    let g = group_of(slot);
    let inner = slot - g; // gruplar arasinda HOTBAR_GAP yerine grup boslugu var
    x0 + slot as f32 * HOTBAR_SLOT + inner as f32 * HOTBAR_GAP + g as f32 * HOTBAR_GROUP_GAP
}

/// Gruplanmis yuvalar: her grup bordo cerceveli ayri bir kutu.
/// Envanter ekraninda da ayni cizim kullanilir.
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
        // Tuslarla ayni: ilk uc yuva Z X C, sonrakiler 1..8
        let n = match i {
            0 => "Z".to_string(),
            1 => "X".to_string(),
            2 => "C".to_string(),
            _ => (i - 2).to_string(),
        };
        theme::text(&n, x + 4.0, y + 13.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.55));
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
    let (_, y) = hotbar_origin();
    let s = 34.0;
    let x = hotbar_slot_x(HOTBAR_SLOTS - 1) + HOTBAR_SLOT + 18.0;
    let y = y + (HOTBAR_SLOT - s) / 2.0;
    let color = if speaking {
        Color::new(0.45, 0.95, 0.45, 1.0)
    } else {
        Color::new(0.92, 0.90, 0.85, 0.75)
    };
    draw_mic_icon(x, y, s, color);
}

pub fn draw_hotbar(inventory: &Inventory, selected: usize, name_timer: f32) {
    let (_, y) = hotbar_origin();
    draw_slot_group(
        inventory,
        Some(selected),
        hotbar_slot_x,
        y,
        HOTBAR_SLOT,
        None,
    );
    // Secilen esyanin ismi, cubugun ustunde belirir ve sonra kaybolur
    if name_timer > 0.0 {
        if let Some(id) = inventory.selected_block(selected) {
            let a = name_timer.min(1.0);
            let label = block_name(id);
            let tx = screen_width() / 2.0 - theme::text_width(label, 26.0) / 2.0;
            // Blok grubunun ustundeki kalplerin de ustunde kalir
            let ty = y - 48.0;
            theme::text(
                label,
                tx + 2.0,
                ty + 2.0,
                26.0,
                Color::new(0.24, 0.08, 0.07, a),
            );
            theme::text(label, tx, ty, 26.0, Color::new(1.0, 1.0, 1.0, a));
        }
    }
}

/// Gostergedeki kalbin kutusu (cerceve dahil, piksel). Paket dokusu bu
/// boyda cizilir (Default: 22x22).
pub const HUD_HEART_BOX: f32 = 22.0;
/// Iki kalbin sol kenarlari arasi (kutu + 18 px bosluk; eskiden 52)
pub const HUD_HEART_STEP: f32 = 40.0;

/// Kalp satiri: grubun [gx0, gx1] araligina ortali `count` kalp, ustu
/// `top_y` olan grup cercevesinin 6 px ustunde. (ilk kalbin x'i, y, kutu, adim)
pub fn heart_row_layout_for(gx0: f32, gx1: f32, frame_top: f32, count: i32) -> (f32, f32, f32, f32) {
    let n = count.max(1) as f32;
    // Cok kalp olursa grubun genisligine sigsin
    let step = HUD_HEART_STEP.min((gx1 - gx0 - HUD_HEART_BOX) / (n - 1.0).max(1.0));
    let row_w = step * (n - 1.0) + HUD_HEART_BOX;
    let x0 = (gx0 + gx1) / 2.0 - row_w / 2.0;
    let y = frame_top - 6.0 - HUD_HEART_BOX;
    (x0.round(), y, HUD_HEART_BOX, step)
}

/// Kalp satirinin yerlesimi: kalpler blok grubunun (HOTBAR_GROUPS[1]) tam
/// ustunde ve ortasinda. Cubuk ekrana gore ortalandigi icin her ekran
/// genisliginde ayni hizada kalir.
fn heart_row_layout() -> (f32, f32, f32, f32) {
    let (_, hotbar_y) = hotbar_origin();
    let (a, b) = HOTBAR_GROUPS[1];
    let gx0 = hotbar_slot_x(a);
    let gx1 = hotbar_slot_x(b - 1) + HOTBAR_SLOT;
    // Grup cercevesi yuvalardan 4 px yukarida baslar
    heart_row_layout_for(gx0, gx1, hotbar_y - 4.0, MAX_HEALTH)
}

/// Tek kalp (cerceve dahil `bx` boyunda kutuya): once paket dokusu, yoksa kodla
pub(super) fn draw_heart_box(x: f32, y: f32, bx: f32, full: bool, flash: bool) {
    let key = match (full, flash) {
        (true, false) => "heart_full",
        (false, false) => "heart_empty",
        (true, true) => "heart_full_flash",
        (false, true) => "heart_empty_flash",
    };
    if theme::draw_skin(key, x, y, bx, bx) {
        return;
    }
    // Kalp kutunun icinde, cerceve (1.5/18 oraninda) etrafinda
    let size = bx * HEART_SIZE / (HEART_SIZE + 3.0);
    let o = (bx - size) / 2.0;
    let outline = if flash {
        WHITE
    } else {
        Color::new(0.08, 0.02, 0.02, 1.0)
    };
    draw_heart_sized(x, y, bx, outline, false);
    let color = if full {
        Color::new(0.88, 0.1, 0.12, 1.0)
    } else {
        Color::new(0.22, 0.06, 0.06, 1.0)
    };
    draw_heart_sized(x + o, y + o, size, color, false);
}

/// MAX_HEALTH kadar kalp; her kalp 1 can (yarim kalp yok). `flash` > 0 iken
/// (hasar alinca) kalpler beyaz yanip soner.
pub fn draw_health_bar(hp: i32, flash: f32) {
    let (x0, y, bx, step) = heart_row_layout();
    let blink = flash > 0.0 && ((flash * 20.0) as i32) % 2 == 0;
    // Tek kalp kalinca kalpler hafifce titrer
    let low = hp <= 1;
    for i in 0..MAX_HEALTH {
        let x = x0 + i as f32 * step;
        let shake = if low {
            ((get_time() * 30.0 + i as f64 * 1.7).sin() * 1.5) as f32
        } else {
            0.0
        };
        draw_heart_box(x, y + shake, bx, hp > i, blink);
    }
}

/// Tokluk simge sayisi (her simge 2 puan)
pub const HUNGER_ICONS: i32 = MAX_FOOD / 2;

/// Tokluk satirinin yerlesimi: kalplerle ayni yukseklikte, sag grubun
/// (HOTBAR_GROUPS[2]) ustunde ve ortasinda
fn hunger_row_layout() -> (f32, f32, f32, f32) {
    let (_, hotbar_y) = hotbar_origin();
    let (a, b) = HOTBAR_GROUPS[2];
    let gx0 = hotbar_slot_x(a);
    let gx1 = hotbar_slot_x(b - 1) + HOTBAR_SLOT;
    heart_row_layout_for(gx0, gx1, hotbar_y - 4.0, HUNGER_ICONS)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hearts_one_per_hp_centered_over_block_group() {
        // 1280 genislikte blok grubu (oyundaki hesapla)
        let (a, b) = HOTBAR_GROUPS[1];
        let total = HOTBAR_SLOTS as f32 * HOTBAR_SLOT + (HOTBAR_SLOTS - 3) as f32 * HOTBAR_GAP + 2.0 * HOTBAR_GROUP_GAP;
        let x0 = (1280.0 - total) / 2.0;
        let sx = |s: usize| {
            let g = group_of(s);
            x0 + s as f32 * HOTBAR_SLOT + (s - g) as f32 * HOTBAR_GAP + g as f32 * HOTBAR_GROUP_GAP
        };
        let (gx0, gx1) = (sx(a), sx(b - 1) + HOTBAR_SLOT);
        let (hx, hy, bx, step) = heart_row_layout_for(gx0, gx1, 600.0, MAX_HEALTH);
        let n = MAX_HEALTH as f32;
        // Satir grubun ortasinda (yuvarlama payi 1 px)
        let row_mid = hx + (step * (n - 1.0) + bx) / 2.0;
        assert!((row_mid - (gx0 + gx1) / 2.0).abs() <= 1.0);
        // Kalpler yuva adimindan sik ve eskisinden kucuk; ust uste binmez
        assert!(step < HOTBAR_SLOT + HOTBAR_GAP);
        assert!(bx < 24.0 + 3.0 && step >= bx);
        // Grubun disina tasmaz, cercevenin ustunde durur
        assert!(hx >= gx0 && hx + step * (n - 1.0) + bx <= gx1 + 1.0);
        assert!(hy + bx <= 600.0);
        // Cok kalp olsa bile gruba sigar
        let (hx, _, bx, step) = heart_row_layout_for(gx0, gx1, 600.0, 20);
        assert!(hx >= gx0 - 1.0 && hx + step * 19.0 + bx <= gx1 + 1.0);
        // Tokluk satiri: sag grubun ustunde, kalplerle ayni yukseklikte, gruba sigar
        let (a, b) = HOTBAR_GROUPS[2];
        let (rx0, rx1) = (sx(a), sx(b - 1) + HOTBAR_SLOT);
        let (fx, fy, fb, fstep) = heart_row_layout_for(rx0, rx1, 600.0, HUNGER_ICONS);
        assert_eq!(fy, hy);
        assert!(fx >= rx0 - 1.0 && fx + fstep * (HUNGER_ICONS - 1) as f32 + fb <= rx1 + 1.0);
        assert!(fstep >= fb * 0.9, "simgeler ust uste binmez");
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
        "Eşyaların öldüğün yere düştü.",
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
