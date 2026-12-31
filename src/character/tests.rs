use super::*;

fn close(a: f32, b: f32) -> bool {
    wrap_angle(a - b).abs() < 1e-4
}

/// Bakis sabitken govdenin sonunda durdugu yon
fn settle(mut body: f32, look: f32) -> f32 {
    for _ in 0..120 {
        body = follow_body_yaw(body, look, None, 0.016);
    }
    body
}

#[test]
fn breath_is_gentle_and_fades_when_walking() {
    let mut a = Animator::default();
    let (mut low, mut high, mut last) = (0.0f32, 0.0f32, a.breath(0.0));
    for i in 0..=480 {
        a.time = i as f32 / 60.0;
        let b = a.breath(0.0);
        assert!((b - last).abs() < 0.4 || i == 0, "sicrama");
        (low, high, last) = (low.min(b), high.max(b), b);
    }
    assert!(low < -0.95 && high > 0.95 && high <= 1.0);
    let end = |time: f32| {
        let mut a = Animator::default();
        a.time = time;
        a.breath(0.0)
    };
    assert!((end(3600.0) - end(0.0)).abs() < 0.01, "saat basa donunce");
    a.amount = 1.0;
    assert_eq!(a.breath(0.0).abs(), 0.0);
}

/// Yururken basan ayak dunyada kaymaz, hizi ne olursa olsun; durunca ayaklar toplanir
#[test]
fn planted_foot_does_not_slide() {
    let def = player_def();
    let dt = 1.0 / 60.0;
    for (speed, side) in [(1.3f32, 0.0f32), (4.3, 0.0), (5.6, 0.0), (4.3, 0.7), (4.3, PI)] {
        let mut a = Animator::default();
        let yaw = FRAC_PI_2;
        let step = vec3((yaw + side).cos(), 0.0, (yaw + side).sin()) * speed * dt;
        let mut pos = Vec3::ZERO;
        let foot = |a: &Animator, pos: Vec3, i: usize| {
            let pose = Pose { body_yaw: yaw, feet: a.feet(yaw), hips: a.hips(), ..Default::default() };
            let part = def.part(["shin_left", "shin_right"][i]).unwrap();
            let hip = def.parts[def.part(["leg_left", "leg_right"][i]).unwrap()].pivot;
            player_mats(&def, pos, &pose)[part].transform_point3(vec3(hip.x, 0.0, hip.z))
        };
        let (mut planted, mut steps) = (0, 0);
        for n in 0..240 {
            let before = [0, 1].map(|i| (a.feet[i], foot(&a, pos, i)));
            pos += step;
            a.update(pos, true, dt);
            a.step_feet(yaw, true, dt, 0.0, &|_| None);
            if n < 60 {
                continue;
            }
            for (i, (f, at)) in before.into_iter().enumerate() {
                if f.swing.is_none() && a.feet[i].swing.is_none() {
                    planted += 1;
                    let slid = foot(&a, pos, i) - at;
                    assert!(vec2(slid.x, slid.z).length() < 0.012, "hiz {speed} yon {side}: {slid:?}");
                    assert!(at.y < 0.16, "basan ayak havada: {at:?}");
                }
                steps += (f.swing.is_some() && a.feet[i].swing.is_none()) as i32;
            }
        }
        assert!(planted > 90, "hiz {speed}: {planted}");
        // Adim sayisi gercek hizla eslesir
        let want = 3.0 * speed / step_length(speed, running(speed));
        assert!((steps as f32 - want).abs() <= 1.6, "hiz {speed}: {steps} adim, beklenen {want}");
        for _ in 0..90 {
            a.update(pos, true, dt);
            a.step_feet(yaw, true, dt, 0.0, &|_| None);
        }
        for f in a.feet(yaw).unwrap() {
            assert!(f.length() < 0.1, "durunca ayak {f:?}");
        }
    }
}

