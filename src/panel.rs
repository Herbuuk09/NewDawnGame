//! Panel modu (`--panel <port>`): oyunu tarayicida / Claude'un yan panelinde
//! gelistirirken oynamak icin.
//!
//! Oyun normal calisir ama penceresi ekranin disinda durur. Goruntusu yalnizca
//! bu bilgisayardan (127.0.0.1) acilan kucuk bir sayfaya gider; sayfadaki fare
//! ve tuslar SADECE oyunun kendi penceresine mesaj olarak birakilir. Gercek
//! imlec, klavye ve baska pencereler hic etkilenmez (SendInput / SetCursorPos
//! yok). Modeller ve secili kaynak paketi diskte degisince kendiliginden
//! yeniden yuklenir. Ayar dosyasina yazilmaz.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Panel modunda acilan dunya: oyuncunun kendi dunyalarina dokunulmaz
pub const WORLD_NAME: &str = "Panel Testi";
/// Panele saniyede en fazla bu kadar kare gider; oyun da bundan hizli donmez
pub const FPS: u32 = 60;
const PAGE: &str = include_str!("panel.html");

struct Frame {
    n: u64,
    w: u32,
    h: u32,
    capture: bool,
    rgba: Arc<Vec<u8>>,
}

static FRAME: Mutex<Option<Frame>> = Mutex::new(None);
static NEW_FRAME: Condvar = Condvar::new();
static LOOK: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));
/// Panelin son kare istegi (kimse bakmiyorsa ekran okunmaz)
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);
/// Oyun baska surecte suruyor: port birakilir (bkz. `stop`)
static STOPPED: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static PREVIOUS: AtomicIsize = AtomicIsize::new(0);

pub fn active() -> bool {
    crate::paths::launch_args().panel.is_some()
}

/// Pencere ekranin disinda mi durur: panel ya da gizli olcum
fn hidden() -> bool {
    active() || crate::paths::launch_args().bench.as_ref().is_some_and(|b| b.hidden)
}

