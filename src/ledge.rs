//! Kenara tutunup cikma: havadayken ziplama tusuna yeniden basilinca, oyuncunun
//! onunde ellerinin yetistigi bir kenar varsa tutunup asili kalir. Bir basis
//! daha yukari ceker, sag / sol tusu kenar boyunca kaydirir, Ctrl ya da egilme tusu birakir. Kenar yoksa hicbir sey
//! olmaz (havada ikinci ziplama degildir). Yalnizca ziplayisin basladigi yerin
//! uc blok ustune kadar olan kenarlar tutulur. Blogun kosesinde egilirken
//! ziplama tusu asagi sarkitip ayni kenara tutturur. Kayarken kenar bitince
//! kose donulur ya da yandaki / caprazdaki bloga gecilir. Asiliyken baska bir
//! kenara bakip ziplama tusuna basinca oraya atlanir.
use crate::character::wrap_angle;
use crate::player::{HALF_W, TICK};
use crate::world::{collides, solid_top, World};
use macroquad::prelude::*;

/// Tutulan kenar ayaktan en az / en cok bu kadar yukarida
const LOW: f32 = 0.5;
const REACH: f32 = 2.05;
/// Kenar, ayagin son bastigi yerden en cok bu kadar yukarida
const HIGHEST: f32 = 3.05;
/// Normal ziplamayla zaten cikilan yukseklik: yukselirken tutunmaya gerek yok
const JUMPED: f32 = 1.05;
/// Asiliyken ayaklar kenarin bu kadar altinda; daha az yer varsa tutunmaz
const HANG_DEPTH: f32 = 1.72;
const MIN_DEPTH: f32 = 1.2;
/// Bakilan yondeki duvar en cok bu kadar uzakta
const FAR: f32 = 0.9;
/// Ellerin acikligi (ortadan) ve kenardan iceride durdugu yer
pub const HANDS: f32 = 0.24;
const INSIDE: f32 = 0.06;
/// Kenar boyunca kayma hizi (blok/sn)
const SLIDE_SPEED: f32 = 1.3;
/// Tutunduktan sonra asili duruma gecis (sn)
const SETTLE_SECS: f32 = 0.18;
/// Yukaridan sarkma suresi (sn); bu ana kadar kenardan disari cikilir (0..1)
const DROP_SECS: f32 = 0.50;
const OUT: f32 = 0.40;
/// Sarkmak icin ayaklarin ortasi kenardan en cok bu kadar iceride / disarida
const CORNER: f32 = 0.45;
/// Cekilme (dikey) ve ustune gecme (yatay) bu anlarda biter / baslar (0..1)
const HANG: f32 = 0.10;
const UP: f32 = 0.74;

/// Kayarken gecilen kenarin yukseklik farklari ve arada atlanan en uzun yol
const LEVELS: [f32; 5] = [0.0, 0.5, -0.5, 1.0, -1.0];
const HOP: f32 = 1.6;

/// Atlanan kenar en cok bu kadar uzakta (yatay), yukarida ve asagida
const LEAP: f32 = 4.2;
const LEAP_UP: f32 = 1.25;
const LEAP_DOWN: f32 = 3.0;
/// Bakis tutulan duvardan en az ~37 derece ayrilmali (yoksa ustune cikilir) ve
/// hedefe en cok ~25 derece uzak olmali
const LOOK_AWAY: f32 = 0.8;
const AIM: f32 = 0.90;
/// Ustu kapaliyken bakilan yondeki acik yere en cok bu kadar kayip cikilir;
/// bakis kenar boyunca en az bu kadar donuk olmali
const ASIDE: f32 = 1.6;
const LOOK_ASIDE: f32 = 0.2;
/// Asiliyken gozun ayaklara gore yuksekligi
const EYE: f32 = 1.62;

