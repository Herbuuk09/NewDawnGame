use super::{
    MAX_MOB_RADIUS, MAX_FPS_LIMIT, MAX_LOD_DISTANCE, MAX_VIEW_DISTANCE, MIN_MOB_RADIUS,
    MIN_FPS_LIMIT, MIN_LOD_DISTANCE, MIN_VIEW_DISTANCE,
};
use macroquad::prelude::*;
use std::path::PathBuf;

/// Gorus acisi (dikey, derece) siniri ve varsayilani
pub const MIN_FOV: f32 = 30.0;
pub const MAX_FOV: f32 = 110.0;
pub const DEFAULT_FOV: f32 = 90.0;
/// Sesli sohbet ses seviyesinin ust siniri (yuzde)
pub const MAX_VOICE_VOLUME: f32 = 200.0;

// ======================= AYARLAR (KAYDEDILIR) =======================
#[derive(Clone)]
pub struct Settings {
    pub player_name: String,
    pub fullscreen: bool,
    /// 0 = Tam ekran, 1 = Pencereli tam ekran, 2 = Cerceveli pencere
    pub display_mode: usize,
    /// (0, 0) = Yerel
    pub resolution: (u32, u32),
    pub lod_enabled: bool,
    /// LOD acikken gorus mesafesinin otesine eklenen dusuk detayli chunk sayisi
    pub lod_distance: i32,
    pub vsync: bool,
    /// Dahili ekran karti (degilse harici; bkz. gpu.rs)
    pub integrated_gpu: bool,
    pub fps_limit: u32,
    pub view_distance: i32,
    /// Hayvanlarin cizildigi / islendigi yaricap (chunk)
    pub mob_radius: i32,
    pub chunk_loading: usize,
    pub particles: bool,
    pub leaf_quality: usize,
    pub water_quality: usize,
    pub graphics_quality: usize,
    /// Kenar yumusatma (render::AA_NAMES sirasi: Kapali, FXAA, MSAA 2x/4x/8x)
    pub anti_aliasing: usize,
    /// Blok dokusu mipmap'i (render::MIPMAP_NAMES sirasi: Kapali, 2, 4, Maks)
    pub mipmap: usize,
    pub frustum_culling: bool,
    pub backface_culling: bool,
    pub occlusion_culling: bool,
    pub dlss_mode: usize,
    pub selected_pack: String,
    /// Arayuz fontu (theme::font_choices adlarindan biri)
    pub font: String,
    /// Gorus acisi (dikey, derece)
    pub fov: f32,
    pub forward: KeyCode,
    pub backward: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub jump: KeyCode,
    pub crouch: KeyCode,
    pub sprint: KeyCode,
    /// Secili yuvadan esya at (basili tutunca tek tek hizli)
    pub drop: KeyCode,
    /// Bakilan firini / sandigi / calisma masasini ac, kapiyi ac-kapa
    pub interact: KeyCode,
    /// Ekran kenarlarinin kararmasi (vinyet), yuzde 0..100
    pub vignette: f32,
    /// Yumusak golgeler (render::SHADOW_NAMES sirasi)
    pub shadows: usize,
    pub ambient_occlusion: bool,
    pub volumetric: bool,
    /// Isik gecirgenligi: yaprak ve kar
    pub subsurface: bool,
    /// ACES Filmic ton esleme
    pub aces: bool,
    /// Mesale alevinin parlakligi cevreye yayilir
    pub bloom: bool,
    /// Mesalelerin cevresindeki isik halesi
    pub glow: bool,
    /// Otomatik pozlama; alttakiler onun uzerine kurulur (bkz. render::PostSettings)
    pub auto_exposure: bool,
    pub eye_adaptation: bool,
    pub light_adaptation: bool,
    pub dark_adaptation: bool,
    /// Isigin bloklardan sekmesi (voxel cone tracing)
    pub global_illumination: bool,
    /// Ekranda gorunen yuzeylerden seken isik
    pub ssgi: bool,
    pub contact_shadows: bool,
    pub volumetric_fog: bool,
    /// Hesaplanan gokyuzu ve uzaktaki arazinin havaya karismasi
    pub atmospheric_scattering: bool,
    /// Suda isin izlemeyle yansima
    pub ray_tracing: bool,
    /// Sesli sohbette diger oyuncularin ses seviyesi (yuzde, 0..MAX_VOICE_VOLUME)
    pub voice_volume: f32,
    /// Mikrofon hassasiyeti (0..100): yuksek = kisik sesler de gonderilir
    pub mic_sensitivity: f32,
    /// Degisti ama henuz diske yazilmadi (bkz. request_save / flush_save)
    pending_save: bool,
}

