//! 3B dunyanin cizimi ve ustune binen ekran efektleri.
use super::bench_scenes::{draw_ledge_sheet, draw_lying_sheet, draw_pose_sheet};
use super::*;
use crate::character::head_yaw_for;
use crate::sight::{sight_id, Seen};

use crate::render::timing::mark;

/// Birinci sahis elin cizildigi sabit gorus acisi (el bu aciya gore tasarlandi)
const HAND_FOV: f32 = 45.0;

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
fn draw_corpses(corpses: &[Corpse], camera: Vec3, tint: &dyn Fn(Vec3) -> Color, seen: Seen) {
    let near = corpses.iter().filter(|c| (c.pos - camera).length() < 96.0);
    for c in near.filter(|c| seen(sight_id(5, c.id), c.pos - vec3(1.0, 0.0, 1.0), c.pos + vec3(1.0, 0.5, 1.0))) {
        crate::character::set_light_tint(tint(c.pos + vec3(0.0, 0.5, 0.0)));
        crate::character::draw_corpse(c.pos, c.yaw, c.fallen(), c.is_skeleton().then(|| (c.crumble(), c.moss())), &look_from_skin(&c.skin), c.doll.as_ref());
    }
}

/// Oyuncunun bu karedeki durusu
fn own_pose(g: &Game, held: Option<u8>) -> Pose {
    let (jump, lead) = g.player_anim.jump(g.body_yaw);
    Pose {
        body_yaw: g.body_yaw,
        feet: g.player_anim.feet(g.body_yaw),
        hips: g.player_anim.hips(),
        jump,
        lead,
        head_yaw: head_yaw_for(g.body_yaw, g.player.yaw),
        head_pitch: g.player.pitch,
        walk_phase: g.player_anim.phase,
        walk_amount: g.player_anim.amount,
        run: g.player_anim.run,
        tread: g.player_anim.tread(),
        push: g.player_anim.push(g.body_yaw),
        swing: g.player_anim.swing_progress(),
        axe: g.player_anim.axe,
        crouch: g.player.crouching,
        crawl: g.player_anim.crawl(),
        climb: g.player_anim.climb(),
        ledge: g.player_anim.ledge(g.body_yaw),
        slide: g.player_anim.slide,
        air: g.player_anim.air,
        time: g.player_anim.time,
        held,
        ..Default::default()
    }
}

/// Oyuncunun modelinin cizildigi yer
fn own_place(g: &Game) -> Vec3 {
    g.player.render_pos() + g.player_anim.lean()
}

/// Olen yerel oyuncunun son ani: ayak yeri, durusu ve hizi (blok / sn)
pub(super) fn last_moment(g: &Game) -> (Vec3, Pose, Vec3) {
    (own_place(g), own_pose(g, None), g.player.vel / crate::player::TICK)
}

/// Oyuncular, hayvanlar, esyalar ve kapilar da golge haritasina cizilir
fn draw_entity_shadows(
    g: &mut Game,
    gfx: &mut Gfx,
    net: &Net,
    pose: &Pose,
    (frame, pass): (crate::render::ShadowFrame, miniquad::RenderPass),
    camera_position: Vec3,
    rel: Vec3,
) {
    // Yerden yukseldikce oyuncunun golgesi kuculur, sonunda kaybolur
    let own_shadow = shadow_size(&g.world, g.player.render_pos());
    for cascade in frame.stale() {
        let used = std::cell::Cell::new(0);
        let mark = |_: u64, min: Vec3, max: Vec3| {
            used.set(used.get() | frame.tiles(cascade, min, max, rel));
            true
        };
        set_camera(&crate::render::ShadowCamera(frame.cascade(cascade), frame.viewport(cascade)));
        unsafe {
            let gl = get_internal_gl().quad_gl;
            gl.render_pass(Some(pass));
            gl.push_model_matrix(Mat4::from_translation(-rel));
        }
        crate::character::clear_light_tint();
        sky::draw_special_blocks(&g.world, &gfx.textures.blocks, camera_position, &crate::render::SceneLight::default(), &mark);
        if !g.health.dead && own_shadow > 0.02 {
            let feet = own_place(g);
            mark(0, feet - 0.8, feet + vec3(0.8, 2.0, 0.8));
            let middle = feet + vec3(0.0, 0.9, 0.0);
            let shrink = Mat4::from_translation(middle) * Mat4::from_scale(Vec3::splat(own_shadow)) * Mat4::from_translation(-middle);
            unsafe {
                get_internal_gl().quad_gl.push_model_matrix(shrink);
            }
            draw_character(feet, pose, &Look::local(), 1.0);
            unsafe {
                get_internal_gl().quad_gl.pop_model_matrix();
            }
        }
        for r in net.remotes.values().filter(|r| r.visible()) {
            mark(0, r.avatar.place() - 0.8, r.avatar.place() + vec3(0.8, 2.0, 0.8));
            draw_character(r.avatar.place(), &r.avatar.pose(), &r.look, 1.0);
        }
        draw_corpses(&g.world.corpses, camera_position, &|_| WHITE, &mark);
        g.mobs.draw_shadows(camera_position, frame.cascade(cascade), rel, &mark);
        g.falling.draw(&gfx.textures.blocks, |_| WHITE, &mark);
        g.dropped.draw(&gfx.textures.blocks, camera_position, None, crate::clock::now() as f32, &|_| WHITE, &mark);
        // Cizimler hala sirada: karolar bu an yalnizca arazi
        gfx.shadow_map.save(cascade, used.get());
        unsafe {
            get_internal_gl().quad_gl.pop_model_matrix();
        }
    }
}

