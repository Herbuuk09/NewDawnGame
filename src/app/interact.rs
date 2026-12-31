//! Bakilan blok, blok kirma / koyma ve firin acma.
use super::*;
use crate::sound::Sound;

/// Oyuncunun carpisma kutusunun yari genisligi (world::collides ile ayni)
const PLAYER_HALF_W: f32 = 0.3;
/// Oyuncunun boyu (world::collides en ust nokta 1.8)
const PLAYER_HEIGHT: f32 = 1.8;
/// Diger oyuncular icin guvenlik payi: ag konumu ~50 ms geriden gelir
const REMOTE_MARGIN: f32 = 0.1;
/// Yuzeye tam degmek (ornegin ayagin altindaki blok) cakisma sayilmasin
const TOUCH_EPS: f32 = 0.01;
/// Duran oyuncunun ayagi tam blok ustunde durur (player.rs: hucre + 0.5).
/// Kutunun alti bu kadar yukaridan baslar: ag konumu biraz asagida gelse de
/// ayagin altindaki hucre dolu sayilmaz (kenarda duranin altina kopru uzar).
const FEET_TOLERANCE: f32 = 0.06;
/// Diger oyuncuya vurma erimi (gozden, blok). Host 4.5'e kadar kabul eder.
const ATTACK_REACH: f32 = 3.5;
/// Comelen oyuncunun carpisma kutusu boyu
const CROUCH_HEIGHT: f32 = 1.5;
/// Fare tusu basili tutulunca iki blok koyma (ve tanri modunda iki kirma)
/// arasindaki sure, saniye. Tiklama her zaman hemen calisir.
const HOLD_REPEAT: f32 = 0.25;

/// Isin (`origin`, birim `dir`) ile eksenlere hizali kutunun kesisimi: kutuya
/// giris uzakligi (isin kutunun icinden basliyorsa 0). Kesmiyorsa None.
/// Bakis yonu `front` olan oyuncunun koydugu blogun donmesi: ON yuz bakisin
/// tersine (oyuncuya) en yakin yatay yone doner.
fn facing_rot_toward_viewer(front: Vec3) -> u8 {
    let dir = if front.x.abs() > front.z.abs() {
        if front.x > 0.0 { 3 } else { 2 }
    } else if front.z > 0.0 {
        5
    } else {
        4
    };
    crate::world::rot_for_front(dir)
}

/// E / sag tikla kullanilan blok mu
fn is_usable_block(b: u8) -> bool {
    matches!(b, FURNACE | CHEST | CRAFTING_TABLE | BED) || is_door(b)
}

/// Tarla isleri (sag tik): capa cimen ya da topragi tarla yapar (ustundeki ot
/// gider), tohum bos tarlaya ekilir. Baska esyada bir sey olmaz.
fn farm(g: &mut Game, session: Option<&mut MultiplayerSession>, hit: Cell, held: u8) {
    let hoe = matches!(tool_info(held), Some((ToolKind::Hoe, _)));
    // Ota bakarken altindaki blok islenir
    let on_plant = is_wild_grass(g.world.get(hit.0, hit.1, hit.2));
    let ground = if on_plant { (hit.0, hit.1 - 1, hit.2) } else { hit };
    let above = (ground.0, ground.1 + 1, ground.2);
    let (soil, top) = (g.world.get(ground.0, ground.1, ground.2), g.world.get(above.0, above.1, above.2));
    let mut changes: Vec<(Cell, u8)> = Vec::new();
    if hoe && matches!(soil, GRASS | DIRT) && (top == AIR || is_wild_grass(top)) {
        if top != AIR {
            changes.push((above, AIR));
        }
        changes.push((ground, FARMLAND));
        if !g.god_mode {
            g.inventory.wear_tool(g.selected);
        }
    } else if held == SEEDS && soil == FARMLAND && top == AIR && above.1 < CH {
        changes.push((above, WHEAT_YOUNG));
        if !g.god_mode {
            g.inventory.consume(g.selected);
        }
    }
    for &(c, id) in &changes {
        g.world.set(c.0, c.1, c.2, id);
    }
    if let Some(session) = session {
        for (c, id) in changes {
            session.send_block(c.0, c.1, c.2, id);
        }
    }
}

/// Bir kirimda suyun dolabilecegi en fazla hucre (dev bosluklarda takilmasin)
const WATER_FILL_MAX: usize = 4096;

/// Kirilan hucreye su girdi: su, oradan baglantili butun bos (hava) hucrelere
/// yayilir. Su asagi ve yanlara akar, yukari cikmaz (`start` seviyesinin
/// ustune dolmaz). Doldurulacak hucreler (start dahil), en fazla WATER_FILL_MAX.
pub(super) fn water_fill(start: Cell, get: impl Fn(i32, i32, i32) -> u8) -> Vec<Cell> {
    let max_y = start.1;
    let mut seen: std::collections::HashSet<Cell> = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let mut out = Vec::new();
    seen.insert(start);
    queue.push_back(start);
    while let Some(c) = queue.pop_front() {
        out.push(c);
        if out.len() >= WATER_FILL_MAX {
            break;
        }
        for (dx, dy, dz) in [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
            let n = (c.0 + dx, c.1 + dy, c.2 + dz);
            if n.1 < 0 || n.1 > max_y || seen.contains(&n) {
                continue;
            }
            if get(n.0, n.1, n.2) == AIR {
                seen.insert(n);
                queue.push_back(n);
            }
        }
    }
    out
}

