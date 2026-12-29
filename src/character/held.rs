//! Eldeki esya ve birinci sahista gorunen el.
use super::*;

/// Alet pikselinin ve kucuk esya (kulce, et) pikselinin boyu (blok)
pub(super) const TOOL_PIXEL: f32 = 0.052;
pub(super) const ITEM_PIXEL: f32 = 0.036;

/// Eldeki esyayi cizer. `hand`: avucun ortasi (hand_right); kol asagi
/// sarkarken +Z ileri, -Y parmak ucu. Sap +Z boyunca avuctan gecer, aletin
/// agzi -Y'ye bakar: kol kalkip inince agiz one vurur.
pub fn draw_held_item(hand: Mat4, id: u8, textures: &HashMap<(u8, u8), Texture2D>) {
    let place = match grip_of(id) {
        // Yumrugun onunde, kosesi ileri
        Grip::Block => Mat4::from_translation(vec3(0.0, -0.30, 0.06)) * Mat4::from_rotation_z(PI / 4.0) * Mat4::from_scale(Vec3::splat(0.375)),
        Grip::Food | Grip::Small => Mat4::from_translation(vec3(0.0, -0.07, 0.02)),
        Grip::Tool | Grip::Torch => Mat4::IDENTITY,
    };
    draw_item(hand * place, id, textures);
}

/// Esya kendi ekseninde: sap / dik yon +Z, agiz -Y, tutulan yer ortada;
/// blok 1 birimlik kup
pub(super) fn draw_item(m: Mat4, id: u8, textures: &HashMap<(u8, u8), Texture2D>) {
    let mut batch = CubeBatch::new();
    if grip_of(id) == Grip::Block {
        // Blogun ustu +Z'ye gelsin
        let m = m * Mat4::from_rotation_x(FRAC_PI_2);
        match block_cube_textures(textures, id) {
            Some(t) => {
                for (f, (corners, uv)) in block_cube_corners(Vec3::ZERO, Vec3::ONE).into_iter().enumerate() {
                    batch.quad(Some(t[f]), &m, corners, uv, shaded(&m, corners, WHITE));
                }
            }
            None => shaded_box(&mut batch, &m, Vec3::ZERO, Vec3::ONE, face_color(id, 1, 1.0, 1.0)),
        }
        return;
    }
    if id == crate::blocks::TORCH {
        for i in 0..6 {
            let k = if i % 2 == 0 { 1.0 } else { 0.86 };
            let wood = Color::new(0.52 * k, 0.36 * k, 0.18 * k, 1.0);
            shaded_box(&mut batch, &m, vec3(0.0, 0.0, -0.15 + 0.1 * i as f32), vec3(0.105, 0.105, 0.1), wood);
        }
        batch.flush();
        let tip = m * Mat4::from_translation(vec3(0.0, 0.0, 0.45)) * Mat4::from_rotation_x(FRAC_PI_2);
        let tint = LIGHT_TINT.with(|t| t.replace([1.0, 1.0, 1.0]));
        crate::render::add_flame(&mut batch, &tip, Vec3::ZERO, 0.15, 1.0);
        LIGHT_TINT.with(|t| t.set(tint));
        crate::render::flush_flames(&mut batch);
        return;
    }
    add_shape(&mut batch, &m, id);
}