impl Settings {
    /// Telefonda ilk acilis: kisa gorus, hafif isik (ayarlardan acilabilir)
    fn phone_defaults(&mut self) {
        self.view_distance = 4;
        self.lod_distance = 8;
        self.graphics_quality = 0;
        self.mob_radius = self.mob_radius.min(4).max(MIN_MOB_RADIUS);
        self.frustum_culling = true;
        self.backface_culling = true;
        self.occlusion_culling = true;
        self.shadows = 0;
        for effect in [
            &mut self.ambient_occlusion,
            &mut self.volumetric,
            &mut self.subsurface,
            &mut self.aces,
            &mut self.bloom,
            &mut self.glow,
            &mut self.auto_exposure,
            &mut self.eye_adaptation,
            &mut self.light_adaptation,
            &mut self.dark_adaptation,
            &mut self.global_illumination,
            &mut self.ssgi,
            &mut self.contact_shadows,
            &mut self.volumetric_fog,
            &mut self.atmospheric_scattering,
            &mut self.ray_tracing,
        ] {
            *effect = false;
        }
    }

    pub fn path() -> PathBuf {
        crate::paths::game_dir().join("ayarlar.txt")
    }

    pub fn load() -> Settings {
        let mut s = Settings {
            player_name: "Oyuncu".to_string(),
            fullscreen: false,
            display_mode: 2,
            resolution: (0, 0),
            lod_enabled: true,
            lod_distance: 16,
            vsync: false,
            integrated_gpu: false,
            fps_limit: 60,
            view_distance: 8,
            mob_radius: crate::mobs::DEFAULT_ACTIVE_RADIUS as i32,
            chunk_loading: 1,
            particles: true,
            leaf_quality: 1,
            water_quality: 1,
            graphics_quality: 1,
            anti_aliasing: crate::render::AA_DEFAULT,
            mipmap: crate::render::MIPMAP_DEFAULT,
            frustum_culling: false,
            backface_culling: false,
            occlusion_culling: false,
            dlss_mode: 0,
            selected_pack: "Default".to_string(),
            font: crate::theme::DEFAULT_FONT.to_string(),
            fov: DEFAULT_FOV,
            forward: KeyCode::W,
            backward: KeyCode::S,
            left: KeyCode::A,
            right: KeyCode::D,
            jump: KeyCode::Space,
            crouch: KeyCode::LeftShift,
            sprint: KeyCode::LeftControl,
            drop: KeyCode::Q,
            interact: KeyCode::E,
            vignette: 25.0,
            shadows: crate::render::SHADOW_MAX,
            ambient_occlusion: true,
            volumetric: true,
            subsurface: true,
            aces: true,
            bloom: true,
            glow: true,
            auto_exposure: true,
            eye_adaptation: true,
            light_adaptation: true,
            dark_adaptation: true,
            global_illumination: true,
            ssgi: true,
            contact_shadows: true,
            volumetric_fog: true,
            atmospheric_scattering: true,
            ray_tracing: true,
            voice_volume: 100.0,
            mic_sensitivity: 50.0,
            pending_save: false,
        };
        if cfg!(target_os = "android") {
            s.phone_defaults();
        }
        let mut display_mode_seen = false;
        if let Ok(text) = std::fs::read_to_string(Settings::path()) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let v = v.trim();
                    match k.trim() {
                        "fullscreen" => s.fullscreen = v == "1",
                        "display_mode" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.display_mode = i.min(2);
                                display_mode_seen = true;
                            }
                        }
                        "resolution" => {
                            if let Some((w, h)) = v.split_once('x') {
                                if let (Ok(w), Ok(h)) = (w.trim().parse::<u32>(), h.trim().parse::<u32>()) {
                                    s.resolution = (w, h);
                                }
                            }
                        }
                        "lod_enabled" => s.lod_enabled = v == "1",
                        "lod_distance" => {
                            if let Ok(n) = v.parse::<i32>() {
                                s.lod_distance = n.clamp(MIN_LOD_DISTANCE, MAX_LOD_DISTANCE);
                            }
                        }
                        "vsync" => s.vsync = v == "1",
                        "integrated_gpu" => s.integrated_gpu = v == "1",
                        "fps_limit" => {
                            if let Ok(n) = v.parse::<u32>() {
                                s.fps_limit = if n == 0 {
                                    0
                                } else {
                                    n.clamp(MIN_FPS_LIMIT, MAX_FPS_LIMIT)
                                };
                            }
                        }
                        "mob_radius" => {
                            if let Ok(n) = v.parse::<i32>() {
                                s.mob_radius = n.clamp(MIN_MOB_RADIUS, MAX_MOB_RADIUS);
                            }
                        }
                        "view_distance" => {
                            if let Ok(n) = v.parse::<i32>() {
                                s.view_distance = n.clamp(MIN_VIEW_DISTANCE, MAX_VIEW_DISTANCE);
                            }
                        }
                        "chunk_loading" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.chunk_loading = i.min(2);
                            }
                        }
                        "particles" => s.particles = v == "1",
                        "leaf_quality" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.leaf_quality = i.min(1);
                            }
                        }
                        "water_quality" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.water_quality = i.min(1);
                            }
                        }
                        "graphics_quality" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.graphics_quality = i.min(2);
                            }
                        }
                        "anti_aliasing" => {
                            if let Some(i) = parse_choice(v, crate::render::AA_MAX) {
                                s.anti_aliasing = i;
                            }
                        }
                        "mipmap" => {
                            if let Some(i) = parse_choice(v, crate::render::MIPMAP_MAX) {
                                s.mipmap = i;
                            }
                        }
                        "frustum_culling" => s.frustum_culling = v == "1",
                        "backface_culling" => s.backface_culling = v == "1",
                        "occlusion_culling" => s.occlusion_culling = v == "1",
                        "dlss_mode" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.dlss_mode = i.min(3);
                            }
                        }
                        "fps_idx" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.fps_limit =
                                    [30, 60, 120, 144, 240, 0].get(i).copied().unwrap_or(60);
                            }
                        }
                        "view_idx" => {
                            if let Ok(i) = v.parse::<usize>() {
                                s.view_distance =
                                    [2, 3, 4, 6, 8, 12, 16].get(i).copied().unwrap_or(8);
                            }
                        }
                        "selected_pack" => s.selected_pack = v.to_string(),
                        "font" if !v.is_empty() => s.font = v.to_string(),
                        "fov" => {
                            if let Ok(f) = v.parse::<f32>() {
                                if f.is_finite() {
                                    s.fov = f.clamp(MIN_FOV, MAX_FOV);
                                }
                            }
                        }
                        "player_name" => {
                            if !v.trim().is_empty() {
                                s.player_name = v.trim().chars().take(16).collect();
                            }
                        }
                        "forward" => {
                            if let Some(k) = parse_key(v) {
                                s.forward = k
                            }
                        }
                        "backward" => {
                            if let Some(k) = parse_key(v) {
                                s.backward = k
                            }
                        }
                        "left" => {
                            if let Some(k) = parse_key(v) {
                                s.left = k
                            }
                        }
                        "right" => {
                            if let Some(k) = parse_key(v) {
                                s.right = k
                            }
                        }
                        "jump" => {
                            if let Some(k) = parse_key(v) {
                                s.jump = k
                            }
                        }
                        "crouch" => {
                            if let Some(k) = parse_key(v) {
                                s.crouch = k
                            }
                        }
                        "sprint" => {
                            if let Some(k) = parse_key(v) {
                                s.sprint = k
                            }
                        }
                        "drop" => {
                            if let Some(k) = parse_key(v) {
                                s.drop = k
                            }
                        }
                        "voice_volume" => {
                            if let Ok(f) = v.parse::<f32>() {
                                if f.is_finite() {
                                    s.voice_volume = f.clamp(0.0, MAX_VOICE_VOLUME);
                                }
                            }
                        }
                        "interact" => {
                            if let Some(k) = parse_key(v) {
                                s.interact = k
                            }
                        }
                        "vignette" => {
                            if let Ok(f) = v.parse::<f32>() {
                                if f.is_finite() {
                                    s.vignette = f.clamp(0.0, 100.0);
                                }
                            }
                        }
                        "shadows" => {
                            if let Some(i) = parse_choice(v, crate::render::SHADOW_MAX) {
                                s.shadows = i;
                            }
                        }
                        "ambient_occlusion" => s.ambient_occlusion = v == "1",
                        "volumetric" => s.volumetric = v == "1",
                        "subsurface" => s.subsurface = v == "1",
                        "aces" => s.aces = v == "1",
                        "bloom" => s.bloom = v == "1",
                        "glow" => s.glow = v == "1",
                        "auto_exposure" => s.auto_exposure = v == "1",
                        "eye_adaptation" => s.eye_adaptation = v == "1",
                        "light_adaptation" => s.light_adaptation = v == "1",
                        "dark_adaptation" => s.dark_adaptation = v == "1",
                        "global_illumination" => s.global_illumination = v == "1",
                        "ssgi" => s.ssgi = v == "1",
                        "contact_shadows" => s.contact_shadows = v == "1",
                        "volumetric_fog" => s.volumetric_fog = v == "1",
                        "atmospheric_scattering" => s.atmospheric_scattering = v == "1",
                        "ray_tracing" => s.ray_tracing = v == "1",
                        "mic_sensitivity" => {
                            if let Ok(f) = v.parse::<f32>() {
                                if f.is_finite() {
                                    s.mic_sensitivity = f.clamp(0.0, 100.0);
                                }
                            }
                        }
                        // Bilinmeyen / artik kullanilmayan anahtarlar yok sayilir
                        _ => {}
                    }
                }
            }
        }
        // Eski ayar dosyasi: sadece tam ekran acik/kapali biliniyordu
        if !display_mode_seen {
            s.display_mode = if s.fullscreen { 0 } else { 2 };
        }
        // Launcher'dan gelen degerler kayitli ayarlarin onune gecer
        let args = crate::paths::launch_args();
        if let Some(name) = &args.username {
            s.player_name = name.clone();
        }
        if args.fullscreen {
            s.display_mode = 0;
        } else if let Some(res) = args.resolution {
            s.display_mode = 2;
            s.resolution = res;
        }
        if args.panel.is_some() {
            s.display_mode = 2;
            s.resolution = (0, 0);
            s.vsync = false;
            s.integrated_gpu = crate::gpu::inherited().unwrap_or(s.integrated_gpu);
        }
        s.fullscreen = s.display_mode != 2;
        // Olcum: her bilgisayarda/her calistirmada ayni kosullar
        if let Some(b) = &args.bench {
            s.display_mode = 2;
            s.fullscreen = false;
            s.resolution = args.resolution.unwrap_or((1280, 720));
            s.vsync = false;
            s.fps_limit = 0;
            s.view_distance = b.view.clamp(MIN_VIEW_DISTANCE, MAX_VIEW_DISTANCE);
            s.lod_enabled = b.lod > 0;
            s.lod_distance = b.lod.clamp(MIN_LOD_DISTANCE, MAX_LOD_DISTANCE);
            s.graphics_quality = b.quality;
            // Onceki olcumlerle karsilastirilabilsin: kenar yumusatma ve mipmap
            // kapali; --bench-max en yuksegini acar.
            s.anti_aliasing = if b.max { crate::render::AA_MAX } else { 0 };
            s.mipmap = if b.max { crate::render::MIPMAP_MAX } else { 0 };
            // Isik efektleri de oyle: --bench-fx ile secilir
            s.shadows = (b.fx & 3).min(crate::render::SHADOW_MAX as u32) as usize;
            s.ambient_occlusion = b.fx & 4 != 0;
            s.volumetric = b.fx & 8 != 0;
            s.subsurface = b.fx & 16 != 0;
            s.aces = b.fx & 32 != 0;
            s.bloom = b.fx & 64 != 0;
            s.glow = b.fx & 128 != 0;
            s.auto_exposure = b.fx & 256 != 0;
            s.eye_adaptation = b.fx & 512 != 0;
            s.light_adaptation = b.fx & 1024 != 0;
            s.dark_adaptation = b.fx & 2048 != 0;
            s.global_illumination = b.fx & 4096 != 0;
            s.ssgi = b.fx & 8192 != 0;
            s.contact_shadows = b.fx & 16384 != 0;
            s.volumetric_fog = b.fx & 32768 != 0;
            s.atmospheric_scattering = b.fx & 65536 != 0;
            s.ray_tracing = b.fx & 131072 != 0;
            s.chunk_loading = 2;
            s.particles = true;
            s.leaf_quality = 1;
            s.water_quality = 1;
            s.frustum_culling = true;
            s.backface_culling = true;
            s.occlusion_culling = true;
            // Varsayilan 45: onceki olcumlerle karsilastirilabilsin
            s.fov = b.fov.clamp(MIN_FOV, MAX_FOV);
        }
        s
    }

    /// Acik son islem efektleri
    pub fn post(&self) -> crate::render::PostSettings {
        crate::render::PostSettings {
            ao: self.ambient_occlusion,
            volumetric: self.volumetric,
            aces: self.aces,
            bloom: self.bloom,
            glow: self.glow,
            auto_exposure: self.auto_exposure,
            eye_adaptation: self.eye_adaptation,
            light_adaptation: self.light_adaptation,
            dark_adaptation: self.dark_adaptation,
            gi: self.global_illumination,
            ssgi: self.ssgi,
            contact_shadows: self.contact_shadows,
            fog: self.volumetric_fog,
            scattering: self.atmospheric_scattering,
        }
    }

    /// Kaydetmeyi isaretle. Asil yazma lush_save ile (kare sonunda, surgu
    /// birakilinca) yapilir: surgu suruklenirken her karede diske yazilmaz.
    pub fn request_save(&mut self) {
        self.pending_save = true;
    }

    pub fn flush_save(&mut self) {
        if self.pending_save {
            self.pending_save = false;
            self.save();
        }
    }

    pub fn save(&self) {
        // Olcum ve panel ayarlari oyuncunun ayar dosyasina asla yazilmaz
        if crate::paths::launch_args().bench.is_some() || crate::panel::active() {
            return;
        }
        let mut text = format!(
            "fullscreen={}\nvsync={}\nfps_limit={}\nview_distance={}\nchunk_loading={}\nparticles={}\nleaf_quality={}\nwater_quality={}\ngraphics_quality={}\nfrustum_culling={}\nbackface_culling={}\nocclusion_culling={}\ndlss_mode={}\nselected_pack={}\nplayer_name={}\nforward={}\nbackward={}\nleft={}\nright={}\njump={}\ncrouch={}\nsprint={}\n",
            self.fullscreen as u8, self.vsync as u8, self.fps_limit, self.view_distance,
            self.chunk_loading, self.particles as u8, self.leaf_quality, self.water_quality,
            self.graphics_quality, self.frustum_culling as u8, self.backface_culling as u8, self.occlusion_culling as u8, self.dlss_mode, self.selected_pack, self.player_name,
            key_name(self.forward), key_name(self.backward), key_name(self.left), key_name(self.right),
            key_name(self.jump), key_name(self.crouch), key_name(self.sprint)
        );
        text.push_str(&format!(
            "display_mode={}\nresolution={}x{}\nlod_enabled={}\nlod_distance={}\nfov={}\ndrop={}\n",
            self.display_mode,
            self.resolution.0,
            self.resolution.1,
            self.lod_enabled as u8,
            self.lod_distance,
            self.fov,
            key_name(self.drop)
        ));
        text.push_str(&format!(
            "voice_volume={}\nmic_sensitivity={}\nmob_radius={}\n",
            self.voice_volume, self.mic_sensitivity, self.mob_radius
        ));
        text.push_str(&format!(
            "anti_aliasing={}\nmipmap={}\nfont={}\ninteract={}\nvignette={}\n",
            self.anti_aliasing, self.mipmap, self.font, key_name(self.interact), self.vignette
        ));
        text.push_str(&format!(
            "shadows={}\nambient_occlusion={}\nvolumetric={}\nsubsurface={}\naces={}\nbloom={}\nglow={}\n",
            self.shadows, self.ambient_occlusion as u8, self.volumetric as u8, self.subsurface as u8, self.aces as u8,
            self.bloom as u8, self.glow as u8
        ));
        text.push_str(&format!(
            "auto_exposure={}\neye_adaptation={}\nlight_adaptation={}\ndark_adaptation={}\n",
            self.auto_exposure as u8, self.eye_adaptation as u8, self.light_adaptation as u8, self.dark_adaptation as u8
        ));
        text.push_str(&format!(
            "global_illumination={}\nssgi={}\ncontact_shadows={}\nvolumetric_fog={}\natmospheric_scattering={}\nray_tracing={}\n",
            self.global_illumination as u8, self.ssgi as u8, self.contact_shadows as u8, self.volumetric_fog as u8, self.atmospheric_scattering as u8, self.ray_tracing as u8
        ));
        text.push_str(&format!("integrated_gpu={}\n", self.integrated_gpu as u8));
        let _ = std::fs::write(Settings::path(), text);
    }
}