/// Yarim blokluk basamaklarda (cikarken ve inerken, basamaga capraz da
/// gidilse) iki ayak ayni yolu izler: basan ayak bulundugu yerin yuksekligindedir,
/// biri ustte oteki altta yurumeye devam etmez; ayak basamaga gomulmez, govde ziplamaz
#[test]
fn both_feet_climb_steps_together() {
    let dt = 1.0 / 60.0;
    // Her 3 blokta bir yarim blok; x'te 9'dan sonra geri iner
    let height = |x: f32| ((x / 3.0).floor().clamp(0.0, 6.0) - 3.0).abs() * -0.5 + 1.5;
    for (speed, turn) in [(2.0f32, 0.0f32), (4.3, 0.0), (5.4, 0.0), (5.6, 0.0), (4.3, 0.6)] {
        let mut a = Animator::default();
        a.sprinting = Some(speed > 5.5);
        let dir = vec2(turn.cos(), turn.sin());
        let (mut stair, mut last_top, mut last_base, mut apart) = (0.0f32, 0.0f32, None::<f32>, 0);
        for n in 0..(20.0 / dir.x / speed / dt) as i32 {
            let at = dir * (speed * dt * n as f32);
            // Oyuncu gibi: kutunun on kenari basamaga degince cikar, arkasi ayrilinca iner
            let top = height(at.x - 0.3).max(height(at.x + 0.3));
            stair = (stair + top - last_top) * (-12.0 * dt).exp();
            last_top = top;
            let pos = vec3(at.x, top - stair, at.y);
            a.update(pos, true, dt);
            a.step_feet(turn, true, dt, top, &|p| Some(height(p.x)));
            if n < 40 {
                continue;
            }
            let base = pos.y + a.hips() - a.hips;
            if let Some(last) = last_base.replace(base) {
                assert!((base - last).abs() < 0.075, "hiz {speed}: govde sicradi {last} {base}");
            }
            for f in a.feet {
                // Ayak ortasinin altindaki zemin
                assert!(f.level + f.y > height(f.at.x) - 0.12, "hiz {speed}: ayak basamagin icinde {:?} {}", f.at, f.level + f.y);
            }
            let planted = a.feet.iter().filter(|f| f.swing.is_none()).count();
            apart = if planted == 2 && (a.feet[0].level - a.feet[1].level).abs() > 0.3 { apart + 1 } else { 0 };
            assert!(apart < 9, "hiz {speed}: ayaklar ayri basamakta kaldi");
        }
    }
}

/// Kenarda dururken iki ayak da bloga basar, hicbiri boslukta asili kalmaz
#[test]
fn standing_feet_stay_on_the_block() {
    let dt = 1.0 / 60.0;
    // Blok x < 0'da; ayaklar x'te ayrilir
    for (x, yaw) in [(-0.02f32, FRAC_PI_2), (0.05, -FRAC_PI_2), (-0.1, 0.4), (-0.3, FRAC_PI_2)] {
        let mut a = Animator::default();
        for _ in 0..90 {
            a.update(vec3(x, 0.0, 0.0), true, dt);
            a.step_feet(yaw, true, dt, 0.0, &|p| (p.x < 0.0).then_some(0.0));
        }
        for f in a.feet {
            assert!(f.at.x < -0.06 && f.swing.is_none() && f.y < 0.01, "{x}: {:?}", f.at);
        }
        let apart = a.feet[0].at.distance(a.feet[1].at);
        assert!((apart - 2.0 * animator::FOOT_SIDE).abs() < 0.1, "bacaklar ust uste: {apart}");
        assert!(x > -0.2 || a.lean().length() < 1e-3, "yer varken kaymaz");
    }
}

