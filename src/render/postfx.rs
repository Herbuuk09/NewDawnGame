//! Son islem: sahne (HDR renk + derinlik) -> dusuk cozunurlukte ortam
//! golgelemesi (ambient occlusion), volumetrik isik ve mesale halesi (glow);
//! alevlerden bloom -> birlestirme + ACES
//! Filmic ton esleme -> ekrana giden 8 bit doku.
//! Otomatik pozlama ve goz uyumu 1x1'lik bir dokuda, tamamen GPU'da hesaplanir
//! (islemci goruntuyu geri okumaz, kare beklemez).
use super::{glsl_sources, pass_complete, SceneLight, ShadowFrame, SkyLight, SkyTones, VoxelFrame, VOXEL_GLSL};
use super::timing::mark;
use super::postfx_shaders::*;
use macroquad::miniquad;
use macroquad::prelude::*;

/// Bloom seviyeleri (ilki yarim cozunurluk)
const BLOOM_LEVELS: usize = 6;
/// Halesi cizilen en fazla mesale (Flames dizisi)
pub const MAX_FLAMES: usize = 16;

const BLOOM_STRENGTH: f32 = 0.35;
const GLOW_STRENGTH: f32 = 0.045;
/// Uzaktaki arazinin havaya karismasi (blok basina)
const HAZE: f32 = 0.0005;

/// Hangi son islemler acik
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PostSettings {
    pub ao: bool,
    pub volumetric: bool,
    pub aces: bool,
    /// Alevlerin parlakligi cevreye yayilir
    pub bloom: bool,
    /// Mesalelerin cevresinde havada isik halesi
    pub glow: bool,
    /// Otomatik pozlama: parlaklik ekranda gorunenden olculur
    pub auto_exposure: bool,
    /// Pozlama aninda degil, goz gibi zamanla degisir
    pub eye_adaptation: bool,
    /// Aydinliga cikinca kisa bir kamasma
    pub light_adaptation: bool,
    /// Karanlikta goz yavas yavas daha iyi gorur, renkler solar
    pub dark_adaptation: bool,
    /// Isigin bloklardan sekmesi (voxel cone tracing)
    pub gi: bool,
    /// Ekrandaki yuzeylerden seken isik
    pub ssgi: bool,
    pub contact_shadows: bool,
    pub fog: bool,
    /// Uzak arazi havanin rengine karisir
    pub scattering: bool,
}

impl PostSettings {
    /// Seken isik ya da temas golgesi gecisi gerekli mi
    fn bounce(&self) -> bool {
        self.gi || self.ssgi || self.contact_shadows
    }

    fn half(&self) -> bool {
        self.ao || self.volumetric || self.bounce() || self.fog || self.scattering
    }

    pub fn any(&self) -> bool {
        self.half() || self.aces || self.bloom || self.glow || self.auto_exposure
    }
}

/// Bu karenin kamerasi ve isigi (cizim kokune gore)
pub struct PostFrame {
    pub settings: PostSettings,
    pub camera: Camera3D,
    pub shadow: ShadowFrame,
    pub sky: SkyLight,
    /// Huzmelerin gucu 0..1: gokyuzu gorunmeli ve kamera bir golgenin icinde olmali
    pub open: f32,
    /// Kamera bir seyin golgesinde 0..1: sisteki golge cizgileri de yalnizca orada
    pub cover: f32,
    /// Yalnizca kapali yerde azalir (bulut kesmez): uzaktaki pusun isigi
    pub air: f32,
    /// Otomatik pozlama kapaliyken parlaklik carpani (bkz. `exposure_for`)
    pub exposure: f32,
    /// Gecen sure (sn)
    pub dt: f32,
    /// Gorunen mesaleler (cizim kokune gore, w: guc), en fazla MAX_FLAMES
    pub flames: Vec<Vec4>,
    /// Sahnenin isigi; seken isik ve sis ayni degerleri kullanir
    pub light: SceneLight,
    /// Voxel isik hacmi (yoksa seken isik ve sis cizilmez)
    pub voxels: Option<VoxelFrame>,
    pub tones: SkyTones,
    /// Cizim koku (dunyadaki yeri)
    pub rel: Vec3,
    /// Golge haritasi bu karede cizildi mi
    pub sunlit: bool,
    pub fog: FogFrame,
    /// Kamera su altindaysa derin suyun rengi (dogrusal), w: blok basina
    /// yogunluk; degilse 0 (bkz. `enter_water`)
    pub water: Vec4,
}

impl PostFrame {
    /// Kamera su altinda, yuzeyden `depth` blok asagida. `surface`: yuzeye
    /// dusen isik. Havanin sisi ve pusu suda yoktur, huzmeler zayiflar.
    pub fn enter_water(&mut self, surface: Vec3, depth: f32) {
        self.water = water_fog(surface, depth, &mut self.fog);
        self.open *= 0.35;
    }
}

fn water_fog(surface: Vec3, depth: f32, air: &mut FogFrame) -> Vec4 {
    (air.density, air.far) = (0.0, 0.0);
    ((WATER_FOG * surface).powf(2.2) * (-depth.max(0.0) * 0.05).exp().max(0.15)).extend(WATER_DENSITY)
}

/// Su altinda uzagin rengi (gunduz, ekran uzayinda) ve blok basina yogunluk
const WATER_FOG: Vec3 = vec3(0.10, 0.31, 0.50);
const WATER_DENSITY: f32 = 0.075;

