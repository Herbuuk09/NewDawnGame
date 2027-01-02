//! 3B sahnenin cizildigi render hedefi (32-bit derinlik), kenar yumusatma
//! (MSAA / FXAA) ve sahnenin ekrana aktarilmasi.
#[allow(unused_imports)]
use macroquad::miniquad;
use macroquad::prelude::*;
use super::timing::mark;
use super::gles::{has_extensions, load};
use super::postfx::SCENE_UNITS;
use super::{PostFrame, PostFx};

// ======================= KENAR YUMUSATMA AYARI =======================
/// Ayarlar ekraninda kenar yumusatma secenekleri (sira = ayar degeri)
pub const AA_NAMES: [&str; 5] = ["Kapalı", "FXAA", "MSAA 2x", "MSAA 4x", "MSAA 8x"];
/// En yuksek kenar yumusatma ayari (`--bench-max` icin)
pub const AA_MAX: usize = AA_NAMES.len() - 1;
/// Varsayilan: kapali (eski goruntu ve FPS)
pub const AA_DEFAULT: usize = 0;

/// Ayar -> MSAA ornek sayisi (1 = MSAA yok)
pub fn aa_samples(aa: usize) -> i32 {
    match aa {
        2 => 2,
        3 => 4,
        4 => 8,
        _ => 1,
    }
}

/// Ayar FXAA mi (sahne ekrana aktarilirken tek gecislik filtre)
pub fn aa_fxaa(aa: usize) -> bool {
    aa == 1
}

/// Ekran pikseli basina istenen ornek sayisini supersampling ile birlikte
/// karsilayan MSAA ornegi: istek / olcek^2, 2'nin kuvvetine yukari yuvarlanir,
/// istekten fazla olmaz. Ornek: Kalite (2x, piksel basina 4 ornek) + MSAA 8x
/// -> 2x (toplam 8); Kalite + MSAA 4x -> MSAA yok (supersampling zaten 4).
/// 2560x1440 ic cozunurlukte 8x MSAA ~240 MB bellek ve ~1 ms yerdi.
pub fn effective_samples(aa: usize, scale: f32) -> i32 {
    let want = aa_samples(aa);
    if want <= 1 {
        return 1;
    }
    let per_sample = (scale * scale).max(0.01);
    let need = (want as f32 / per_sample - 0.01).ceil().max(1.0) as i32;
    (need as u32).next_power_of_two().min(want as u32) as i32
}

const GL_MAX_SAMPLES: u32 = 0x8D57;

/// 3B sahnenin cizildigi kendi render hedefimiz.
///
/// macroquad'in `render_target_ex(depth: true)` fonksiyonu 16-bit derinlik
/// tamponu olusturur. Kamera near=0.01 ile 16-bit derinlik, ~100 bloktan sonra
/// derinlik testini cokertir: uzaktaki arazi titrer, ust uste biner, kaybolur.
/// Burada 32-bit derinlik kullaniyoruz ve sahneyi her zaman bu hedefe ciziyoruz.
///
/// MSAA acikken sahne cok ornekli (renderbuffer) bir hedefe cizilir ve karede
/// BIR kez (`present` / `resolve`) normal dokuya indirilir. miniquad'in kendi
/// "resolve" eki kullanilmaz: o her `end_render_pass`ta (macroquad'in her
/// toplu ciziminde) tum ekrani kopyalardi.
pub struct SceneTarget {
    /// Cizimlerin gittigi gecis (MSAA'da cok ornekli)
    pass: Option<miniquad::RenderPass>,
    /// Sahnenin okunabilir dokusu (MSAA'da indirilmis kopya)
    texture: Option<Texture2D>,
    size: (u32, u32),
    /// MSAA: indirme hedefi (tek ornekli renk dokusu) ve GL framebuffer'lari
    msaa: Option<Msaa>,
    /// Istenen kenar yumusatma ayari (AA_NAMES sirasi)
    aa: usize,
    /// FXAA malzemesi (ilk kullanimda bir kez kurulur; derlenmezse None)
    fxaa: Option<Material>,
    fxaa_failed: bool,
    /// Istenen MSAA ornegi (effective_samples; surucu daha azini verebilir)
    wanted_samples: i32,
    /// Sahnenin ekrana gore buyuklugu (grafik kalitesi)
    scale: f32,
    /// Sahnenin okunabilir derinligi (MSAA'da indirilmis kopya)
    depth: Option<miniquad::TextureId>,
    /// Suyun altinda kalan sahnenin derinligi: su cizilmeden once kopyalanir
    behind: Option<Behind>,
    /// Son islem (AO, volumetrik isik, ton esleme); ilk kullanimda kurulur
    post: Option<PostFx>,
    /// Baska ornek sayilari icin derlenmis olanlar: kenar yumusatma
    /// degistikce yeniden derlenmesin (programlar silinemez, birikirdi)
    spare_posts: Vec<(i32, PostFx)>,
    post_failed: bool,
    /// `post`un okudugu ornek sayisi (1: tek ornekli doku)
    post_samples: i32,
    /// Surucu cok ornekli dokudan okutmuyor
    no_direct: bool,
    /// Son islem acik: sahne kayan noktali (HDR) hedefe cizilir
    hdr: bool,
    /// Sahnenin rengi yari boydaki bicimde (`SMALL_FORMAT`)
    small: bool,
    /// `texture`in son tazelendigi an
    kept: f64,
}

