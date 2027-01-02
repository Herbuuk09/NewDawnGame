//! Shader kaynaginin ekran kartina uydurulmasi: telefonda (OpenGL ES) duzeltme,
//! masaustunde yeni GLSL surumu.
use macroquad::miniquad;
use std::borrow::Cow;
use std::ffi::c_void;

/// `lowp` ve `mediump` masaustunde yok sayilir, telefonda gercekten 8-16
/// bittir: HDR renk kesilir, derinlik ve dunya konumu bozulurdu.
pub fn portable(source: &str) -> Cow<'_, str> {
    if !cfg!(target_os = "android") {
        return Cow::Borrowed(source);
    }
    Cow::Owned(
        source
            .replace("lowp ", "highp ")
            .replace("mediump ", "highp ")
            .replace("precision highp float;", "precision highp float;\nprecision highp sampler2D;"),
    )
}

/// miniquad'in bilmedigi bir OpenGL islevi; yoksa bos. Yalnizca Windows: orada
/// surucuye sorulur.
#[cfg(windows)]
pub(super) fn load(name: &std::ffi::CStr) -> *const c_void {
    #[link(name = "opengl32")]
    extern "system" {
        fn wglGetProcAddress(name: *const std::ffi::c_char) -> *const c_void;
    }
    let p = unsafe { wglGetProcAddress(name.as_ptr()) };
    // Surucu "yok" icin 1, 2, 3 ya da -1 de dondurebilir
    if matches!(p as isize, -1..=3) { std::ptr::null() } else { p }
}
#[cfg(not(windows))]
pub(super) fn load(_: &std::ffi::CStr) -> *const c_void {
    std::ptr::null()
}

/// Uzantilarin hepsi var mi. Surum sayisina bakilmaz: miniquad 3.1 baglami
/// ister, surucu yenisini destekledigini yalnizca uzantilarla soyler.
pub(super) fn has_extensions(needed: &[&str]) -> bool {
    use miniquad::gl::*;
    let mut count = 0;
    unsafe { glGetIntegerv(GL_NUM_EXTENSIONS, &mut count) };
    let found = (0..count as u32).filter(|&i| {
        let p = unsafe { glGetStringi(GL_EXTENSIONS, i) };
        !p.is_null() && unsafe { std::ffi::CStr::from_ptr(p as _) }.to_str().is_ok_and(|name| needed.contains(&name))
    });
    found.count() == needed.len()
}

/// `#version 100` ile yazilan kaynaklarin denenme sirasi: once surucunun
/// destekledigi yeni GLSL (tam sayi islemleri, texelFetch), sonra kendisi.
pub(super) fn glsl_sources(support: &miniquad::GlslSupport, vertex: &str, fragment: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (ok, version) in [(support.v330, 330), (support.v150, 150), (support.v130, 130)] {
        let (Some(v), Some(f), true) = (vertex.strip_prefix("#version 100"), fragment.strip_prefix("#version 100"), ok) else {
            continue;
        };
        // Birden cok cikisi olan shader ciktilarini kendi tanimlar
        let output = if f.contains("gl_FragColor") { "out vec4 nd_FragColor;\n#define gl_FragColor nd_FragColor" } else { "" };
        out.push((
            format!("#version {version}\n#define attribute in\n#define varying out{v}"),
            format!("#version {version}\n#extension GL_ARB_explicit_attrib_location : enable\n#extension GL_ARB_texture_multisample : enable\n#define varying in\n#define texture2D texture\n{output}{f}"),
        ));
    }
    out.push((portable(vertex).into_owned(), portable(fragment).into_owned()));
    out
}