/// Bu karenin sisi
#[derive(Clone, Copy, Debug, Default)]
pub struct FogFrame {
    /// Oyuncunun yakinindaki yogunluk (blok basina)
    pub density: f32,
    /// Uzaktaki sisin yogunlugu: gun boyu surer
    pub far: f32,
    /// Sisin en yogun oldugu yukseklik
    pub base: f32,
    pub time: f32,
}

/// Gozun alisacagi pozlama: `light` = goz hizasindaki isigin parlakligi (0..1).
/// ACES koyu tonlari iyice koyultur; gece ve magarada bu telafi edilir.
pub fn exposure_for(light: f32) -> f32 {
    1.1 * light.clamp(0.05, 1.0).powf(-0.65)
}

/// Isik gecisleri (AO, seken isik, sis) ekranin yarisi kadar pikselde
/// hesaplanir. Kalite ayari sahneyi buyutunce onlar buyumez: yumusak
/// etkilerde fark gorunmez ama yuk dort katina cikardi.
fn light_divisor(scale: f32) -> u32 {
    (2.0 * scale).round().max(2.0) as u32
}

#[repr(C)]
struct GatherUniforms {
    shadow: Mat4,
    proj: Vec4,
    eye: Vec4,
    right: Vec4,
    up: Vec4,
    front: Vec4,
    sun: Vec4,
    size: Vec4,
    grid: Vec4,
    flames: [Vec4; MAX_FLAMES],
}

/// LIT_HEADER'in uniform'lari + gecisin kendi iki vektoru
#[repr(C)]
struct LitUniforms {
    shadow: Mat4,
    proj: Vec4,
    eye: Vec4,
    right: Vec4,
    up: Vec4,
    front: Vec4,
    sun: Vec4,
    size: Vec4,
    sun_light: Vec4,
    level: Vec4,
    torch: Vec4,
    vox: Vec4,
    own: [Vec4; 2],
}

#[repr(C)]
struct SmoothUniforms {
    half: Vec4,
    mode: Vec4,
    back: Mat4,
}

#[repr(C)]
struct CompositeUniforms {
    half: Vec4,
    clip: Vec4,
    shafts: Vec4,
    glow: Vec4,
    eye: Vec4,
    haze_sun: Vec4,
    haze_far: Vec4,
    view: Vec4,
    to_sun: Vec4,
    water: Vec4,
    full: Vec4,
}

/// Goz uyumunun durumu: sirayla yazilan iki 1x1 doku (biri onceki kare)
struct Adapt {
    /// Sahnenin parlakligi: 16x9, MEASURE_FRAGMENT
    cells: (miniquad::RenderPass, miniquad::TextureId),
    passes: [(miniquad::RenderPass, miniquad::TextureId); 2],
    current: usize,
    weight: f32,
    /// Son hesaplanan karenin zamani (yoksa bastan baslar)
    last: Option<f64>,
}

/// Pozlama olcumunde 64 x 36 yerin agirliklarinin toplami (`MEASURE_FRAGMENT`)
fn measure_weight() -> f32 {
    let at = |i: i32, n: i32| ((i as f64 + 0.5) / n as f64 - 0.5).powi(2);
    (0..36).flat_map(|y| (0..64).map(move |x| 0.25 + (-7.0 * (at(x, 64) + at(y, 36))).exp())).sum::<f64>() as f32
}

/// Bu kadar ara verilirse (menu, dunya yukleme) goz yeni yere alismis baslar
const ADAPT_RESTART_SECS: f64 = 1.0;

/// Onceki karenin kamerasi. Isik gecisleri iki yariya ayrilir, her karede
/// biri yenilenir; oteki, yuzeyin onceki karedeki yerinden okunur
/// (SMOOTH_ALL_FRAGMENT).
#[derive(Clone, Copy)]
struct Past {
    /// Ekran yeri * uzaklik <-> dunya yonu
    basis: Mat3,
    eye: Vec3,
    settings: PostSettings,
    time: f64,
    /// Yenilenen yari: AO ve huzmeler mi, seken isik ve sis mi
    gathered: bool,
}

/// Onceki kareden bu kadar sonra (sn) ya da goz bu kadar (blok) ziplayinca
/// gecislerin hepsi yenilenir
const PAST_SECS: f64 = 0.2;
const PAST_JUMP: f32 = 4.0;

/// Boyuta bagli hedefler
struct Targets {
    size: (u32, u32),
    out: (u32, u32),
    divisor: u32,
    /// Isik gecislerinin cozunurlugu (kayan noktali hedef desteklenmiyorsa None)
    half: Option<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    /// Seken isik, sis ve sahnenin kucuk hali (NEAR_FRAGMENT); `half` ile ayni boy
    lit: Vec<(miniquad::RenderPass, miniquad::TextureId)>,
    /// `lit`in sonuncusunun onceki karedeki hali: her kare yer degisirler
    near_past: Option<(miniquad::RenderPass, miniquad::TextureId)>,
    /// `half` ve `lit`in gurultusu alinmis halleri (uc doku) ve gecisleri:
    /// hepsini birden yazan tek gecis ya da doku basina bir
    smooth: Vec<miniquad::TextureId>,
    smooth_passes: Vec<miniquad::RenderPass>,
    /// Bloom seviyeleri (desteklenmiyorsa bos)
    bloom: Vec<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    output: miniquad::RenderPass,
    texture: Texture2D,
}