/// bkz. SceneTarget::present
const KEEP_SECS: f64 = 1.0;

struct Behind {
    pass: miniquad::RenderPass,
    depth: miniquad::TextureId,
    /// Kopyalanan ve kopyalayan GL framebuffer'lari
    from: u32,
    to: u32,
    /// Kopya bir kez denendi, hata vermedi
    tried: bool,
}

struct Msaa {
    resolve_pass: miniquad::RenderPass,
    draw_fb: u32,
    resolve_fb: u32,
    #[allow(dead_code)]
    samples: i32,
    /// Renk ve derinlik dokulari: son islem ornekleri dogrudan okur, indirme yok
    direct: Option<[u32; 2]>,
}

impl SceneTarget {
    pub fn new() -> Self {
        SceneTarget {
            pass: None,
            texture: None,
            size: (0, 0),
            msaa: None,
            aa: AA_DEFAULT,
            fxaa: None,
            fxaa_failed: false,
            wanted_samples: 1,
            scale: 1.0,
            depth: None,
            behind: None,
            post: None,
            spare_posts: Vec::new(),
            post_failed: false,
            post_samples: 1,
            no_direct: false,
            hdr: false,
            small: false,
            kept: f64::NEG_INFINITY,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Sahne kayan noktali hedefe mi cizilir (alevler 1'den parlak olabilir)
    pub fn hdr(&self) -> bool {
        self.hdr
    }

    /// Sahnenin okunabilir 8 bit dokusu (son islemden gecmis hali). MSAA ya
    /// da son islem acikken son `process` / `present`teki hali.
    pub fn texture(&self) -> Option<&Texture2D> {
        if self.hdr {
            self.post.as_ref().and_then(|p| p.texture())
        } else {
            self.texture.as_ref()
        }
    }

    /// Gercekten kullanilan MSAA ornek sayisi (1 = yok)
    #[allow(dead_code)] // olcum / tani ciktisi icin
    pub fn msaa_samples(&self) -> i32 {
        self.msaa.as_ref().map_or(1, |m| m.samples)
    }

    /// Kare basinda (hicbir sey cizilmeden once) cagrilmali. Boyut ya da
    /// kenar yumusatma degistiyse hedef yeniden kurulur; eskiler silinir.
    /// `scale`: ic cizim olcegi (grafik kalitesi); supersampling zaten piksel
    /// basina birden cok ornek verdigi icin MSAA ornegi ona gore azaltilir.
    /// `post`: son islem etkilerinden biri acik.
    pub fn ensure(&mut self, width: u32, height: u32, aa: usize, scale: f32, post: bool) {
        let aa = aa.min(AA_MAX);
        if aa_fxaa(aa) && self.fxaa.is_none() && !self.fxaa_failed {
            match load_fxaa() {
                Some(m) => self.fxaa = Some(m),
                None => self.fxaa_failed = true,
            }
        }
        let samples = effective_samples(aa, scale).min(max_samples());
        if post && !self.post_failed {
            self.load_post(samples);
        }
        let hdr = post && self.post.is_some();
        let hdr_changed = hdr != self.hdr;
        self.hdr = hdr;
        if let Some(p) = self.post.as_mut().filter(|_| !hdr) {
            p.release();
        }
        // FXAA <-> Kapali gecisi hedefi degistirmez (sadece MSAA ornegi)
        let samples_changed = samples != self.wanted_samples;
        self.aa = aa;
        self.scale = scale;
        self.wanted_samples = samples;
        let small = self.halves_at((width, height)) && !cfg!(target_os = "android");
        if self.pass.is_some() && self.size == (width, height) && !samples_changed && !hdr_changed && self.small == small {
            return;
        }
        self.small = small;
        self.kept = f64::NEG_INFINITY;
        self.release();
        if samples > 1 && self.create_msaa(width, height, samples) {
            return;
        }
        if self.hdr && self.post_samples > 1 {
            // Cok ornekli hedef kurulamadi: son islem tek ornekli dokudan okur
            self.no_direct = true;
            self.load_post(1);
        }
        self.create_plain(width, height);
    }

    /// Sahnenin su cizilmeden onceki derinligi (su altindaki yolun uzunlugu
    /// bundan bulunur); surucu kopyalayamazsa None. `area`: suyun kapladigi
    /// dortgen (ekranda -1..1), yalnizca orasi kopyalanir; None: hicbir yer.
    pub fn copy_depth(&mut self, area: Option<[f32; 4]>) -> Option<miniquad::TextureId> {
        let halves = self.halves() && self.msaa.as_ref().is_some_and(|m| m.direct.is_some());
        let b = self.behind.as_mut()?;
        let mut gl = unsafe { get_internal_gl() };
        // Siradaki cizimler (karakterler, esyalar) once hedefe gitsin
        gl.flush();
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let px = |v: f32, n: i32, pad: i32| ((v * 0.5 + 0.5) * n as f32) as i32 + pad;
        let [x0, y0, x1, y1] = area.map_or([0; 4], |a| {
            [px(a[0], w, -2).max(0), px(a[1], h, -2).max(0), px(a[2], w, 3).min(w), px(a[3], h, 3).min(h)]
        });
        if x0 >= x1 || y0 >= y1 {
            return Some(b.depth);
        }
        // Ekranin iki kati sahnede su ekran pikseli basina tek derinlik okur
        let small = self.post.as_mut().filter(|_| halves);
        if let Some(t) = small.and_then(|p| p.copy_behind((self.size.0 / 2, self.size.1 / 2), [x0 / 2, y0 / 2, (x1 + 1) / 2, (y1 + 1) / 2])) {
            return Some(t);
        }
        let failed = unsafe {
            use miniquad::gl::*;
            // Hata bir kez sorulur: her sorgu islemciye surucuyu bekletir
            if !b.tried {
                while glGetError() != 0 {}
            }
            glScissor(0, 0, w, h);
            glBindFramebuffer(GL_READ_FRAMEBUFFER, b.from);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, b.to);
            glBlitFramebuffer(x0, y0, x1, y1, x0, y0, x1, y1, GL_DEPTH_BUFFER_BIT, GL_NEAREST);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            !b.tried && glGetError() != 0
        };
        b.tried = true;
        let depth = b.depth;
        if failed {
            eprintln!("Su icin derinlik kopyalanamadi");
            self.release_behind();
            return None;
        }
        Some(depth)
    }

    fn build_post(&mut self, samples: i32) -> Option<PostFx> {
        match self.spare_posts.iter().position(|s| s.0 == samples) {
            Some(i) => Some(self.spare_posts.swap_remove(i).1),
            None => PostFx::new(samples),
        }
    }

    /// Son islemi sahnenin ornek sayisina gore kurar
    fn load_post(&mut self, samples: i32) {
        let wanted = if self.no_direct || !multisample_textures() { 1 } else { samples };
        if self.post.is_some() && self.post_samples == wanted {
            return;
        }
        if let Some(mut old) = self.post.take() {
            old.release();
            self.spare_posts.push((self.post_samples, old));
        }
        self.post_samples = wanted;
        self.post = self.build_post(wanted);
        if self.post.is_none() && wanted > 1 {
            self.no_direct = true;
            self.post_samples = 1;
            self.post = self.build_post(1);
        }
        self.post_failed = self.post.is_none();
    }

    fn release_behind(&mut self) {
        if let Some(b) = self.behind.take() {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(b.pass);
        }
    }

    /// `depth`: `from` framebuffer'inin derinligiyle ayni bicimde doku
    fn create_behind(&mut self, from: u32, depth: miniquad::TextureId, (width, height): (u32, u32)) {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        if !matches!(ctx.info().backend, miniquad::Backend::OpenGl) {
            ctx.delete_texture(depth);
            return;
        }
        let color = ctx.new_render_texture(miniquad::TextureParams { width, height, ..Default::default() });
        let pass = ctx.new_render_pass(color, Some(depth));
        let (ok, to) = pass_complete(pass);
        if ok {
            self.behind = Some(Behind { pass, depth, from, to, tried: false });
        } else {
            ctx.delete_render_pass(pass);
        }
    }

    /// Butun GPU nesnelerini siler (gecislere bagli dokular da gider)
    fn release(&mut self) {
        self.release_behind();
        let gl = unsafe { get_internal_gl() };
        if let Some(pass) = self.pass.take() {
            // Bagli renk ve derinlik dokularini da siler.
            gl.quad_context.delete_render_pass(pass);
        }
        if let Some(m) = self.msaa.take() {
            if let Some(textures) = m.direct {
                unsafe { miniquad::gl::glDeleteTextures(2, textures.as_ptr()) };
            }
            gl.quad_context.delete_render_pass(m.resolve_pass);
        }
        self.depth = None;
        self.texture = None;
    }

    /// Tek ornekli hedef (eski yol): renk dokusu + 32-bit derinlik
    fn create_plain(&mut self, width: u32, height: u32) {
        let gl = unsafe { get_internal_gl() };
        // 32-bit derinligi desteklemeyen surucude 16-bit'e dus (siyah ekran olmasin).
        let color_format = self.color_format();
        for (attempt, (color_format, format)) in [
            (color_format, miniquad::TextureFormat::Depth32),
            (color_format, miniquad::TextureFormat::Depth),
            (miniquad::TextureFormat::RGBA8, miniquad::TextureFormat::Depth),
        ]
        .into_iter()
        .enumerate()
        {
            let color = gl.quad_context.new_render_texture(miniquad::TextureParams {
                width,
                height,
                format: color_format,
                min_filter: miniquad::FilterMode::Linear,
                mag_filter: miniquad::FilterMode::Linear,
                ..Default::default()
            });
            let depth = gl.quad_context.new_render_texture(miniquad::TextureParams {
                width,
                height,
                format,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            // OpenGL ES, miniquad'in boyutsuz 32 bit bicimini tanimaz
            let sized = cfg!(target_os = "android") && format == miniquad::TextureFormat::Depth32;
            if sized {
                size_depth_texture(gl.quad_context, depth, width, height);
            }
            let pass = gl.quad_context.new_render_pass(color, Some(depth));
            let (ok, fb) = pass_complete(pass);
            if ok || attempt == 2 {
                let copy = gl.quad_context.new_render_texture(miniquad::TextureParams {
                    width,
                    height,
                    format,
                    min_filter: miniquad::FilterMode::Nearest,
                    mag_filter: miniquad::FilterMode::Nearest,
                    ..Default::default()
                });
                if sized {
                    size_depth_texture(gl.quad_context, copy, width, height);
                }
                self.create_behind(fb, copy, (width, height));
                self.pass = Some(pass);
                self.depth = Some(depth);
                self.texture = Some(Texture2D::from_miniquad_texture(color));
                self.size = (width, height);
                return;
            }
            gl.quad_context.delete_render_pass(pass);
        }
    }

    /// Sahne ekranin tam iki kati mi: dort pikseli ekranda birdir, ortalamasini
    /// son islem alir
    pub fn halves(&self) -> bool {
        self.halves_at(self.size)
    }

    fn halves_at(&self, size: (u32, u32)) -> bool {
        let (w, h) = miniquad::window::screen_size();
        self.hdr && !aa_fxaa(self.aa) && size == (w as u32 * 2, h as u32 * 2)
    }

    fn color_format(&self) -> miniquad::TextureFormat {
        if self.hdr {
            miniquad::TextureFormat::RGBA16F
        } else {
            miniquad::TextureFormat::RGBA8
        }
    }

    /// Cok ornekli hedef + tek ornekli indirme dokusu. Desteklenmiyorsa
    /// (GL 2, eksik framebuffer) false: tek ornekli yola dusulur.
    fn create_msaa(&mut self, width: u32, height: u32, samples: i32) -> bool {
        let gl = unsafe { get_internal_gl() };
        let ctx = gl.quad_context;
        if !matches!(ctx.info().backend, miniquad::Backend::OpenGl) || !ctx.info().features.resolve_attachments {
            return false;
        }
        if samples < 2 {
            return false;
        }
        let color_format = self.color_format();
        let resolve_color = ctx.new_render_texture(miniquad::TextureParams {
            width,
            height,
            format: color_format,
            min_filter: miniquad::FilterMode::Linear,
            mag_filter: miniquad::FilterMode::Linear,
            ..Default::default()
        });
        // Son islem derinligi de okur: indirme hedefinin derinligi de var
        let wants_direct = self.hdr && self.post_samples > 1;
        let resolve_depth = (self.hdr && !wants_direct).then(|| resolve_depth_texture(ctx, width, height));
        let resolve_pass = ctx.new_render_pass(resolve_color, resolve_depth);
        let (resolve_ok, resolve_fb) = pass_complete(resolve_pass);
        if !resolve_ok {
            ctx.delete_render_pass(resolve_pass);
            return false;
        }
        for format in [miniquad::TextureFormat::Depth32, miniquad::TextureFormat::Depth] {
            let color = ctx.new_render_texture(miniquad::TextureParams {
                width,
                height,
                format: color_format,
                sample_count: samples,
                ..Default::default()
            });
            let depth = ctx.new_render_texture(miniquad::TextureParams {
                width,
                height,
                format,
                sample_count: samples,
                ..Default::default()
            });
            let pass = ctx.new_render_pass(color, Some(depth));
            let (ok, draw_fb) = pass_complete(pass);
            if ok {
                self.pass = Some(pass);
                self.texture = Some(Texture2D::from_miniquad_texture(resolve_color));
                self.size = (width, height);
                // Derinlik indirme iki tarafta ayni bicimi ister
                self.depth = resolve_depth.filter(|_| format == miniquad::TextureFormat::Depth32);
                let direct = if wants_direct { sampled_textures(draw_fb, width, height, samples, if self.small { SMALL_FORMAT } else { miniquad::gl::GL_RGBA16F }) } else { None };
                if self.small && direct.is_some() {
                    // Indirme iki tarafta ayni bicimi ister
                    size_texture(unsafe { get_internal_gl() }.quad_context, resolve_color, width, height, SMALL_FORMAT, miniquad::gl::GL_RGB);
                }
                self.msaa = Some(Msaa {
                    resolve_pass,
                    draw_fb,
                    resolve_fb,
                    samples,
                    direct,
                });
                if format == miniquad::TextureFormat::Depth32 {
                    let copy = resolve_depth_texture(unsafe { get_internal_gl() }.quad_context, width, height);
                    self.create_behind(draw_fb, copy, (width, height));
                }
                if wants_direct && direct.is_none() {
                    // Kopyalayan eski yol
                    eprintln!("Cok ornekli dokuya cizilemedi");
                    self.no_direct = true;
                    self.load_post(samples);
                    self.release();
                    return self.create_msaa(width, height, samples);
                }
                if direct.is_some() {
                    // Shader'lar kendi yuvasindan okur: bu yalnizca "derinlik var" demek
                    self.depth = self.behind.as_ref().map(|b| b.depth);
                }
                return true;
            }
            ctx.delete_render_pass(pass);
        }
        ctx.delete_render_pass(resolve_pass);
        false
    }

    /// `set_camera` SONRASI cagrilir: sonraki cizimler bu hedefe gider.
    pub fn bind(&self) {
        if let Some(pass) = self.pass {
            unsafe { get_internal_gl() }.quad_gl.render_pass(Some(pass));
        }
    }

    pub fn pass(&self) -> Option<miniquad::RenderPass> {
        self.pass
    }

    /// MSAA: siradaki sahne cizimlerini isletir ve cok ornekli hedefi
    /// okunabilir dokuya indirir (karede bir kez). MSAA yoksa bir sey yapmaz.
    /// Ornekler dogrudan okunuyorsa kopyalanmaz (bkz. `Msaa::direct`).
    pub fn resolve(&self) {
        let Some(m) = self.msaa.as_ref() else {
            return;
        };
        if m.direct.is_some() {
            return unsafe { get_internal_gl() }.flush();
        }
        let mut gl = unsafe { get_internal_gl() };
        // macroquad'in siradaki cizimleri (esyalar, el...) once hedefe gitsin
        gl.flush();
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        unsafe {
            use miniquad::gl::*;
            let mut previous: GLint = 0;
            glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut previous);
            glBindFramebuffer(GL_READ_FRAMEBUFFER, m.draw_fb);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, m.resolve_fb);
            glBlitFramebuffer(0, 0, w, h, 0, 0, w, h, GL_COLOR_BUFFER_BIT, GL_NEAREST);
            if self.depth.is_some() {
                glBlitFramebuffer(0, 0, w, h, 0, 0, w, h, GL_DEPTH_BUFFER_BIT, GL_NEAREST);
            }
            glBindFramebuffer(GL_FRAMEBUFFER, previous as GLuint);
        }
    }

    /// Ekrandaki sahneyi bulaniklastirir (`present`ten sonra). `amount`: yaricap,
    /// ekran yuksekligine oranla
    pub fn blur(&self, amount: f32) {
        const TAPS: usize = 20;
        let Some(texture) = self.texture().filter(|_| amount > 0.0005) else {
            return;
        };
        for i in 0..TAPS {
            // Altin aci sarmali; her kopya oncekilerle esit agirlikta karisir
            let r = ((i as f32 + 0.5) / TAPS as f32).sqrt() * amount * screen_height();
            let at = Vec2::from_angle(i as f32 * 2.399963) * r;
            draw_texture_ex(
                texture,
                at.x,
                at.y,
                Color::new(1.0, 1.0, 1.0, 1.0 / (i as f32 + 2.0)),
                DrawTextureParams { dest_size: Some(vec2(screen_width(), screen_height())), flip_y: true, ..Default::default() },
            );
        }
    }

    /// Sahneyi ekrana (varsayilan kamera ile tum ekrana) cizer: once MSAA
    /// indirme, sonra son islem (AO, volumetrik isik, ACES), FXAA seciliyse filtreli cizim. Sahnenin dokusu yoksa bir sey yapmaz.
    /// `keep`: goruntu bu karede `texture`da da gerekli. Gerekmedikce ara dokuya
    /// ugramaz; kapaktaki resim icin doku yine de arada bir tazelenir.
    pub fn present(&mut self, frame: &PostFrame, keep: bool) {
        mark("ornek_indirme");
        self.resolve();
        let halves = self.halves();
        if self.hdr {
            if let (Some(post), Some(scene)) = (self.post.as_mut(), self.texture.as_ref()) {
                // Sahne ekranin tam iki katiysa dort pikselin ortalamasini son islem alir
                let out = if halves { (self.size.0 / 2, self.size.1 / 2) } else { self.size };
                let direct = self.msaa.as_ref().filter(|m| m.direct.is_some());
                let resolve = |[x0, y0, x1, y1]: [i32; 4]| {
                    let Some(m) = direct.filter(|_| x0 < x1 && y0 < y1) else {
                        return;
                    };
                    unsafe {
                        use miniquad::gl::*;
                        glBindFramebuffer(GL_READ_FRAMEBUFFER, m.draw_fb);
                        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, m.resolve_fb);
                        glBlitFramebuffer(x0, y0, x1, y1, x0, y0, x1, y1, GL_COLOR_BUFFER_BIT, GL_NEAREST);
                        glBindFramebuffer(GL_READ_FRAMEBUFFER, m.resolve_fb);
                    }
                };
                let now = get_time();
                let keep = keep || !halves || now - self.kept > KEEP_SECS;
                if post.run(scene.raw_miniquad_id(), self.depth, self.size, out, self.scale, frame, !keep, &resolve) {
                    return;
                }
                self.kept = now;
            }
        }
        mark("ekrana");
        let Some(texture) = self.texture() else {
            return;
        };
        let fxaa = self.fxaa.as_ref().filter(|_| aa_fxaa(self.aa));
        if let Some(material) = fxaa {
            material.set_uniform(
                "Texel",
                vec2(1.0 / self.size.0.max(1) as f32, 1.0 / self.size.1.max(1) as f32),
            );
            gl_use_material(material);
        }
        draw_texture_ex(
            texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                flip_y: true,
                ..Default::default()
            },
        );
        if fxaa.is_some() {
            gl_use_default_material();
        }
    }
}

