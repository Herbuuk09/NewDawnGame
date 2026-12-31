//! Son islem: sahne (HDR renk + derinlik) -> dusuk cozunurlukte ortam
//! golgelemesi (ambient occlusion), volumetrik isik ve mesale halesi (glow);
//! alevlerden bloom -> birlestirme + ACES
//! Filmic ton esleme -> ekrana giden 8 bit doku.
//! Otomatik pozlama ve goz uyumu 1x1'lik bir dokuda, tamamen GPU'da hesaplanir
//! (islemci goruntuyu geri okumaz, kare beklemez).
use super::{pass_complete, SceneLight, ShadowFrame, SkyLight, SkyTones, VoxelFrame, VOXEL_GLSL};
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
}

/// Goz uyumunun durumu: sirayla yazilan iki 1x1 doku (biri onceki kare)
struct Adapt {
    passes: [(miniquad::RenderPass, miniquad::TextureId); 2],
    current: usize,
    /// Son hesaplanan karenin zamani (yoksa bastan baslar)
    last: Option<f64>,
}

/// Bu kadar ara verilirse (menu, dunya yukleme) goz yeni yere alismis baslar
const ADAPT_RESTART_SECS: f64 = 1.0;

/// Boyuta bagli hedefler
struct Targets {
    size: (u32, u32),
    divisor: u32,
    /// Isik gecislerinin cozunurlugu (kayan noktali hedef desteklenmiyorsa None)
    half: Option<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    /// Seken isik ve sis (`half` ile ayni boy)
    lit: Vec<(miniquad::RenderPass, miniquad::TextureId)>,
    /// `half` ve `lit`in gurultusu alinmis halleri
    smooth: Vec<(miniquad::RenderPass, miniquad::TextureId)>,
    /// Bloom seviyeleri (desteklenmiyorsa bos)
    bloom: Vec<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    output: miniquad::RenderPass,
    texture: Texture2D,
}

pub struct PostFx {
    gather: miniquad::Pipeline,
    /// Derlenmezse None: o etki cizilmez
    bounce: Option<miniquad::Pipeline>,
    fog: Option<miniquad::Pipeline>,
    smooth: miniquad::Pipeline,
    composite: miniquad::Pipeline,
    bloom_down: miniquad::Pipeline,
    bloom_up: miniquad::Pipeline,
    adapt_pipeline: miniquad::Pipeline,
    /// Kayan noktali 1x1 hedef desteklenmiyorsa None (eski pozlama kullanilir)
    adapt: Option<Adapt>,
    quad: miniquad::Bindings,
    targets: Option<Targets>,
}

fn pipeline(
    ctx: &mut dyn miniquad::RenderingBackend,
    fragment: &str,
    images: &[&str],
    uniforms: Vec<miniquad::UniformDesc>,
    params: miniquad::PipelineParams,
) -> Option<miniquad::Pipeline> {
    use miniquad::*;
    let shader = ctx
        .new_shader(
            ShaderSource::Glsl { vertex: VERTEX, fragment },
            ShaderMeta {
                images: images.iter().map(|s| s.to_string()).collect(),
                uniforms: UniformBlockLayout { uniforms },
            },
        )
        .map_err(|e| eprintln!("Son islem shader'i derlenemedi: {e}"))
        .ok()?;
    Some(ctx.new_pipeline(
        &[BufferLayout::default()],
        &[VertexAttribute::new("pos", VertexFormat::Float2)],
        shader,
        params,
    ))
}

impl Adapt {
    fn new() -> Option<Self> {
        let mut passes = Vec::new();
        for _ in 0..2 {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: 1,
                height: 1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            passes.push((ctx.new_render_pass(texture, None), texture));
        }
        if passes.iter().all(|p| pass_complete(p.0).0) {
            return Some(Adapt { passes: [passes[0], passes[1]], current: 0, last: None });
        }
        for (pass, _) in passes {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
        }
        None
    }
}