pub fn key_name(key: KeyCode) -> &'static str {
    match key {
        KeyCode::Space => "Space",
        KeyCode::LeftShift => "Shift",
        KeyCode::RightShift => "RightShift",
        KeyCode::LeftControl => "Ctrl",
        KeyCode::RightControl => "RightCtrl",
        KeyCode::A => "A",
        KeyCode::B => "B",
        KeyCode::C => "C",
        KeyCode::D => "D",
        KeyCode::E => "E",
        KeyCode::F => "F",
        KeyCode::G => "G",
        KeyCode::H => "H",
        KeyCode::I => "I",
        KeyCode::J => "J",
        KeyCode::K => "K",
        KeyCode::L => "L",
        KeyCode::M => "M",
        KeyCode::N => "N",
        KeyCode::O => "O",
        KeyCode::P => "P",
        KeyCode::Q => "Q",
        KeyCode::R => "R",
        KeyCode::S => "S",
        KeyCode::T => "T",
        KeyCode::U => "U",
        KeyCode::V => "V",
        KeyCode::W => "W",
        KeyCode::X => "X",
        KeyCode::Y => "Y",
        KeyCode::Z => "Z",
        KeyCode::Key0 => "0",
        KeyCode::Key1 => "1",
        KeyCode::Key2 => "2",
        KeyCode::Key3 => "3",
        KeyCode::Key4 => "4",
        KeyCode::Key5 => "5",
        KeyCode::Key6 => "6",
        KeyCode::Key7 => "7",
        KeyCode::Key8 => "8",
        KeyCode::Key9 => "9",
        KeyCode::Enter => "Enter",
        KeyCode::Tab => "Tab",
        KeyCode::F1 => "F1",
        KeyCode::F2 => "F2",
        KeyCode::F3 => "F3",
        KeyCode::F4 => "F4",
        KeyCode::F5 => "F5",
        KeyCode::F6 => "F6",
        KeyCode::F7 => "F7",
        KeyCode::F8 => "F8",
        KeyCode::F9 => "F9",
        KeyCode::F10 => "F10",
        KeyCode::F11 => "F11",
        KeyCode::F12 => "F12",
        _ => "Bilinmeyen",
    }
}