fn max_samples() -> i32 {
    let mut n = 0;
    unsafe { miniquad::gl::glGetIntegerv(GL_MAX_SAMPLES, &mut n) };
    n.max(1)
}

type TexImageMultisample = unsafe extern "system" fn(u32, i32, u32, i32, i32, u8);
const GL_TEXTURE_2D_MULTISAMPLE: u32 = 0x9100;

/// Shader cok ornekli dokudan okuyabiliyor mu (`SCENE_GLSL`). Her karede
/// sorulur, surucuye bir kez (uzanti listesi yuzlerce cagridir).
fn multisample_textures() -> bool {
    static ANSWER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ANSWER.get_or_init(|| {
        matches!(unsafe { get_internal_gl() }.quad_context.info().backend, miniquad::Backend::OpenGl)
            && !load(c"glTexImage2DMultisample").is_null()
            && has_extensions(&["GL_ARB_texture_multisample"])
    })
}

/// miniquad cok ornekli hedefi okunamayan tampona (renderbuffer) cizer. Ayni
/// framebuffer'a okunabilen dokular baglanir, tamponlarin bellegi birakilir.
fn sampled_textures(framebuffer: u32, width: u32, height: u32, samples: i32, color_format: u32) -> Option<[u32; 2]> {
    use miniquad::gl::*;
    type GetAttachment = unsafe extern "system" fn(u32, u32, u32, *mut i32);
    let (image, attachment) = (load(c"glTexImage2DMultisample"), load(c"glGetFramebufferAttachmentParameteriv"));
    if image.is_null() || attachment.is_null() {
        return None;
    }
    let (image, attachment) = unsafe { (std::mem::transmute::<*const std::ffi::c_void, TexImageMultisample>(image), std::mem::transmute::<*const std::ffi::c_void, GetAttachment>(attachment)) };
    let parts = [(GL_COLOR_ATTACHMENT0, color_format), (GL_DEPTH_ATTACHMENT, DEPTH_FORMAT)];
    let mut textures = [0u32; 2];
    unsafe {
        glGenTextures(2, textures.as_mut_ptr());
        glBindFramebuffer(GL_FRAMEBUFFER, framebuffer);
        for (i, (point, format)) in parts.into_iter().enumerate() {
            let mut buffer = 0;
            attachment(GL_FRAMEBUFFER, point, 0x8CD1, &mut buffer); // OBJECT_NAME
            glActiveTexture(GL_TEXTURE0 + SCENE_UNITS[i]);
            glBindTexture(GL_TEXTURE_2D_MULTISAMPLE, textures[i]);
            image(GL_TEXTURE_2D_MULTISAMPLE, samples, format, width as i32, height as i32, 1);
            glFramebufferTexture2D(GL_FRAMEBUFFER, point, GL_TEXTURE_2D_MULTISAMPLE, textures[i], 0);
            if buffer > 0 {
                glBindRenderbuffer(GL_RENDERBUFFER, buffer as u32);
                glRenderbufferStorage(GL_RENDERBUFFER, if i == 0 { GL_RGBA8 } else { GL_DEPTH_COMPONENT16 }, 1, 1);
                glBindRenderbuffer(GL_RENDERBUFFER, 0);
            }
        }
        glActiveTexture(GL_TEXTURE0);
        let complete = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        if !complete {
            glDeleteTextures(2, textures.as_ptr());
            return None;
        }
    }
    Some(textures)
}