pub struct PostFx {
    near: miniquad::Pipeline,
    gather: miniquad::Pipeline,
    /// Derlenmezse None: o etki cizilmez
    bounce: Option<miniquad::Pipeline>,
    fog: Option<miniquad::Pipeline>,
    smooth: miniquad::Pipeline,
    /// Uc gurultu temizligi tek geciste (desteklenmiyorsa None)
    smooth_all: Option<miniquad::Pipeline>,
    composite: miniquad::Pipeline,
    /// Sahne ekranin iki katiyken: 2x2 pikseli kendisi ortalar
    composite_half: Option<miniquad::Pipeline>,
    /// Suyun altindaki derinlik (BEHIND_FRAGMENT): yalnizca cok ornekli sahneden
    behind: Option<miniquad::Pipeline>,
    behind_target: Option<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    measure: miniquad::Pipeline,
    bloom_down: miniquad::Pipeline,
    bloom_up: miniquad::Pipeline,
    adapt_pipeline: miniquad::Pipeline,
    /// Kayan noktali 1x1 hedef desteklenmiyorsa None (eski pozlama kullanilir)
    adapt: Option<Adapt>,
    quad: miniquad::Bindings,
    targets: Option<Targets>,
    past: Option<Past>,
}

const GL_R32F: u32 = 0x822E;
const GL_RED: u32 = 0x1903;

/// Cok ornekli sahnenin (renk, derinlik) bagli durdugu doku yuvalari: miniquad
/// en fazla 12 kullanir
pub(super) const SCENE_UNITS: [u32; 2] = [12, 13];

/// Ekrani kaplayan tek ucgen
pub(super) fn screen_triangle(ctx: &mut dyn miniquad::RenderingBackend) -> miniquad::Bindings {
    use miniquad::{BufferSource, BufferType, BufferUsage::Immutable};
    let vb = ctx.new_buffer(BufferType::VertexBuffer, Immutable, BufferSource::slice(&[-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0]));
    let ib = ctx.new_buffer(BufferType::IndexBuffer, Immutable, BufferSource::slice(&[0u16, 1, 2]));
    miniquad::Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: Vec::new() }
}

pub(super) fn pipeline(
    ctx: &mut dyn miniquad::RenderingBackend,
    fragment: &str,
    images: &[&str],
    uniforms: Vec<miniquad::UniformDesc>,
    params: miniquad::PipelineParams,
) -> Option<miniquad::Pipeline> {
    use miniquad::*;
    let support = ctx.info().glsl_support;
    let shader = glsl_sources(&support, VERTEX, fragment).iter().find_map(|(vertex, fragment)| {
        let meta = ShaderMeta {
            images: images.iter().map(|s| s.to_string()).collect(),
            uniforms: UniformBlockLayout { uniforms: uniforms.clone() },
        };
        ctx.new_shader(ShaderSource::Glsl { vertex, fragment }, meta)
            .map_err(|e| eprintln!("Son islem shader'i derlenemedi: {e}"))
            .ok()
    })?;
    let pipeline = ctx.new_pipeline(
        &[BufferLayout::default()],
        &[VertexAttribute::new("pos", VertexFormat::Float2)],
        shader,
        params,
    );
    if fragment.contains("sampler2DMS") {
        // miniquad cok ornekli doku baglayamaz: yuvalari burada verilir
        ctx.apply_pipeline(&pipeline);
        unsafe {
            use miniquad::gl::*;
            let mut program = 0;
            glGetIntegerv(0x8B8D, &mut program); // GL_CURRENT_PROGRAM
            for (name, unit) in [(c"SceneMS", SCENE_UNITS[0]), (c"DepthMS", SCENE_UNITS[1])] {
                let at = glGetUniformLocation(program as u32, name.as_ptr() as *const _);
                if at >= 0 {
                    glUniform1i(at, unit as i32);
                }
            }
        }
    }
    Some(pipeline)
}

impl Adapt {
    fn new() -> Option<Self> {
        let mut passes = Vec::new();
        for (width, height) in [(1, 1), (1, 1), (16, 9)] {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width,
                height,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            passes.push((ctx.new_render_pass(texture, None), texture));
        }
        if passes.iter().all(|p| pass_complete(p.0).0) {
            return Some(Adapt { cells: passes[2], passes: [passes[0], passes[1]], current: 0, weight: measure_weight(), last: None });
        }
        for (pass, _) in passes {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
        }
        None
    }
}