#[cfg(windows)]
mod win {
    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> isize;
        pub fn SetForegroundWindow(h: isize) -> i32;
        pub fn EnumThreadWindows(thread: u32, f: extern "system" fn(isize, isize) -> i32, l: isize) -> i32;
        pub fn IsWindowVisible(h: isize) -> i32;
        pub fn SetWindowLongPtrW(h: isize, index: i32, value: isize) -> isize;
        pub fn SetWindowPos(h: isize, after: isize, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> i32;
        pub fn PostMessageW(h: isize, msg: u32, w: usize, l: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentThreadId() -> u32;
    }
    pub extern "system" fn first_visible(h: isize, out: isize) -> i32 {
        unsafe {
            if IsWindowVisible(h) == 0 {
                return 1;
            }
            *(out as *mut isize) = h;
        }
        0
    }
}

/// Pencere acilmadan once: odagi sonra geri verebilmek icin on plandaki pencere
pub fn before_window() {
    #[cfg(windows)]
    if hidden() {
        PREVIOUS.store(unsafe { win::GetForegroundWindow() }, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn move_away() {
    let (w, h) = crate::paths::launch_args().resolution.filter(|_| !active()).unwrap_or((1280, 720));
    unsafe {
        let mut window = 0isize;
        win::EnumThreadWindows(win::GetCurrentThreadId(), win::first_visible, &mut window as *mut isize as isize);
        if window != 0 {
            // Cercevesiz, gorev cubugunda gorunmez, tiklamayla etkinlesmez
            win::SetWindowLongPtrW(window, -16, 0x9000_0000u32 as i32 as isize); // WS_POPUP | WS_VISIBLE
            win::SetWindowLongPtrW(window, -20, 0x0800_0080); // WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
            win::SetWindowPos(window, 0, -30000, -30000, w as i32, h as i32, 0x0034); // NOZORDER | NOACTIVATE | FRAMECHANGED
            WINDOW.store(window, Ordering::Relaxed);
            let prev = PREVIOUS.load(Ordering::Relaxed);
            if prev != 0 {
                win::SetForegroundWindow(prev);
            }
        }
    }
}

/// Pencere acilinca: ekranin disina al, odagi geri ver, sunucuyu baslat
pub fn start() {
    #[cfg(windows)]
    if hidden() {
        move_away();
    }
    let Some(port) = crate::paths::launch_args().panel else {
        return;
    };
    // Kart degisiminde eski surec portu yeni birakiyor olabilir
    let mut listener = TcpListener::bind(("127.0.0.1", port));
    for _ in 0..if crate::gpu::inherited().is_some() { 100 } else { 0 } {
        if listener.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        listener = TcpListener::bind(("127.0.0.1", port));
    }
    match listener {
        Ok(l) => {
            println!("New Dawn panel: http://localhost:{port}");
            std::thread::spawn(move || {
                for s in l.incoming().flatten() {
                    if STOPPED.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::spawn(move || {
                        let _ = serve(s, port);
                    });
                }
            });
        }
        Err(e) => {
            eprintln!("Panel portu acilamadi ({port}): {e}");
            std::process::exit(1);
        }
    }
}

/// Portu birakir: oyunun yeni sureci ayni sayfadan surer
pub fn stop() {
    STOPPED.store(true, Ordering::Relaxed);
    if let Some(port) = crate::paths::launch_args().panel {
        // Bekleyen `accept` bu baglantiyla uyanir
        let _ = TcpStream::connect(("127.0.0.1", port));
    }
}

/// Son kareden beri paneldeki bakis hareketi
pub fn take_look_delta() -> (f32, f32) {
    LOOK.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
}

/// Kare sonunda: panel bekliyorsa ekrani okuyup verir. `capture`: oyuncu
/// oynuyor (sayfa fareyi yakalar), degilse menu / envanter acik.
pub fn publish(capture: bool) {
    let watched = || WANTED.lock().is_ok_and(|w| w.is_some_and(|t| t.elapsed() < Duration::from_millis(300)));
    if !active() || !watched() {
        return;
    }
    let mut gl = unsafe { macroquad::prelude::get_internal_gl() };
    // Siradaki arayuz cizimleri once ekrana gitsin
    gl.flush();
    let (w, h) = macroquad::miniquad::window::screen_size();
    let (w, h) = (w as usize, h as usize);
    let mut px = vec![0u8; w * h * 4];
    unsafe {
        use macroquad::miniquad::gl::*;
        let mut previous: GLint = 0;
        glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut previous);
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        glReadPixels(0, 0, w as i32, h as i32, GL_RGBA, GL_UNSIGNED_BYTE, px.as_mut_ptr() as *mut _);
        glBindFramebuffer(GL_FRAMEBUFFER, previous as GLuint);
    }
    // OpenGL alttan baslar
    let mut out = Vec::with_capacity(px.len());
    for row in px.chunks_exact(w * 4).rev() {
        out.extend_from_slice(row);
    }
    for a in out.iter_mut().skip(3).step_by(4) {
        *a = 255;
    }
    if let Ok(mut f) = FRAME.lock() {
        let n = f.as_ref().map_or(1, |f| f.n + 1);
        *f = Some(Frame { n, w: w as u32, h: h as u32, capture, rgba: Arc::new(out) });
        NEW_FRAME.notify_all();
    }
}

// ======================= SUNUCU =======================
/// Istek bu bilgisayardaki panel sayfasindan mi (baska bir site oyunu
/// suremesin / goruntusunu alamasin)
fn allowed(host: &str, origin: Option<&str>, port: u16) -> bool {
    let names = [format!("localhost:{port}"), format!("127.0.0.1:{port}")];
    names.iter().any(|n| n == host) && origin.is_none_or(|o| names.iter().any(|n| o == format!("http://{n}")))
}

fn respond(s: &mut TcpStream, status: &str, kind: &str, extra: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{extra}\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body)
}

fn serve(mut s: TcpStream, port: u16) -> std::io::Result<()> {
    s.set_nodelay(true)?;
    let mut r = BufReader::new(s.try_clone()?);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 || STOPPED.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut words = line.split_whitespace();
        let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
        let (mut len, mut host, mut origin) = (0usize, String::new(), None);
        loop {
            let mut h = String::new();
            if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                match k.to_ascii_lowercase().as_str() {
                    "content-length" => len = v.trim().parse().unwrap_or(0),
                    "host" => host = v.trim().to_string(),
                    "origin" => origin = Some(v.trim().to_string()),
                    _ => {}
                }
            }
        }
        if len > 1 << 20 || !allowed(&host, origin.as_deref(), port) {
            return respond(&mut s, "403 Forbidden", "text/plain", "Connection: close\r\n", b"");
        }
        let mut body = vec![0u8; len];
        r.read_exact(&mut body)?;
        match (method.as_str(), path.split('?').next().unwrap_or("")) {
            ("GET", "/") => respond(&mut s, "200 OK", "text/html; charset=utf-8", "", PAGE.as_bytes())?,
            ("GET", "/frame") => {
                let after = path.split_once("after=").and_then(|(_, n)| n.parse::<u64>().ok()).unwrap_or(0);
                match wait_frame(after) {
                    Some((n, w, h, cap, px)) => {
                        let extra = format!("X-N: {n}\r\nX-W: {w}\r\nX-H: {h}\r\nX-Capture: {}\r\n", cap as u8);
                        respond(&mut s, "200 OK", "application/octet-stream", &extra, &px)?
                    }
                    None => respond(&mut s, "204 No Content", "text/plain", "", b"")?,
                }
            }
            ("POST", "/input") => {
                for l in String::from_utf8_lossy(&body).lines() {
                    input(l);
                }
                respond(&mut s, "204 No Content", "text/plain", "", b"")?
            }
            _ => respond(&mut s, "404 Not Found", "text/plain", "", b"")?,
        }
    }
}