/// MSAA derinliginin indirildigi doku. miniquad boyutsuz bicim verir (surucu
/// 24 bit secebilir); glBlitFramebuffer cok ornekli tamponla AYNI bicimi istedigi
/// icin doku 32 bit olarak yeniden tanimlanir.
fn resolve_depth_texture(ctx: &mut dyn miniquad::RenderingBackend, width: u32, height: u32) -> miniquad::TextureId {
    let id = ctx.new_render_texture(miniquad::TextureParams {
        width,
        height,
        format: miniquad::TextureFormat::Depth32,
        min_filter: miniquad::FilterMode::Nearest,
        mag_filter: miniquad::FilterMode::Nearest,
        ..Default::default()
    });
    size_depth_texture(ctx, id, width, height);
    id
}

/// OpenGL ES'te boyutlu 32 bit derinlik yalnizca kayan noktali olur
pub(super) const DEPTH_FORMAT: u32 = if cfg!(target_os = "android") { 0x8CAC } else { miniquad::gl::GL_DEPTH_COMPONENT32 };

/// Derinlik dokusunu boyutlu 32 bit bicimle yeniden tanimlar
pub(super) fn size_depth_texture(ctx: &mut dyn miniquad::RenderingBackend, id: miniquad::TextureId, width: u32, height: u32) {
    size_texture(ctx, id, width, height, DEPTH_FORMAT, miniquad::gl::GL_DEPTH_COMPONENT);
}

