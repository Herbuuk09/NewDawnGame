//! 3B dunyanin cizimi ve ustune binen ekran efektleri.
use super::*;
use crate::character::head_yaw_for;
use std::f32::consts::PI;

/// Birinci sahis elin cizildigi sabit gorus acisi (el bu aciya gore tasarlandi)
const HAND_FOV: f32 = 45.0;

/// `--bench-shot poses`: duruslar kameranin (+X'e bakar) onunde uc sira
fn draw_pose_sheet(eye: Vec3, textures: &std::collections::HashMap<(u8, u8), Texture2D>) {
    use crate::blocks::*;
    use crate::mobs::{models, render::draw_posed, MobKind};
    crate::character::clear_light_tint();
    let base = Pose { body_yaw: PI + 0.6, time: 1.0, ..Default::default() };
    let side = Pose { body_yaw: PI * 0.5 + 0.25, ..base };
    let hold = |id: u8| Pose { held: Some(id), ..base };
    // Gercek yuruyus: `speed` hizla `frames` kare gitmis karakter
    let walk = |speed: f32, frames: i32| {
        let (yaw, dt) = (side.body_yaw, 1.0 / 60.0);
        let mut anim = Animator::default();
        for i in 0..frames {
            anim.update(vec3(yaw.cos(), 0.0, yaw.sin()) * (speed * dt * i as f32), true, dt);
            anim.step_feet(yaw, true, dt);
        }
        Pose { walk_phase: anim.phase, walk_amount: anim.amount, run: anim.run, feet: anim.feet(yaw), hips: anim.hips, ..side }
    };
    let chop = |swing: f32| Pose { swing, held: Some(IRON_PICKAXE), ..side };
    let top = [base, hold(IRON_PICKAXE), hold(STONE_AXE), hold(IRON_SHOVEL), hold(TORCH), hold(STONE), hold(RAW_BEEF), hold(IRON_INGOT)];
    let mid = [
        walk(4.3, 90),
        walk(4.3, 94),
        walk(4.3, 98),
        Pose { held: Some(IRON_AXE), ..walk(4.3, 102) },
        walk(5.6, 97),
        chop(0.3),
        chop(0.5),
        Pose { crouch: true, held: Some(TORCH), ..walk(1.3, 80) },
    ];
    let at = |i: usize, y: f32| eye + vec3(10.0, y, (i as f32 - 3.5) * 1.75);
    for (row, y) in [(top, 1.6), (mid, -0.8)] {
        for (i, pose) in row.iter().enumerate() {
            let hand = draw_character(at(i, y), pose, &Look::local(), 1.0);
            if let Some(id) = pose.held {
                draw_held_item(hand, id, textures);
            }
        }
    }
    let bird = models::find("chicken").map(MobKind::Custom);
    let kinds = [Some(MobKind::Cow), Some(MobKind::Sheep), bird];
    for (i, kind) in kinds.into_iter().enumerate() {
        let Some(kind) = kind else { continue };
        draw_posed(kind, at(i * 5 / 2, -2.7) + vec3(0.0, 0.0, 0.2), PI * 0.5 + 0.3, 2.6, 1.0, 0.0);
        draw_posed(kind, at(i * 5 / 2 + 1, -2.7) + vec3(0.0, 0.0, 0.7), PI * 0.5 + 0.3, 0.0, 0.0, 1.0);
    }
}
/// Oyuncunun golgesinin boyu (1 tam, 0 yok): ayaklarin altindaki zemine
/// uzakliga gore. Gercekte de yuksekteki kucuk cismin tam golgesi kuculur.
fn shadow_size(world: &World, feet: Vec3) -> f32 {
    const FROM: f32 = 8.0;
    const TO: f32 = 26.0;
    let c = cell_of(feet);
    let ground = (0..=TO as i32 + 1).map(|d| c.1 - d).find(|&y| is_solid(world.get(c.0, y, c.2)));
    let height = ground.map_or(TO, |y| (feet.y - y as f32 - 0.5).max(0.0));
    let t = ((TO - height) / (TO - FROM)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cesetler ve iskeletler (uzaktakiler cizilmez)
fn draw_corpses(corpses: &[Corpse], camera: Vec3, tint: &dyn Fn(Vec3) -> Color) {
    for c in corpses.iter().filter(|c| (c.pos - camera).length() < 96.0) {
        crate::character::set_light_tint(tint(c.pos + vec3(0.0, 0.5, 0.0)));
        crate::character::draw_corpse(c.pos, c.yaw, c.fallen(), c.is_skeleton(), c.crumble(), &look_from_skin(&c.skin));
    }
}

/// `--bench-shot poses:255`: surunme (dort an), ceset ve iskelet
fn draw_lying_sheet(eye: Vec3, textures: &std::collections::HashMap<(u8, u8), Texture2D>) {
    crate::character::clear_light_tint();
    let base = Pose { crawl: 1.0, walk_amount: 0.3, body_yaw: PI * 0.5 + 0.3, ..Default::default() };
    let at = |x: f32, y: f32, z: f32| eye + vec3(x, y, z);
    for (i, held) in [None, None, Some(crate::blocks::TORCH), Some(IRON_PICKAXE)].into_iter().enumerate() {
        let pose = Pose { walk_phase: i as f32 * 1.57, held, ..base };
        let hand = draw_character(at(6.0, 0.7, i as f32 * 2.4 - 2.6), &pose, &Look::local(), 1.0);
        if let Some(id) = held {
            draw_held_item(hand, id, textures);
        }
    }
    let look = Look::local();
    crate::character::draw_corpse(at(5.0, -1.4, -1.9), PI * 0.5, 1.0, false, 0.0, &look);
    crate::character::draw_corpse(at(5.0, -1.4, 0.6), PI * 0.5, 0.4, false, 0.0, &look);
    crate::character::draw_corpse(at(5.0, -1.4, 2.6), PI * 0.5, 1.0, true, 0.0, &look);
    crate::character::draw_corpse(at(5.0, -1.4, 4.8), PI * 0.5, 1.0, true, 0.5, &look);
    // Yere yatma (soldan saga)
    for i in 0..6 {
        let pose = Pose { crawl: i as f32 * 0.2, body_yaw: PI * 0.5 + 0.2, feet: Some([Vec3::ZERO; 2]), ..Default::default() };
        draw_character(at(9.0, 1.8, i as f32 * 1.9 - 4.6), &pose, &look, 1.0);
    }
}

/// Ucuncu sahis (F5) kamerasinin oyuncudan uzakligi: omuz ustu, yakin plan
const THIRD_PERSON_DISTANCE: f32 = 2.3;
/// Kameranin oyuncunun sagina kaymasi: oyuncu ortada degil, yanda durur
const THIRD_PERSON_SIDE: f32 = 0.8;
/// Kameranin goz hizasindan yuksekligi
const THIRD_PERSON_RISE: f32 = 0.1;
/// Kameranin baktigi noktanin gozden uzakligi (bakis cizgisi uzerinde): ekranin
/// ortasi oyuncunun nisan aldigi yere yakin kalir
const THIRD_PERSON_FOCUS: f32 = 16.0;
/// Kamera gozden bundan daha yakina sikisirsa (duvar, alcak tavan) o kare
/// birinci sahis cizilir: kamera kafanin icine girmez, bakis matrisi bozulmaz.
const MIN_THIRD_PERSON_DISTANCE: f32 = 0.6;

/// `from` noktasindan `dir` yonunde en fazla `len` ilerler; arada blok varsa
/// blogun onunde durur (kamera yerin / duvarin icine girmez).
fn free_distance(from: Vec3, dir: Vec3, len: f32, solid: impl Fn(Cell) -> bool) -> f32 {
    // Kameranin kendi payi: yakin duzlem yuzeye degip icini gostermesin
    const MARGIN: f32 = 0.35;
    let mut t = 0.0;
    while t < len {
        if solid(cell_of(from + dir * (t + MARGIN))) {
            return t;
        }
        t += 0.02;
    }
    len
}

/// Ucuncu sahis kamerasinin izledigi nokta: goze hafif gecikmeyle yetisir
/// (hizlaninca oyuncu biraz one kacar, durunca kamera yumusakca gelir).
/// Birinci sahiste ve isinlaninca gozun kendisi. Araya blok girerse onunde kalir.
pub(super) fn follow_eye(from: Vec3, eye: Vec3, view: CameraView, dt: f32, solid: impl Fn(Cell) -> bool) -> Vec3 {
    if view == CameraView::FirstPerson || (from - eye).length() > 4.0 {
        return eye;
    }
    let keep = vec3((-dt * 11.0).exp(), (-dt * 8.0).exp(), (-dt * 11.0).exp());
    let lag = (from - eye) * keep;
    let len = lag.length();
    if len < 1e-3 {
        return eye;
    }
    eye + lag / len * free_distance(eye, lag / len, len, solid)
}

/// Omuz ustu kamera: once gozden `right` yonune, sonra `dir` yonune gidilir.
/// Yandaki duvar yalnizca yana kaymayi, arkadaki duvar yalnizca uzakligi kisar.
/// Arkadan gorunum icin `dir = -front`, onden gorunum icin `dir = front`.
/// Kameranin konumunu ve `dir` yonundeki uzakligini dondurur.
fn third_person_camera(eye: Vec3, dir: Vec3, right: Vec3, solid: impl Fn(Cell) -> bool) -> (Vec3, f32) {
    let side = free_distance(eye, right, THIRD_PERSON_SIDE, &solid);
    let shoulder = eye + right * side;
    let shoulder = shoulder + Vec3::Y * free_distance(shoulder, Vec3::Y, THIRD_PERSON_RISE, &solid);
    let dist = free_distance(shoulder, dir, THIRD_PERSON_DISTANCE, &solid);
    (shoulder + dir * dist, dist)
}

/// Bu karenin kamerasi: konum, hedef ve model / el / nisangah kararlari tek yerde.
/// Ucuncu sahis kamerasi cok yakina sikisirsa kare tamamen birinci sahis olur
/// (el ve nisangah gorunur, model gizli): oyuncu duvara dayaninca da tutarli.
pub(super) fn camera_setup(
    view: CameraView,
    eye: Vec3,
    front: Vec3,
    solid: impl Fn(Cell) -> bool,
) -> CameraSetup {
    let dir = match view {
        CameraView::FirstPerson => return CameraSetup::first_person(eye, front),
        CameraView::ThirdBack => -front,
        CameraView::ThirdFront => front,
    };
    // Iki gorunumde de kamera kendi sagina kayar: oyuncu ekranin solunda durur
    let right = (-dir).cross(Vec3::Y).normalize_or_zero();
    let (position, dist) = third_person_camera(eye, dir, right, solid);
    if dist < MIN_THIRD_PERSON_DISTANCE {
        return CameraSetup::first_person(eye, front);
    }
    CameraSetup {
        position,
        target: eye - dir * THIRD_PERSON_FOCUS,
        draw_model: true,
        draw_hand: false,
        hand_drop: 0.0,
        up: Vec3::Y,
        // F5 (ucuncu sahis) gorunumlerinde nisangah yok
        show_crosshair: false,
    }
}

/// Yerde uyanan oyuncunun gozu: yatarken basi ayaklarinin gerisinde
pub(super) fn waking_camera(w: &crate::intro::Waking, player: &Player, solid: impl Fn(Cell) -> bool) -> CameraSetup {
    let (yaw, pitch) = (player.yaw + w.yaw, player.pitch + w.pitch);
    let front = vec3(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
    let feet = player.render_pos() + Vec3::Y * w.height;
    // Arkasi yamacsa kamera bloga girmez
    let behind = vec3(-player.yaw.cos(), 0.0, -player.yaw.sin());
    let eye = feet + behind * (free_distance(feet, behind, w.back + 0.2, &solid) - 0.2).clamp(0.0, w.back);
    let up = Quat::from_axis_angle(front, w.roll) * Vec3::Y;
    CameraSetup { draw_hand: w.hand_visible(), hand_drop: w.hand_drop, up, show_crosshair: false, ..CameraSetup::first_person(eye, front) }
}

/// Birinci sahistan arkadan gorunume gecisin suresi (sn)
const ZOOM_SECS: f32 = 0.45;

/// Birinci sahistan cikinca kamera gozden arkaya yumusakca cekilir. `zoom`:
/// gecisin neresinde (0 gozde, 1 yerinde). Arkadan one gecis aninda olur.
pub(super) fn zoom_out(setup: CameraSetup, zoom: &mut f32, view: CameraView, eye: Vec3, front: Vec3, dt: f32) -> CameraSetup {
    if !setup.draw_model {
        *zoom = 0.0;
        return setup;
    }
    *zoom = if view == CameraView::ThirdFront { 1.0 } else { (*zoom + dt / ZOOM_SECS).min(1.0) };
    if *zoom >= 1.0 {
        return setup;
    }
    let k = *zoom * *zoom * (3.0 - 2.0 * *zoom);
    let position = eye.lerp(setup.position, k);
    CameraSetup {
        position,
        target: (eye + front * THIRD_PERSON_FOCUS).lerp(setup.target, k),
        // Kamera kafanin icindeyken model cizilmez
        draw_model: position.distance(eye) > 0.95,
        ..setup
    }
}

impl App {
    /// Dunya (chunk'lar, oyuncular, esyalar, el), gece / su alti efektleri,
    /// diger oyuncularin isimleri. Menulerde gun batimi arka plani.
    pub(super) fn draw_world(&mut self, f: &mut Frame) {
        f.show_world = self.game.in_game
            && (matches!(self.state, State::Playing | State::Intro)
                || self.state == State::Pause
                || (self.state == State::Settings && self.settings_from == State::Pause));

        if f.show_world {
            self.draw_scene(f);
        } else {
            clear_background(Color::new(0.10, 0.14, 0.22, 1.0));
        }

        set_default_camera();

        if !f.show_world {
            let time = get_time() as f32;
            if self.state == State::MainMenu {
                theme::draw_menu_backdrop(time);
            } else {
                theme::draw_backdrop(time);
            }
            return;
        }
        // Sahne ekrana: MSAA indirme / FXAA (Dev-A, render/target.rs)
        if let Some(frame) = self.gfx.post_frame.take() {
            self.gfx.scene_target.present(&frame);
        }
        if self.state == State::Intro {
            if let Some(intro) = &self.game.intro {
                match intro.wake_time() {
                    Some(t) => {
                        let w = crate::intro::waking(t, 0.0);
                        self.gfx.scene_target.blur(w.blur);
                        sky::draw_vignette(self.settings.vignette);
                        w.draw_eyelids();
                    }
                    None => intro.draw_story(),
                }
            }
            return;
        }
        let full_screen = |color: Color| {
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), color);
        };
        // Gece karartmasi artik isikta (chunk shader'i ve isikla boyanan
        // varliklar: bkz. SceneLight); mesale geceleri de aydinlatir
        let world = &self.game.world;
        // Su alti efekti
        let ec = cell_of(f.eye);
        if self.settings.water_quality > 0 && world.get(ec.0, ec.1, ec.2) == WATER {
            full_screen(Color::new(0.1, 0.3, 0.7, 0.35));
        }
        // Ekran kenarlarinin kararmasi (ayarlar: vinyet %)
        sky::draw_vignette(self.settings.vignette);
        self.draw_nameplates(f);
    }

    /// `--bench-shot outline`: test blogunu (firin, altinda tahta direk) dunyaya
    /// koyar ve kamera ile blok arasini bosaltir. Olcum hicbir seyi kaydetmez.
    fn setup_outline_bench(&mut self) {
        let Some(b) = self.bench.as_mut() else {
            return;
        };
        if !b.outline() || b.outline_ready {
            return;
        }
        let t = b.outline_target(self.game.spawn);
        let world = &mut self.game.world;
        let loaded = (-1..=1).all(|dz| {
            (-1..=1).all(|dx| world.is_full((t.0 + dx * 4).div_euclid(16), (t.2 + dz * 4).div_euclid(16)))
        });
        if !loaded {
            return;
        }
        b.outline_ready = true;
        // Kamera tarafini (ve blogun cevresini) bosalt
        for y in t.1..t.1 + 4 {
            for z in t.2 - 3..=t.2 + 1 {
                for x in t.0 - 4..=t.0 + 1 {
                    world.set(x, y, z, AIR);
                }
            }
        }
        world.set(t.0, t.1, t.2, FURNACE);
        // Altinda yere kadar tahta direk (blok havada asili durmasin)
        let mut y = t.1 - 1;
        while y > 0 && !is_solid(world.get(t.0, y, t.2)) {
            world.set(t.0, y, t.2, PLANKS);
            y -= 1;
        }
        // Yaninda tek tas: komsu blokla hizasi da gorunsun; ustunde mesale
        // (isik kontrolu: --bench-hour ile gece)
        world.set(t.0, t.1, t.2 + 1, STONE);
        world.set(t.0, t.1 + 1, t.2 + 1, TORCH);
    }

    /// 3B sahne: sahne hedefine (32-bit derinlik) cizilir
    fn draw_scene(&mut self, f: &Frame) {
        self.setup_outline_bench();
        let bench_outline = self.bench.as_ref().map_or(false, |b| b.outline());
        let g = &mut self.game;
        let gfx = &mut self.gfx;
        // Kamera ve model / el kararlari `aim` asamasinda (camera_setup) hesaplandi
        let view = f.camera;
        let camera_position = view.position;
        let (target_w, target_h) = gfx.scene_target.size();
        // Cizim koku: kameraya yakin tam sayi nokta. Her sey bu koke gore
        // (kucuk sayilarla) cizilir; mutlak koordinatlar 100 bin / milyona
        // cikinca 32 bit hassasiyet bitiyor, dunya ve karakter titreyip ic
        // ice giriyordu.
        let rel = vec3(camera_position.x.floor(), 0.0, camera_position.z.floor());
        let camera = Camera3D {
            position: camera_position,
            target: view.target,
            up: view.up,
            fovy: g.player.fov.to_radians(),
            aspect: Some(target_w.max(1) as f32 / target_h.max(1) as f32),
            z_near: CAMERA_NEAR,
            // Yatay gorus + dikey fark: dunyanin tepesinden (y 511) asagidaki
            // araziye ya da yerden yuksek yapilara bakinca da kesilmesin
            z_far: {
                let horizontal = ((f.radius + 2) as f32 * 16.0 * 1.5).max(512.0);
                let vertical = camera_position.y.abs().max(crate::CH as f32 - camera_position.y) + 16.0;
                (horizontal * horizontal + vertical * vertical).sqrt()
            },
            ..Default::default()
        };
        let render_camera = Camera3D {
            position: camera_position - rel,
            target: view.target - rel,
            up: camera.up,
            fovy: camera.fovy,
            aspect: camera.aspect,
            z_near: camera.z_near,
            z_far: camera.z_far,
            ..Default::default()
        };
        let t = crate::tuning::get();
        // Gokyuzu isigi ve golge haritasi (sahneden once, kendi hedefine)
        let s = &self.settings;
        let sky = sky::sky_light(g.world.time_of_day);
        let hours = g.world.day as f64 * daytime::HOURS_PER_DAY as f64 + g.world.time_of_day as f64;
        let clouds = gfx.clouds.update(camera_position, &sky, hours);
        let sun_ok = gfx.chunk_renderer.sunlight_ok();
        // Voxel hacmini ve golge haritasini kullanan etkiler
        let voxel_light = s.global_illumination || s.ssgi || s.contact_shadows || s.volumetric_fog;
        let map_used = s.shadows > 0 || s.volumetric || s.subsurface || voxel_light || s.ray_tracing;
        let needs_map = sun_ok && sky.strength > 0.0 && map_used;
        // Yeni gelen mesh'ler GPU'ya bir kez yuklenir, sonra her karede sadece cizilir
        g.world.upload_pending();
        let map = needs_map.then(|| gfx.shadow_map.begin(s.shadows, sky.dir, camera_position, rel)).flatten();
        if !map_used {
            gfx.shadow_map.release();
        }
        let voxels = if voxel_light || s.ray_tracing {
            Some(gfx.voxels.update(&g.world, &gfx.textures.atlas, camera_position, rel))
        } else {
            gfx.voxels.release();
            None
        };
        let tones = sky::sky_tones(g.world.time_of_day, s.atmospheric_scattering);
        let shadow = map.unwrap_or_else(|| gfx.shadow_map.disabled());
        let (jump, lead) = g.player_anim.jump(g.body_yaw);
        let pose = Pose {
            body_yaw: g.body_yaw,
            feet: g.player_anim.feet(g.body_yaw),
            hips: g.player_anim.hips,
            jump,
            lead,
            head_yaw: head_yaw_for(g.body_yaw, g.player.yaw),
            head_pitch: g.player.pitch,
            walk_phase: g.player_anim.phase,
            walk_amount: g.player_anim.amount,
            run: g.player_anim.run,
            swing: g.player_anim.swing_progress(),
            crouch: g.player.crouching,
            crawl: g.player_anim.crawl(),
            air: g.player_anim.air,
            time: g.player_anim.time,
            held: f.held,
            ..Default::default()
        };
        if let (Some(frame), Some(pass)) = (map, gfx.shadow_map.pass()) {
            draw_chunk_shadows(&g.world, &gfx.chunk_renderer, &gfx.textures.atlas, pass, &frame, rel);
            // Yerden yukseldikce oyuncunun golgesi kuculur, sonunda kaybolur
            let own_shadow = shadow_size(&g.world, g.player.render_pos());
            // Oyuncular, hayvanlar, esyalar, kapilar da golge dusurur
            for cascade in 0..crate::render::CASCADES {
                set_camera(&crate::render::ShadowCamera(frame.cascade(cascade), frame.viewport(cascade)));
                unsafe {
                    let gl = get_internal_gl().quad_gl;
                    gl.render_pass(Some(pass));
                    gl.push_model_matrix(Mat4::from_translation(-rel));
                }
                crate::character::clear_light_tint();
                sky::draw_special_blocks(&g.world, &gfx.textures.blocks, camera_position, &crate::render::SceneLight::default());
                if !g.health.dead && own_shadow > 0.02 {
                    let feet = g.player.render_pos();
                    let middle = feet + vec3(0.0, 0.9, 0.0);
                    let shrink = Mat4::from_translation(middle) * Mat4::from_scale(Vec3::splat(own_shadow)) * Mat4::from_translation(-middle);
                    unsafe {
                        get_internal_gl().quad_gl.push_model_matrix(shrink);
                    }
                    draw_character(feet, &pose, &Look::local(), 1.0);
                    unsafe {
                        get_internal_gl().quad_gl.pop_model_matrix();
                    }
                }
                for r in self.net.remotes.values().filter(|r| r.visible()) {
                    draw_character(r.avatar.pos, &r.avatar.pose(), &r.look, 1.0);
                }
                draw_corpses(&g.world.corpses, camera_position, &|_| WHITE);
                g.mobs.draw(camera_position, &|_| WHITE);
                g.dropped.draw(&gfx.textures.blocks, get_time() as f32, &|_| WHITE);
                unsafe {
                    get_internal_gl().quad_gl.pop_model_matrix();
                }
            }
        }
        let open = (sky::smooth_light(&g.world, camera_position).0 / 3.0).min(1.0);
        gfx.sky_open += (open - gfx.sky_open) * (1.0 - (-f.dt * 4.0).exp());
        gfx.post_frame = Some(crate::render::PostFrame {
            settings: crate::render::PostSettings { volumetric: s.volumetric && map.is_some(), ..s.post() },
            camera: Camera3D { render_target: None, ..render_camera },
            shadow,
            sky,
            // Bulut Gunes'i kapatinca huzmeler de soner
            air: gfx.sky_open,
            open: gfx.sky_open * (1.0 - clouds.strength * sky::cloud_cover(camera_position, sky.dir, hours)),
            exposure: 1.0,
            light: Default::default(),
            voxels,
            tones,
            sunlit: map.is_some(),
            fog: sky::fog(g.world.time_of_day, get_time() as f32, camera_position.y),
            dt: f.dt,
            flames: if s.glow {
                sky::visible_flames(&g.world, &mut gfx.flame_fade, camera_position, f.front, rel, get_time() as f32, f.dt)
            } else {
                Vec::new()
            },
        });
        crate::render::set_hdr(gfx.scene_target.hdr());
        set_camera(&render_camera);
        // macroquad ile cizilenler (oyuncular, hayvanlar, esyalar, parcaciklar,
        // secim kutusu) mutlak konumla verilir; model matrisi koku cikarir
        unsafe {
            get_internal_gl().quad_gl.push_model_matrix(Mat4::from_translation(-rel));
        }
        gfx.scene_target.bind();
        clear_background(daytime::sky_color(g.world.time_of_day));
        sky::draw_sky_bodies(camera_position, g.world.time_of_day, get_time() as f32, s.atmospheric_scattering);
        // Isik: gokyuzu isigi gun isigiyla (gece ay isigi kadar), mesale rengi
        let day = daytime::daylight(g.world.time_of_day);
        let warm = t.light_warm;
        // Elinde mesale olan oyuncular cevrelerini aydinlatir
        let time = get_time() as f32;
        let mut held = [Vec4::ZERO; crate::render::MAX_HELD];
        let own = (f.held == Some(TORCH) && !g.health.dead)
            .then(|| sky::held_torch(g.player.render_pos(), g.player.eye_h, g.player.yaw, time));
        let mut others: Vec<Vec4> = self
            .net
            .remotes
            .values()
            .filter(|r| r.visible() && r.avatar.held() == Some(TORCH))
            .map(|r| {
                let pose = r.avatar.pose();
                sky::held_torch(r.avatar.pos, 1.6 - pose.crawl, pose.body_yaw, time)
            })
            .collect();
        others.sort_by(|a, b| (a.truncate() - camera_position).length_squared().total_cmp(&(b.truncate() - camera_position).length_squared()));
        for (slot, torch) in held.iter_mut().zip(own.into_iter().chain(others)) {
            *slot = torch;
        }
        let scene_light = crate::render::SceneLight {
            held,
            clouds,
            daylight: t.light_moon + (1.0 - t.light_moon) * day,
            min: t.light_min,
            curve: t.light_curve,
            torch_color: [1.0, 1.0 - 0.28 * warm, 1.0 - 0.58 * warm],
            torch: t.light_torch,
            sky,
            shadow: if s.shadows > 0 && map.is_some() { sky.strength } else { 0.0 },
            subsurface: if s.subsurface && map.is_some() { sky.strength } else { 0.0 },
            mirror: voxels.filter(|_| s.ray_tracing).map(|voxels| crate::render::Mirror {
                voxels,
                sky: tones,
                cloud: 0.13 + 0.80 * day,
                time: time % 3600.0,
            }),
        };
        gfx.scene_light = scene_light;
        // Otomatik pozlama kapaliyken: goz, bulundugu yerin isigina yaklasik
        // bir saniyede alisir (acikken postfx.rs ekrandan olcer)
        let ec = cell_of(f.eye);
        let l = g.world.light_at(ec.0, ec.1, ec.2);
        let seen = scene_light.tint(crate::world::light::sky_of(l) as f32, crate::world::light::block_of(l) as f32);
        let target = crate::render::exposure_for(seen.r.max(seen.g));
        gfx.exposure = if gfx.exposure <= 0.0 {
            target
        } else {
            gfx.exposure + (target - gfx.exposure) * (1.0 - (-f.dt * 2.0).exp())
        };
        if let Some(p) = gfx.post_frame.as_mut() {
            p.exposure = gfx.exposure;
            p.light = scene_light;
        }
        let occlusion_started = Instant::now();
        gfx.occlusion.update(
            self.settings.occlusion_culling,
            &g.world,
            camera_position,
            f.chunk,
            f.radius,
            f.dt,
        );
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_OCCLUSION, occlusion_started);
        }
        gfx.view_proj = camera.matrix();
        let draw_started = Instant::now();
        gfx.render_stats = draw_chunks(
            &g.world,
            &gfx.chunk_renderer,
            &gfx.textures.atlas,
            gfx.scene_target.pass(),
            gfx.scene_target.size(),
            gfx.view_proj,
            (render_camera.matrix(), rel),
            camera_position,
            f.chunk,
            f.radius,
            Culling {
                frustum: self.settings.frustum_culling,
                backface: self.settings.backface_culling,
                occlusion: self.settings.occlusion_culling,
            },
            &gfx.occlusion.hidden,
            &scene_light,
            &shadow,
        );
        // Mesale ve kapilar (ince geometri: ayri cizilir)
        sky::draw_special_blocks(&g.world, &gfx.textures.blocks, camera_position, &scene_light);
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_DRAW, draw_started);
        }
        // Oyuncu modelleri ve yerdeki esyalar macroquad ile, ayni derinlik
        // tamponuna (chunk'lardan sonra) cizilir.
        if view.draw_model && !g.health.dead {
            crate::character::set_light_tint(sky::tint_at(&g.world, &scene_light, g.player.pos + vec3(0.0, 1.2, 0.0)));
            let hand = draw_character(g.player.render_pos(), &pose, &Look::local(), 1.0);
            if let Some(id) = f.held {
                draw_held_item(hand, id, &gfx.textures.blocks);
            }
        }
        // Ag oyunculari: yumusak hareket + yurume animasyonu, kafa bakis yonune,
        // comelme / kol vurusu / eldeki esya agdan; kendi gorunumleriyle.
        // Olu oyuncu cizilmez.
        for r in self.net.remotes.values_mut().filter(|r| r.visible()) {
            r.avatar.tick(f.dt);
            crate::character::set_light_tint(sky::tint_at(&g.world, &scene_light, r.avatar.pos + vec3(0.0, 1.2, 0.0)));
            let hand = draw_character(r.avatar.pos, &r.avatar.pose(), &r.look, 1.0);
            if let Some(id) = r.avatar.held() {
                draw_held_item(hand, id, &gfx.textures.blocks);
            }
        }

        match self.bench.as_ref().map(|b| b.shot()) {
            Some(bench::BenchShot::Poses(255)) => draw_lying_sheet(f.eye, &gfx.textures.blocks),
            Some(bench::BenchShot::Poses(_)) => draw_pose_sheet(f.eye, &gfx.textures.blocks),
            _ => {}
        }
        // Hayvanlar (inek, koyun): tek model tamponu, uzaktakiler cizilmez
        let tint = |p: Vec3| sky::tint_at(&g.world, &scene_light, p);
        draw_corpses(&g.world.corpses, camera_position, &tint);
        g.mobs.draw(camera_position, &tint);
        g.dropped.draw(&gfx.textures.blocks, get_time() as f32, &tint);
        sky::draw_clouds(camera_position, g.world.time_of_day, hours);
        crate::character::clear_light_tint();
        g.particles.draw();

        if let Some((hit, _)) = f.target {
            // Kutu blogun tam uzerinde. Yuzeyle ic ice titremesin diye buyutulmez,
            // butun koseler kameraya dogru binde iki yaklastirilir: ekranda
            // blogun kenarina birebir oturur, arada bosluk kalmaz.
            const PULL: f32 = 0.998;
            let (center, size) = block_box(&g.world, hit);
            let p = vec3(hit.0 as f32, hit.1 as f32, hit.2 as f32) + center;
            let p = camera_position + (p - camera_position) * PULL;
            let size = size * PULL;
            draw_cube_wires(p, size, BLACK);
            // Kirma ilerlemesi: blok giderek kararir
            // (--bench-shot outline: sabit ilerlemeyle hep cizilir)
            let progress = match g.breaking {
                Some((cell, p, _)) if cell == hit => Some(p.clamp(0.0, 1.0)),
                _ if bench_outline => Some(bench::OUTLINE_BREAK_PROGRESS),
                _ => None,
            };
            if let Some(progress) = progress {
                draw_cube(
                    p,
                    size,
                    None,
                    Color::new(0.0, 0.0, 0.0, 0.12 + 0.45 * progress),
                );
            }
        }

        unsafe {
            get_internal_gl().quad_gl.pop_model_matrix();
        }

        // Birinci sahis: el (ve eldeki esya) her seyin onunde, yururken sallanir.
        // El, oyuncunun sectigi FOV'dan bagimsiz sabit bir acida cizilir (oyunlarda
        // "viewmodel FOV"): genis FOV'da kucuk ve kenara kacmis gorunmez.
        if view.draw_hand && !g.health.dead {
            let hand_camera = Camera3D {
                position: f.eye - rel,
                target: f.eye - rel + f.front,
                up: Vec3::Y,
                fovy: HAND_FOV.to_radians(),
                aspect: Some(target_w.max(1) as f32 / target_h.max(1) as f32),
                z_near: CAMERA_NEAR,
                z_far: 64.0,
                ..Default::default()
            };
            let scene_target = &gfx.scene_target;
            crate::character::set_light_tint(sky::tint_at(&g.world, &gfx.scene_light, f.eye));
            draw_first_person_hand(
                hand_camera.matrix() * Mat4::from_translation(Vec3::NEG_Y * view.hand_drop),
                f.eye - rel,
                f.front,
                &g.player_anim,
                &Look::local(),
                f.held,
                &gfx.textures.blocks,
                1.0,
                || scene_target.bind(),
            );
            crate::character::clear_light_tint();
        }
        crate::render::set_hdr(false);
    }

    /// Diger oyuncularin isimleri (kafalarinin ustunde)
    fn draw_nameplates(&self, f: &Frame) {
        let now = get_time();
        for (id, r) in self.net.remotes.iter().filter(|(_, r)| r.visible() && !r.name.is_empty()) {
            let name = &r.name;
            let p = &r.avatar.pos;
            let clip = self.gfx.view_proj * vec4(p.x, p.y + 2.4, p.z, 1.0);
            if clip.w <= 0.1 {
                continue; // kameranin arkasinda
            }
            let ndc = clip.truncate() / clip.w;
            if ndc.x.abs() > 1.1 || ndc.y.abs() > 1.1 {
                continue;
            }
            let sx = (ndc.x * 0.5 + 0.5) * screen_width();
            let sy = (0.5 - ndc.y * 0.5) * screen_height();
            let distance = (*p - f.eye).length();
            // Tam sayi boy: font onbellegi az sayida boy tutsun
            let size = (26.0 - distance * 0.15).clamp(14.0, 26.0).round();
            let m = crate::theme::measure(name, size);
            draw_rectangle(
                sx - m.width / 2.0 - 5.0,
                sy - size,
                m.width + 10.0,
                size + 6.0,
                Color::new(0.0, 0.0, 0.0, 0.5),
            );
            crate::theme::text(name, sx - m.width / 2.0, sy, size, WHITE);
            // Sesli sohbette konusuyor: etiketin ustunde kucuk hoparlor
            if self.voice.is_speaking(*id, now) {
                let s = size.round();
                draw_speaking_icon(sx - s / 2.0, sy - size - s - 4.0, s, Color::new(0.45, 0.95, 0.45, 0.95));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f5_cycles_views() {
        let v = CameraView::FirstPerson;
        assert_eq!(v.next(), CameraView::ThirdBack);
        assert_eq!(v.next().next(), CameraView::ThirdFront);
        assert_eq!(v.next().next().next(), CameraView::FirstPerson);
    }

    #[test]
    fn open_space_third_person() {
        let eye = vec3(0.5, 10.0, 0.5);
        let front = vec3(1.0, 0.0, 0.0);
        let back = camera_setup(CameraView::ThirdBack, eye, front, |_| false);
        assert!(back.draw_model && !back.draw_hand && !back.show_crosshair);
        assert!(back.position.x < eye.x - 2.0);
        // Tam arkadan degil: +x'e bakan oyuncunun sagi +z
        assert!(back.position.z > eye.z + 0.7);
        assert!(back.target.x > eye.x + 10.0);
        let fr = camera_setup(CameraView::ThirdFront, eye, front, |_| false);
        assert!(fr.draw_model && !fr.draw_hand && !fr.show_crosshair);
        assert!(fr.position.x > eye.x + 2.0);
        assert!(fr.position.z < eye.z - 0.7);
        assert!(fr.target.x < eye.x - 10.0);
        let fp = camera_setup(CameraView::FirstPerson, eye, front, |_| false);
        assert!(!fp.draw_model && fp.draw_hand && fp.show_crosshair);
        assert_eq!(fp.target, eye + front);
    }

    #[test]
    fn camera_pulls_back_smoothly_but_flips_to_front_at_once() {
        let (eye, front) = (vec3(0.5, 5.0, 0.5), Vec3::X);
        let mut zoom = 0.0;
        let mut last = 0.0;
        for _ in 0..40 {
            let to = camera_setup(CameraView::ThirdBack, eye, front, |_| false);
            let c = zoom_out(to, &mut zoom, CameraView::ThirdBack, eye, front, 1.0 / 60.0);
            let d = c.position.distance(eye);
            assert!(d >= last - 1e-4 && d - last < 0.2, "{last} -> {d}");
            assert!(!c.draw_hand && (c.draw_model == (d > 0.95)));
            last = d;
        }
        assert!(last > 2.0 && zoom == 1.0);
        zoom = 0.3;
        let to = camera_setup(CameraView::ThirdFront, eye, front, |_| false);
        assert_eq!(zoom_out(to, &mut zoom, CameraView::ThirdFront, eye, front, 0.016).position, to.position);
    }

    #[test]
    fn third_person_camera_lags_then_catches_up() {
        let view = CameraView::ThirdBack;
        let (mut eye, mut cam) = (vec3(0.5, 5.0, 0.5), vec3(0.5, 5.0, 0.5));
        for _ in 0..60 {
            eye.x += 5.6 / 60.0;
            cam = follow_eye(cam, eye, view, 1.0 / 60.0, |_| false);
        }
        assert!((0.3..0.8).contains(&(eye.x - cam.x)), "{}", eye.x - cam.x);
        for _ in 0..60 {
            cam = follow_eye(cam, eye, view, 1.0 / 60.0, |_| false);
        }
        assert!((eye - cam).length() < 0.01);
        assert_eq!(follow_eye(cam, eye + Vec3::X, CameraView::FirstPerson, 0.016, |_| false), eye + Vec3::X);
        assert_eq!(follow_eye(cam, eye + Vec3::X * 50.0, view, 0.016, |_| false), eye + Vec3::X * 50.0);
    }

    #[test]
    fn wall_in_front_falls_back_to_first_person() {
        // Hemen onunde duvar (x >= 1): onden kamera sikisir -> birinci sahis kare
        let eye = vec3(0.5, 10.0, 0.5);
        let front = vec3(1.0, 0.0, 0.0);
        let s = camera_setup(CameraView::ThirdFront, eye, front, |c| c.0 >= 1);
        assert!(!s.draw_model && s.draw_hand && s.show_crosshair);
        assert_eq!(s.position, eye);
        assert!((s.target - s.position).length() > 0.5); // bozuk bakis matrisi yok
        // Arka bos: arkadan gorunum etkilenmez
        let b = camera_setup(CameraView::ThirdBack, eye, front, |c| c.0 >= 1);
        assert!(b.draw_model);
        // Duvar biraz uzakta: kamera duvarin onunde durur, model gorunur
        let m = camera_setup(CameraView::ThirdFront, eye, front, |c| c.0 >= 3);
        assert!(m.draw_model);
        assert!(m.position.x < 2.5 - 0.3 && m.position.x > eye.x + 0.6);
        // Sagda duvar: kamera yana kaymaz ama arkada kalir
        let eye = vec3(0.5, 10.0, 0.0);
        let w = camera_setup(CameraView::ThirdBack, eye, front, |c| c.2 >= 1);
        assert!(w.draw_model && w.position.z < 0.2 && w.position.x < eye.x - 2.0);
    }
}