pub fn parse_key(value: &str) -> Option<KeyCode> {
    Some(match value.to_uppercase().as_str() {
        "SPACE" => KeyCode::Space,
        "SHIFT" => KeyCode::LeftShift,
        "RIGHTSHIFT" => KeyCode::RightShift,
        "CTRL" => KeyCode::LeftControl,
        "RIGHTCTRL" => KeyCode::RightControl,
        "ENTER" => KeyCode::Enter,
        "TAB" => KeyCode::Tab,
        "0" => KeyCode::Key0,
        "1" => KeyCode::Key1,
        "2" => KeyCode::Key2,
        "3" => KeyCode::Key3,
        "4" => KeyCode::Key4,
        "5" => KeyCode::Key5,
        "6" => KeyCode::Key6,
        "7" => KeyCode::Key7,
        "8" => KeyCode::Key8,
        "9" => KeyCode::Key9,
        "A" => KeyCode::A,
        "B" => KeyCode::B,
        "C" => KeyCode::C,
        "D" => KeyCode::D,
        "E" => KeyCode::E,
        "F" => KeyCode::F,
        "G" => KeyCode::G,
        "H" => KeyCode::H,
        "I" => KeyCode::I,
        "J" => KeyCode::J,
        "K" => KeyCode::K,
        "L" => KeyCode::L,
        "M" => KeyCode::M,
        "N" => KeyCode::N,
        "O" => KeyCode::O,
        "P" => KeyCode::P,
        "Q" => KeyCode::Q,
        "R" => KeyCode::R,
        "S" => KeyCode::S,
        "T" => KeyCode::T,
        "U" => KeyCode::U,
        "V" => KeyCode::V,
        "W" => KeyCode::W,
        "X" => KeyCode::X,
        "Y" => KeyCode::Y,
        "Z" => KeyCode::Z,
        "F1" => KeyCode::F1,
        "F2" => KeyCode::F2,
        "F3" => KeyCode::F3,
        "F4" => KeyCode::F4,
        "F5" => KeyCode::F5,
        "F6" => KeyCode::F6,
        "F7" => KeyCode::F7,
        "F8" => KeyCode::F8,
        "F9" => KeyCode::F9,
        "F10" => KeyCode::F10,
        "F11" => KeyCode::F11,
        "F12" => KeyCode::F12,
        _ => return None,
    })
}