/// R11F_G11F_B10F: 1'den parlagi da tutar, RGBA16F'in yarisi kadar yer kaplar;
/// dahili ekran kartinda bellek hizi kareyi sinirlar. Kaba basamaklari
/// gorunmesin diye sahneye desen eklenir (`DITHER_GLSL`): ekranin bir
/// pikseline inen dort piksel desenin icinde ortalanir.
const SMALL_FORMAT: u32 = 0x8C3A;

pub(super) fn size_texture(ctx: &mut dyn miniquad::RenderingBackend, id: miniquad::TextureId, width: u32, height: u32, format: u32, parts: u32) {
    use miniquad::gl::*;
    #[allow(irrefutable_let_patterns)]
    if let miniquad::RawId::OpenGl(raw) = unsafe { ctx.texture_raw_id(id) } {
        unsafe {
            let mut previous: GLint = 0;
            glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut previous);
            glBindTexture(GL_TEXTURE_2D, raw);
            glTexImage2D(
                GL_TEXTURE_2D,
                0,
                format as i32,
                width as i32,
                height as i32,
                0,
                parts,
                GL_FLOAT,
                std::ptr::null(),
            );
            glBindTexture(GL_TEXTURE_2D, previous as GLuint);
        }
    }
}

const GL_TEXTURE_BINDING_2D: u32 = 0x8069;

