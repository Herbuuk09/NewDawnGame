// ======================= EKRAN MODU / COZUNURLUK =======================
// 0 = Tam ekran, 1 = Pencereli tam ekran (cercevesiz), 2 = Cerceveli pencere
use macroquad::prelude::*;

pub const DISPLAY_MODE_NAMES: [&str; 3] = ["Tam ekran", "Pencereli tam ekran", "Çerçeveli pencere"];

/// Bilinen tum yaygin cozunurlukler. (0, 0) = Yerel (ekranin kendi cozunurlugu).
const ALL_RESOLUTIONS: [(u32, u32); 26] = [
    (0, 0),
    (640, 480),
    (800, 600),
    (1024, 576),
    (1024, 768),
    (1152, 648),
    (1152, 864),
    (1176, 664),
    (1280, 720),
    (1280, 768),
    (1280, 800),
    (1280, 960),
    (1280, 1024),
    (1360, 768),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1600, 1024),
    (1600, 1200),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2560, 1440),
    (3440, 1440),
    (3840, 2160),
];

/// Pencereli modda "Yerel" secilince kullanilan pencere boyutu
pub const DEFAULT_WINDOW: (u32, u32) = (1280, 720);

#[cfg(all(windows, target_pointer_width = "64"))]
mod win {
    #[link(name = "user32")]
    extern "system" {
        pub fn GetActiveWindow() -> isize;
        pub fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
        pub fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        pub fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        pub fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        pub fn GetSystemMetrics(index: i32) -> i32;
    }

    pub const GWL_STYLE: i32 = -16;
    pub const WS_OVERLAPPEDWINDOW: isize = 0x00CF_0000;
    pub const WS_POPUP: isize = 0x8000_0000u32 as i32 as isize;
    pub const WS_VISIBLE: isize = 0x1000_0000;
    pub const SWP_NOZORDER: u32 = 0x0004;
    pub const SWP_FRAMECHANGED: u32 = 0x0020;
    pub const SWP_SHOWWINDOW: u32 = 0x0040;

    pub fn window_handle() -> isize {
        unsafe {
            let h = GetActiveWindow();
            if h != 0 {
                return h;
            }
            let title: Vec<u16> = "New Dawn\0".encode_utf16().collect();
            FindWindowW(std::ptr::null(), title.as_ptr())
        }
    }
}

/// Monitorun cozunurlugu (yalnizca Windows'ta bilinir)
pub fn monitor_size() -> Option<(u32, u32)> {
    #[cfg(all(windows, target_pointer_width = "64"))]
    {
        let (w, h) = unsafe { (win::GetSystemMetrics(0), win::GetSystemMetrics(1)) };
        if w > 0 && h > 0 {
            return Some((w as u32, h as u32));
        }
    }
    None
}

/// Monitore sigan tum cozunurlukler; ilk eleman her zaman "Yerel"
pub fn available_resolutions() -> Vec<(u32, u32)> {
    let monitor = monitor_size();
    let mut list: Vec<(u32, u32)> = ALL_RESOLUTIONS
        .iter()
        .cloned()
        .filter(|&(w, h)| match monitor {
            Some((mw, mh)) => (w, h) == (0, 0) || (w <= mw && h <= mh),
            None => true,
        })
        .collect();
    // Monitorun kendi cozunurlugu listede yoksa ekle
    if let Some(m) = monitor {
        if !list.contains(&m) {
            list.push(m);
            list[1..].sort();
        }
    }
    list
}

pub fn resolution_label(res: (u32, u32), mode: usize) -> String {
    if res == (0, 0) {
        if mode == 2 {
            format!("Varsayılan ({}x{})", DEFAULT_WINDOW.0, DEFAULT_WINDOW.1)
        } else {
            "Yerel".to_string()
        }
    } else {
        format!("{}x{}", res.0, res.1)
    }
}