/// Ziplarken bacaklar gidilen yone acilir ve havada hareket eder; inince adim surer
#[test]
fn jump_moves_limbs_toward_the_jump() {
    let dt = 1.0 / 60.0;
    let yaw = FRAC_PI_2; // ileri = +Z, sol = +X
    for dir in [Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X] {
        let mut a = Animator::default();
        let mut pos = Vec3::ZERO;
        let mut go = |a: &mut Animator, y: f32| {
            pos += dir * 5.0 * dt;
            pos.y = y;
            a.update(pos, y <= 0.0, dt);
            a.step_feet(yaw, y <= 0.0, dt, 0.0, &|_| None);
        };
        for _ in 0..60 {
            go(&mut a, 0.0);
        }
        let mut poses = Vec::new();
        for i in 1..36 {
            let t = i as f32 * dt;
            go(&mut a, (8.4 * t - 14.5 * t * t).max(0.001));
            poses.push(a.feet(yaw).unwrap());
        }
        let (jump, _) = a.jump(yaw);
        assert!(vec3(jump.x, 0.0, jump.z).dot(dir) > 0.8 && jump.y < -0.5, "{jump:?}");
        // Bir ayak yon tarafinda, oteki geride
        let mid = poses[14].map(|f| f.dot(dir));
        assert!(mid[0].max(mid[1]) > 0.2 && mid[0].min(mid[1]) < -0.15, "{dir}: {mid:?}");
        let moved = (0..2).map(|i| (poses[4][i] - poses[30][i]).length()).fold(0.0, f32::max);
        assert!(moved > 0.1, "ayaklar havada sabit: {moved}");
        for _ in 0..30 {
            go(&mut a, 0.0);
        }
        assert!(a.walking && a.feet.iter().any(|f| f.swing.is_some() || f.y < 0.02));
    }
}

/// Ust uste ziplayinca onden giden (ve once basan) bacak her seferinde degisir
#[test]
fn jumps_alternate_legs() {
    let dt = 1.0 / 60.0;
    for speed in [0.0, 4.3, 5.6] {
        let mut a = Animator::default();
        let mut pos = Vec3::ZERO;
        let mut front = Vec::new();
        for _ in 0..4 {
            for i in 0..46 {
                let t = i as f32 * dt;
                pos.x += speed * dt;
                pos.y = (8.4 * t - 14.5 * t * t).max(0.0);
                let grounded = i > 0 && pos.y <= 0.0;
                a.update(pos, grounded, dt);
                a.step_feet(0.0, grounded, dt, 0.0, &|_| None);
                if i == 32 {
                    let feet = a.feet(0.0).unwrap();
                    assert!((feet[0].z - feet[1].z).abs() > 0.08, "hiz {speed}: {feet:?}");
                    front.push(feet[0].z > feet[1].z);
                }
            }
        }
        assert!(front.windows(2).all(|w| w[0] != w[1]), "hiz {speed}: {front:?}");
    }
}

/// Kosarken govde ve kafa one egilir, yururken dik kalir
#[test]
fn running_leans_forward() {
    let lean = |speed: f32| {
        let mut a = Animator::default();
        let mut pos = Vec3::ZERO;
        for _ in 0..90 {
            pos.x += speed / 60.0;
            a.update(pos, true, 1.0 / 60.0);
        }
        let pose = Pose { run: a.run, walk_amount: a.amount, ..Default::default() };
        let tilt = |m: Mat4| m.transform_vector3(Vec3::Y).z;
        let body = player_part_pose("body", &pose).unwrap();
        (tilt(body), tilt(body * player_part_pose("head", &pose).unwrap()))
    };
    let (walk, run) = (lean(4.3), lean(5.6));
    assert!(walk.0 < 0.05 && walk.1.abs() < 0.02, "yururken {walk:?}");
    assert!(run.0 > 0.18 && run.0 < 0.32 && run.1 > 0.08, "kosarken {run:?}");
}