/// Gecisin framebuffer'i tamam mi; (tamam, GL framebuffer numarasi).
/// GL disi arka uclarda (Metal) her zaman tamam sayilir.
pub(super) fn pass_complete(pass: miniquad::RenderPass) -> (bool, u32) {
    let gl = unsafe { get_internal_gl() };
    match gl.quad_context.info().backend {
        miniquad::Backend::OpenGl => {
            gl.quad_context.begin_pass(Some(pass), miniquad::PassAction::Nothing);
            let (status, fb) = unsafe {
                let mut fb: miniquad::gl::GLint = 0;
                miniquad::gl::glGetIntegerv(miniquad::gl::GL_FRAMEBUFFER_BINDING, &mut fb);
                (miniquad::gl::glCheckFramebufferStatus(miniquad::gl::GL_FRAMEBUFFER), fb as u32)
            };
            gl.quad_context.end_render_pass();
            (status == miniquad::gl::GL_FRAMEBUFFER_COMPLETE, fb)
        }
        _ => (true, 0),
    }
}

// ======================= FXAA =======================
// Timothy Lottes'in FXAA'sinin kucuk (tek gecis, 5 + 4 okuma) surumu: kenarin
// yonunu komsu parlakliklardan bulur, kenar boyunca yumusatir. Sahne zaten
// tek dokuda oldugu icin ekrana aktarilirken uygulanir: ek hedef / bellek yok.

