//! Kamera: birinci / ucuncu sahis gorunumu, aralarindaki gecis ve uyanma sahnesi.
use super::*;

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
