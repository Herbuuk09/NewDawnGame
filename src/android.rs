//! Android'e ozel acilis ve kapanis: ses kutuphanesine etkinligi tanitir,
//! hata satirlarini oyun klasorundeki bir dosyaya yazar.
use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, ACTIVITY};
use std::os::fd::IntoRawFd;

extern "C" {
    fn dup2(from: i32, to: i32) -> i32;
}

/// Pencereden once, etkinligin is parcaciginda bir kez cagrilir
pub fn init() {
    // Telefonda konsol yok: shader ve ses hatalari bu dosyada gorunur
    if let Ok(file) = std::fs::File::create(crate::paths::game_dir().join("android_hatalari.txt")) {
        unsafe { dup2(file.into_raw_fd(), 2) };
    }
    unsafe {
        let env = attach_jni_env();
        let mut vm: *mut ndk_sys::JavaVM = std::ptr::null_mut();
        if let Some(get) = (**env).GetJavaVM {
            get(env, &mut vm);
        }
        if !vm.is_null() {
            ndk_context::initialize_android_context(vm.cast(), ACTIVITY.cast());
        }
    }
}

/// Dongu bitince etkinlik bos ekranla kalmasin
pub fn exit() -> ! {
    std::process::exit(0)
}