/// 16x16 seklin her pikselini kalin bir kup olarak ekler; komsu pikselle
/// bitisen yuzler cizilmez
pub(super) fn add_shape(batch: &mut CubeBatch, m: &Mat4, id: u8) {
    let shape = held_shape(id);
    let at = |x: i32, y: i32| -> u8 {
        if (0..16).contains(&x) && (0..16).contains(&y) {
            shape[15 - y as usize].as_bytes()[x as usize]
        } else {
            b'.'
        }
    };
    // Aletlerin capraz sapi +Z'ye gelir; digerleri dik durur. Resmin sagi -Y.
    let tool = grip_of(id) == Grip::Tool;
    let (turn, px, grip) = if tool { (-PI / 4.0, TOOL_PIXEL, vec2(4.0, 4.0)) } else { (0.0, ITEM_PIXEL, vec2(8.0, 5.0)) };
    let m = *m
        * Mat4::from_rotation_x(turn)
        * Mat4::from_cols(-Vec4::Y * px, Vec4::Z * px, -Vec4::X * px, Vec4::W)
        * Mat4::from_translation(vec3(-grip.x, -grip.y, 0.0));
    for y in 0..16 {
        for x in 0..16 {
            let key = at(x, y);
            if key == b'.' {
                continue;
            }
            let color = shape_color(id, key);
            // block_cube_corners sirasi: +X, -X, ust, alt, on, arka
            let hidden = [at(x + 1, y), at(x - 1, y), at(x, y + 1), at(x, y - 1), b'.', b'.'].map(|k| k != b'.');
            let depth = if tool { 1.0 } else { 1.4 };
            for (f, (corners, uv)) in block_cube_corners(vec3(x as f32, y as f32, 0.0), vec3(1.0, 1.0, depth)).into_iter().enumerate() {
                if !hidden[f] {
                    batch.quad(None, &m, corners, uv, shaded(&m, corners, color));
                }
            }
        }
    }
}

/// Yuzun yonune gore golgeli renk (modellerin golgesiyle ayni)
pub(super) fn shaded(m: &Mat4, c: [Vec3; 4], color: Color) -> Color {
    let p = c.map(|c| m.transform_point3(c));
    // block_cube_corners koseleri disaridan bakana gore hep ayni sirada
    let k = models::face_shade((p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(), 1.0);
    Color::new(color.r * k, color.g * k, color.b * k, color.a)
}

pub(super) fn shaded_box(batch: &mut CubeBatch, m: &Mat4, center: Vec3, size: Vec3, color: Color) {
    for (corners, uv) in block_cube_corners(center, size) {
        batch.quad(None, m, corners, uv, shaded(m, corners, color));
    }
}

/// Esyanin piksel sekli
pub(super) fn held_shape(id: u8) -> &'static crate::held_shapes::Shape {
    use crate::blocks::{COAL, COOKED_BEEF, COOKED_MUTTON, RAW_BEEF, RAW_MUTTON, SEEDS, STICK, WHEAT};
    use crate::held_shapes as shapes;
    use crate::survival::{tool_info, ToolKind};
    match (tool_info(id), id) {
        (Some((ToolKind::Pickaxe, _)), _) => &shapes::PICKAXE,
        (Some((ToolKind::Axe, _)), _) => &shapes::AXE,
        (Some((ToolKind::Shovel, _)), _) => &shapes::SHOVEL,
        (Some((ToolKind::Hoe, _)), _) => &shapes::HOE,
        (_, STICK) => &shapes::STICK,
        (_, SEEDS) => &shapes::SEEDS,
        (_, WHEAT) => &shapes::WHEAT,
        (_, RAW_BEEF | COOKED_BEEF | RAW_MUTTON | COOKED_MUTTON) => &shapes::MEAT,
        (_, COAL) => &shapes::LUMP,
        _ => &shapes::INGOT,
    }
}

/// Sekildeki harfin rengi (bkz. held_shapes)
pub(super) fn shape_color(id: u8, key: u8) -> Color {
    let tone = |c: Color, k: f32| Color::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), 1.0);
    let wood = Color::new(0.58, 0.40, 0.20, 1.0);
    let meat = grip_of(id) == Grip::Food;
    let (body, dark) = if crate::survival::tool_info(id).is_some() {
        crate::ui::tool_head_colors(id)
    } else if meat {
        let c = crate::ui::meat_colors(id).0;
        (c, tone(c, 0.72))
    } else {
        let c = face_color(id, 1, 1.0, 1.0);
        (c, tone(c, 0.68))
    };
    match key {
        b'h' => wood,
        b'g' => tone(wood, 0.78),
        b'H' => tone(wood, 0.58),
        b'a' => tone(body, 1.18),
        b'c' => dark,
        b'f' => crate::ui::meat_colors(id).1,
        b'w' => Color::new(0.93, 0.89, 0.80, 1.0),
        _ => body,
    }
}