const FXAA_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying lowp vec4 color;
varying mediump vec2 uv;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const FXAA_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying mediump vec2 uv;

uniform sampler2D Texture;
// Sahne dokusunun bir pikselinin doku koordinatindaki boyu
uniform vec2 Texel;

void main() {
    vec3 rgbNW = texture2D(Texture, uv + vec2(-1.0, -1.0) * Texel).rgb;
    vec3 rgbNE = texture2D(Texture, uv + vec2(1.0, -1.0) * Texel).rgb;
    vec3 rgbSW = texture2D(Texture, uv + vec2(-1.0, 1.0) * Texel).rgb;
    vec3 rgbSE = texture2D(Texture, uv + vec2(1.0, 1.0) * Texel).rgb;
    vec4 center = texture2D(Texture, uv);
    vec3 luma = vec3(0.299, 0.587, 0.114);
    float lNW = dot(rgbNW, luma);
    float lNE = dot(rgbNE, luma);
    float lSW = dot(rgbSW, luma);
    float lSE = dot(rgbSE, luma);
    float lM = dot(center.rgb, luma);
    float lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
    float lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
    // Duz alan: filtre yok (dokular bulaniklasmasin)
    if (lMax - lMin < max(0.0312, lMax * 0.125)) {
        gl_FragColor = center * color;
        return;
    }
    vec2 dir = vec2(-((lNW + lNE) - (lSW + lSE)), (lNW + lSW) - (lNE + lSE));
    float reduce = max((lNW + lNE + lSW + lSE) * (0.25 / 8.0), 1.0 / 128.0);
    float rcpMin = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    dir = clamp(dir * rcpMin, vec2(-8.0), vec2(8.0)) * Texel;
    vec3 rgbA = 0.5 * (texture2D(Texture, uv + dir * (1.0 / 3.0 - 0.5)).rgb
                     + texture2D(Texture, uv + dir * (2.0 / 3.0 - 0.5)).rgb);
    vec3 rgbB = rgbA * 0.5 + 0.25 * (texture2D(Texture, uv - dir * 0.5).rgb
                                   + texture2D(Texture, uv + dir * 0.5).rgb);
    float lB = dot(rgbB, luma);
    vec3 rgb = (lB < lMin || lB > lMax) ? rgbA : rgbB;
    gl_FragColor = vec4(rgb, center.a) * color;
}"#;