/// Kenardaki hareket; `t` ilerlemesidir, bitince asili kalinir
#[derive(Clone, Copy, PartialEq)]
enum Move {
    /// Tutundu, yerine oturuyor
    Settle,
    /// Yukaridan sarkiyor
    Drop,
    /// Baska bir kenara geciyor
    Cross,
    /// Baktigi kenara havadan atliyor
    Leap,
    /// Yukari cekiliyor
    Climb,
}

/// Tutulan bir kenar
#[derive(Clone, Copy)]
pub struct Ledge {
    from: Vec3,
    /// Asili kaldigi ve ustunde durdugu yer
    hang: Vec3,
    to: Vec3,
    /// Iki elin ortasi: blogun ust kenarinda, duvara dik
    pub grip: Vec3,
    /// `grip`in bir onceki tikteki yeri
    pub before: Vec3,
    /// Duvarin icine dogru birim yon
    into: Vec3,
    /// Baska kenara gecerken ugradigi yer (dis kosenin acigi) ve biraktigi kenar
    via: Vec3,
    left: Vec3,
    act: Move,
    /// Cikmadan once yana kayarak gecen kisim (0..1)
    aside: f32,
    /// Basili tutulan yan tus ve duvara gore yonu: kose donulurken yon degismez
    push: (f32, f32),
    /// Hareketin gecen kismi (0..1) ve butun suresi (sn)
    t: f32,
    secs: f32,
}