/// Eli dunyanin onune cizen kamera: derinlik degerleri en yakin dilime sikistirilir,
/// boylece el duvara yaklasinca blogun icine girmez.
pub(super) struct HandCamera {
    matrix: Mat4,
}

impl Camera for HandCamera {
    fn matrix(&self) -> Mat4 {
        self.matrix
    }
    fn depth_enabled(&self) -> bool {
        true
    }
    fn render_pass(&self) -> Option<macroquad::texture::RenderPass> {
        None
    }
    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

/// Birinci sahiste esyanin yeri ve vurusu (Minecraft'taki gibi: kol gorunmez,
/// esya sag altta buyuk durur). Eksen: x sag, y yukari, -z ileri. `s`: vurus
/// ilerlemesi (0..1).
pub(super) fn held_in_view(id: u8, s: f32) -> Mat4 {
    let grip = grip_of(id);
    let (hit, root) = ((s * PI).sin(), (s.sqrt() * PI).sin());
    if grip == Grip::Food {
        // Yerken agza goturulur
        let at = vec3(0.50, -0.42, -1.15).lerp(vec3(0.02, -0.24, -0.85), root);
        return Mat4::from_translation(at) * upright(0.95 - 0.6 * root, 0.1) * Mat4::from_scale(Vec3::splat(0.78));
    }
    let deg = |d: f32| d.to_radians();
    let swing = Mat4::from_translation(vec3(-0.4 * root, 0.2 * (s.sqrt() * TAU).sin(), -0.25 * hit))
        * Mat4::from_translation(vec3(0.56, -0.52, -1.22))
        * Mat4::from_rotation_y(deg(45.0 - 20.0 * (s * s * PI).sin()))
        * Mat4::from_rotation_z(deg(-20.0) * root)
        * Mat4::from_rotation_x(deg(-80.0) * root)
        * Mat4::from_rotation_y(deg(-45.0));
    swing
        * match grip {
            Grip::Tool => Mat4::from_translation(vec3(0.04, -0.10, 0.0)) * upright(0.55, 0.30) * Mat4::from_scale(Vec3::splat(0.84)),
            Grip::Torch => Mat4::from_translation(vec3(-0.06, 0.02, 0.0)) * upright(0.4, 0.12) * Mat4::from_scale(Vec3::splat(0.68)),
            Grip::Block => Mat4::from_rotation_y(PI / 4.0) * Mat4::from_rotation_x(-FRAC_PI_2) * Mat4::from_scale(Vec3::splat(0.40)),
            Grip::Food | Grip::Small => Mat4::from_translation(vec3(-0.05, 0.10, 0.0)) * upright(0.95, 0.1) * Mat4::from_scale(Vec3::splat(0.78)),
        }
}

/// Esya ekseninden (sap +Z, agiz -Y) goruse: sap yukari, agiz ileri; `yaw`
/// kadar donuk (yassi yuzu gorunsun), `lean` kadar one yatik
pub(super) fn upright(yaw: f32, lean: f32) -> Mat4 {
    Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(-lean) * Mat4::from_rotation_y(PI) * Mat4::from_rotation_x(-FRAC_PI_2)
}

/// Birinci sahis el / eldeki esya. Sahnenin kendi kamerasi (`view_proj`) ile
/// ayni gorunur; `rebind` kameradan sonra sahne hedefini tekrar baglar.
pub fn draw_first_person_hand(
    view_proj: Mat4,
    eye: Vec3,
    front: Vec3,
    anim: &Animator,
    look: &Look,
    held: Option<u8>,
    textures: &HashMap<(u8, u8), Texture2D>,
    brightness: f32,
    rebind: impl Fn(),
) {
    // Derinligi [-1, -0.9] araligina sikistir (z' = 0.05 z - 0.95 w)
    let squash = Mat4::from_cols(
        vec4(1.0, 0.0, 0.0, 0.0),
        vec4(0.0, 1.0, 0.0, 0.0),
        vec4(0.0, 0.0, 0.05, 0.0),
        vec4(0.0, 0.0, -0.95, 1.0),
    );
    set_camera(&HandCamera {
        matrix: squash * view_proj,
    });
    rebind();

    // Kamera cercevesi: x = ekranin sagi, y = yukari, z = bakis yonu
    let right = front.cross(Vec3::Y).normalize_or_zero();
    let up = right.cross(front).normalize_or_zero();
    let frame = Mat4::from_cols(
        right.extend(0.0),
        up.extend(0.0),
        front.extend(0.0),
        eye.extend(1.0),
    );

    // Kosarken sallanma: yanlara yay, asagi yukari zipla. Yururken el govdenin
    // agirligini biraz gecikmeyle izler: basan ayagin yanina kayar, basista coker. Bas donerken el geride kalir
    let a = anim.amount.min(1.2) * (1.0 - anim.tread());
    let (side, high) = animator::weight(anim.phase - 0.45);
    let bob_x = anim.phase.sin() * 0.035 * a - side * 0.014 * anim.tread() - anim.turn.x * 0.022;
    let bob_y = -anim.phase.cos().powi(2) * 0.03 * a + 0.012 * a + high * 0.009 * anim.tread() - anim.turn.y * 0.016;
    // Dururken hafif nefes alma: kol goguse gore biraz gec kalir
    let breath = anim.breath(0.25);
    let breathe = breath * 0.011;
    let s = anim.swing_progress();
    let hit = (s * PI).sin();
    let hit2 = (s.sqrt() * PI).sin();

    if let Some(id) = held {
        let view = Mat4::from_cols(right.extend(0.0), up.extend(0.0), (-front).extend(0.0), eye.extend(1.0));
        let bob = Mat4::from_translation(vec3(bob_x, bob_y + breathe, 0.0)) * Mat4::from_rotation_x(breath * 0.008);
        if anim.axe <= 0.0 || !crate::survival::is_axe(held) {
            draw_item(view * bob * held_in_view(id, s), id, textures);
            return;
        }
        // Balta iki elle: kollar da gorunur
        let axe = axe::in_view(held_in_view(id, 0.0), s, anim.axe);
        draw_item(view * bob * axe, id, textures);
        let reg = models::registry();
        let Some((pi, def)) = models::index_in(&reg, models::PLAYER_NAME).and_then(|pi| Some((pi, reg.get(pi as usize)?))) else {
            return;
        };
        let texture = player_texture(def, look, false);
        let mut batch = CubeBatch::new();
        for (name, place) in axe::arms_in_view(def, axe, anim.axe).into_iter().flatten() {
            if let Some(i) = def.part(name) {
                models::add_parts(&mut batch, pi, &models::subtree(def, i, view * bob * place), 0.0, brightness, texture.as_ref());
            }
        }
        batch.flush();
        return;
    }

    // Omuz ekranin sag altinin disinda; kol yukari-ileri uzanir, el sag altta gorunur.
    // Vurusta kol ileri-asagi ve biraz ice dogru savrulur.
    let tx = 0.27 + bob_x - hit2 * 0.12;
    let ty = -0.29 + bob_y + breathe + hit * 0.05;
    let tz = 0.32 + hit * 0.08;
    let arm = frame
        * Mat4::from_translation(vec3(tx, ty, tz))
        * Mat4::from_scale(Vec3::splat(0.58))
        * Mat4::from_rotation_y(-0.12 - hit * 0.45)
        * Mat4::from_rotation_x(-1.85 - hit * 0.30 + breath * 0.02)
        * Mat4::from_rotation_z(0.10 + hit * 0.2);

    // Sag kol (ve alt gruplari) oyuncu modelinden: omuz = `arm` orijini
    let reg = models::registry();
    let pi = models::index_in(&reg, models::PLAYER_NAME);
    if let Some((pi, def, i)) = pi.and_then(|pi| reg.get(pi as usize).and_then(|d| Some((pi, d, d.part("arm_right")?)))) {
        let place = arm * Mat4::from_translation(-def.parts[i].pivot);
        let mats = models::subtree(def, i, place);
        let texture = player_texture(def, look, false);
        let mut batch = CubeBatch::new();
        models::add_parts(&mut batch, pi, &mats, 0.0, brightness, texture.as_ref());
        batch.flush();
    }
}
