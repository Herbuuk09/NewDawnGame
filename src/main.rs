#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! New Dawn oyununun exe'si. Butun oyun `src/lib.rs` kutuphanesinde.
use macroquad::prelude::*;
use new_dawn::app::App;
use new_dawn::diagnostics::*;
use new_dawn::display::*; // DEFAULT_WINDOW, enable_precise_sleep, ...
use new_dawn::saves::wait_for_background_save;
use new_dawn::settings::Settings;
use new_dawn::{theme, MAX_DRAW_INDICES, MAX_DRAW_VERTICES};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

/// Hibrit grafikli dizustulerde guclu ekran kartini iste (bkz. build.rs).
/// Suruculer bu isimleri exe'nin disa acilan sembollerinde arar; deger 1 = "harici kart".
/// Pencere acilirken okunur: `window_conf` oyuncunun secimini yazar.
#[no_mangle]
#[used]
pub static NvOptimusEnablement: AtomicU32 = AtomicU32::new(1);
#[no_mangle]
#[used]
pub static AmdPowerXpressRequestHighPerformance: AtomicU32 = AtomicU32::new(1);

// ======================= PENCERE =======================
fn window_conf() -> Conf {
    #[cfg(target_os = "android")]
    new_dawn::android::init();
    install_crash_logger();
    new_dawn::panel::before_window();
    let s = Settings::load();
    for card in [&NvOptimusEnablement, &AmdPowerXpressRequestHighPerformance] {
        card.store(!s.integrated_gpu as u32, Ordering::SeqCst);
    }
    Conf {
        window_title: "New Dawn".to_owned(),
        icon: Some(theme::window_icon()),
        window_width: if s.display_mode == 2 && s.resolution.0 > 0 {
            s.resolution.0 as i32
        } else {
            DEFAULT_WINDOW.0 as i32
        },
        window_height: if s.display_mode == 2 && s.resolution.1 > 0 {
            s.resolution.1 as i32
        } else {
            DEFAULT_WINDOW.1 as i32
        },
        window_resizable: true,
        fullscreen: s.display_mode == 0,
        platform: macroquad::miniquad::conf::Platform {
            // Hata notunu kendimiz yazariz (install_crash_logger)
            android_panic_hook: false,
            swap_interval: Some(if s.vsync { 1 } else { 0 }),
            ..Default::default()
        },
        ..Default::default()
    }
}

// ======================= ANA DONGU =======================
// Butun oyun durumu ve kare asamalari src/app/ altinda (bkz. app/mod.rs).
#[macroquad::main(window_conf)]
async fn main() {
    gl_set_drawcall_buffer_capacity(MAX_DRAW_VERTICES, MAX_DRAW_INDICES);
    enable_precise_sleep();
    new_dawn::panel::start();
    // Pencere kapatilinca hemen cikma: once dunya kaydedilsin (bkz. handle_quit_request)
    prevent_quit();
    let mut app = App::new().await;
    while app.frame().await {
        if app.handle_quit_request() {
            break;
        }
        next_frame().await;
        // FPS siniri
        let cap = if new_dawn::panel::active() { new_dawn::panel::FPS } else { app.settings.fps_limit };
        wait_for_frame_cap(app.last_frame, cap);
        app.last_frame = Instant::now();
    }
    app.settings.flush_save();
    // Yarim kalmis otomatik kayit varsa bitsin (dosyalar farkli anlardan kalmasin)
    wait_for_background_save();
    new_dawn::gpu::wait_for_next();
    #[cfg(target_os = "android")]
    new_dawn::android::exit();
}

/// Android'de programi etkinlik (MainActivity) bu adla baslatir
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn quad_main() {
    main();
}