/// Yururken adimlar seyrek, iki ayak birden yalnizca bir an havada ve agirlik
/// basan ayaktadir, yurume hizi ayardan artirilsa da; bas yururken de kosarken de yumusakca oynar, durunca durur
#[test]
fn walking_shifts_weight_onto_the_planted_foot() {
    let dt = 1.0 / 60.0;
    // Yurume hizi 1 ve 1.25 iken
    for walk in [4.32f32, 5.4] {
        let mut a = Animator::default();
        let mut pos = Vec3::ZERO;
        let mut last = Vec2::ZERO;
        let (mut floating, mut steps, mut was_up) = (0, 0, false);
        let mut range = [(Vec2::ZERO, Vec2::ZERO); 5];
        for n in 0..900 {
            let part = n / 180;
            let speed = [0.0, walk, 5.61, walk, 0.0][part];
            pos.x += speed * dt;
            a.sprinting = Some(part == 2);
            a.turn_head(0.0, 0.0, dt);
            a.update(pos, true, dt);
            a.step_feet(0.0, true, dt, 0.0, &|_| None);
            let (eye, roll, nod) = a.head_step();
            assert!((eye - last).length() < 0.012 && roll.abs() < 0.005 && nod.abs() < 0.003, "{n}: {eye} {last}");
            last = eye;
            if n % 180 < 90 {
                continue;
            }
            range[part] = (range[part].0.min(eye), range[part].1.max(eye));
            if part == 1 || part == 3 {
                assert!(a.tread() > 0.95, "{n}: yuruyus kosu sayildi");
                let up = a.feet.map(|f| f.swing.is_some());
                floating += (up[0] && up[1]) as i32;
                steps += (was_up && !up[0]) as i32;
                was_up = up[0];
                let side = weight(a.phase).0;
                if up[0] != up[1] {
                    assert!(if up[1] { side > 0.0 } else { side < 0.0 }, "{n}: {side} {up:?}");
                }
            }
        }
        // 3 saniyede sol ayak: saniyede en cok 4 adim (iki ayakla)
        assert!((4..=6).contains(&steps) && floating < 180 * 3 / 10, "{walk}: {steps} {floating}");
        for (part, (low, high)) in range.into_iter().enumerate() {
            let moved = high - low;
            if (1..4).contains(&part) {
                assert!(moved.x > 0.03 && moved.y > 0.025, "{part}: {moved}");
            } else {
                assert!(moved.length() < 0.002, "{part}: {moved}");
            }
        }
    }
}

/// Bas cevrilince goz ve el savrulur, durunca bir kez karsiya salinip durur;
/// kare hizindan bagimsiz
#[test]
fn turning_the_head_sways_then_settles() {
    for fps in [30.0f32, 60.0, 240.0] {
        let dt = 1.0 / fps;
        let mut a = Animator::default();
        let (mut yaw, mut most, mut back) = (0.0f32, 0.0f32, 0.0f32);
        for n in 0..(fps * 2.0) as usize {
            let turning = n as f32 * dt < 0.5;
            yaw += if turning { 4.0 * dt } else { 0.0 };
            a.turn_head(yaw, 0.0, dt);
            most = most.max(a.turn.x);
            back = back.min(a.turn.x);
        }
        assert!(most > 0.75 && most < 1.2 && back < -0.05 && back > -0.4, "{fps}: {most} {back}");
        assert!(a.turn.length() < 0.01, "{fps}: {}", a.turn);
    }
}

/// Yere yatarken hicbir parca bir anda sicramaz, govde yere girmez
#[test]
fn lying_down_is_smooth() {
    let def = player_def();
    let mut a = Animator::default();
    a.update(Vec3::ZERO, true, 0.016);
    a.step_feet(0.0, true, 0.016, 0.0, &|_| None);
    let mats = |c: f32| player_mats(&def, Vec3::ZERO, &Pose { crawl: c, feet: a.feet(0.0), ..Default::default() });
    let at = |m: &[Mat4]| -> Vec<Vec3> { m.iter().zip(&def.parts).map(|(m, p)| m.transform_point3(p.pivot)).collect() };
    let mut last = at(&mats(0.0));
    for i in 1..=60 {
        let now = at(&mats(i as f32 / 60.0));
        for ((p, q), part) in now.iter().zip(&last).zip(&def.parts) {
            assert!((*p - *q).length() < 0.10, "{} {i}: {}", part.name, (*p - *q).length());
            assert!(part.name.is_empty() || p.y > -0.05, "{} {i} yerde: {}", part.name, p.y);
        }
        last = now;
    }
}

