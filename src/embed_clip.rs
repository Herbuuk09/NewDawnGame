//! Engine'e gomulu oyunda fare (Unity'deki Game gorunumu gibi).
//!
//! Normalde macroquad imleci yakalarken pencerenin alanini bir kez kilitler
//! (ClipCursor). Gomulu pencerede bu alan eskir (pencere sonradan baska
//! pencerenin icine tasinir) ve Windows odak degisince kilidi kaldirir; fare
//! oyunun disina kacar. `--embedded` ile acilan oyun bu yuzden her karede:
//! oynarken ve odak kendisindeyse fareyi kendi alanina kilitler, degilse
//! (menu, envanter, ESC, baska yere tiklandi) kilidi birakir.
//!
//! Bakis: Windows ham fare girdisini (WM_INPUT) yalnizca on plandaki
//! pencerenin surecine verir; gomulu oyunda on planda engine vardir, oyun
//! hic fare hareketi almaz (olculdu: yaw hic degismiyordu). Bu yuzden gomulu
//! oyun bakisi kendisi olcer: imlec her kare ortaya alinir, bir sonraki
//! karede ortadan ne kadar kaydigi bakis hareketidir (`take_look_delta`).
//!
//! Odak: oyuna tiklama dogrudan oyunun penceresine gider (engine gormez) ve
//! Windows cocuk pencereye kendiliginden klavye odagi vermez; oyun tiklaninca
//! odagi kendisi alir (`focus_on_click`).
//!
//! Tani: `ND_MOUSE_LOG=<dosya>` ile oyun yarim saniyede bir fare durumunu
//! yazar (`debug_log`).
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static CLIPPED: AtomicBool = AtomicBool::new(false);
/// Odak gidince kilit bir kez birakildi mi (her kare birakip baska
/// uygulamalarin kilidini bozmamak icin)
static RELEASED: AtomicBool = AtomicBool::new(false);
/// Imlecin en son konuldugu orta nokta (ekran pikseli)
static CENTER: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// Tani: olculen toplam hareket ve okuma sayisi
static DBG_SUM: Mutex<(f32, f32, u32)> = Mutex::new((0.0, 0.0, 0));
/// Tani: (tik gorulen kare sayisi, son SetFocus sonucu, son hata, hedef pencere)
static DBG_FOCUS: Mutex<(u32, isize, u32, isize)> = Mutex::new((0, 0, 0, 0));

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
        pub fn SetFocus(h: isize) -> isize;
        pub fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
        pub fn GetClientRect(h: isize, r: *mut Rect) -> i32;
        pub fn ClientToScreen(h: isize, p: *mut Point) -> i32;
        pub fn ClipCursor(r: *const Rect) -> i32;
        pub fn SetCursorPos(x: i32, y: i32) -> i32;
        pub fn GetCursorPos(p: *mut Point) -> i32;
        pub fn WindowFromPoint(p: Point) -> isize;
        pub fn GetForegroundWindow() -> isize;
        pub fn GetAncestor(h: isize, flags: u32) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLastError() -> u32;
    }
}

/// Odakli pencere bu surecin mi VE kullanici gercekten onunla mi calisiyor?
/// Oyleyse o pencere.
///
/// GetFocus yalnizca "bu girdi kuyrugunda odak kimde" der; engine arka
/// plandayken (kullanici tarayicida) da oyunun penceresini dondurur. Olculdu:
/// on planda Edge varken oyun focus=true sanip imleci kendi alanina
/// kilitliyordu. Bu yuzden pencerenin en ust atasi (engine) on plandaki
/// pencere olmali.
#[cfg(windows)]
fn own_focus() -> Option<isize> {
    let h = unsafe { win::GetFocus() };
    if h == 0 {
        return None;
    }
    let mut pid = 0u32;
    unsafe { win::GetWindowThreadProcessId(h, &mut pid) };
    if pid != std::process::id() {
        return None;
    }
    let root = unsafe { win::GetAncestor(h, 2) }; // GA_ROOT
    (root != 0 && root == unsafe { win::GetForegroundWindow() }).then_some(h)
}

/// Pencerenin ic alani ekran pikseliyle (bos alansa None)
#[cfg(windows)]
fn client_screen_rect(h: isize) -> Option<win::Rect> {
    let mut r = win::Rect::default();
    unsafe { win::GetClientRect(h, &mut r) };
    let mut a = win::Point { x: r.left, y: r.top };
    let mut b = win::Point { x: r.right, y: r.bottom };
    unsafe {
        win::ClientToScreen(h, &mut a);
        win::ClientToScreen(h, &mut b);
    }
    let s = win::Rect { left: a.x, top: a.y, right: b.x, bottom: b.y };
    (s.right > s.left && s.bottom > s.top).then_some(s)
}

#[cfg(windows)]
fn center_of(s: &win::Rect) -> (i32, i32) {
    ((s.left + s.right) / 2, (s.top + s.bottom) / 2)
}