impl PostFx {
    /// Shader'lar derlenmezse None (sahne eskisi gibi dogrudan cizilir)
    pub fn new() -> Option<Self> {
        use miniquad::{UniformDesc as U, UniformType::*};
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let gather = pipeline(
            ctx,
            GATHER_FRAGMENT,
            &["Depth", "ShadowMap"],
            vec![
                U::new("ShadowMat", Mat4),
                U::new("Proj", Float4),
                U::new("Eye", Float4),
                U::new("Right", Float4),
                U::new("Up", Float4),
                U::new("Front", Float4),
                U::new("Sun", Float4),
                U::new("Size", Float4),
                U::new("Flames", Float4).array(MAX_FLAMES),
            ],
            Default::default(),
        )?;
        let lit = |ctx: &mut dyn miniquad::RenderingBackend, body: &str, image: &[&str], own: [&str; 2]| {
            let source = format!("{}{}", LIT_HEADER.replace("//VOXELS", VOXEL_GLSL), body);
            let names = ["Proj", "Eye", "Right", "Up", "Front", "Sun", "Size", "SunLight", "Level", "Torch", "Vox", own[0], own[1]];
            let mut uniforms = vec![U::new("ShadowMat", Mat4)];
            uniforms.extend(names.map(|n| U::new(n, Float4)));
            let images = [&["Depth", "ShadowMap", "VoxColor", "VoxLight"], image].concat();
            pipeline(ctx, &source, &images, uniforms, Default::default())
        };
        let bounce = lit(ctx, BOUNCE_FRAGMENT, &["Scene"], ["Mode", "Unused"]);
        let fog = lit(ctx, FOG_FRAGMENT, &[], ["Fog", "FogSky"]);
        let smooth = pipeline(ctx, SMOOTH_FRAGMENT, &["Gather", "Source"], vec![U::new("Half", Float4), U::new("Mode", Float4)], Default::default())?;
        let composite = pipeline(
            ctx,
            COMPOSITE_FRAGMENT,
            &["Scene", "Depth", "Gather", "Bloom", "Adapted", "Bounce", "FogMap"],
            vec![
                U::new("Half", Float4),
                U::new("Clip", Float4),
                U::new("Shafts", Float4),
                U::new("Glow", Float4),
                U::new("Eye", Float4),
                U::new("HazeSun", Float4),
                U::new("HazeFar", Float4),
                U::new("View", Float4),
                U::new("ToSun", Float4),
                U::new("Water", Float4),
            ],
            Default::default(),
        )?;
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
            &["Scene", "Previous"],
            vec![U::new("Eye", Float4), U::new("Dark", Float4)],
            Default::default(),
        )?;
        // Ekrani kaplayan tek ucgen
        let vb = ctx.new_buffer(
            miniquad::BufferType::VertexBuffer,
            miniquad::BufferUsage::Immutable,
            miniquad::BufferSource::slice(&[-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0]),
        );
        let ib = ctx.new_buffer(
            miniquad::BufferType::IndexBuffer,
            miniquad::BufferUsage::Immutable,
            miniquad::BufferSource::slice(&[0u16, 1, 2]),
        );
        Some(PostFx {
            gather,
            bounce,
            fog,
            smooth,
            composite,
            bloom_down,
            bloom_up,
            adapt_pipeline,
            adapt: Adapt::new(),
            quad: miniquad::Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: Vec::new() },
            targets: None,
        })
    }

    pub fn texture(&self) -> Option<&Texture2D> {
        self.targets.as_ref().map(|t| &t.texture)
    }

    pub fn release(&mut self) {
        if let Some(t) = self.targets.take() {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.delete_render_pass(t.output);
            if let Some((pass, ..)) = t.half {
                ctx.delete_render_pass(pass);
            }
            for (pass, _) in t.lit.into_iter().chain(t.smooth) {
                ctx.delete_render_pass(pass);
            }
            for (pass, ..) in t.bloom {
                ctx.delete_render_pass(pass);
            }
        }
    }

    fn ensure(&mut self, size: (u32, u32), divisor: u32) {
        if self.targets.as_ref().is_some_and(|t| t.size == size && t.divisor == divisor) {
            return;
        }
        self.release();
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
            width: size.0,
            height: size.1,
            ..Default::default()
        });
        let output = ctx.new_render_pass(output_tex, None);
        let half = if pass_complete(half_pass).0 {
            Some((half_pass, gather, hs))
        } else {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(half_pass);
            None
        };
        let mut lit = Vec::new();
        for _ in 0..if half.is_some() { 5 } else { 0 } {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: hs.0,
                height: hs.1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            lit.push((ctx.new_render_pass(texture, None), texture));
        }
        let smooth = lit.split_off(lit.len().min(2));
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
        self.targets = Some(Targets { size, divisor, half, lit, smooth, bloom, output, texture: Texture2D::from_miniquad_texture(output_tex) });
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
            vec4(on(s.eye_adaptation && s.dark_adaptation), frame.water.truncate().dot(vec3(0.2126, 0.7152, 0.0722)), 0.0, 0.0),
        ];
        let ctx = unsafe { get_internal_gl() }.quad_context;
        self.quad.images = vec![scene, previous];
        ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&self.adapt_pipeline);
        ctx.apply_bindings(&self.quad);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
        Some(texture)
    }

    /// Sahneyi isler; sonuc `texture()`. `depth` yoksa sadece ton esleme.
    /// `scale`: sahnenin ekrana gore buyuklugu (grafik kalitesi)
    pub fn run(
        &mut self,
        scene: miniquad::TextureId,
        depth: Option<miniquad::TextureId>,
        size: (u32, u32),
        scale: f32,
        frame: &PostFrame,
    ) {
        self.ensure(size, light_divisor(scale));
        unsafe { get_internal_gl() }.flush();
        let adapted = self.step_adaptation(scene, frame);
        let Some(t) = self.targets.as_ref() else {
            return;
        };
        let s = frame.settings;
        let cam = &frame.camera;
        let gl = unsafe { get_internal_gl() };
        let ctx = gl.quad_context;
        let inv = |s: (u32, u32)| vec4(s.0 as f32, s.1 as f32, 1.0 / s.0.max(1) as f32, 1.0 / s.1.max(1) as f32);
        let flames = if s.glow { frame.flames.len().min(MAX_FLAMES) } else { 0 };
        let bloom = super::flame::take_drawn() && s.bloom && !t.bloom.is_empty();
        let half = t.half.filter(|_| s.half() || flames > 0).zip(depth);
        let mut drawn = [false; 2];
        if let Some(((pass, gathered, hs), depth)) = half {
            let front = (cam.target - cam.position).normalize();
            let right = front.cross(cam.up).normalize_or_zero();
            let up = right.cross(front);
            let tan = (cam.fovy * 0.5).tan();
            let uniforms = GatherUniforms {
                shadow: frame.shadow.matrix,
                proj: vec4(tan * cam.aspect.unwrap_or(1.0), tan, cam.z_near, cam.z_far),
                eye: cam.position.extend(s.ao as u8 as f32),
                right: right.extend(s.volumetric as u8 as f32),
                up: up.extend(flames as f32),
                front: front.extend(0.0),
                sun: frame.sky.dir.extend(0.0),
                size: inv(size),
                flames: std::array::from_fn(|i| frame.flames.get(i).copied().unwrap_or_default()),
            };
            self.quad.images = vec![depth, frame.shadow.texture];
            ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
            ctx.apply_pipeline(&self.gather);
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            ctx.draw(0, 3, 1);
            ctx.end_render_pass();
            // Seken isik + temas golgesi, sonra sis
            let l = &frame.light;
            let torch = Vec3::from(l.torch_color).powf(2.2);
            let on = |b: bool| b as u8 as f32;
            let strength = if frame.sunlit { frame.sky.strength } else { 0.0 };
            let day = l.daylight.max(l.min);
            let modes = vec4(on(s.gi), on(s.ssgi), on(s.contact_shadows), 1.0 / tan);
            let fog_sky = frame.tones.far.lerp(frame.tones.sun, 0.35).lerp(frame.tones.top, 0.35).powf(2.2) * (0.35 + 0.65 * day);
            let jobs = [
                (s.bounce(), self.bounce.as_ref(), [modes, Vec4::ZERO], true),
                (s.fog, self.fog.as_ref(), [vec4(frame.fog.density, frame.fog.base, frame.fog.time, strength * day), fog_sky.extend(frame.fog.far)], false),
            ];
            for (i, (wanted, pipeline, own, needs_scene)) in jobs.into_iter().enumerate() {
                let (true, Some(pipeline), Some(v), Some(&(pass, _))) = (wanted, pipeline, frame.voxels, t.lit.get(i)) else {
                    continue;
                };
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
                if needs_scene {
                    self.quad.images.push(scene);
                }
                ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(pipeline);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
                drawn[i] = true;
            }
            // Gurultu burada, az sayida pikselde temizlenir; birlestirme tam
            // cozunurlukte yalnizca dort komsu okur
            let sources = [Some(gathered), drawn[0].then(|| t.lit[0].1), drawn[1].then(|| t.lit[1].1)];
            for (i, (source, &(pass, _))) in sources.into_iter().zip(&t.smooth).enumerate() {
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
        if bloom {
            // Asagi: sahne -> 1/2 -> 1/4 ...; sonra yukari dogru toplanir
            let mut source = (scene, size);
            for (i, &(pass, texture, level)) in t.bloom.iter().enumerate() {
                let texel = inv(source.1);
                let texel = vec4(texel.z, texel.w, (i == 0) as u8 as f32, 0.0);
                self.quad.images = vec![source.0];
                ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(&self.bloom_down);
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
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&vec4(texel.z, texel.w, 0.0, 0.0)));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
            }
        }
        let shafts = if s.volumetric { // Gunduz huzmeler sicak: gokyuzunun ve bulutun beyazindan ayrilir
            let warm = if frame.sky.color.x > frame.sky.color.z { vec3(1.0, 0.86, 0.62) } else { Vec3::ONE };
            frame.sky.color.powf(2.2) * warm * frame.sky.scatter * frame.open
        } else { Vec3::ZERO };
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
        };
        // Yarim gecis yoksa okunmaz; yine de gecerli bir doku baglanmali
        let gather = half.map_or(frame.shadow.texture, |_| t.smooth[0].1);
        self.quad.images = vec![
            scene,
            depth.unwrap_or(frame.shadow.texture),
            gather,
            if bloom { t.bloom[0].1 } else { frame.shadow.texture },
            adapted.unwrap_or(frame.shadow.texture),
            if drawn[0] { t.smooth[1].1 } else { frame.shadow.texture },
            if drawn[1] { t.smooth[2].1 } else { frame.shadow.texture },
        ];
        ctx.begin_pass(Some(t.output), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&self.composite);
        ctx.apply_bindings(&self.quad);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