impl PostFx {
    /// Shader'lar derlenmezse None (sahne eskisi gibi dogrudan cizilir).
    /// `samples`: sahne cok ornekli dokudan okunacaksa ornek sayisi, yoksa 1
    pub fn new(samples: i32) -> Option<Self> {
        use miniquad::{UniformDesc as U, UniformType::*};
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let direct = samples > 1;
        let scene = format!("#define MS {samples}\n{}", SCENE_GLSL[direct as usize]);
        let from_scene = |source: &str| source.replace("//SCENE", &scene);
        let near = pipeline(ctx, &from_scene(NEAR_FRAGMENT), &["Depth", "Scene"], vec![U::new("Proj", Float4), U::new("Size", Float4)], Default::default())?;
        let gather = pipeline(
            ctx,
            &from_scene(GATHER_FRAGMENT),
            &["Depth", "ShadowMap", "Near"],
            vec![
                U::new("ShadowMat", Mat4),
                U::new("Proj", Float4),
                U::new("Eye", Float4),
                U::new("Right", Float4),
                U::new("Up", Float4),
                U::new("Front", Float4),
                U::new("Sun", Float4),
                U::new("Size", Float4),
                U::new("Grid", Float4),
                U::new("Flames", Float4).array(MAX_FLAMES),
            ],
            Default::default(),
        )?;
        let lit = |ctx: &mut dyn miniquad::RenderingBackend, body: &str, image: &[&str], own: [&str; 2]| {
            let source = format!("{}{}", from_scene(LIT_HEADER).replace("//VOXELS", VOXEL_GLSL), body);
            let names = ["Proj", "Eye", "Right", "Up", "Front", "Sun", "Size", "SunLight", "Level", "Torch", "Vox", own[0], own[1]];
            let mut uniforms = vec![U::new("ShadowMat", Mat4)];
            uniforms.extend(names.map(|n| U::new(n, Float4)));
            let images = [&["Depth", "ShadowMap", "VoxColor", "VoxLight"], image].concat();
            pipeline(ctx, &source, &images, uniforms, Default::default())
        };
        let bounce = lit(ctx, BOUNCE_FRAGMENT, &["Near"], ["Mode", "Grid"]);
        let fog = lit(ctx, FOG_FRAGMENT, &[], ["Fog", "FogSky"]);
        let smooth = pipeline(ctx, SMOOTH_FRAGMENT, &["Gather", "Source"], vec![U::new("Half", Float4), U::new("Mode", Float4)], Default::default())?;
        let modern = ctx.info().glsl_support;
        let smooth_all = (modern.v130 || modern.v150 || modern.v330)
            .then(|| pipeline(ctx, SMOOTH_ALL_FRAGMENT, &["Gather", "Bounce", "FogMap", "Near", "NearPast"], vec![U::new("Half", Float4), U::new("Mode", Float4), U::new("Back", Mat4)], Default::default()))
            .flatten();
        let composite = |ctx: &mut dyn miniquad::RenderingBackend, side: &str| {
            let names = ["Half", "Clip", "Shafts", "Glow", "Eye", "HazeSun", "HazeFar", "View", "ToSun", "Water", "Full"];
            pipeline(
                ctx,
                &from_scene(COMPOSITE_FRAGMENT).replace("//SIDE", side),
                &["Scene", "Depth", "Gather", "Bloom", "Adapted", "Bounce", "FogMap"],
                names.map(|n| U::new(n, Float4)).to_vec(),
                Default::default(),
            )
        };
        let composite_half = composite(ctx, "#define SIDE 2.0");
        let composite = composite(ctx, "#define SIDE 1.0")?;
        let behind = direct.then(|| pipeline(ctx, BEHIND_FRAGMENT, &[], Vec::new(), Default::default())).flatten();
        let measure = pipeline(ctx, &from_scene(MEASURE_FRAGMENT), &["Scene"], Vec::new(), Default::default())?;
        let bloom_down = pipeline(ctx, BLOOM_DOWN, &["Source"], vec![U::new("Texel", Float4)], Default::default())?;
        let add = miniquad::BlendState::new(
            miniquad::Equation::Add,
            miniquad::BlendFactor::One,
            miniquad::BlendFactor::One,
        );
        let bloom_up = pipeline(
            ctx,
            BLOOM_UP,
            &["Source"],
            vec![U::new("Texel", Float4)],
            miniquad::PipelineParams { color_blend: Some(add), ..Default::default() },
        )?;
        let adapt_pipeline = pipeline(
            ctx,
            ADAPT_FRAGMENT,
            &["Cells", "Previous"],
            vec![U::new("Eye", Float4), U::new("Dark", Float4)],
            Default::default(),
        )?;
        let quad = screen_triangle(ctx);
        Some(PostFx {
            near,
            gather,
            bounce,
            fog,
            smooth,
            smooth_all,
            composite,
            composite_half,
            behind,
            behind_target: None,
            measure,
            bloom_down,
            bloom_up,
            adapt_pipeline,
            adapt: Adapt::new(),
            quad,
            targets: None,
            past: None,
        })
    }

    pub fn texture(&self) -> Option<&Texture2D> {
        self.targets.as_ref().map(|t| &t.texture)
    }

