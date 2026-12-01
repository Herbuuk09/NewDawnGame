//! Engine'e gomulu oyunda fareyi oyun alaninda tutar (Unity'deki Game
//! gorunumu gibi).
//!
//! Normalde macroquad imleci yakalarken pencerenin alanini bir kez kilitler
//! (ClipCursor). Gomulu pencerede bu alan eskir (pencere sonradan baska
//! pencerenin icine tasinir) ve Windows odak degisince kilidi kaldirir; fare
//! oyunun disina kacar. `--embedded` ile acilan oyun bu yuzden her karede:
//! oynarken ve odak kendisindeyse fareyi kendi alanina kilitler, degilse
//! (menu, envanter, ESC, baska yere tiklandi) kilidi birakir.
use std::sync::atomic::{AtomicBool, Ordering};

static CLIPPED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
mod win {
    #[repr(C)]
    #[derive(Default)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }
    #[repr(C)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn GetFocus() -> isize;
        pub fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
        pub fn GetClientRect(h: isize, r: *mut Rect) -> i32;
        pub fn ClientToScreen(h: isize, p: *mut Point) -> i32;
        pub fn ClipCursor(r: *const Rect) -> i32;
        pub fn SetCursorPos(x: i32, y: i32) -> i32;
    }
}

/// Odakli pencere bu surecin mi? Oyleyse o pencere
#[cfg(windows)]
fn own_focus() -> Option<isize> {
    let h = unsafe { win::GetFocus() };
    if h == 0 {
        return None;
    }
    let mut pid = 0u32;
    unsafe { win::GetWindowThreadProcessId(h, &mut pid) };
    (pid == std::process::id()).then_some(h)
}

/// Her kare cagrilir. `want`: oyuncu oynuyor (imlec yakalanmis olmali).
pub fn keep_cursor_inside(want: bool) {
    #[cfg(windows)]
    {
        if let Some(h) = own_focus().filter(|_| want) {
            let mut r = win::Rect::default();
            unsafe { win::GetClientRect(h, &mut r) };
            let mut a = win::Point { x: r.left, y: r.top };
            let mut b = win::Point { x: r.right, y: r.bottom };
            unsafe {
                win::ClientToScreen(h, &mut a);
                win::ClientToScreen(h, &mut b);
            }
            let screen = win::Rect { left: a.x, top: a.y, right: b.x, bottom: b.y };
            if screen.right > screen.left && screen.bottom > screen.top {
                // Kilit + imleci ortada tut: Windows kilidi kaldirsa da fare
                // disari kacmaz; bakis ham fare hareketinden okunur
                unsafe {
                    win::ClipCursor(&screen);
                    win::SetCursorPos((screen.left + screen.right) / 2, (screen.top + screen.bottom) / 2);
                }
                CLIPPED.store(true, Ordering::Relaxed);
            }
            return;
        }
        if CLIPPED.swap(false, Ordering::Relaxed) {
            unsafe { win::ClipCursor(std::ptr::null()) };
        }
    }
    #[cfg(not(windows))]
    let _ = want;
}
