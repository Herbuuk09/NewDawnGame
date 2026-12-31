//! Ekran karti secimi (dahili / harici). Surucu karti oyun acilirken bir kez
//! secer, acik pencere kart degistiremez: secim degisince oyun kendini obur
//! kartla yeniden acar ve ayni dunyadan surer.
use std::process::{Child, Command};
use std::sync::Mutex;

/// Panel modunda ayar dosyasina yazilmaz: secim yeni surece bununla gecer
const CARD_VAR: &str = "NEW_DAWN_INTEGRATED_GPU";
static NEXT: Mutex<Option<Child>> = Mutex::new(None);

/// Panelde onceki surecten gelen secim
pub fn inherited() -> Option<bool> {
    let v = std::env::var(CARD_VAR).ok()?;
    crate::panel::active().then_some(v == "1")
}

/// Oyunun gercekte calistigi kart: (ad, uretici)
pub fn name() -> (String, String) {
    const GL_VENDOR: u32 = 0x1F00;
    const GL_RENDERER: u32 = 0x1F01;
    let read = |name: u32| unsafe {
        let p = macroquad::miniquad::gl::glGetString(name);
        if p.is_null() {
            return String::from("?");
        }
        std::ffi::CStr::from_ptr(p as *const std::ffi::c_char).to_string_lossy().into_owned()
    };
    (read(GL_RENDERER), read(GL_VENDOR))
}

/// NVIDIA surucusunun kart kararini alt sureclere tasidigi degiskenler:
/// gecerlerse yeni surec secime bakmadan eski kartta acilir
const DRIVER_VARS: [&str; 3] = ["SHIM_MCCOMPAT", "SHIM_RENDERING_MODE", "NVIDIAWHITELISTED"];

/// Yeni surecin bayraklari: eskilerin aynisi, `--resume` tazelenir. Pencere
/// bayraklari gecmez: oyuncu oyunda degistirmis olabilir, son hali ayar dosyasinda.
fn arguments(old: impl Iterator<Item = String>, world: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut old = old;
    while let Some(a) = old.next() {
        match a.as_str() {
            "--resume" | "--width" | "--height" => {
                old.next();
            }
            "--fullscreen" => {}
            _ => out.push(a),
        }
    }
    if let Some(w) = world {
        out.extend(["--resume".to_string(), w.to_string()]);
    }
    out
}

/// Oyunu yeniden acar; `world`: girilecek dunyanin klasoru. Basarirsa bu
/// surec kapanmali.
pub fn reopen(integrated: bool, world: Option<&str>) -> std::io::Result<()> {
    let mut game = Command::new(std::env::current_exe()?);
    game.args(arguments(std::env::args().skip(1), world)).env(CARD_VAR, if integrated { "1" } else { "0" });
    for v in DRIVER_VARS {
        game.env_remove(v);
    }
    let child = game.spawn()?;
    if crate::panel::active() {
        crate::panel::stop();
        if let Ok(mut next) = NEXT.lock() {
            *next = Some(child);
        }
    }
    Ok(())
}

/// Program biterken: panelde yeni surec bitene kadar beklenir, cunku paneli
/// acan arac ilk sureci izler
pub fn wait_for_next() {
    let next = NEXT.lock().ok().and_then(|mut n| n.take());
    if let Some(mut child) = next {
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_keep_flags_and_renew_the_world() {
        let old = ["--panel", "5180", "--resume", "eski", "--width", "1280", "--fullscreen", "--ram", "4096"].map(String::from);
        assert_eq!(arguments(old.clone().into_iter(), Some("yeni dunya")), ["--panel", "5180", "--ram", "4096", "--resume", "yeni dunya"]);
        assert_eq!(arguments(old.into_iter(), None), ["--panel", "5180", "--ram", "4096"]);
    }
}