/// Elinde mesale olan oyuncularin isiklari (kendimiz, sonra en yakinlar)
fn held_torches(g: &Game, net: &Net, held: Option<u8>, camera_position: Vec3, time: f32) -> [Vec4; crate::render::MAX_HELD] {
    let mut torches = [Vec4::ZERO; crate::render::MAX_HELD];
    let own = (held == Some(TORCH) && !g.health.dead)
        .then(|| sky::held_torch(g.player.render_pos(), g.player.eye_h, g.player.yaw, time));
    let mut others: Vec<Vec4> = net
        .remotes
        .values()
        .filter(|r| r.visible() && r.avatar.held() == Some(TORCH))
        .map(|r| {
            let pose = r.avatar.pose();
            sky::held_torch(r.avatar.pos, 1.6 - pose.crawl, pose.body_yaw, time)
        })
        .collect();
    others.sort_by(|a, b| (a.truncate() - camera_position).length_squared().total_cmp(&(b.truncate() - camera_position).length_squared()));
    for (slot, torch) in torches.iter_mut().zip(own.into_iter().chain(others)) {
        *slot = torch;
    }
    torches
}

/// Bakilan blogun cercevesi ve kirma ilerlemesi. `fixed_progress`: olcumde
/// kirilmayan blokta da gosterilen ilerleme.
fn draw_target_box(g: &Game, hit: Cell, camera_position: Vec3, fixed_progress: Option<f32>) {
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
        _ => fixed_progress,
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

/// Birinci sahis: el (ve eldeki esya) her seyin onunde, yururken sallanir.
/// El, oyuncunun sectigi FOV'dan bagimsiz sabit bir acida cizilir (oyunlarda
/// "viewmodel FOV"): genis FOV'da kucuk ve kenara kacmis gorunmez.
fn draw_hand(g: &Game, gfx: &Gfx, f: &Frame, rel: Vec3) {
    let (target_w, target_h) = gfx.scene_target.size();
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
        hand_camera.matrix() * Mat4::from_translation(Vec3::NEG_Y * f.camera.hand_drop),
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
            let waking = self.state == State::Intro;
            self.gfx.scene_target.present(&frame, waking);
        }
        mark("arayuz");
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
        // Su alti sisi son islemdedir (postfx.rs `Water`); son islem kapaliysa duz renk
        if self.gfx.under_water && !self.gfx.scene_target.hdr() {
            full_screen(Color::new(0.06, 0.22, 0.42, 0.6));
        }
        // Ekran kenarlarinin kararmasi (ayarlar: vinyet %)
        sky::draw_vignette(self.settings.vignette);
        self.draw_nameplates(f);
    }

    /// 3B sahne: sahne hedefine (32-bit derinlik) cizilir
    fn draw_scene(&mut self, f: &Frame) {
        self.setup_outline_bench();
        self.setup_water_bench();
        let bench_outline = self.bench.as_ref().is_some_and(|b| b.outline());
        let g = &mut self.game;
        let gfx = &mut self.gfx;
        // Kamera ve model / el kararlari `aim` asamasinda (camera_setup) hesaplandi
        let view = f.camera;
        let camera_position = view.position;
        // Dondurulunca kamera gezer ama neyin cizilecegi kilitli kalir
        let locked = g.freeze.map(|z| z.seen);
        let seen_from = locked.map_or(camera_position, |s| s.camera);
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
                let horizontal = ((f.radius + 2) as f32 * 16.0 * 1.5).max(512.0) + camera_position.distance(seen_from);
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
        mark("yukleme");
        // Yeni gelen mesh'ler GPU'ya bir kez yuklenir, sonra her karede sadece cizilir
        if locked.is_none() {
            g.world.upload_pending();
        }
        mark("golge_temizlik");
        let map = needs_map.then(|| gfx.shadow_map.begin(s.shadows, sky.dir, seen_from, rel)).flatten();
        if !map_used {
            gfx.shadow_map.release();
        }
        let voxels = if voxel_light || s.ray_tracing {
            Some(gfx.voxels.update(&g.world, &gfx.textures.atlas, seen_from, rel))
        } else {
            gfx.voxels.release();
            None
        };
        let tones = sky::sky_tones(g.world.time_of_day, s.atmospheric_scattering);
        let shadow = map.unwrap_or_else(|| gfx.shadow_map.disabled());
        let pose = own_pose(g, f.held);
        if let (Some(frame), Some(pass)) = (map, gfx.shadow_map.pass()) {
            draw_chunk_shadows(&g.world, &gfx.chunk_renderer, &gfx.textures.atlas, pass, &frame, rel);
            mark("golge_varlik");
            draw_entity_shadows(g, gfx, &self.net, &pose, (frame, pass), seen_from, rel);
            mark("kare_hazirlik");
        }
        let open = (sky::smooth_light(&g.world, camera_position).0 / 3.0).min(1.0);
        gfx.sky_open += (open - gfx.sky_open) * (1.0 - (-f.dt * 4.0).exp());
        let cover = sky::behind_cover(&g.world, sky.dir, camera_position);
        gfx.sun_cover += (cover - gfx.sun_cover) * (1.0 - (-f.dt * 3.0).exp());
        // Sis altimizdaki yere oturur; ucurumun kenarinda birden dusmesin
        let c = cell_of(camera_position);
        let ground = crate::world::terrain_height(c.0, c.2, g.world.terrain()).max(crate::blocks::SEA) as f32;
        gfx.fog_ground = if (gfx.fog_ground - ground).abs() > 60.0 { ground } else { gfx.fog_ground + (ground - gfx.fog_ground) * (1.0 - (-f.dt * 0.8).exp()) };
        gfx.post_frame = Some(crate::render::PostFrame {
            settings: crate::render::PostSettings { volumetric: s.volumetric && map.is_some(), ..s.post() },
            camera: Camera3D { render_target: None, ..render_camera },
            shadow,
            sky,
            // Bulut Gunes'i kapatinca huzmeler de soner
            air: gfx.sky_open,
            cover: gfx.sun_cover,
            open: gfx.sky_open * gfx.sun_cover * (1.0 - clouds.strength * sky::cloud_cover(camera_position, sky.dir, hours)),
            exposure: 1.0,
            light: Default::default(),
            voxels,
            tones,
            water: Vec4::ZERO,
            rel,
            sunlit: map.is_some(),
            fog: sky::fog(g.world.time_of_day, crate::clock::now() as f32, camera_position.y, gfx.fog_ground),
            dt: f.dt,
            flames: if s.glow {
                sky::visible_flames(&g.world, &mut gfx.flame_fade, camera_position, f.front, rel, crate::clock::now() as f32, f.dt)
            } else {
                Vec::new()
            },
        });
        mark("gokyuzu");
        let halves = gfx.scene_target.halves();
        gfx.chunk_renderer.halves = halves;
        crate::render::set_hdr(gfx.scene_target.hdr(), halves);
        crate::render::set_bright_view(render_camera.matrix(), rel);
        set_camera(&render_camera);
        // macroquad ile cizilenler (oyuncular, hayvanlar, esyalar, parcaciklar,
        // secim kutusu) mutlak konumla verilir; model matrisi koku cikarir
        unsafe {
            get_internal_gl().quad_gl.push_model_matrix(Mat4::from_translation(-rel));
        }
        gfx.scene_target.bind();
        // Kubbe her yeri orter; siyah temizlik ekran kartinda bedavadir
        clear_background(BLACK);
        // Isik: gokyuzu isigi gun isigiyla (gece ay isigi kadar), mesale rengi
        let day = daytime::daylight(g.world.time_of_day);
        let warm = t.light_warm;
        let time = crate::clock::now() as f32;
        let held = held_torches(g, &self.net, f.held, camera_position, time);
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
            }),
            water: Some(gfx.water.update(&mut g.world)),
        };
        gfx.scene_light = scene_light;
        // Otomatik pozlama kapaliyken: goz, bulundugu yerin isigina yaklasik
        // bir saniyede alisir (acikken postfx.rs ekrandan olcer)
        // Su altinda olcu yuzeyin isigidir: daldikca pozlama artip goruntuyu bozmasin
        let under = g.world.water_surface(camera_position).filter(|&y| y > camera_position.y);
        let ec = cell_of(under.map_or(f.eye, |y| vec3(camera_position.x, y + 0.6, camera_position.z)));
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
            if let Some(y) = under.filter(|_| s.water_quality > 0) {
                p.enter_water(vec3(seen.r, seen.g, seen.b), y - camera_position.y);
            }
        }
        gfx.under_water = under.is_some() && s.water_quality > 0;
        let occlusion_started = Instant::now();
        if locked.is_none() {
            gfx.occlusion.update(
                self.settings.occlusion_culling,
                &g.world,
                camera_position,
                f.chunk,
                f.radius,
                f.dt,
            );
        }
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_OCCLUSION, occlusion_started);
        }
        gfx.view_proj = camera.matrix();
        let chosen = locked.map_or(gfx.view_proj, |s| s.view_proj);
        let draw_started = Instant::now();
        let culling = Culling {
            frustum: self.settings.frustum_culling,
            backface: self.settings.backface_culling,
            occlusion: self.settings.occlusion_culling,
            sprigs: self.settings.leaf_quality > 0,
        };
        gfx.selection = gfx.selection.take().filter(|s| locked.is_none() && s.fits(&g.world, chosen, seen_from, f.chunk, f.radius, culling));
        if gfx.selection.is_none() {
            gfx.probe.begin(self.settings.occlusion_culling && !g.world.fading(), locked.is_some(), camera_position, g.world.remeshed);
        }
        mark("secim");
        let (stats, late) = draw_chunks(
            &g.world,
            &gfx.chunk_renderer,
            &gfx.textures.atlas,
            gfx.scene_target.pass(),
            gfx.scene_target.size(),
            chosen,
            (render_camera.matrix(), rel, camera_position - rel),
            seen_from,
            f.chunk,
            f.radius,
            culling,
            &gfx.occlusion.hidden,
            &mut gfx.probe,
            &scene_light,
            &shadow,
            &mut gfx.selection,
        );
        gfx.render_stats = stats;
        mark("gokyuzu_cizim");
        let (hour, scattering) = (g.world.time_of_day, self.settings.atmospheric_scattering);
        gfx.sky_mesh.draw((gfx.scene_target.pass(), gfx.scene_target.size()), camera_position, hour, scattering, || sky::sky_shapes(hour, crate::clock::now() as f32, scattering));
        mark("varliklar");
        // Mesale ve kapilar (ince geometri: ayri cizilir)
        let now = get_time();
        gfx.sight.begin(now);
        let (s, frustum) = (&self.settings, crate::render::Frustum::from_matrix(chosen));
        let (frustum, walls) = (s.frustum_culling.then_some(&frustum), s.occlusion_culling.then_some(&g.world));
        let seen = |id: u64, lo: Vec3, hi: Vec3| gfx.sight.sees(id, (lo, hi), seen_from, frustum, walls, now);
        sky::draw_special_blocks(&g.world, &gfx.textures.blocks, seen_from, &scene_light, &seen);
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_DRAW, draw_started);
        }
        // Oyuncu modelleri ve yerdeki esyalar macroquad ile, ayni derinlik
        // tamponuna (chunk'lardan sonra) cizilir.
        if view.draw_model && !g.health.dead {
            crate::character::set_light_tint(sky::tint_at(&g.world, &scene_light, g.player.pos + vec3(0.0, 1.2, 0.0)));
            let hand = draw_character(own_place(g), &pose, &Look::local(), 1.0);
            if let Some(id) = f.held.filter(|_| !pose.hands_busy()) {
                draw_held_item(hand, id, &gfx.textures.blocks);
            }
        } else if view.draw_hand && !g.health.dead && pose.ledge.x > 0.0 {
            crate::character::set_light_tint(sky::tint_at(&g.world, &scene_light, f.eye));
            crate::character::draw_ledge_arms(g.player.render_pos(), &pose, &Look::local());
        }
        // Ag oyunculari: yumusak hareket + yurume animasyonu, kafa bakis yonune,
        // comelme / kol vurusu / eldeki esya agdan; kendi gorunumleriyle.
        // Olu oyuncu cizilmez.
        for (id, r) in self.net.remotes.iter_mut().filter(|(_, r)| r.visible()) {
            r.avatar.set_climbing(crate::world::on_ladder(&g.world, r.avatar.pos));
            r.avatar.tick(f.dt, &|p| crate::world::floor_near(&g.world, p));
            if !seen(sight_id(6, *id), r.avatar.pos - vec3(0.8, 0.0, 0.8), r.avatar.pos + vec3(0.8, 2.0, 0.8)) {
                continue;
            }
            crate::character::set_light_tint(sky::tint_at(&g.world, &scene_light, r.avatar.pos + vec3(0.0, 1.2, 0.0)));
            let pose = r.avatar.pose();
            let hand = draw_character(r.avatar.place(), &pose, &r.look, 1.0);
            if let Some(id) = r.avatar.held().filter(|_| !pose.hands_busy()) {
                draw_held_item(hand, id, &gfx.textures.blocks);
            }
        }

        match self.bench.as_ref().map(|b| b.shot()) {
            Some(bench::BenchShot::Poses(254)) => draw_ledge_sheet(f.eye),
            Some(bench::BenchShot::Poses(255)) => draw_lying_sheet(f.eye, &gfx.textures.blocks),
            Some(bench::BenchShot::Poses(_)) => draw_pose_sheet(f.eye, &gfx.textures.blocks),
            _ => {}
        }
        // Hayvanlar (inek, koyun): tek model tamponu, uzaktakiler cizilmez
        let tint = |p: Vec3| sky::tint_at(&g.world, &scene_light, p);
        draw_corpses(&g.world.corpses, seen_from, &tint, &seen);
        let mobs_started = Instant::now();
        g.mobs.draw(seen_from, chosen, Vec3::ZERO, &tint, &seen);
        if let Some(b) = self.bench.as_mut() {
            b.add(bench::S_MOB_DRAW, mobs_started);
        }
        g.falling.draw(&gfx.textures.blocks, tint, &seen);
        g.dropped.draw(&gfx.textures.blocks, seen_from, Some(camera_position), crate::clock::now() as f32, &tint, &seen);
        let target = (gfx.scene_target.pass(), gfx.scene_target.size());
        sky::draw_clouds(&mut gfx.cloud_mesh, target, (render_camera.matrix(), rel, camera_position), g.world.time_of_day, hours);
        crate::character::clear_light_tint();
        g.particles.draw();

        if let Some((hit, _)) = f.target {
            let fixed = bench_outline.then_some(bench::OUTLINE_BREAK_PROGRESS);
            draw_target_box(g, hit, camera_position, fixed);
        }

        // Su en son: icinde kalan govde, esya ve bloklari orter; alttan
        // bakinca da gokyuzu ve bulutlar onun arkasinda kalir
        mark("su");
        let kept_water = gfx.selection.as_mut().map(|s| std::mem::take(&mut s.water)).unwrap_or_default();
        let surface = if late.kept { Pieces::Kept(&kept_water) } else { Pieces::Fresh(&late.water) };
        let behind = if surface.is_empty() && late.fading_water.is_empty() { None } else { gfx.scene_target.copy_depth(late.water_area) };
        let water = crate::render::ChunkPass::Water { behind, near: camera.z_near, far: camera.z_far };
        let mut drawn_water = Default::default();
        for (i, (items, layer)) in [(surface, water), (Pieces::Fresh(&late.fading), crate::render::ChunkPass::Fading), (Pieces::Fresh(&late.fading_water), water)].into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            let batch = gfx.chunk_renderer.draw(
                gfx.scene_target.pass(),
                gfx.scene_target.size(),
                render_camera.matrix(),
                rel,
                &gfx.textures.atlas,
                items,
                layer,
                &scene_light,
                &shadow,
                camera_position - rel,
                &mut gfx.probe,
            );
            if i == 0 {
                drawn_water = batch;
            }
        }
        if let Some(s) = gfx.selection.as_mut() {
            s.water = if late.kept { kept_water } else { drawn_water };
        }

        unsafe {
            get_internal_gl().quad_gl.pop_model_matrix();
        }

        mark("el");
        if view.draw_hand && !g.health.dead && pose.ledge.x <= 0.0 {
            draw_hand(g, gfx, f, rel);
        }
        crate::render::set_hdr(false, false);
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
