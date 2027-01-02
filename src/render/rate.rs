//! Ekran kartinin boyama hizi: sahne ekranin iki kati cizilirken (`halves`) bir
//! ekran pikseline inen 2 x 2 pikselin rengi bir kez hesaplanir. Kenarlar
//! etkilenmez, ornekler yine tek tek ortulur.
use super::gles::{has_extensions, load};
use macroquad::miniquad::gl::*;
use std::ffi::c_void;
use std::sync::OnceLock;

const GL_SHADING_RATE_1X1_PIXELS_EXT: u32 = 0x96A6;
const GL_SHADING_RATE_2X2_PIXELS_EXT: u32 = 0x96A9;
const GL_SHADING_RATE_IMAGE_NV: u32 = 0x9563;
const GL_SHADING_RATE_1_INVOCATION_PER_2X2_PIXELS_NV: u32 = 0x9568;

#[derive(Clone, Copy)]
enum Way {
    /// GL_EXT_fragment_shading_rate (AMD, Intel)
    Rate(unsafe extern "system" fn(u32)),
    /// GL_NV_shading_rate_image: doku baglanmaz, paletin ilk hizi her yerde gecer
    Palette(unsafe extern "system" fn(u32, u32, i32, *const u32)),
}

fn way() -> Option<Way> {
    static ANSWER: OnceLock<Option<Way>> = OnceLock::new();
    *ANSWER.get_or_init(|| {
        let find = |name: &std::ffi::CStr| Some(load(name)).filter(|f| !f.is_null());
        if has_extensions(&["GL_EXT_fragment_shading_rate"]) {
            let f = find(c"glShadingRateEXT")?;
            return Some(Way::Rate(unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn(u32)>(f) }));
        }
        if has_extensions(&["GL_NV_shading_rate_image"]) {
            let f = find(c"glShadingRateImagePaletteNV")?;
            return Some(Way::Palette(unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn(u32, u32, i32, *const u32)>(f) }));
        }
        None
    })
}

/// Surucu bu hizi biliyor mu
pub fn available() -> bool {
    way().is_some()
}

/// Yasadigi surece cizimler 2 x 2 piksele bir kez boyanir
pub struct Coarse(());

impl Coarse {
    pub fn start() -> Self {
        set_coarse(true);
        Coarse(())
    }
}

impl Drop for Coarse {
    fn drop(&mut self) {
        set_coarse(false);
    }
}

fn set_coarse(on: bool) {
    unsafe {
        match way() {
            Some(Way::Rate(set)) => set(if on { GL_SHADING_RATE_2X2_PIXELS_EXT } else { GL_SHADING_RATE_1X1_PIXELS_EXT }),
            Some(Way::Palette(set)) if on => {
                set(0, 0, 1, &GL_SHADING_RATE_1_INVOCATION_PER_2X2_PIXELS_NV);
                glEnable(GL_SHADING_RATE_IMAGE_NV);
            }
            Some(Way::Palette(_)) => glDisable(GL_SHADING_RATE_IMAGE_NV),
            None => {}
        }
    }
}