#[test]
fn blinks_briefly_every_few_seconds() {
    let shut: Vec<bool> = (0..6000).map(|i| blinking(i as f32 * 0.01)).collect();
    let blinks = shut.windows(2).filter(|w| !w[0] && w[1]).count();
    assert!((13..30).contains(&blinks), "{blinks}");
    assert!(shut.iter().filter(|s| **s).count() < 400 && !blinking(0.0));
}

#[test]
fn body_stays_within_limit() {
    let body = 0.3;
    assert!(close(follow_body_yaw(body, body + 0.5, None, 0.016), body));
    assert!(close(follow_body_yaw(body, body - 0.7, None, 0.016), body));
}

#[test]
fn body_dragged_to_limit() {
    assert!(close(settle(0.0, 1.5), 1.5 - HEAD_TURN_LIMIT));
    assert!(close(settle(0.0, -1.5), -1.5 + HEAD_TURN_LIMIT));
    // Aninda degil, yumusakca doner
    let b = follow_body_yaw(0.0, 1.3, None, 0.016);
    assert!(b > 0.0 && b < 0.2, "{b}");
}

#[test]
fn wraps_around_pi() {
    // Govde +170 derece, bakis -170 derece: fark sadece 20 derece
    let body = 170f32.to_radians();
    let look = -170f32.to_radians();
    assert!(close(follow_body_yaw(body, look, None, 0.016), body));
    // Govde +170, bakis -100: fark 90 derece, govde -145'e cekilir
    let look = -100f32.to_radians();
    let b = settle(body, look);
    assert!(close(b, (-145f32).to_radians()));
    assert!(b.abs() <= PI);
}

#[test]
fn moving_converges_to_look() {
    let mut body = 0.0;
    let look = 0.6;
    let mut last = wrap_angle(look - body).abs();
    for _ in 0..120 {
        body = follow_body_yaw(body, look, Some(look), 1.0 / 60.0);
        let d = wrap_angle(look - body).abs();
        assert!(d <= last + 1e-6);
        last = d;
    }
    assert!(last < 0.01);
}

/// Modelin kafasinin (yuzunun) dunyada baktigi yon (draw_character zinciri)
fn head_front(pose: &Pose) -> Vec3 {
    let lean = if pose.crouch { 0.45 } else { 0.0 };
    let m = body_rotation(pose.body_yaw) * torso_lean(lean) * head_rotation(pose, lean);
    m.transform_vector3(Vec3::Z)
}

fn front_for(yaw: f32, pitch: f32) -> Vec3 {
    let mut player = crate::player::Player::new();
    player.yaw = yaw;
    player.pitch = pitch;
    player.front()
}

#[test]
fn remote_head_follows_network_look_while_standing() {
    let pos = vec3(5.0, 20.0, 5.0);
    let mut avatar = RemoteAvatar::new(pos);
    avatar.update(pos, Some((0.0, 0.0)), 1.0 / 60.0, &|_| None);
    // Yerinde durup arkasina (ve asagi) bakiyor: kafa tam o yone donmeli
    for &(yaw, pitch) in &[(2.5f32, -0.6f32), (-2.0, 0.9), (8.0, 0.3)] {
        for _ in 0..90 {
            avatar.update(pos, Some((yaw, pitch)), 1.0 / 60.0, &|_| None);
        }
        let pose = avatar.pose();
        let face = head_front(&pose);
        let want = front_for(yaw, pitch);
        assert!((face - want).length() < 1e-3, "yaw={yaw}: {face:?} != {want:?}");
        // Govde kafadan en fazla 45 derece sapar
        assert!(wrap_angle(yaw - pose.body_yaw).abs() <= HEAD_TURN_LIMIT + 1e-3);
    }
}