pub fn binding_key(settings: &Settings, action: usize) -> KeyCode {
    [
        settings.forward,
        settings.backward,
        settings.left,
        settings.right,
        settings.jump,
        settings.crouch,
        settings.sprint,
        settings.drop,
        settings.interact,
    ][action]
}

/// Secenekli ayar (0..=max): bozuk deger yok sayilir, buyuk deger en yuksege
/// indirilir (eski / elle duzenlenmis ayar dosyasi oyunu bozmasin).
pub fn parse_choice(value: &str, max: usize) -> Option<usize> {
    value.trim().parse::<usize>().ok().map(|i| i.min(max))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{AA_MAX, MIPMAP_MAX};

    #[test]
    fn choice_settings_parse_and_clamp() {
        assert_eq!(parse_choice("0", AA_MAX), Some(0));
        assert_eq!(parse_choice(" 3 ", AA_MAX), Some(3));
        assert_eq!(parse_choice("99", AA_MAX), Some(AA_MAX));
        assert_eq!(parse_choice("7", MIPMAP_MAX), Some(MIPMAP_MAX));
        assert_eq!(parse_choice("-1", MIPMAP_MAX), None);
        assert_eq!(parse_choice("abc", MIPMAP_MAX), None);
        assert_eq!(parse_choice("", AA_MAX), None);
    }
}