    /// Cok ornekli sahnenin derinligini yari boyda bir dokuya yazar; `area`:
    /// dortgen (x0, y0, x1, y1), `size`: dokunun boyu. Yapilamiyorsa None
    pub fn copy_behind(&mut self, size: (u32, u32), area: Area) -> Option<miniquad::TextureId> {
        let pipeline = self.behind?;
        if self.behind_target.is_none_or(|t| t.2 != size) {
            self.release_behind();
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: size.0,
                height: size.1,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            super::target::size_texture(ctx, texture, size.0, size.1, GL_R32F, GL_RED);
            self.behind_target = Some((ctx.new_render_pass(texture, None), texture, size));
            if !pass_complete(self.behind_target?.0).0 {
                self.release_behind();
                self.behind = None;
                return None;
            }
        }
        let (pass, texture, _) = self.behind_target?;
        let ctx = unsafe { get_internal_gl() }.quad_context;
        self.quad.images.clear();
        ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&pipeline);
        cut(ctx, area);
        ctx.apply_bindings(&self.quad);
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
        Some(texture)
    }

    fn release_behind(&mut self) {
        if let Some((pass, ..)) = self.behind_target.take() {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
        }
    }

    pub fn release(&mut self) {
        self.release_behind();
        if let Some(t) = self.targets.take() {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.delete_render_pass(t.output);
            if let Some((pass, ..)) = t.half {
                ctx.delete_render_pass(pass);
            }
            for pass in t.lit.into_iter().chain(t.near_past).map(|l| l.0).chain(t.smooth_passes) {
                ctx.delete_render_pass(pass);
            }
            for (pass, ..) in t.bloom {
                ctx.delete_render_pass(pass);
            }
        }
    }

    fn ensure(&mut self, size: (u32, u32), out: (u32, u32), divisor: u32) {
        if self.targets.as_ref().is_some_and(|t| t.size == size && t.out == out && t.divisor == divisor) {
            return;
        }
        self.release();
        self.past = None;
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let hs = (size.0.div_ceil(divisor), size.1.div_ceil(divisor));
        let gather = ctx.new_render_texture(miniquad::TextureParams {
            width: hs.0,
            height: hs.1,
            format: miniquad::TextureFormat::RGBA16F,
            min_filter: miniquad::FilterMode::Nearest,
            mag_filter: miniquad::FilterMode::Nearest,
            ..Default::default()
        });
        let half_pass = ctx.new_render_pass(gather, None);
        let output_tex = ctx.new_render_texture(miniquad::TextureParams {
            width: out.0,
            height: out.1,
            ..Default::default()
        });
        let output = ctx.new_render_pass(output_tex, None);
        let half = if pass_complete(half_pass).0 {
            Some((half_pass, gather, hs))
        } else {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(half_pass);
            None
        };
        let texture = || {
            unsafe { get_internal_gl() }.quad_context.new_render_texture(miniquad::TextureParams {
                width: hs.0,
                height: hs.1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            })
        };
        let pass_of = |t: &miniquad::TextureId| unsafe { get_internal_gl() }.quad_context.new_render_pass(*t, None);
        let mut near_past = None;
        let (mut lit, mut smooth, mut smooth_passes) = (Vec::new(), Vec::new(), Vec::new());
        if half.is_some() {
            lit.extend((0..3).map(|_| texture()).map(|t| (pass_of(&t), t)));
            near_past = Some(texture()).map(|t| (pass_of(&t), t));
            smooth.extend((0..3).map(|_| texture()));
            if self.smooth_all.is_some() {
                let pass = unsafe { get_internal_gl() }.quad_context.new_render_pass_mrt(&smooth, None, None);
                if pass_complete(pass).0 {
                    smooth_passes.push(pass);
                } else {
                    // Gecisle birlikte dokulari da silinir
                    unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
                    smooth = (0..3).map(|_| texture()).collect();
                    self.smooth_all = None;
                }
            }
            if smooth_passes.is_empty() {
                smooth_passes.extend(smooth.iter().map(pass_of));
            }
        }
        let mut bloom = Vec::new();
        let mut level = size;
        for _ in 0..BLOOM_LEVELS {
            level = (level.0.div_ceil(2), level.1.div_ceil(2));
            if level.0.min(level.1) < 4 {
                break;
            }
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: level.0,
                height: level.1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Linear,
                mag_filter: miniquad::FilterMode::Linear,
                ..Default::default()
            });
            let pass = ctx.new_render_pass(texture, None);
            if !pass_complete(pass).0 {
                unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
                break;
            }
            bloom.push((pass, texture, level));
        }
        self.targets = Some(Targets { size, out, divisor, half, lit, near_past, smooth, smooth_passes, bloom, output, texture: Texture2D::from_miniquad_texture(output_tex) });
    }

    /// Otomatik pozlama ve goz uyumunu bir kare ilerletir; kapaliysa ya da
    /// desteklenmiyorsa None, yoksa durumun dokusu.
    fn step_adaptation(&mut self, scene: miniquad::TextureId, frame: &PostFrame) -> Option<miniquad::TextureId> {
        let s = frame.settings;
        let state = self.adapt.as_mut()?;
        if !s.auto_exposure {
            state.last = None;
            return None;
        }
        let now = get_time();
        let first = state.last.is_none_or(|t| now - t > ADAPT_RESTART_SECS);
        state.last = Some(now);
        let previous = state.passes[state.current].1;
        state.current = 1 - state.current;
        let (pass, texture) = state.passes[state.current];
        let on = |b: bool| b as u8 as f32;
        // Isiga ve karanliga alisma goz uyumunun parcalari
        let uniforms = [
            vec4(frame.dt.clamp(0.0, 0.1), on(first), on(s.eye_adaptation), on(s.light_adaptation)),
            vec4(on(s.eye_adaptation && s.dark_adaptation), frame.water.truncate().dot(vec3(0.2126, 0.7152, 0.0722)), state.weight, 0.0),
        ];
        let ctx = unsafe { get_internal_gl() }.quad_context;
        self.quad.images = vec![scene];
        ctx.begin_pass(Some(state.cells.0), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&self.measure);
        ctx.apply_bindings(&self.quad);
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
        self.quad.images = vec![state.cells.1, previous];
        ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&self.adapt_pipeline);
        ctx.apply_bindings(&self.quad);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
        Some(texture)
    }

    /// Sahneyi isler; sonuc `texture()`, `to_screen` ise (ve sahne ekranin iki
    /// katiysa) dogrudan ekran: o zaman `true` dondurur. `depth` yoksa sadece ton esleme.
    /// `out`: sonucun boyu (sahneninki ya da tam yarisi). `scale`: sahnenin
    /// ekrana gore buyuklugu (grafik kalitesi). `resolve`: sahne cok ornekliyse
    /// verilen dortgeni (x0, y0, x1, y1) `scene` dokusuna indirir
    pub fn run(
        &mut self,
        scene: miniquad::TextureId,
        depth: Option<miniquad::TextureId>,
        size: (u32, u32),
        out: (u32, u32),
        scale: f32,
        frame: &PostFrame,
        to_screen: bool,
        resolve: &dyn Fn([i32; 4]),
    ) -> bool {
        let out = if self.composite_half.is_some() { out } else { size };
        let to_screen = to_screen && out != size;
        self.ensure(size, out, light_divisor(scale));
        unsafe { get_internal_gl() }.flush();
        mark("pozlama");
        let adapted = self.step_adaptation(scene, frame);
        let Some(t) = self.targets.as_mut() else {
            return false;
        };
        if let Some((now, past)) = t.lit.get_mut(2).zip(t.near_past.as_mut()) {
            std::mem::swap(now, past);
        }
        let t = &*t;
        let s = frame.settings;
        let cam = &frame.camera;
        let gl = unsafe { get_internal_gl() };
        let ctx = gl.quad_context;
        let inv = |s: (u32, u32)| vec4(s.0 as f32, s.1 as f32, 1.0 / s.0.max(1) as f32, 1.0 / s.1.max(1) as f32);
        let flames = if s.glow { frame.flames.len().min(MAX_FLAMES) } else { 0 };
        let bright = super::flame::take_region().filter(|_| s.bloom && !t.bloom.is_empty());
        let bloom = bright.is_some();
        let half = t.half.filter(|_| s.half() || flames > 0).zip(depth);
        let mut drawn = [false; 2];
        let last = self.past.take();
        let shafts = if s.volumetric { // Gunduz huzmeler sicak: gokyuzunun ve bulutun beyazindan ayrilir
            let warm = if frame.sky.color.x > frame.sky.color.z { vec3(1.0, 0.86, 0.62) } else { Vec3::ONE };
            frame.sky.color.powf(2.2) * warm * frame.sky.scatter * frame.open
        } else { Vec3::ZERO };
        // `open` ustel soner, tam sifir olmaz: gorunmeyecek kadar azsa golge haritasi hic okunmaz
        let shafts = if shafts.max_element() > 1e-7 { shafts } else { Vec3::ZERO };
        if let Some(((pass, gathered, hs), depth)) = half {
            let front = (cam.target - cam.position).normalize();
            let right = front.cross(cam.up).normalize_or_zero();
            let up = right.cross(front);
            let tan = (cam.fovy * 0.5).tan();
            let uniforms = GatherUniforms {
                shadow: frame.shadow.matrix,
                proj: vec4(tan * cam.aspect.unwrap_or(1.0), tan, cam.z_near, cam.z_far),
                eye: cam.position.extend(s.ao as u8 as f32),
                right: right.extend((shafts != Vec3::ZERO) as u8 as f32),
                up: up.extend(flames as f32),
                front: front.extend(0.0),
                sun: frame.sky.dir.extend(0.0),
                size: inv(size),
                grid: inv(hs),
                flames: std::array::from_fn(|i| frame.flames.get(i).copied().unwrap_or_default()),
            };
            // Iki yarisi da gerekliyse her karede biri: seken isik tek basina
            // ortam golgesi, huzme ve sisin toplami kadar surer
            let (now, eye) = (get_time(), cam.position + frame.rel);
            let whole = (s.bounce() || s.fog) && frame.voxels.is_some() && self.smooth_all.is_some();
            let last = last.filter(|p| whole && p.settings == s && now - p.time < PAST_SECS && p.eye.distance(eye) < PAST_JUMP);
            let gathers = last.is_none_or(|p| !p.gathered);
            let lights = last.is_none_or(|p| p.gathered);
            let basis = Mat3::from_cols(right * uniforms.proj.x, up * tan, front);
            mark("ao_huzme");
            let (near_pass, near) = t.lit[2];
            if s.ao || s.ssgi || whole {
                self.quad.images = vec![depth, scene];
                ctx.begin_pass(Some(near_pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(&self.near);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&[vec4((lights && s.ssgi) as u8 as f32, 0.0, cam.z_near, cam.z_far), uniforms.size]));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
            }
            if gathers {
            self.quad.images = vec![depth, frame.shadow.texture, near];
            ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
            ctx.apply_pipeline(&self.gather);
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            ctx.draw(0, 3, 1);
            ctx.end_render_pass();
            }
            // Seken isik + temas golgesi, sonra sis
            let l = &frame.light;
            let torch = Vec3::from(l.torch_color).powf(2.2);
            let on = |b: bool| b as u8 as f32;
            let strength = if frame.sunlit { frame.sky.strength } else { 0.0 };
            let day = l.daylight.max(l.min);
            let modes = vec4(on(s.gi), on(s.ssgi), on(s.contact_shadows), 0.0);
            let fog_sky = frame.tones.far.lerp(frame.tones.sun, 0.35).lerp(frame.tones.top, 0.35).powf(2.2) * (0.35 + 0.65 * day);
            let jobs = [
                (s.bounce(), self.bounce.as_ref(), [modes, inv(hs)], true),
                (s.fog, self.fog.as_ref(), [vec4(frame.fog.density, frame.fog.base, frame.fog.time, strength * day), fog_sky.extend(frame.fog.far)], false),
            ];
            for (i, (wanted, pipeline, own, needs_near)) in jobs.into_iter().enumerate() {
                let (true, Some(pipeline), Some(v), Some(&(pass, _))) = (wanted, pipeline, frame.voxels, t.lit.get(i)) else {
                    continue;
                };
                drawn[i] = true;
                if !(if i == 0 { lights } else { gathers }) {
                    continue;
                }
                let uniforms = LitUniforms {
                    shadow: frame.shadow.matrix,
                    proj: vec4(tan * cam.aspect.unwrap_or(1.0), tan, cam.z_near, cam.z_far),
                    eye: cam.position.extend(0.0),
                    right: right.extend(0.0),
                    up: up.extend(0.0),
                    front: front.extend(0.0),
                    sun: frame.sky.dir.extend(strength),
                    size: inv(size),
                    sun_light: frame.sky.color.powf(2.2).extend(frame.cover),
                    level: vec4(l.daylight, l.min, l.curve, l.torch),
                    torch: torch.extend(0.0),
                    vox: v.vox,
                    own,
                };
                self.quad.images = vec![depth, frame.shadow.texture, v.color, v.light];
                mark(if i == 0 { "seken_isik" } else { "sis" });
                if needs_near {
                    self.quad.images.push(near);
                }
                ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(pipeline);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
            }
            // Gurultu burada, az sayida pikselde temizlenir; birlestirme tam
            // cozunurlukte yalnizca dort komsu okur
            mark("gurultu");
            let sources = [Some(gathered), drawn[0].then(|| t.lit[0].1), drawn[1].then(|| t.lit[1].1)];
            if let (Some(all), [pass]) = (&self.smooth_all, &t.smooth_passes[..]) {
                self.quad.images = sources.iter().map(|s| s.unwrap_or(gathered)).collect();
                self.quad.images.extend([near, t.near_past.map_or(near, |p| p.1)]);
                let back = last.map_or(Mat4::IDENTITY, |p| {
                    let turn = p.basis.inverse();
                    Mat4::from_mat3(turn * basis) + Mat4::from_cols(Vec4::ZERO, Vec4::ZERO, Vec4::ZERO, (turn * (eye - p.eye)).extend(0.0))
                });
                ctx.begin_pass(Some(*pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(all);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&SmoothUniforms { half: inv(hs), mode: vec4(on(drawn[0]), on(drawn[1]), on(!gathers), on(!lights)), back }));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
                self.past = whole.then_some(Past { basis, eye, settings: s, time: now, gathered: gathers });
            } else {
            for (i, (source, &pass)) in sources.into_iter().zip(&t.smooth_passes).enumerate() {
                let Some(source) = source else {
                    continue;
                };
                self.quad.images = vec![gathered, source];
                ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(&self.smooth);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&[inv(hs), vec4(on(i == 0), 0.0, 0.0, 0.0)]));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
            }
            }
        }
        mark("bloom");
        if let Some(bright) = bright {
            // Asagi: sahne -> 1/2 -> 1/4 ...; sonra yukari dogru toplanir.
            // Yalnizca isigin ulasabildigi dortgen hesaplanir: gerisi siyahtir
            let levels: Vec<_> = t.bloom.iter().map(|b| b.2).collect();
            let (down, up) = bloom_areas(bright, size, &levels);
            let [x0, y0, x1, y1] = down[0].map(|v| v * 2);
            resolve([(x0 - 4).max(0), (y0 - 4).max(0), (x1 + 4).min(size.0 as i32), (y1 + 4).min(size.1 as i32)]);
            let mut source = (scene, size);
            for (i, &(pass, texture, level)) in t.bloom.iter().enumerate() {
                let texel = inv(source.1);
                let texel = vec4(texel.z, texel.w, (i == 0) as u8 as f32, 0.0);
                self.quad.images = vec![source.0];
                ctx.begin_pass(Some(pass), miniquad::PassAction::clear_color(0.0, 0.0, 0.0, 0.0));
                ctx.apply_pipeline(&self.bloom_down);
                cut(ctx, down[i]);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&texel));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
                source = (texture, level);
            }
            for i in (1..t.bloom.len()).rev() {
                let (_, small, level) = t.bloom[i];
                let texel = inv(level);
                self.quad.images = vec![small];
                ctx.begin_pass(Some(t.bloom[i - 1].0), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(&self.bloom_up);
                cut(ctx, up[i - 1]);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&texel));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
            }
        }
        let uniforms = CompositeUniforms {
            half: inv(t.half.map_or((1, 1), |h| h.2)),
            clip: vec4(cam.z_near, cam.z_far, half.is_some() as u8 as f32, s.aces as u8 as f32),
            // Ne ACES ne otomatik pozlama: goruntunun parlakligi degismez
            shafts: shafts.extend(if s.aces { frame.exposure } else { 1.0 }),
            glow: (vec3(1.0, 0.46, 0.13) * GLOW_STRENGTH).extend(if bloom { BLOOM_STRENGTH } else { 0.0 }),
            eye: vec4(
                adapted.is_some() as u8 as f32,
                (drawn[0] && (s.gi || s.ssgi)) as u8 as f32,
                drawn[1] as u8 as f32,
                (drawn[0] && s.contact_shadows) as u8 as f32,
            ),
            haze_sun: frame.tones.sun.powf(2.2).extend(if s.scattering && frame.water.w <= 0.0 { HAZE } else { 0.0 }),
            haze_far: frame.tones.far.powf(2.2).extend(frame.air),
            view: {
                let tan = (cam.fovy * 0.5).tan();
                vec4(tan * cam.aspect.unwrap_or(1.0), tan, 0.0, 0.0)
            },
            to_sun: {
                let front = (cam.target - cam.position).normalize();
                let right = front.cross(cam.up).normalize_or_zero();
                let side = frame.tones.side;
                vec4(side.dot(right), side.dot(right.cross(front)), side.dot(front), 0.0)
            },
            water: if depth.is_some() { frame.water } else { Vec4::ZERO },
            full: inv(size),
        };
        // Yarim gecis yoksa okunmaz; yine de gecerli bir doku baglanmali
        let gather = half.map_or(frame.shadow.texture, |_| t.smooth[0]);
        self.quad.images = vec![
            scene,
            depth.unwrap_or(frame.shadow.texture),
            gather,
            if bloom { t.bloom[0].1 } else { frame.shadow.texture },
            adapted.unwrap_or(frame.shadow.texture),
            if drawn[0] { t.smooth[1] } else { frame.shadow.texture },
            if drawn[1] { t.smooth[2] } else { frame.shadow.texture },
        ];
        mark("birlestirme");
        ctx.begin_pass((!to_screen).then_some(t.output), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(self.composite_half.as_ref().filter(|_| out != size).unwrap_or(&self.composite));
        ctx.apply_bindings(&self.quad);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
        to_screen
    }
}