#[test]
fn remote_walking_backward_does_not_flip_body() {
    let look = 0.4f32;
    let back = vec3(-look.cos(), 0.0, -look.sin()); // bakisin tersi
    let mut pos = vec3(0.0, 20.0, 0.0);
    let mut avatar = RemoteAvatar::new(pos);
    for _ in 0..180 {
        pos += back * (4.0 / 60.0);
        avatar.update(pos, Some((look, 0.0)), 1.0 / 60.0, &|_| None);
        let body = avatar.pose().body_yaw;
        assert!(wrap_angle(look - body).abs() <= HEAD_TURN_LIMIT + 1e-3, "govde dondu: {body}");
    }
    // Yururken govde bakisa hizalanir (Minecraft gibi), harekete degil
    let pose = avatar.pose();
    assert!(wrap_angle(look - pose.body_yaw).abs() < 0.05);
    assert!((head_front(&pose) - front_for(look, 0.0)).length() < 1e-3);
}

#[test]
fn remote_state_crouch_held_and_swing_once_per_seq() {
    use crate::protocol::PlayerStateData;
    let dt = 1.0 / 60.0;
    let mut avatar = RemoteAvatar::new(Vec3::ZERO);
    let s = PlayerStateData { p: [10.0, 20.0, 5.0], swing_seq: 200, crouch: true, held: 3, ..Default::default() };
    avatar.apply_state(&s);
    avatar.tick(dt, &|_| None);
    // Ilk durum: model hemen orada, vurus yok (eski sayac degeri vurus degil)
    assert_eq!(avatar.pos, vec3(10.0, 20.0, 5.0));
    assert_eq!(avatar.pose().swing, 0.0);
    assert!(avatar.pose().crouch);
    assert_eq!(avatar.held(), Some(3));
    // Ayni sayac tekrar gelince vurus baslamaz
    avatar.apply_state(&s);
    avatar.tick(dt, &|_| None);
    assert_eq!(avatar.pose().swing, 0.0);
    // Sayac degisince (sarmali: 255 -> 0 da) tek vurus
    let s2 = PlayerStateData { swing_seq: 201, crouch: false, held: 0, ..s };
    avatar.apply_state(&s2);
    avatar.tick(dt, &|_| None);
    assert!(avatar.pose().swing > 0.0);
    assert!(!avatar.pose().crouch);
    assert_eq!(avatar.held(), None);
    for _ in 0..30 {
        avatar.apply_state(&s2);
        avatar.tick(dt, &|_| None);
    }
    assert_eq!(avatar.pose().swing, 0.0, "vurus bitti, yenisi baslamadi");
    let mut wrap = RemoteAvatar::new(Vec3::ZERO);
    wrap.apply_state(&PlayerStateData { swing_seq: 255, ..s });
    wrap.apply_state(&PlayerStateData { swing_seq: 0, ..s });
    wrap.tick(dt, &|_| None);
    assert!(wrap.pose().swing > 0.0);
}

#[test]
fn local_swing_reports_only_new_swings() {
    let mut a = Animator::default();
    assert!(a.swing(None));
    assert!(!a.swing(None), "calisan vurus yeniden sayilmaz");
    for _ in 0..30 {
        a.update(Vec3::ZERO, true, 1.0 / 60.0);
    }
    assert!(a.swing(None));
}

#[test]
fn remote_without_look_faces_movement() {
    let mut pos = vec3(0.0, 20.0, 0.0);
    let mut avatar = RemoteAvatar::new(pos);
    for _ in 0..120 {
        pos.z += 4.0 / 60.0;
        avatar.update(pos, None, 1.0 / 60.0, &|_| None);
    }
    assert!(wrap_angle(FRAC_PI_2 - avatar.pose().body_yaw).abs() < 0.05);
}