fn ray_box(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    for a in 0..3 {
        if dir[a].abs() < 1e-8 {
            if origin[a] < min[a] || origin[a] > max[a] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir[a];
        let (mut n, mut f) = ((min[a] - origin[a]) * inv, (max[a] - origin[a]) * inv);
        if n > f {
            std::mem::swap(&mut n, &mut f);
        }
        t0 = t0.max(n);
        t1 = t1.min(f);
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// Diger oyuncunun vurulabilen boyu (comelince 1.5, surununce bir blok)
fn body_height(s: &protocol::PlayerStateData) -> f32 {
    match (s.crawl, s.crouch) {
        (true, _) => 0.9,
        (_, true) => CROUCH_HEIGHT,
        _ => PLAYER_HEIGHT,
    }
}

/// Bakilan diger oyuncu: (id, uzaklik). Erim (ATTACK_REACH) icinde ve
/// bakilan bloktan (`block_dist`) yakin olanlarin en yakini. `players`:
/// (id, ayak konumu, boy); kutu 0.6 x boy x 0.6.
fn aimed_player(
    eye: Vec3,
    front: Vec3,
    players: impl Iterator<Item = (u64, Vec3, f32)>,
    block_dist: Option<f32>,
) -> Option<(u64, f32)> {
    let dir = front.normalize_or_zero();
    let limit = block_dist.map_or(ATTACK_REACH, |b| b.min(ATTACK_REACH));
    players
        .filter_map(|(id, feet, h)| {
            let min = feet - vec3(PLAYER_HALF_W, 0.0, PLAYER_HALF_W);
            let max = feet + vec3(PLAYER_HALF_W, h, PLAYER_HALF_W);
            ray_box(eye, dir, min, max).filter(|t| *t <= limit).map(|t| (id, t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Bakilan hayvan: (id, uzaklik). Erim (blok erimi REACH) icinde ve bakilan
/// bloktan (`block_dist`) yakin olanlarin en yakini. `boxes`: (id, kutu en
/// kucuk, en buyuk kose).
fn aimed_mob(
    eye: Vec3,
    front: Vec3,
    boxes: impl Iterator<Item = (u64, Vec3, Vec3)>,
    block_dist: Option<f32>,
) -> Option<(u64, f32)> {
    let dir = front.normalize_or_zero();
    // Hayvana blok kadar uzaktan vurulur
    let limit = block_dist.map_or(crate::world::REACH, |b| b.min(crate::world::REACH));
    boxes
        .filter_map(|(id, min, max)| ray_box(eye, dir, min, max).filter(|t| *t <= limit).map(|t| (id, t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// y = 0 blogunun ustunde duran oyuncunun ayak yuksekligi: tam blok ustu
/// (player.rs zemine oturtma: hucre + 0.5)
#[cfg(test)]
const RESTING_FEET_Y: f32 = 0.5;

/// `cell` hucresi (merkez = tamsayi koordinat, kenar 1) ayaklari `feet`te duran
/// bir oyuncunun kutusuyla (pay dahil) kesisiyor mu? Ayagin altindaki hucre
/// serbest: pay sadece yanlara ve kafanin ustune eklenir.
fn cell_hits_player(cell: Cell, feet: Vec3) -> bool {
    let half = PLAYER_HALF_W + REMOTE_MARGIN;
    let (cx, cy, cz) = (cell.0 as f32, cell.1 as f32, cell.2 as f32);
    let overlap = |c: f32, lo: f32, hi: f32| c - 0.5 < hi - TOUCH_EPS && c + 0.5 > lo + TOUCH_EPS;
    overlap(cx, feet.x - half, feet.x + half)
        && overlap(cz, feet.z - half, feet.z + half)
        && overlap(cy, feet.y + FEET_TOLERANCE, feet.y + PLAYER_HEIGHT + REMOTE_MARGIN)
}

impl App {
    /// Kamera yumusatmalari ve bakilan blok
    pub(super) fn aim(&mut self, f: &mut Frame) {
        let g = &mut self.game;
        g.player.smooth_camera(f.dt, self.settings.fov);
        f.eye = g.player.eye();
        f.front = g.player.front();
        let world = &g.world;
        let solid = |c: Cell| is_solid(world.get(c.0, c.1, c.2));
        g.camera_eye = super::camera::follow_eye(g.camera_eye, f.eye, g.camera_view, f.dt, solid);
        f.camera = super::camera::camera_setup(g.camera_view, g.camera_eye, f.front, solid);
        if !f.camera.draw_model {
            // Duvara sikisti: birinci sahis, gecikmesiz
            // Nefes: goz ~1 cm iner kalkar, bakis belli belirsiz oynar; yururken bas
            // adimlarla oynar. Nisan (f.eye, f.front) sabit kalir: secilen blok degismez
            let breath = if g.health.dead { 0.0 } else { g.player_anim.breath(0.0) };
            let (step, roll, nod) = if g.health.dead { Default::default() } else { g.player_anim.head_step() };
            // Kenara cikarken bas asagi egilir ve yuklenilen kola yatar
            let pull = (g.player.ledge_progress() * std::f32::consts::PI).sin();
            let (roll, nod) = (roll + 0.035 * pull, nod + 0.10 * pull);
            let right = f.front.cross(Vec3::Y).normalize_or_zero();
            let up = right.cross(f.front).normalize_or_zero();
            let front = (f.front + up * (breath * 0.0022 - nod)).normalize_or_zero();
            // Asiliyken bas kenarin ustunden bakar ve duvardan uzaklasir: tutan eller gorunur
            let ledge = g.player_anim.ledge(g.body_yaw);
            let hang = ledge.x * ((ledge.z - 0.4) / 1.2).clamp(0.0, 1.0);
            let back = vec3(-g.body_yaw.cos(), 0.0, -g.body_yaw.sin()) * 0.30 * hang;
            let lifted = f.eye + Vec3::Y * 0.28 * hang;
            // Arkada blok varsa icine girmesin (yakin duzlem payiyla)
            let eye = if solid(cell_of(lifted + back * 1.4)) { lifted } else { lifted + back };
            f.camera = CameraSetup::first_person(eye + Vec3::Y * (breath * 0.011 + step.y) + right * step.x, front);
            f.camera.up = (Vec3::Y + right * roll).normalize();
        }
        f.camera = super::camera::zoom_out(f.camera, &mut g.camera_zoom, g.camera_view, f.eye, f.front, f.dt);
        if let Some(t) = g.intro.as_ref().filter(|_| self.state == State::Intro).and_then(|i| i.wake_time()) {
            f.camera = super::camera::waking_camera(&crate::intro::waking(t, f.eye.y - g.player.render_pos().y), &g.player, solid);
        }
        f.target = if self.state == State::Playing {
            raycast(&g.world, f.eye, f.front)
        } else {
            None
        };
    }

    /// Blok kirma / koyma ve firin acma (envanterde tiklamak blok kirmasin)
    pub(super) fn interact_blocks(&mut self, f: &mut Frame) {
        let can_interact = self.state == State::Playing
            && !self.mouse_free
            && !self.chat.open
            && !self.game.inventory_open
            && !self.game.map_open
            && !self.game.admin_open
            && !self.game.health.dead
            && self.game.player.grip().is_none();
        let g = &mut self.game;
        g.break_cooldown = (g.break_cooldown - f.dt).max(0.0);
        g.place_cooldown = (g.place_cooldown - f.dt).max(0.0);
        g.attack_cooldown = (g.attack_cooldown - f.dt).max(0.0);
        // PvP: bakilan oyuncu (bloktan yakinsa) sol tikla vurulur; o sirada
        // arkasindaki blok kazilmaz. Vurusu host dogrular (NetEvent::Hurt).
        // God modunda PvP yok: god modundaki oyuncu vurmaz (sol tik blok
        // kirar) ve god modundaki oyuncuya nisan alinmaz (host da reddeder).
        let block_dist = f.target.and_then(|(hit, _)| {
            let c = vec3(hit.0 as f32, hit.1 as f32, hit.2 as f32);
            ray_box(f.eye, f.front.normalize_or_zero(), c - Vec3::splat(0.5), c + Vec3::splat(0.5))
        });
        let aimed = if can_interact && g.pvp && self.net.session.is_some() {
            let players = self.net.remotes.iter().filter_map(|(id, r)| {
                r.state.filter(|s| !s.dead && !s.god).map(|s| (*id, vec3(s.p[0], s.p[1], s.p[2]), body_height(&s)))
            });
            aimed_player(f.eye, f.front, players, block_dist)
        } else {
            None
        };
        // Hayvan: bakilan (bloktan ve oyuncudan yakin) hayvan sol tikla
        // vurulur; her modda (tanri modunda tek vurus). Arkasindaki blok kazilmaz.
        let aimed_animal = if can_interact {
            aimed_mob(f.eye, f.front, g.mobs.hit_boxes(), block_dist)
                .filter(|(_, d)| aimed.is_none_or(|(_, p)| *d < p))
        } else {
            None
        };
        let aimed = aimed.filter(|_| aimed_animal.is_none());
        // Vurustan sonra sol tus birakilana kadar blok kirilmaz: hayvan olup /
        // geri itilip nisandan cikinca basili tus arkasindaki (altindaki)
        // blogu kirmaya baslamasin
        if !is_mouse_button_down(MouseButton::Left) {
            g.attack_latch = false;
        }
        let held_now = g.inventory.selected_block(g.selected);
        if let Some((mob_id, _)) = aimed_animal {
            g.breaking = None;
            if is_mouse_button_pressed(MouseButton::Left) && g.attack_cooldown <= 0.0 {
                g.attack_cooldown = protocol::CLIENT_ATTACK_INTERVAL;
                g.attack_latch = true;
                self.hit_mob_local(mob_id, held_now);
                // Vurus da aleti asindirir
                if !self.game.god_mode {
                    self.game.inventory.wear_tool(self.game.selected);
                }
            }
        }
        let interact_pressed = is_key_pressed(self.settings.interact) && !std::mem::take(&mut self.game.interact_lock);
        let mut use_cell: Option<Cell> = None;
        let g = &mut self.game;
        // Yanindaki ceset (bakilan bloktan yakinsa) E ile acilir
        let corpse = g
            .world
            .corpses
            .iter()
            .filter(|c| c.within_open_range(g.player.pos, 0.0))
            .filter_map(|c| c.hit(f.eye, f.front).map(|t| (c.id, t, c.chest.is_empty())))
            .filter(|(_, t, _)| block_dist.is_none_or(|b| *t <= b))
            // Ust uste cesetlerde once dolu olan
            .min_by(|a, b| a.2.cmp(&b.2).then(a.1.total_cmp(&b.1)));
        let open_corpse = corpse.filter(|_| can_interact && interact_pressed);
        let interact_pressed = interact_pressed && open_corpse.is_none();
        if let Some((id, ..)) = open_corpse {
            g.open_corpse = Some(id);
            g.inventory_open = true;
            g.breaking = None;
            grab_cursor(false);
            show_mouse(true);
            self.skip_look = true;
        }
        if let Some((target, _)) = aimed {
            g.breaking = None;
            if is_mouse_button_pressed(MouseButton::Left) && g.attack_cooldown <= 0.0 {
                g.attack_cooldown = protocol::CLIENT_ATTACK_INTERVAL;
                g.attack_latch = true;
                if let Some(session) = self.net.session.as_mut() {
                    session.attack(target);
                }
                if let Some(r) = self.net.remotes.get_mut(&target) {
                    r.avatar.flash_hurt();
                }
            }
        }
        let mut broke_block: Option<(Cell, u8)> = None;
        let mut placed_block: Option<(Cell, u8)> = None;
        let held = g.inventory.selected_block(g.selected);
        f.held = match self.bench.as_ref().map(|b| b.shot()) {
            Some(crate::bench::BenchShot::Poses(id)) => (id != 0 && id < 254).then_some(id),
            _ => held,
        };
        // Orta tik: bakilan blok cubuktaysa yuvasi secilir, cantadaysa secili yuvaya gelir
        if can_interact && is_mouse_button_pressed(MouseButton::Middle) {
            if let Some((c, _)) = f.target {
                let id = g.world.get(c.0, c.1, c.2);
                let id = match id {
                    _ if is_door(id) => DOOR,
                    _ if is_wheat_crop(id) => SEEDS,
                    FARMLAND => DIRT,
                    _ => id,
                };
                if let Some(slot) = g.inventory.pick_block(id, g.selected) {
                    g.selected = slot;
                    g.name_timer = 2.0;
                }
            }
        }
        // Tiklayinca / kazarken kol sallanir (birinci ve ucuncu sahis)
        let posing = self.bench.as_ref().is_some_and(|b| matches!(b.shot(), crate::bench::BenchShot::Poses(_))) && is_axe(f.held);
        if posing
            || can_interact
                && (is_mouse_button_pressed(MouseButton::Left)
                    || is_mouse_button_pressed(MouseButton::Right)
                    || g.breaking.is_some())
        {
            // Yeni baslayan her vurus sayilir: digerleri sayac degisince vurusu oynatir
            if g.player_anim.swing(f.held) {
                g.swing_seq = g.swing_seq.wrapping_add(1);
            }
        }
        // Balta oduna indi: tak
        if let Some((cell, ..)) = g.breaking.filter(|_| g.player_anim.struck) {
            let id = g.world.get(cell.0, cell.1, cell.2);
            if crate::sound::is_wooden(id) {
                self.block_sounds.play(Sound::Knock, 0.0);
                if self.settings.particles {
                    let at = vec3(cell.0 as f32, cell.1 as f32, cell.2 as f32);
                    g.particles.chips(at + (f.eye - at).normalize_or_zero() * 0.75, id);
                }
            }
        }
        match (can_interact, f.target) {
            (true, Some((hit, prev))) => {
                // Oyuncuya / hayvana bakarken sol tus blok kirmaz (vurus)
                let fighting = aimed.is_some() || aimed_animal.is_some() || g.attack_latch;
                let left_down = is_mouse_button_down(MouseButton::Left) && !fighting;
                if g.god_mode {
                    // Tanri modu: aninda kirar, esya dusmez. Tiklayinca hemen,
                    // basili tutulunca HOLD_REPEAT araliklarla kirmaya devam eder.
                    g.breaking = None;
                    let left_pressed = is_mouse_button_pressed(MouseButton::Left) && !fighting;
                    if (left_pressed || (left_down && g.break_cooldown <= 0.0)) && hit.1 > 0 {
                        broke_block = Some((hit, g.world.get(hit.0, hit.1, hit.2)));
                        g.break_cooldown = HOLD_REPEAT;
                    }
                } else if left_down && hit.1 > 0 && g.break_cooldown <= 0.0 {
                    // Hayatta kalma: basili tutarak kirilir. Ilerleme 0..1;
                    // baska blok ya da eldeki degisince bastan (kazmaya gecince
                    // yarim kalan blok aninda kirilmasin). Kazma isteyen blok
                    // elle hic ilerlemez.
                    let id = g.world.get(hit.0, hit.1, hit.2);
                    let before = match g.breaking {
                        Some((cell, p, tool)) if cell == hit && tool == held => p,
                        _ => 0.0,
                    };
                    let time = break_time(id, held);
                    let progress = if time.is_finite() { before + f.dt / time.max(0.001) } else { 0.0 };
                    if progress >= 1.0 {
                        broke_block = Some((hit, id));
                        g.breaking = None;
                        g.break_cooldown = 0.15;
                        // Alet her kirdigi blokta asinir; biterse kirilir
                        // (ot ve ekin aleti asindirmaz)
                        if !is_plant(id) && g.inventory.wear_tool(g.selected) {
                            g.name_timer = 0.0;
                        }
                    } else {
                        g.breaking = Some((hit, progress, held));
                    }
                } else if !left_down {
                    g.breaking = None;
                }

                let right_pressed = is_mouse_button_pressed(MouseButton::Right);
                // Basili tutulunca HOLD_REPEAT araliklarla koymaya devam eder
                let right_held = is_mouse_button_down(MouseButton::Right) && g.place_cooldown <= 0.0;
                let hit_id = g.world.get(hit.0, hit.1, hit.2);
                let usable = is_usable_block(hit_id);
                if broke_block.is_none() && usable && (interact_pressed || (right_pressed && !g.player.crouching)) {
                    // Firin / sandik / masa acilir, kapi acilip kapanir, yatak
                    // dogus noktasi olur (egilirken sag tik ise yanina blok koyar)
                    use_cell = Some(hit);
                    g.breaking = None;
                } else if broke_block.is_none() && (right_pressed || (right_held && !usable)) {
                    // Konamasa da (oyuncunun icine vb.) her karede tekrar denenmesin
                    g.place_cooldown = HOLD_REPEAT;
                    if let Some(id) = held {
                        farm(g, self.net.session.as_mut(), hit, id);
                    }
                    // Otun yerine blok konur
                    let prev = if is_wild_grass(hit_id) { hit } else { prev };
                    let old = g.world.get(prev.0, prev.1, prev.2);
                    // Tanri modunda envantere paletten blok alinir; koyunca azalmaz.
                    // Komur ve kazma gibi esyalar yere konamaz.
                    if let Some(place_id) = held.filter(|id| is_placeable(*id)) {
                        let free = |b: u8| b == AIR || b == WATER || is_wild_grass(b);
                        let top = (prev.0, prev.1 + 1, prev.2);
                        // Kapi iki blok yuksek (ustu de bos olmali); mesale bir
                        // blogun ustune ya da yanina, merdiven yanina konur
                        let mount = match place_id {
                            TORCH => torch_mount(&g.world, prev, hit),
                            LADDER => ladder_mount(&g.world, prev, hit),
                            _ => None,
                        };
                        let fits = match place_id {
                            DOOR => prev.1 + 1 < CH && free(g.world.get(top.0, top.1, top.2)),
                            TORCH | LADDER => mount.is_some(),
                            _ => true,
                        };
                        if free(old) && fits && prev.1 >= 0 && prev.1 < CH {
                            // Baska bir oyuncunun icine blok konmaz (onu hapsetmesin)
                            let door = place_id == DOOR;
                            let blocks_other = self
                                .net
                                .remotes
                                .values()
                                .filter_map(|r| r.feet())
                                .any(|feet| cell_hits_player(prev, feet) || (door && cell_hits_player(top, feet)));
                            let old_top = g.world.get(top.0, top.1, top.2);
                            g.world.set(prev.0, prev.1, prev.2, place_id);
                            if door {
                                g.world.set(top.0, top.1, top.2, DOOR_TOP);
                            }
                            if blocks_other || g.player.collides_now(&g.world) {
                                g.world.set(prev.0, prev.1, prev.2, old);
                                if door {
                                    g.world.set(top.0, top.1, top.2, old_top);
                                }
                            } else {
                                if place_id == FURNACE {
                                    g.world.furnaces.insert(prev, Furnace::default());
                                }
                                if place_id == CHEST {
                                    g.world.chests.insert(prev, Chest::default());
                                }
                                if !g.god_mode {
                                    g.inventory.consume(g.selected);
                                }
                                placed_block = Some((prev, place_id));
                                // Her blogun ON yuzu koyana baksin. Yon her blokta
                                // saklanir; yanlari ayni bloklarda gorunmez (mesh
                                // onlari birlestirir), paket on yuz verince gorunur.
                                let rot = mount.unwrap_or_else(|| facing_rot_toward_viewer(f.front));
                                g.world.set_facing(prev.0, prev.1, prev.2, rot);
                                if door {
                                    g.world.set_facing(top.0, top.1, top.2, rot);
                                }
                                if let Some(session) = self.net.session.as_mut() {
                                    session.send_block(prev.0, prev.1, prev.2, place_id);
                                    if door {
                                        session.send_block(top.0, top.1, top.2, DOOR_TOP);
                                    }
                                    if rot != 0 {
                                        session.send_facing(prev.0, prev.1, prev.2, rot);
                                        if door {
                                            session.send_facing(top.0, top.1, top.2, rot);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => g.breaking = None,
        }
        // Basili tutarak tekrarlanan koyma / tanri modu kirma da kolu sallar
        let fresh_click = is_mouse_button_pressed(MouseButton::Left) || is_mouse_button_pressed(MouseButton::Right);
        if !fresh_click && (placed_block.is_some() || (g.god_mode && broke_block.is_some())) && g.player_anim.swing(f.held) {
            g.swing_seq = g.swing_seq.wrapping_add(1);
        }
        if let Some(cell) = use_cell {
            self.use_block(cell);
        }

        // Mod betikleri: blok koyma olayi
        if let Some((cell, id)) = placed_block {
            if !self.scripts.is_empty() {
                self.run_scripts(f.front, |s, view| s.on_place(cell, id, view));
            }
        }
        if let Some((hit, old_id)) = broke_block {
            self.break_block(f, hit, old_id, held);
        }
    }

    /// Bakilan blogu kullan (E ya da sag tik): firin / sandik / calisma
    /// masasi acilir, kapi acilip kapanir, yatak dogus noktasi olur.
    pub(super) fn use_block(&mut self, cell: Cell) {
        let is_client = self.net.session.as_ref().is_some_and(|s| !s.is_host());
        let g = &mut self.game;
        let id = g.world.get(cell.0, cell.1, cell.2);
        let open_screen = |g: &mut Game| {
            g.inventory_open = true;
            g.breaking = None;
            grab_cursor(false);
            show_mouse(true);
        };
        match id {
            FURNACE => {
                g.world.furnaces.entry(cell).or_default();
                g.open_furnace = Some(cell);
                open_screen(g);
                self.skip_look = true;
            }
            CHEST => {
                g.world.chests.entry(cell).or_default();
                g.open_chest = Some(cell);
                open_screen(g);
                self.skip_look = true;
            }
            CRAFTING_TABLE => {
                g.open_table = Some(cell);
                open_screen(g);
                self.skip_look = true;
            }
            BED => {
                // Dogus noktasi olur; geceyse sabah olur (istemci saati
                // degistiremez, host'unki gecer)
                let free = (1..=2).all(|dy| !is_solid(g.world.get(cell.0, cell.1 + dy, cell.2)));
                let msg = if free {
                    // Ayak yatagin ustunde (blok ustu y + 0.5)
                    g.spawn = vec3(cell.0 as f32, cell.1 as f32 + 0.5, cell.2 as f32);
                    g.own_bed = true;
                    g.world.unsaved_changes = true;
                    if !is_client && !crate::daytime::is_day(g.world.time_of_day) {
                        g.world.time_of_day = crate::daytime::MORNING_HOUR;
                        g.world.day += 1;
                    }
                    "[Sistem] Doğuş noktası yatağa ayarlandı"
                } else {
                    "[Sistem] Yatağın üstü kapalı"
                };
                self.chat.push(msg);
            }
            _ if is_door(id) => {
                // Iki yari birlikte acilir / kapanir
                let lower = if is_door_top(id) { (cell.0, cell.1 - 1, cell.2) } else { cell };
                let upper = (lower.0, lower.1 + 1, lower.2);
                for c in [lower, upper] {
                    let b = g.world.get(c.0, c.1, c.2);
                    if is_door(b) {
                        let rot = g.world.facing_of(c.0, c.1, c.2);
                        let nb = door_toggled(b);
                        g.world.set(c.0, c.1, c.2, nb);
                        g.world.set_facing(c.0, c.1, c.2, rot);
                        if let Some(session) = self.net.session.as_mut() {
                            session.send_block(c.0, c.1, c.2, nb);
                            if rot != 0 {
                                session.send_facing(c.0, c.1, c.2, rot);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Kirilan blok: parcaciklar, su dolmasi, ag, firin icerigi, dusen esya, mod olayi
    fn break_block(&mut self, f: &Frame, hit: Cell, old_id: u8, held: Option<u8>) {
        let g = &mut self.game;
        self.block_sounds.broken(old_id, 0.0);
        g.world.set(hit.0, hit.1, hit.2, AIR);
        if self.settings.particles {
            g.particles.burst(hit, old_id);
        }
        // Kirilan yerin yaninda su varsa su dolsun
        let water_near = [(0, 1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
            .iter()
            .any(|(dx, dy, dz)| g.world.get(hit.0 + dx, hit.1 + dy, hit.2 + dz) == WATER);
        let filled = if water_near {
            water_fill(hit, |x, y, z| g.world.get(x, y, z))
        } else {
            Vec::new()
        };
        for &c in &filled {
            g.world.set(c.0, c.1, c.2, WATER);
        }
        // Aga sadece kirilan hucre gider (su ise digerleri de suyu kendileri
        // yayar: bkz. net.rs; uzak hucreler host'un erim sinirina takilmaz)
        if let Some(session) = self.net.session.as_mut() {
            session.send_block(hit.0, hit.1, hit.2, if filled.is_empty() { AIR } else { WATER });
        }
        let center = vec3(hit.0 as f32, hit.1 as f32, hit.2 as f32);
        // Birlikte gidenler: kapinin diger yarisi, ustteki mesale / kapi / bitki
        // (altindaki blok gitti). Kapi tek esya dusurur.
        let one = |id: u8| drop_for(id).map(|d| (d, 1)).into_iter().collect::<Vec<_>>();
        let mut extra: Vec<(Cell, Vec<(u8, u32)>)> = Vec::new();
        if is_door(old_id) {
            let other = if is_door_top(old_id) { (hit.0, hit.1 - 1, hit.2) } else { (hit.0, hit.1 + 1, hit.2) };
            let b = g.world.get(other.0, other.1, other.2);
            if is_door(b) {
                extra.push((other, Vec::new()));
            }
        } else {
            let above = (hit.0, hit.1 + 1, hit.2);
            let a = g.world.get(above.0, above.1, above.2);
            if is_door(a) && !is_door_top(a) {
                extra.push((above, one(a)));
                extra.push(((above.0, above.1 + 1, above.2), Vec::new()));
            }
            if is_plant(a) {
                extra.push((above, plant_drops(a, macroquad::rand::gen_range(0.0, 1.0))));
            }
            // Dogal agac en altindan baltayla kesildi: kesildigi yana, oyuncuya dogru devrilir
            let felled = if old_id == WOOD && is_axe(held) { cut_tree(&g.world, hit) } else { Vec::new() };
            if !felled.is_empty() {
                let dir = [g.player.pos.x - center.x, g.player.pos.z - center.z];
                if let Some(session) = self.net.session.as_mut() {
                    let cells = felled.iter().map(|c| ((c.0 - hit.0) as i8, (c.1 - hit.1) as i8, (c.2 - hit.2) as i8)).collect();
                    session.send_fell(hit, dir, cells);
                }
                g.falling.fell(&mut g.world, hit, Vec2::from_array(dir), &felled, Some(branch_sticks(held)));
            }
            // Giden bloklara tutunan mesaleler ve merdivenler (ustundeki ve yanlarindaki)
            for (from, facing) in felled.iter().chain([&hit]).flat_map(|c| (0..=4u8).map(move |facing| (*c, facing))) {
                let s = torch_support(facing);
                let c = (from.0 - s.0, from.1 - s.1, from.2 - s.2);
                let b = g.world.get(c.0, c.1, c.2);
                if matches!(b, TORCH | LADDER) && g.world.facing_of(c.0, c.1, c.2) == facing {
                    extra.push((c, one(b)));
                }
            }
        }
        for (c, drops) in extra {
            g.world.set(c.0, c.1, c.2, AIR);
            if let Some(session) = self.net.session.as_mut() {
                session.send_block(c.0, c.1, c.2, AIR);
            }
            let at = vec3(c.0 as f32, c.1 as f32, c.2 as f32);
            for (id, count) in drops.into_iter().filter(|_| !g.god_mode) {
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, id, count, 2.0, 0.4);
            }
        }
        // Kirilan sandigin icindekiler (sandik agla eslenir: sadece kiran sacar)
        if let Some(mut chest) = g.world.chests.remove(&hit) {
            for s in chest.drain() {
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), center, s.id, s.count, 3.0, 0.4);
            }
            g.world.unsaved_changes = true;
        }
        // Kirilan firinin icindekiler (her modda) yere sacilir. Firin icerigi
        // eslenmez: diger oyuncular kendi kopyalarini sacar (net.rs).
        if let Some(mut fur) = g.world.furnaces.remove(&hit) {
            for s in fur.drain() {
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), center, s.id, s.count, 3.0, 0.4);
            }
            g.world.unsaved_changes = true;
        }
        // Hayatta kalmada kirilan blok yere duser (bazi bloklar kazma ister)
        if !g.god_mode {
            if let Some(drop_id) = mined_drop(old_id, held) {
                if old_id == COAL_ORE {
                    g.xp += XP_COAL_ORE;
                }
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), center, drop_id, 1, 2.0, 0.4);
            }
            if is_branch(old_id) {
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), center, STICK, branch_sticks(held), 2.0, 0.4);
            }
            for (id, count) in plant_drops(old_id, macroquad::rand::gen_range(0.0, 1.0)) {
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), center, id, count, 2.0, 0.4);
            }
        }
        // Mod betikleri: blok kirma olayi (blok artik kirilmis durumda)
        if !self.scripts.is_empty() {
            self.run_scripts(f.front, |s, view| s.on_break(hit, old_id, view));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// y = 0 blogunun ustunde duran oyuncu: gercek oturma yuksekligi (blok ustu)
    const FEET: Vec3 = Vec3::new(0.0, RESTING_FEET_Y, 0.0);

    #[test]
    fn resting_player_frees_cell_under_feet_but_blocks_body() {
        assert!(!cell_hits_player((0, 0, 0), FEET)); // ayagin alti serbest
        assert!(cell_hits_player((0, 1, 0), FEET)); // govde hizasi kapali
        // Kenardan tasan takim arkadasinin altina kopru uzatilabilir
        let overhang = vec3(0.7, RESTING_FEET_Y, 0.0);
        assert!(!cell_hits_player((1, 0, 0), overhang));
        assert!(cell_hits_player((1, 1, 0), overhang));
        // Ag konumu biraz asagida gelse de (FEET_TOLERANCE icinde) ayagin alti serbest
        assert!(!cell_hits_player((0, 0, 0), vec3(0.0, RESTING_FEET_Y - 0.049, 0.0)));
    }

    #[test]
    fn body_and_head_cells_blocked() {
        assert!(cell_hits_player((0, 1, 0), FEET)); // bacak / govde
        assert!(cell_hits_player((0, 2, 0), FEET)); // kafa
        assert!(!cell_hits_player((0, 3, 0), FEET)); // kafanin ustu serbest
    }

    #[test]
    fn cell_under_feet_allowed() {
        assert!(!cell_hits_player((0, 0, 0), FEET));
        assert!(!cell_hits_player((0, -1, 0), FEET));
    }

    #[test]
    fn neighbours_and_touching_edges() {
        // Ortada duran oyuncu: yan ve capraz komsular serbest
        assert!(!cell_hits_player((1, 1, 0), FEET));
        assert!(!cell_hits_player((-1, 1, 0), FEET));
        assert!(!cell_hits_player((0, 1, 1), FEET));
        assert!(!cell_hits_player((1, 1, 1), FEET));
        // Kutu (pay dahil) komsu hucreye tam degiyor: serbest
        assert!(!cell_hits_player((1, 1, 0), vec3(0.1, FEET.y, 0.0)));
        // Biraz tasinca (pay icinde) kapali
        assert!(cell_hits_player((1, 1, 0), vec3(0.15, FEET.y, 0.0)));
        // Kosede duran oyuncu capraz hucreye tasar
        assert!(cell_hits_player((1, 1, 1), vec3(0.3, FEET.y, 0.3)));
        assert!(cell_hits_player((-1, 2, -1), vec3(-0.3, FEET.y, -0.3)));
    }

    #[test]
    fn aiming_at_players_respects_reach_blocks_and_crouch() {
        let eye = vec3(0.0, 1.62, 0.0);
        let east = vec3(1.0, 0.0, 0.0);
        let at = |x: f32, crouch: bool| (7u64, vec3(x, 0.0, 0.0), if crouch { CROUCH_HEIGHT } else { PLAYER_HEIGHT });
        // Ayakta, 2 blok ileride: vurulur (kutu yuzeyi 1.7)
        let hit = aimed_player(eye, east, [at(2.0, false)].into_iter(), None).unwrap();
        assert_eq!(hit.0, 7);
        assert!((hit.1 - 1.7).abs() < 1e-4);
        // Erim disi
        assert!(aimed_player(eye, east, [at(4.0, false)].into_iter(), None).is_none());
        // Arada blok varsa (blok daha yakin) vurulmaz
        assert!(aimed_player(eye, east, [at(2.0, false)].into_iter(), Some(1.0)).is_none());
        assert!(aimed_player(eye, east, [at(2.0, false)].into_iter(), Some(3.0)).is_some());
        // Comelen oyuncunun kafasinin ustunden (y 1.6) gecen isin: 1.5 boyda iska
        assert!(aimed_player(eye, east, [at(2.0, true)].into_iter(), None).is_none());
        // En yakin oyuncu secilir
        let two = [(1u64, vec3(3.0, 0.0, 0.0), PLAYER_HEIGHT), (2u64, vec3(1.5, 0.0, 0.0), PLAYER_HEIGHT)];
        assert_eq!(aimed_player(eye, east, two.into_iter(), None).unwrap().0, 2);
        // Arkadaki oyuncu vurulmaz
        assert!(aimed_player(eye, east, [at(-2.0, false)].into_iter(), None).is_none());
    }

    #[test]
    fn aiming_at_mobs_respects_reach_and_blocks() {
        let eye = vec3(0.0, 1.62, 0.0);
        let east = vec3(1.0, 0.0, 0.0);
        // Inek kutusu: 0.9 genis, 1.3 boy; ayagi x = 2'de
        let cow = |id: u64, x: f32| (id, vec3(x - 0.45, 0.5, -0.45), vec3(x + 0.45, 1.8, 0.45));
        let hit = aimed_mob(eye, east, [cow(4, 2.0)].into_iter(), None).unwrap();
        assert_eq!(hit.0, 4);
        assert!((hit.1 - 1.55).abs() < 1e-4);
        assert!(aimed_mob(eye, east, [cow(4, 6.0)].into_iter(), None).is_some(), "blok erimi icinde");
        assert!(aimed_mob(eye, east, [cow(4, 7.0)].into_iter(), None).is_none(), "erim disi");
        assert!(aimed_mob(eye, east, [cow(4, 2.0)].into_iter(), Some(1.0)).is_none(), "arada blok");
        assert_eq!(aimed_mob(eye, east, [cow(1, 3.0), cow(2, 1.5)].into_iter(), None).unwrap().0, 2);
        assert!(aimed_mob(eye, east, [cow(4, -2.0)].into_iter(), None).is_none(), "arkada");
    }

    #[test]
    fn jumping_player_blocks_cell_below_feet_only_when_inside() {
        // Havada (ayak y = 0.8): ayagin alti (y = 0 hucresinin ustu 0.5) serbest,
        // y = 1 hucresi icinde
        let feet = vec3(0.0, 0.8, 0.0);
        assert!(!cell_hits_player((0, 0, 0), feet));
        assert!(cell_hits_player((0, 1, 0), feet));
    }
}

#[cfg(test)]
mod water_tests {
    use super::*;

    /// Capa otlu cimeni tarla yapar, tohum bir kez ekilir, ekin hasada kadar buyur
    #[test]
    fn hoe_tills_and_seeds_are_planted_once() {
        let mut g = Game::new();
        let mut blocks = crate::world::gen_chunk_data(0, 0, 1.into()).blocks;
        blocks.iter_mut().for_each(|b| *b = AIR);
        g.world.accept_generated(0, 0, blocks);
        g.world.set(5, 30, 5, GRASS);
        g.world.set(5, 31, 5, SHORT_GRASS);
        g.god_mode = false;
        g.inventory = Inventory::new();
        g.inventory.add(SEEDS, 2);
        let seeds = |g: &Game| g.inventory.count_of(SEEDS);
        g.selected = (0..HOTBAR_SLOTS).find(|&s| g.inventory.selected_block(s) == Some(SEEDS)).unwrap();
        // Surulmemis yere ekilmez; tas surulmez
        farm(&mut g, None, (5, 30, 5), SEEDS);
        g.world.set(6, 30, 5, STONE);
        farm(&mut g, None, (6, 30, 5), WOODEN_HOE);
        assert_eq!((g.world.get(5, 30, 5), g.world.get(6, 30, 5), seeds(&g)), (GRASS, STONE, 2));
        // Ota bakarken de surer
        farm(&mut g, None, (5, 31, 5), WOODEN_HOE);
        assert_eq!((g.world.get(5, 30, 5), g.world.get(5, 31, 5)), (FARMLAND, AIR));
        farm(&mut g, None, (5, 30, 5), SEEDS);
        farm(&mut g, None, (5, 30, 5), SEEDS);
        assert_eq!((g.world.get(5, 31, 5), seeds(&g)), (WHEAT_YOUNG, 1));
        for _ in 0..1000 {
            for (c, id) in g.world.crops.tick(1.0) {
                g.world.set(c.0, c.1, c.2, id);
            }
        }
        assert_eq!(g.world.get(5, 31, 5), WHEAT_RIPE);
        assert!(g.world.crops.is_empty());
    }

    #[test]
    fn water_fills_connected_space_but_not_upward() {
        // 3x3x3 oyuk (0..3), ustunde hava; disi tas. Kirilan hucre (1, 2, 1).
        let get = |x: i32, y: i32, z: i32| {
            if (0..3).contains(&x) && (0..3).contains(&z) && (0..4).contains(&y) {
                AIR
            } else {
                STONE
            }
        };
        let cells = water_fill((1, 2, 1), get);
        assert_eq!(cells.len(), 27, "oyugun tamami dolar, ustundeki kat dolmaz");
        assert!(cells.iter().all(|c| c.1 <= 2));
        // Sinir: dev boslukta takilmaz
        let open = water_fill((0, 100, 0), |_, y, _| if y >= 0 { AIR } else { STONE });
        assert_eq!(open.len(), WATER_FILL_MAX);
    }

    #[test]
    fn placed_block_front_faces_the_viewer() {
        use crate::world::facing_tex_dir;
        // (bakis, ON dokusunun gorunmesi gereken dunya yonu)
        for (front, dir) in [(Vec3::Z, 5), (-Vec3::Z, 4), (Vec3::X, 3), (-Vec3::X, 2)] {
            let rot = facing_rot_toward_viewer(front);
            assert_eq!(facing_tex_dir(dir, rot), 4, "ON (+Z dokusu) {dir} yonunde");
            // Ust / alt degismez, arka ON'un karsisinda
            assert_eq!(facing_tex_dir(0, rot), 0);
            let back = match dir { 2 => 3, 3 => 2, 4 => 5, _ => 4 };
            assert_eq!(facing_tex_dir(back, rot), 5);
        }
        // Sag / sol: ON'a bakanin sagi acinimin SAG hucresi (+X dokusu, dir 2)
        let rot = facing_rot_toward_viewer(Vec3::Z); // ON -Z'de; bakan +Z'ye bakar, sagi -X
        assert_eq!(facing_tex_dir(3, rot), 2);
    }
}