/// Dokudaki dortgen: x0, y0, x1, y1 (piksel)
type Area = [i32; 4];

fn cut(ctx: &mut dyn miniquad::RenderingBackend, a: Area) {
    ctx.apply_scissor_rect(a[0], a[1], (a[2] - a[0]).max(0), (a[3] - a[1]).max(0));
}

/// Parlak yerden (`bright`: ekranda -1..1) cikan bloom'un her seviyede
/// ulasabildigi yer: (kuculturken, buyuturken)
fn bloom_areas(bright: [f32; 4], size: (u32, u32), levels: &[(u32, u32)]) -> (Vec<Area>, Vec<Area>) {
    let clip = |a: Area, l: (u32, u32)| [a[0].clamp(0, l.0 as i32), a[1].clamp(0, l.1 as i32), a[2].clamp(0, l.0 as i32), a[3].clamp(0, l.1 as i32)];
    let px = |v: f32, n: u32| (v * 0.5 + 0.5) * n as f32;
    let mut a = [
        px(bright[0], size.0).floor() as i32 - 1,
        px(bright[1], size.1).floor() as i32 - 1,
        px(bright[2], size.0).ceil() as i32 + 1,
        px(bright[3], size.1).ceil() as i32 + 1,
    ];
    // Suzgec kaynakta uc piksel oteyi okur; kalani tek sayili boylarin payi
    let down: Vec<Area> = levels
        .iter()
        .map(|&l| {
            a = clip([a[0].div_euclid(2) - 3, a[1].div_euclid(2) - 3, (a[2] + 1).div_euclid(2) + 3, (a[3] + 1).div_euclid(2) + 3], l);
            a
        })
        .collect();
    let mut up = down.clone();
    for i in (1..levels.len()).rev() {
        let s = up[i];
        let g = clip([s[0] * 2 - 6, s[1] * 2 - 6, s[2] * 2 + 6, s[3] * 2 + 6], levels[i - 1]);
        let d = down[i - 1];
        up[i - 1] = [d[0].min(g[0]), d[1].min(g[1]), d[2].max(g[2]), d[3].max(g[3])];
    }
    (down, up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_reaches_past_the_bright_spot_but_stays_on_screen() {
        let levels = [(960, 540), (480, 270), (240, 135), (120, 68)];
        let (down, up) = bloom_areas([-0.1, -0.1, 0.1, 0.1], (1920, 1080), &levels);
        assert!(down[0][0] < 432 && down[0][2] > 528 && down[0][0] > 400);
        for (i, l) in levels.iter().enumerate() {
            assert!(up[i][0] <= down[i][0] && up[i][2] >= down[i][2]);
            assert!(up[i][0] >= 0 && up[i][3] <= l.1 as i32);
        }
        // Dort seviye yukari cikan hale parlak yerden cok daha genistir
        assert!(up[0][0] < down[0][0] - 20);
        let (_, all) = bloom_areas([-1.0, -1.0, 1.0, 1.0], (1920, 1080), &levels);
        assert_eq!(all[0], [0, 0, 960, 540]);
    }

    #[test]
    fn exposure_weights_match_the_shader() {
        assert!((measure_weight() - 1487.1615).abs() < 0.001);
    }

    /// Suda renk derine indikce koyulasir ama kararmaz; hava sisi susar
    #[test]
    fn water_fog_gets_darker_with_depth_but_never_black() {
        let at = |depth: f32| {
            let mut fog = FogFrame { density: 0.02, far: 0.01, ..Default::default() };
            let color = water_fog(Vec3::ONE, depth, &mut fog);
            assert_eq!((fog.density, fog.far), (0.0, 0.0));
            color
        };
        let (top, mid, deep) = (at(0.0), at(8.0), at(200.0));
        assert!(top.z > mid.z && mid.z > deep.z && deep.z > top.z * 0.1);
        assert!(top.z > top.y && top.y > top.x && top.w == deep.w && top.w > 0.0);
    }

    #[test]
    fn light_passes_keep_their_size_when_the_scene_grows() {
        assert_eq!([0.75, 1.0, 1.5, 2.0].map(light_divisor), [2, 2, 3, 4]);
    }

    #[test]
    fn exposure_rises_in_the_dark_and_stays_bounded() {
        assert!(exposure_for(0.1) > exposure_for(0.5) && exposure_for(0.5) > exposure_for(1.0));
        assert!((exposure_for(1.0) - 1.1).abs() < 1e-5);
        assert!(exposure_for(0.0).is_finite() && exposure_for(0.0) < 8.0);
    }
}