fn player_def() -> ModelDef {
    models::parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/player.bbmodel")).unwrap(), "player").unwrap()
}

#[test]
fn head_looks_ahead_in_every_pose() {
    let def = player_def();
    for (crouch, air, swing) in [(false, 0.0, 0.4), (true, 0.0, 0.0), (false, 1.0, 0.7)] {
        let pose = Pose { body_yaw: 0.7, head_yaw: 0.3, head_pitch: -0.4, walk_phase: 1.1, walk_amount: 0.9, swing, crouch, air, ..Default::default() };
        let mats = player_mats(&def, vec3(3.0, 20.0, -7.0), &pose);
        let face = mats[def.part("head").unwrap()].transform_vector3(Vec3::Z);
        let want = (body_rotation(0.7) * head_rotation(&pose, 0.0)).transform_vector3(Vec3::Z);
        assert!((face - want).length() < 1e-4, "{face:?} != {want:?}");
    }
}

/// Modelde eklemler var ve dogru yone bukuluyor
#[test]
fn knees_bend_back_and_elbows_forward() {
    let def = player_def();
    // body_yaw = PI/2: model +Z'si dunya +Z'si
    let at = |pose: &Pose, part: &str, p: Vec3| {
        let i = def.part(part).unwrap_or_else(|| panic!("{part} yok"));
        player_mats(&def, Vec3::ZERO, pose)[i].transform_point3(p - vec3(def.anchor().w_axis.x, 0.0, def.anchor().w_axis.z))
    };
    let stand = Pose { body_yaw: FRAC_PI_2, ..Default::default() };
    // Adim ortasi: sol bacak one gidiyor, ayagi yerden kalkar ve geride kalir
    let step = Pose { walk_amount: 1.0, ..stand };
    let foot = vec3(0.14, 0.0, 0.0);
    let (a, b) = (at(&stand, "shin_left", foot), at(&step, "shin_left", foot));
    assert!(b.y > a.y + 0.05 && b.z < a.z - 0.1, "{a:?} -> {b:?}");
    assert!((at(&step, "shin_right", vec3(-0.14, 0.0, 0.0)).y).abs() < 0.03, "sag ayak yerde");
    // Comelince ayaklar yerde kalir
    let low = at(&Pose { crouch: true, ..stand }, "shin_left", vec3(0.14, 0.0, 0.12));
    assert!(low.y.abs() < 0.08, "{low:?}");
    let hand = |held| player_mats(&def, Vec3::ZERO, &Pose { held, ..stand })[def.part("hand_right").unwrap()];
    let grip = def.parts[def.part("hand_right").unwrap()].pivot;
    assert!(hand(Some(crate::blocks::STONE_AXE)).transform_point3(grip).z > hand(None).transform_point3(grip).z + 0.1);
}

/// Aletin sapi one-yukari bakar, mesale dik durur; vurusta alet kalkip iner
#[test]
fn held_items_point_the_right_way() {
    let def = player_def();
    let hand = |id: u8, swing: f32| {
        let pose = Pose { body_yaw: FRAC_PI_2, held: Some(id), swing, ..Default::default() };
        let mats = player_mats(&def, Vec3::ZERO, &pose);
        hand_matrix(&def, &mats)
    };
    let tool = hand(crate::blocks::IRON_PICKAXE, 0.0).transform_vector3(Vec3::Z);
    assert!(tool.z > 0.6 && tool.y > 0.3, "{tool:?}");
    let torch = hand(crate::blocks::TORCH, 0.0).transform_vector3(Vec3::Z);
    assert!(torch.y > 0.95, "{torch:?}");
    let up = hand(crate::blocks::IRON_PICKAXE, 0.3).w_axis.y;
    let down = hand(crate::blocks::IRON_PICKAXE, 0.7).w_axis.y;
    assert!(up > hand(crate::blocks::IRON_PICKAXE, 0.0).w_axis.y + 0.4 && down < up - 0.2, "{up} {down}");
    for id in (0..=255u8).filter(|&id| is_tool_or_item(id)) {
        assert!(crate::item_models::find(id).is_some(), "{id}");
    }
}