fn smooth(a: f32, b: f32, t: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Bu noktanin hemen alti kati ve ustu tam bu yukseklikte
fn is_top(world: &World, p: Vec3) -> bool {
    solid_top(world, p - Vec3::Y * 0.04) == Some(p.y)
}

/// Iki el de kenarda durabilir: altlari dolu, ustleri bos
fn hands_fit(world: &World, grip: Vec3, into: Vec3) -> bool {
    let along = vec3(-into.z, 0.0, into.x);
    [-HANDS, HANDS].iter().map(|&h| grip + along * h).all(|p| is_top(world, p) && solid_top(world, p + Vec3::Y * 0.1).is_none())
}

/// Oyuncunun kutusu `a`dan `b`ye giderken bir yere carpmaz
fn clear(world: &World, a: Vec3, b: Vec3) -> bool {
    (0..=8).all(|i| !collides(world, a.lerp(b, i as f32 / 8.0)))
}

impl Ledge {
    /// `pos`ta havada duran oyuncunun baktigi yonde tutabilecegi kenar.
    /// `ground`: son bastigi yerin yuksekligi, `rising`: hala yukseliyor
    pub fn find(world: &World, pos: Vec3, yaw: f32, ground: f32, rising: bool) -> Option<Ledge> {
        let dir = vec3(yaw.cos(), 0.0, yaw.sin());
        let highest = ((pos.y + REACH).min(ground + HIGHEST) * 2.0).floor() as i32;
        let lowest = ((pos.y + LOW) * 2.0).ceil() as i32;
        // Gidilen yolda ustu bu yukseklikte baslayan ilk yer: gercek kenar
        let steps = (FAR * 100.0) as i32;
        (1..=steps).find_map(|i| {
            let (before, at) = (pos + dir * ((i - 1) as f32 * 0.01), pos + dir * (i as f32 * 0.01));
            (lowest..=highest).rev().map(|h| h as f32 * 0.5).find_map(|y| {
                let starts = is_top(world, vec3(at.x, y, at.z)) && !is_top(world, vec3(before.x, y, before.z));
                let low = rising && y <= ground + JUMPED;
                (starts && !low).then(|| Ledge::at(world, pos, vec3(at.x, y, at.z), dir)).flatten()
            })
        })
    }

    /// `edge`den gecen kenar: duvarin yonu bulunur, iki el de blogun ustune
    /// gelecek ve govde sigacak yer secilir
    fn at(world: &World, pos: Vec3, edge: Vec3, dir: Vec3) -> Option<Ledge> {
        // Duvarin ici: bakisa en yakin, kenardan geri adimda blogun bittigi eksen
        let mut axes = [vec3(dir.x.signum(), 0.0, 0.0), vec3(0.0, 0.0, dir.z.signum())];
        if dir.z.abs() > dir.x.abs() {
            axes.reverse();
        }
        let into = axes.into_iter().find(|&n| n.dot(dir) > 0.35 && !is_top(world, edge - n * 0.02))?;
        let along = vec3(into.z.abs(), 0.0, into.x.abs());
        // Blok ve arazi basamagi yuzleri yarim blokluk izgaradadir
        let face = (edge * 2.0).round() * 0.5;
        let edge = edge * along + face * into.abs() + Vec3::Y * edge.y;
        Ledge::hold(world, pos, edge, into, Move::Settle)
    }

    /// Blogun ustunde, kosesinde duran oyuncunun sarkip tutunabilecegi kenar;
    /// birden coksa baktigi yondeki
    pub fn below(world: &World, pos: Vec3, yaw: f32) -> Option<Ledge> {
        let dir = vec3(yaw.cos(), 0.0, yaw.sin());
        let y = (pos.y * 2.0).round() * 0.5;
        let mut sides = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
        sides.sort_by(|a, b| b.dot(dir).total_cmp(&a.dot(dir)));
        sides.into_iter().find_map(|out| {
            let point = |i: i32| vec3(pos.x, y, pos.z) + out * (i as f32 * 0.01);
            let reach = (CORNER * 100.0) as i32;
            let last = (-reach..reach).find(|&i| is_top(world, point(i)) && !is_top(world, point(i + 1)))?;
            let along = vec3(out.z.abs(), 0.0, out.x.abs());
            let edge = point(last) * along + (point(last) * 2.0).round() * 0.5 * out.abs() + Vec3::Y * y;
            Ledge::hold(world, pos, edge, -out, Move::Drop)
        })
    }

    /// `edge` kenarinda iki elin ve govdenin sigdigi en yakin yer. `into`:
    /// duvarin ici. `act`: oraya nasil gidildigi (gecis ve atlayisin yolunu cagiran olcer)
    fn hold(world: &World, pos: Vec3, edge: Vec3, into: Vec3, act: Move) -> Option<Ledge> {
        let along = vec3(into.z.abs(), 0.0, into.x.abs());
        (0..=14).find_map(|i| {
            let shift = (i + 1) / 2 * if i % 2 == 0 { 1 } else { -1 };
            let edge = edge + along * (shift as f32 * 0.05);
            let grip = edge + into * INSIDE;
            if !hands_fit(world, grip, into) {
                return None;
            }
            let to = [0.35, 0.15].iter().map(|&d| edge + into * d).find(|&p| is_top(world, p) && !collides(world, p))?;
            let above = edge - into * (HALF_W + 0.01);
            let near = vec3(above.x, pos.y, above.z);
            // Duvara yanasirken, yukari cikarken ve ustune gecerken bir yere carpmasin
            if !(clear(world, near, above) && clear(world, above, to)) {
                return None;
            }
            // Asili kalacagi yere iner (ayagi bir yere degene kadar) ya da cekilir
            let low = to.y - HANG_DEPTH;
            let mut hang = near;
            while hang.y > low && !collides(world, hang - Vec3::Y * 0.05) {
                hang.y -= 0.05;
            }
            hang.y = hang.y.max(low);
            let (way, secs) = match act {
                Move::Drop => (clear(world, pos, near), DROP_SECS),
                Move::Cross | Move::Leap => (true, 0.0),
                _ => (clear(world, pos, hang), SETTLE_SECS),
            };
            let fits = way && to.y - hang.y >= MIN_DEPTH;
            fits.then_some(Ledge { from: pos, hang, to, grip, before: grip, into, via: pos, left: grip, act, aside: 0.0, push: (0.0, 0.0), t: 0.0, secs })
        })
    }

    /// `pos`tan yukari cekilmeye baslar. Ustu kapaliysa yalnizca `front`
    /// yonunde, yakinda acik bir yer varsa oraya kayip cikar; yoksa asili
    /// kalir. Basladiysa true.
    pub fn climb(&mut self, world: &World, pos: Vec3, front: Vec3) -> bool {
        if !self.settled() && self.act != Move::Settle {
            return false;
        }
        let open = |s: Vec3| {
            let (hang, to) = (self.hang + s, self.to + s);
            let above = vec3(hang.x, to.y, hang.z);
            is_top(world, to) && clear(world, hang, above) && clear(world, above, to)
        };
        let along = vec3(self.into.z.abs(), 0.0, self.into.x.abs());
        let look = along.dot(vec3(front.x, 0.0, front.z).normalize_or_zero());
        let shift = if open(Vec3::ZERO) {
            Vec3::ZERO
        } else if look.abs() > LOOK_ASIDE {
            let found = (1..=(ASIDE / 0.05) as i32)
                .map(|i| along * (look.signum() * i as f32 * 0.05))
                .take_while(|&s| !collides(world, self.hang + s))
                .find(|&s| hands_fit(world, self.grip + s, self.into) && open(s));
            let Some(shift) = found else { return false };
            shift
        } else {
            return false;
        };
        let slide = shift.length() / (SLIDE_SPEED * 1.6);
        self.left = self.grip;
        for p in [&mut self.grip, &mut self.hang, &mut self.to] {
            *p += shift;
        }
        let secs = slide + 0.34 + 0.17 * (self.to.y - pos.y);
        *self = Ledge { from: pos, act: Move::Climb, t: 0.0, aside: slide / secs, secs, ..*self };
        true
    }

    /// Asili duruyor, suren bir hareketi yok
    fn settled(&self) -> bool {
        self.t >= 1.0 && self.act != Move::Climb
    }

    /// Duvara bakan yon
    pub fn wall_yaw(&self) -> f32 {
        self.into.z.atan2(self.into.x)
    }

    pub fn climbing(&self) -> bool {
        self.act == Move::Climb
    }

    /// Asiliyken kenar boyunca bir tik kayar (`side`: -1 sol, 1 sag; bakisa
    /// gore). Kenar bitince yandaki kenara gecmeye baslar, o da yoksa durur.
    /// Hareket ediyorsa true.
    pub fn slide(&mut self, world: &World, yaw: f32, side: f32) -> bool {
        self.before = self.hands();
        if side != self.push.0 {
            // Duvara sirti donukken ekrandaki sag, duvarin soludur
            let back = vec3(yaw.cos(), 0.0, yaw.sin()).dot(self.into) < -0.3;
            self.push = (side, side * if back { -1.0 } else { 1.0 });
        }
        if self.act == Move::Cross && self.t < 1.0 {
            return true;
        }
        if side == 0.0 || !self.settled() {
            return false;
        }
        let way = vec3(-self.into.z, 0.0, self.into.x) * self.push.1;
        let step = way * (SLIDE_SPEED * TICK);
        if hands_fit(world, self.grip + step, self.into) && !collides(world, self.hang + step) {
            for p in [&mut self.grip, &mut self.left, &mut self.hang, &mut self.to, &mut self.from] {
                *p += step;
            }
            return true;
        }
        let next = self.next(world, way);
        if let Some(next) = next {
            *self = Ledge { push: self.push, ..next };
        }
        next.is_some()
    }

    /// Asiliyken `front` yonunde bakilan kenara atlamaya baslar; tutulan duvara
    /// bakiyorsa ya da yetisecegi kenar yoksa false.
    pub fn leap(&mut self, world: &World, front: Vec3) -> bool {
        let flat = vec3(front.x, 0.0, front.z).normalize_or_zero();
        if !self.settled() || flat == Vec3::ZERO || flat.dot(self.into) > LOOK_AWAY {
            return false;
        }
        let (eye, near) = (self.hang + Vec3::Y * EYE, LEAP.ceil() as i32 + 1);
        let (cx, cz) = (self.hang.x.round(), self.hang.z.round());
        let (low, high) = (((self.grip.y - LEAP_DOWN) * 2.0).ceil() as i32, ((self.grip.y + LEAP_UP) * 2.0).floor() as i32);
        let mut seen: Vec<(f32, Vec3, Vec3)> = Vec::new();
        for (x, z) in (-near..=near).flat_map(|x| (-near..=near).map(move |z| (x, z))) {
            for out in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                for h in low..=high {
                    let edge = vec3(cx + x as f32, h as f32 * 0.5, cz + z as f32) + out * 0.5;
                    let to = edge - eye;
                    let aim = to.normalize_or_zero().dot(front);
                    // Bakista, yuzu bize donuk ve tuttugumuz kenar degil
                    let off = edge - self.grip;
                    let same = out == -self.into && off.y == 0.0 && off.dot(self.into).abs() < 0.1 && off.length() < ASIDE + 0.5;
                    let other = !same && off.length() > 1.0;
                    if aim > AIM && to.dot(out) < 0.0 && other && is_top(world, edge - out * INSIDE) && !is_top(world, edge + out * INSIDE) {
                        seen.push(((1.0 - aim) * 10.0 + to.length() * 0.1, edge, -out));
                    }
                }
            }
        }
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        let next = seen.into_iter().find_map(|(_, edge, into)| {
            let mut next = Ledge::hold(world, self.hang, edge, into, Move::Leap)?;
            let far = vec2(next.hang.x - self.hang.x, next.hang.z - self.hang.z).length();
            (next.from, next.left, next.before) = (self.hang, self.grip, self.grip);
            next.secs = 0.28 + 0.11 * far;
            let free = |i: i32| {
                next.t = i as f32 / 24.0;
                !collides(world, next.place())
            };
            let reached = far <= LEAP && (0..=24).all(free);
            next.t = 0.0;
            reached.then_some(next)
        });
        if let Some(next) = next {
            *self = next;
        }
        next.is_some()
    }

    /// Kenarin `way` yonundeki ucundan gecilecek kenar: onunu kesen duvar (ic
    /// kose ve caprazdaki blok), ayni yone bakan yandaki blok, sonra dis kose
    fn next(&self, world: &World, way: Vec3) -> Option<Ledge> {
        let (into, along) = (self.into, way.abs());
        let edge = self.grip - into * INSIDE;
        // `from`dan `way` yonunde, bu yukseklikte ustu baslayan / biten ilk yuz
        let face = |from: Vec3, starts: bool, far: i32| {
            (0..far).map(|i| from + way * (i as f32 * 0.01)).find(|&p| {
                is_top(world, p) != starts && is_top(world, p + way * 0.01) == starts
            }).map(|p| p * (Vec3::ONE - along) + (p * 2.0).round() * 0.5 * along)
        };
        let cross = |edge: Vec3, into: Vec3, corner: bool| {
            let mut next = Ledge::hold(world, self.hang, edge, into, Move::Cross)?;
            // Dis kosede once ileri, sonra yana: govde blogun kosesinden gecmez
            let ahead = self.hang * (Vec3::ONE - along) + next.hang * along;
            next.via = if corner { vec3(ahead.x, (self.hang.y + next.hang.y) * 0.5, ahead.z) } else { self.hang.lerp(next.hang, 0.5) };
            next.left = self.grip;
            next.before = self.grip;
            next.secs = 0.22 + 0.45 * (self.hang.distance(next.via) + next.via.distance(next.hang));
            (clear(world, self.hang, next.via) && clear(world, next.via, next.hang)).then_some(next)
        };
        let up = |level: f32| Vec3::Y * level;
        let ahead = |level: f32| {
            let body = vec3(self.hang.x, edge.y, self.hang.z) + up(level);
            face(body, true, 45).and_then(|e| cross(vec3(e.x, body.y, e.z), way, false))
        };
        let beside = |level: f32, near: bool| {
            let steps = if near { 1..=7 } else { 8..=(HOP * 10.0) as i32 };
            steps.into_iter().find_map(|i| {
                cross(edge + way * (i as f32 * 0.1) + up(level), into, false).filter(|n| (n.grip - self.grip).dot(way) > 0.15)
            })
        };
        let around = |level: f32| {
            let top = self.grip + up(level);
            face(top, false, 60).and_then(|e| cross(vec3(e.x, top.y, e.z) + into * (HANDS - 0.03), -way, true))
        };
        (LEVELS.into_iter().find_map(ahead))
            .or_else(|| LEVELS.into_iter().find_map(|l| beside(l, true)))
            .or_else(|| LEVELS.into_iter().find_map(|l| beside(l, false)))
            .or_else(|| LEVELS.into_iter().find_map(around))
    }

    /// Ellerin su anki yeri: baska kenara gecerken arada, atlarken govdeyle
    /// birlikte ileride
    pub fn hands(&self) -> Vec3 {
        let k = smooth(0.0, 1.0, self.t);
        match self.act {
            Move::Cross => self.left.lerp(self.grip, k),
            Move::Leap => {
                let (a, b) = (self.left - self.from, self.grip - self.hang);
                let (yaw, to) = (a.z.atan2(a.x), b.z.atan2(b.x));
                let yaw = yaw + wrap_angle(to - yaw) * k;
                let ahead = vec2(a.x, a.z).length() + (vec2(b.x, b.z).length() - vec2(a.x, a.z).length()) * k;
                self.place() + vec3(yaw.cos() * ahead, a.y + (b.y - a.y) * k, yaw.sin() * ahead)
            }
            Move::Climb if self.aside > 0.0 => self.left.lerp(self.grip, smooth(0.0, self.aside, self.t)),
            _ => self.grip,
        }
    }

    /// Cikisin gecen kismi (asiliyken 0)
    pub fn progress(&self) -> f32 {
        if self.climbing() { self.t } else { 0.0 }
    }

    /// Bir fizik tiki ilerler; ayaklarin yeni yeri. Kenar yok olduysa None.
    pub fn advance(&mut self, world: &World) -> Option<Vec3> {
        if !is_top(world, self.grip) {
            return None;
        }
        self.t = (self.t + TICK / self.secs).min(1.0);
        Some(self.place())
    }

    /// Ayaklarin `t` anindaki yeri
    fn place(&self) -> Vec3 {
        let (from, hang, to, t) = (self.from, self.hang, self.to, self.t);
        match self.act {
            Move::Settle => from.lerp(hang, smooth(0.0, 1.0, t)),
            Move::Drop => {
                // Once kenardan disari, sonra asagi: kosesinden gecmesin
                let side = from.lerp(hang, smooth(0.0, OUT, t));
                vec3(side.x, from.y + (hang.y - from.y) * smooth(OUT, 1.0, t), side.z)
            }
            Move::Cross => {
                // Iki dogru parcasi, hizi yola gore esit
                let (a, b) = (from.distance(self.via), self.via.distance(hang));
                let gone = smooth(0.0, 1.0, t) * (a + b);
                if gone < a { from.lerp(self.via, gone / a) } else { self.via.lerp(hang, (gone - a) / b.max(1e-4)) }
            }
            Move::Climb if t < self.aside => from.lerp(vec3(hang.x, from.y, hang.z), smooth(0.0, self.aside, t)),
            Move::Climb => {
                let from = if self.aside > 0.0 { vec3(hang.x, from.y, hang.z) } else { from };
                let t = (t - self.aside) / (1.0 - self.aside);
                let side = from.lerp(hang, smooth(0.0, 0.35, t)).lerp(to, smooth(UP - 0.02, 1.0, t));
                vec3(side.x, from.y + (to.y - from.y) * smooth(HANG, UP, t), side.z)
            }
            Move::Leap => {
                let far = vec2(hang.x - from.x, hang.z - from.z).length();
                from.lerp(hang, t) + Vec3::Y * ((0.25 + 0.12 * far) * 4.0 * t * (1.0 - t))
            }
        }
    }

    /// Ustune cikti
    pub fn done(&self) -> bool {
        self.climbing() && self.t >= 1.0
    }
}