/// Cercevesiz, ekrani kaplayan pencere (Pencereli tam ekran)
pub fn make_borderless() {
    #[cfg(all(windows, target_pointer_width = "64"))]
    unsafe {
        let h = win::window_handle();
        if h == 0 {
            return;
        }
        let style = win::GetWindowLongPtrW(h, win::GWL_STYLE);
        let new_style = (style & !win::WS_OVERLAPPEDWINDOW) | win::WS_POPUP | win::WS_VISIBLE;
        win::SetWindowLongPtrW(h, win::GWL_STYLE, new_style);
        let (w, hh) = (win::GetSystemMetrics(0), win::GetSystemMetrics(1));
        win::SetWindowPos(
            h,
            0,
            0,
            0,
            w,
            hh,
            win::SWP_NOZORDER | win::SWP_FRAMECHANGED | win::SWP_SHOWWINDOW,
        );
    }
    #[cfg(not(all(windows, target_pointer_width = "64")))]
    set_fullscreen(true);
}

/// Pencereye cerceveyi geri ver
fn restore_frame() {
    #[cfg(all(windows, target_pointer_width = "64"))]
    unsafe {
        let h = win::window_handle();
        if h == 0 {
            return;
        }
        let style = win::GetWindowLongPtrW(h, win::GWL_STYLE);
        if style & win::WS_POPUP == 0 {
            return; // zaten cerceveli
        }
        let new_style = (style & !win::WS_POPUP) | win::WS_OVERLAPPEDWINDOW | win::WS_VISIBLE;
        win::SetWindowLongPtrW(h, win::GWL_STYLE, new_style);
        win::SetWindowPos(
            h,
            0,
            80,
            80,
            DEFAULT_WINDOW.0 as i32,
            DEFAULT_WINDOW.1 as i32,
            win::SWP_NOZORDER | win::SWP_FRAMECHANGED | win::SWP_SHOWWINDOW,
        );
    }
}

/// Ekran modunu uygular. Pencereli tam ekran icin kac kare sonra
/// cercevesiz yapilmasi gerektigini dondurur (miniquad'in kendi
/// istegi once islensin diye birkac kare beklenir).
pub fn apply_display(mode: usize, res: (u32, u32)) -> u32 {
    // Panelde pencerenin yerini ve boyunu panel.rs belirler
    if crate::panel::active() {
        return 0;
    }
    match mode {
        0 => {
            restore_frame();
            set_fullscreen(true);
            0
        }
        1 => {
            set_fullscreen(false);
            3
        }
        _ => {
            restore_frame();
            set_fullscreen(false);
            let (w, h) = if res == (0, 0) { DEFAULT_WINDOW } else { res };
            request_new_screen_size(w as f32, h as f32);
            0
        }
    }
}

/// Oynarken imleci yakala / birak. Panelde yakalamayi sayfa yapar: gercek
/// imlec ekran disindaki pencereye kilitlenmesin.
pub fn grab_cursor(grab: bool) {
    if !crate::panel::active() {
        set_cursor_grab(grab);
    }
}

// ======================= KARE HIZI SINIRI =======================
/// Windows'un zamanlayici cozunurlugunu 1 ms'ye ceker. Varsayilan ~15.6 ms'de
/// `sleep` hedefi asar: FPS siniri titrer ya da ayarlanandan dusuk kalir.
pub fn enable_precise_sleep() {
    #[cfg(windows)]
    {
        #[link(name = "winmm")]
        extern "system" {
            fn timeBeginPeriod(period: u32) -> u32;
        }
        unsafe {
            timeBeginPeriod(1);
        }
    }
}

/// `last_frame`'den bu yana `1 / cap` saniye gecene kadar bekler. Cogunu uyuyarak,
/// son milisaniyeyi kisa bekleyislerle gecirir (islemciyi bosuna yakmadan).
pub fn wait_for_frame_cap(last_frame: std::time::Instant, cap: u32) {
    use std::time::Duration;
    if cap == 0 {
        return;
    }
    let target = Duration::from_secs_f64(1.0 / cap as f64);
    loop {
        let elapsed = last_frame.elapsed();
        if elapsed >= target {
            break;
        }
        let rest = target - elapsed;
        if rest > Duration::from_millis(1) {
            std::thread::sleep(rest - Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
}