#[test]
fn head_faces_player_front() {
    // draw_character'daki gercek zincir: govde donusu * egilme * kafa donusu.
    // Kafanin yerel +Z'si (yuzu) oyuncunun bakis yonune (Player::front) denk olmali.
    let mut player = crate::player::Player::new();
    let offsets = [0.0f32, 30f32.to_radians(), -30f32.to_radians(), 45f32.to_radians()];
    let yaws = [0.0f32, 1.0, -2.0, 3.1, -3.1];
    let pitches = [0.0f32, 0.6, -0.9, 1.2];
    for &off in &offsets {
        for &yaw in &yaws {
            for &pitch in &pitches {
                for crouch in [false, true] {
                    let lean = if crouch { 0.45 } else { 0.0 };
                    let body = wrap_angle(yaw - off);
                    let pose = Pose {
                        body_yaw: body,
                        head_yaw: head_yaw_for(body, yaw),
                        head_pitch: pitch,
                        crouch,
                        ..Default::default()
                    };
                    let m = body_rotation(pose.body_yaw) * torso_lean(lean) * head_rotation(&pose, lean);
                    let face = m.transform_vector3(Vec3::Z);
                    player.yaw = yaw;
                    player.pitch = pitch;
                    let front = player.front();
                    assert!(
                        (face - front).length() < 1e-4,
                        "off={off} yaw={yaw} pitch={pitch} crouch={crouch}: {face:?} != {front:?}"
                    );
                    // Kafa yana yatmasin: yerel +X yatay kalir
                    assert!(m.transform_vector3(Vec3::X).y.abs() < 1e-4);
                }
            }
        }
    }
}

/// Baltayla vururken iki el de sapta kalir, balta sagdan sola yatay gelir ve
/// her vurusta bir kez degdigi bildirilir
#[test]
fn axe_is_swung_sideways_with_both_hands() {
    let def = player_def();
    let hand = |s: f32| {
        let pose = Pose { body_yaw: FRAC_PI_2, held: Some(crate::blocks::IRON_AXE), swing: s, axe: 1.0, ..Default::default() };
        let mats = player_mats(&def, Vec3::ZERO, &pose);
        let right = def.parts[def.part("hand_right").unwrap()].pivot;
        let palm = |arm: &str, p: Vec3| mats[def.part(arm).unwrap()].transform_point3(p);
        (hand_matrix(&def, &mats), palm("forearm_right", right), palm("forearm_left", vec3(-right.x, right.y, right.z)))
    };
    for i in 0..=20 {
        let (axe, right, left) = hand(i as f32 / 20.0);
        for palm in [right, left] {
            let p = axe.inverse().transform_point3(palm);
            assert!(p.z.abs() < 0.2 && vec2(p.x, p.y).length() < 0.08, "{i}: {p:?}");
        }
    }
    // body_yaw = PI/2: ileri +Z, sol +X
    let (back, hit) = (hand(0.32).0.transform_vector3(Vec3::Z), hand(0.5).0.transform_vector3(Vec3::Z));
    assert!(back.x < -0.5 && back.z < 0.0 && hit.z > 0.9 && hit.y.abs() < 0.2, "{back:?} {hit:?}");
    assert!(hand(0.5).0.transform_vector3(-Vec3::Y).x > 0.9, "agiz sola bakar");

    let mut a = Animator::default();
    assert!(a.swing(Some(crate::blocks::STONE_AXE)));
    let hits = (0..60).filter(|_| {
        a.update(Vec3::ZERO, true, 1.0 / 60.0);
        a.struck
    });
    assert_eq!(hits.count(), 1);
    assert!(a.axe < 0.05, "vurus bitince tek ele doner");
}