type Shot = (u64, u32, u32, bool, Arc<Vec<u8>>);

/// `after`dan yeni kareyi bekler (2 sn'de gelmezse None: sayfa yeniden ister)
fn wait_frame(after: u64) -> Option<Shot> {
    let until = Instant::now() + Duration::from_secs(2);
    *WANTED.lock().ok()? = Some(Instant::now());
    let mut f = FRAME.lock().ok()?;
    // Oyun yeniden baslatildiysa sayfanin numarasi buyuk kalir: esit degil yeter
    loop {
        if let Some(f) = f.as_ref().filter(|f| f.n != after) {
            return Some((f.n, f.w, f.h, f.capture, f.rgba.clone()));
        }
        let left = until.checked_duration_since(Instant::now())?;
        f = NEW_FRAME.wait_timeout(f, left).ok()?.0;
    }
}

/// Sayfadan gelen bir girdi satiri -> oyunun penceresine mesaj
fn input(line: &str) {
    let mut w = line.split_whitespace();
    let kind = w.next().unwrap_or("");
    let v: Vec<f32> = w.filter_map(|x| x.parse().ok()).filter(|x: &f32| x.is_finite()).collect();
    let (a, b) = (v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0));
    if kind == "d" {
        if let Ok(mut l) = LOOK.lock() {
            l.0 += a;
            l.1 += b;
        }
        return;
    }
    #[cfg(windows)]
    {
        let h = WINDOW.load(Ordering::Relaxed);
        if h == 0 {
            return;
        }
        let post = |msg: u32, wp: usize, lp: isize| unsafe {
            win::PostMessageW(h, msg, wp, lp);
        };
        let down = b != 0.0;
        match kind {
            "m" => post(0x0200, 0, ((b as i16 as u16 as isize) << 16) | a as i16 as u16 as isize),
            "b" => {
                let base = [0x0201, 0x0207, 0x0204][(a as usize).min(2)];
                post(base + !down as u32, 0, 0)
            }
            "w" => post(0x020A, (a as i16 as u16 as usize) << 16, 0),
            // Sanal tus 0: Windows ayrica harf uretmez, harfler "c" ile gelir
            "k" => {
                let scan = (a as u32 & 0x1FF) as isize;
                let up = if down { 0 } else { 0xC000_0000u32 as isize };
                post(if down { 0x0100 } else { 0x0101 }, 0, (scan << 16) | up | 1)
            }
            "c" => post(0x0102, a as usize, 1),
            "s" => {
                let (cw, ch) = ((a as i32).clamp(480, 1920), (b as i32).clamp(320, 1200));
                unsafe { win::SetWindowPos(h, 0, -30000, -30000, cw, ch, 0x4014) }; // ASYNC | NOACTIVATE | NOZORDER
            }
            _ => {}
        }
    }
}

// ======================= CANLI DOSYALAR =======================
/// Klasordeki dosyalarin en yeni degisim ani ve sayisi (alt klasorlerle)
fn stamp(dir: &Path) -> (Option<SystemTime>, usize) {
    let mut out = (None, 0);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        let (t, n) = if m.is_dir() { stamp(&e.path()) } else { (m.modified().ok(), 1) };
        out = (out.0.max(t), out.1 + n);
    }
    out
}

/// Diskte degisen klasorleri bulur (saniyede bir bakar)
pub struct Watch {
    checked: Instant,
    dirs: Vec<(PathBuf, (Option<SystemTime>, usize))>,
}

impl Watch {
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Watch { checked: Instant::now(), dirs: dirs.into_iter().map(|d| (d.clone(), stamp(&d))).collect() }
    }

    /// Degisen klasorlerin sirasi
    pub fn poll(&mut self) -> Vec<usize> {
        if self.checked.elapsed() < Duration::from_secs(1) {
            return Vec::new();
        }
        self.checked = Instant::now();
        let mut out = Vec::new();
        for (i, (dir, old)) in self.dirs.iter_mut().enumerate() {
            let now = stamp(dir);
            if now != *old {
                *old = now;
                out.push(i);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_local_page_may_drive_the_game() {
        assert!(allowed("localhost:5180", None, 5180));
        assert!(allowed("127.0.0.1:5180", Some("http://127.0.0.1:5180"), 5180));
        assert!(!allowed("localhost:5180", Some("https://ornek.com"), 5180));
        assert!(!allowed("ornek.com", None, 5180), "DNS ile yonlendirilmis site");
        assert!(!allowed("localhost:5180", Some("null"), 5180));
    }

    #[test]
    fn look_motion_accumulates_until_taken() {
        input("d 3 -2");
        input("d 1 1");
        input("d bozuk");
        assert_eq!(take_look_delta(), (4.0, -1.0));
        assert_eq!(take_look_delta(), (0.0, 0.0));
    }
}