/// Oyunun penceresine tiklaninca klavye / fare odagini oyuna al. Her kare.
pub fn focus_on_click(clicked: bool) {
    #[cfg(windows)]
    {
        if !clicked {
            return;
        }
        if let Ok(mut d) = DBG_FOCUS.lock() {
            d.0 += 1;
        }
        if own_focus().is_some() {
            return;
        }
        let mut p = win::Point { x: 0, y: 0 };
        if unsafe { win::GetCursorPos(&mut p) } == 0 {
            return;
        }
        let h = unsafe { win::WindowFromPoint(p) };
        let mut pid = 0u32;
        unsafe { win::GetWindowThreadProcessId(h, &mut pid) };
        if h != 0 && pid == std::process::id() {
            let res = unsafe { win::SetFocus(h) };
            let err = unsafe { win::GetLastError() };
            if let Ok(mut d) = DBG_FOCUS.lock() {
                d.1 = res;
                d.2 = err;
                d.3 = h;
            }
        } else if let Ok(mut d) = DBG_FOCUS.lock() {
            d.3 = -h;
        }
    }
    #[cfg(not(windows))]
    let _ = clicked;
}

/// Her kare cagrilir. `want`: oyuncu oynuyor (imlec yakalanmis olmali).
pub fn keep_cursor_inside(want: bool) {
    #[cfg(windows)]
    {
        if let Some(screen) = own_focus().filter(|_| want).and_then(client_screen_rect) {
            // Kilit + imleci ortada tut: Windows kilidi kaldirsa da fare
            // disari kacmaz; bakis ortadan kaymadan olculur
            let c = center_of(&screen);
            unsafe {
                win::ClipCursor(&screen);
                win::SetCursorPos(c.0, c.1);
            }
            if let Ok(mut cen) = CENTER.lock() {
                *cen = Some(c);
            }
            CLIPPED.store(true, Ordering::Relaxed);
            RELEASED.store(false, Ordering::Relaxed);
            return;
        }
        // Kilit birakilir: bizim koydugumuz ya da macroquad'in imleci
        // yakalarken koydugu (oyun "oynuyorum" sanip baska uygulamaya
        // gecildiginde fare oyun alanina hapsolmasin). Gecis basina bir kez.
        if CLIPPED.swap(false, Ordering::Relaxed) || (want && !RELEASED.swap(true, Ordering::Relaxed)) {
            unsafe { win::ClipCursor(std::ptr::null()) };
        }
        if let Ok(mut cen) = CENTER.lock() {
            *cen = None;
        }
    }
    #[cfg(not(windows))]
    let _ = want;
}

/// Son ortalamadan beri farenin hareketi (ekran pikseli). Fare kilitli
/// degilse ya da pencere bu arada tasindiysa None (bakis yok).
pub fn take_look_delta() -> Option<(f32, f32)> {
    #[cfg(windows)]
    {
        if !CLIPPED.load(Ordering::Relaxed) {
            return None;
        }
        let c = (*CENTER.lock().ok()?)?;
        // Pencere tasindi / boyutlandi (engine yerlestiriyor): imlec eski
        // ortada kalir, bu fark bakis degildir
        let now = own_focus().and_then(client_screen_rect).map(|s| center_of(&s));
        if now != Some(c) {
            return None;
        }
        let mut p = win::Point { x: c.0, y: c.1 };
        if unsafe { win::GetCursorPos(&mut p) } == 0 {
            return None;
        }
        let d = ((p.x - c.0) as f32, (p.y - c.1) as f32);
        if let Ok(mut s) = DBG_SUM.lock() {
            s.0 += d.0;
            s.1 += d.1;
            s.2 += 1;
        }
        Some(d)
    }
    #[cfg(not(windows))]
    None
}

/// Tani: `ND_MOUSE_LOG=<dosya>` varsa yarim saniyede bir fare durumunu yazar
pub fn debug_log(playing: bool, yaw: f32, pitch: f32) {
    static LAST: Mutex<f64> = Mutex::new(0.0);
    let Some(path) = std::env::var_os("ND_MOUSE_LOG") else {
        return;
    };
    let now = macroquad::time::get_time();
    let Ok(mut last) = LAST.lock() else {
        return;
    };
    if now - *last < 0.5 {
        return;
    }
    *last = now;
    #[cfg(windows)]
    let focus = own_focus().is_some();
    #[cfg(not(windows))]
    let focus = false;
    let sum = DBG_SUM.lock().map(|s| *s).unwrap_or_default();
    let fo = DBG_FOCUS.lock().map(|s| *s).unwrap_or_default();
    #[cfg(windows)]
    let fg = unsafe { win::GetForegroundWindow() };
    #[cfg(not(windows))]
    let fg = 0;
    let line = format!(
        "{now:.1} playing={playing} focus={focus} clipped={} yaw={yaw:.3} pitch={pitch:.3} sum={sum:?} tik/sonuc/hata/hedef={fo:?} fg={fg}\n",
        CLIPPED.load(Ordering::Relaxed)
    );
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}