fn load_fxaa() -> Option<Material> {
    load_material(
        ShaderSource::Glsl {
            vertex: &super::portable(FXAA_VERTEX),
            fragment: &super::portable(FXAA_FRAGMENT),
        },
        MaterialParams {
            uniforms: vec![UniformDesc::new("Texel", UniformType::Float2)],
            ..Default::default()
        },
    )
    .map_err(|e| eprintln!("FXAA shader derlenemedi: {e:?}"))
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aa_settings_map_to_modes() {
        assert_eq!(aa_samples(0), 1);
        assert!(!aa_fxaa(0));
        assert!(aa_fxaa(1));
        assert_eq!(aa_samples(1), 1);
        assert_eq!(aa_samples(2), 2);
        assert_eq!(aa_samples(3), 4);
        assert_eq!(aa_samples(AA_MAX), 8);
        // Supersampling ile birlikte
        assert_eq!(effective_samples(AA_MAX, 1.0), 8);
        assert_eq!(effective_samples(3, 1.0), 4);
        assert_eq!(effective_samples(AA_MAX, 2.0), 2);
        assert_eq!(effective_samples(3, 2.0), 1);
        assert_eq!(effective_samples(2, 2.0), 1);
        assert_eq!(effective_samples(AA_MAX, 1.5), 4);
        assert_eq!(effective_samples(3, 1.5), 2);
        assert_eq!(effective_samples(3, 0.75), 4);
        assert_eq!(effective_samples(1, 1.0), 1);
        assert_eq!(effective_samples(0, 0.75), 1);
        assert_eq!(AA_NAMES.len(), AA_MAX + 1);
        for name in AA_NAMES {
            assert!(crate::theme::renderable(name), "{name}");
        }
    }
}

// ======================= BLOK DOKU ATLASI =======================
// Tum blok dokulari (blok x 6 yuz) tek bir buyuk dokuda toplanir. Boylece
// bir chunk'in butun yuzleri tek seferde cizilebilir (eskiden doku basina ayri
// cizim: ~18 bin draw call/kare). Hangi dokunun atlasta nerede oldugu sabittir;
// resource pack degisince sadece atlasin pikselleri degisir, mesh'ler degil.
// Yuz = mesh'in dunya yonu (0 ust, 1 alt, 2 +X, 3 -X, 4 +Z, 5 -Z); hangi yone
// acinimin hangi hucresi geldigi resource_packs::block_net'te.
