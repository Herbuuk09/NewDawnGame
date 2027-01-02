//! 3B dunya sahnesinin cizimi: gorunen chunk'larin secilmesi (culling),
//! siralanmasi ve GPU'da cizilmesi.
use super::render::{BlockAtlas, ChunkPass, ChunkRenderer, DrawItem, Frustum, GpuMesh, Picked, Probe, ShadowFrame, Pieces, TileRange, FAR_EVERY, NEAR_EVERY};
use super::render::pool::{edits, Batch};
use super::world::{chunk_d2, chunk_face_hidden, fade_value, region_span, ColumnCache, Hidden, HorizonMap, World, REGION_TILES, SPRIG_DIR};
use macroquad::miniquad;
use macroquad::prelude::*;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// F3 ekraninda gosterilen cizim istatistikleri
#[derive(Default, Clone, Copy)]
pub struct RenderStats {
    pub chunks: usize,
    /// Cizilen uzak arazi bolgeleri (8x8 chunk, en uzakta 32x32 chunk)
    pub regions: usize,
    pub lod_counts: [usize; 4],
    pub draw_calls: usize,
    pub vertices: usize,
    pub triangles: usize,
}

/// Hangi culling yontemleri acik
#[derive(Clone, Copy, PartialEq)]
pub struct Culling {
    pub frustum: bool,
    pub backface: bool,
    pub occlusion: bool,
    /// Yaprak bloklarinin yuzundeki yapraklar (yaprak kalitesi)
    pub sprigs: bool,
}

/// Yapraklar bu uzakliktan (blok) sonra cizilmez: pikselden ince kalirlar
const SPRIG_DISTANCE: f32 = 64.0;

/// Tepelerin arkasinda kalan chunk ve uzak bolgeler. Her karede degil, kamera
/// belirgin hareket edince ya da yarim saniyede bir, arka planda hesaplanir.
pub struct OcclusionCache {
    pub hidden: Hidden,
    /// Son hesabin gozu ve payi (blok)
    eye: Vec3,
    slack: f32,
    timer: f32,
    /// Gozun onceki karedeki yeri ve yumusatilmis hizi (blok / sn)
    last: Vec3,
    speed: f32,
    /// Dunyanin yukseklikleri ve ne kadar once alindigi (sn)
    map: Option<(Arc<HorizonMap>, f32)>,
    columns: ColumnCache,
    pending: Option<Receiver<Hidden>>,
}

impl OcclusionCache {
    pub fn new() -> Self {
        OcclusionCache {
            hidden: Hidden::default(),
            eye: Vec3::ZERO,
            slack: 0.0,
            timer: 0.0,
            last: Vec3::ZERO,
            speed: 0.0,
            map: None,
            columns: ColumnCache::default(),
            pending: None,
        }
    }

    pub fn clear(&mut self) {
        self.hidden = Hidden::default();
        self.pending = None;
        self.map = None;
        self.columns = ColumnCache::default();
        self.timer = f32::MAX; // sonraki karede hemen hesaplansin
    }

    pub fn update(
        &mut self,
        enabled: bool,
        world: &World,
        eye: Vec3,
        center: (i32, i32),
        radius: i32,
        dt: f32,
    ) {
        if !enabled {
            self.clear();
            return;
        }
        self.timer += dt;
        if let Some(done) = self.pending.as_ref().and_then(|p| p.try_recv().ok()) {
            self.hidden = done;
            self.pending = None;
        }
        let moved = eye.distance(self.eye);
        if moved > RESET {
            // Isinlanma ya da cok hizli ucus: eski sonuc artik gecersiz
            self.hidden = Hidden::default();
            self.pending = None;
        }
        // Pay hiza gore: dururken dar (yakindaki sirt da engel olur), kosarken genis
        let now = eye.distance(self.last) / dt.max(1e-3);
        self.last = eye;
        self.speed = if now > self.speed { now.min(100.0) } else { self.speed + (now - self.speed) * (dt * 6.0).min(1.0) };
        if let Some((_, age)) = self.map.as_mut() {
            *age += dt;
        }
        // Sonuc gelene kadar da pay asilmasin diye erken baslar
        if self.pending.is_none() && (self.timer > 0.5 || moved > self.slack * 0.4) {
            // Arazi goz kadar sik degismez: yukseklikler saniyede birkac kez alinir
            if self.map.as_ref().is_none_or(|(_, age)| *age > 0.25) {
                self.map = Some((Arc::new(HorizonMap::new(world, center.0, center.1, radius, &mut self.columns)), 0.0));
            }
            let Some(map) = self.map.as_ref().map(|m| m.0.clone()) else {
                return;
            };
            self.slack = (0.3 + self.speed * 0.12).min(4.0);
            let (slack, (tx, rx)) = (self.slack, channel());
            std::thread::spawn(move || tx.send(map.hidden(eye, slack)));
            self.pending = Some(rx);
            self.eye = eye;
            self.timer = 0.0;
        }
    }
}

/// Goz bundan cok ziplarsa (blok; isinlanma) eski sonuc hemen atilir
const RESET: f32 = 8.0;

/// Gorunen iki kare arasindaki gizli parca bu kadar indeksten kisaysa o da
/// cizilir: ayri bir cizim cagrisi o ucgenlerden pahalidir
const TILE_GAP: u32 = 600;

/// Karakterlerden sonra, bu sirayla cizilenler. Eriyen arazi neredeyse
/// saydamken de derinlik yazar: dolu sudan once cizilse arkasinda su kalmazdi.
/// Eriyen su da en son: once cizilse alttaki dolu suyu engellerdi.
pub struct LateItems<'a> {
    pub water: Vec<DrawItem<'a>>,
    pub fading: Vec<DrawItem<'a>>,
    pub fading_water: Vec<DrawItem<'a>>,
    /// `water`in ekranda kapladigi dortgen (-1..1)
    pub water_area: Option<[f32; 4]>,
    /// Onceki karenin secimi cizildi: suyu da oradan (`Selection::water`)
    pub kept: bool,
}

/// Secilen arazi, ekran kartinin istedigi halde. Hizli ekran kartinda kareler
/// arasinda kamera neredeyse oynamaz: secim birkac kare yeniden kullanilir.
pub struct Selection {
    /// Secim yapilirkenki (biraz genis) gorus alani, goz ve an
    view: Frustum,
    eye: Vec3,
    reach: f32,
    time: f64,
    /// Secimin bagli oldugu oteki seyler: dunya, chunk, yaricap, ayarlar, havuz
    of: (u32, (i32, i32), i32, Culling, u32),
    stats: RenderStats,
    opaque: Batch,
    cut: Batch,
    pub water: Batch,
    water_boxes: Vec<[Vec3; 2]>,
}

/// Secim en cok bu kadar sure (sn) ve goz bu kadar (blok) oynayana dek durur;
/// icinde agac ve bloklarin arkasinda diye atlanan parca varsa daha az
const KEEP_SECS: f64 = 0.03;
const KEEP_MOVE: f32 = 0.2;
const KEEP_MOVE_UNSEEN: f32 = 0.04;

impl Selection {
    /// `of`, `view` ve `eye` ile cizilecek kareye uyuyor mu
    pub fn fits(&self, world: &World, view: Mat4, eye: Vec3, center: (i32, i32), radius: i32, culling: Culling) -> bool {
        !world.fading()
            && get_time() - self.time < KEEP_SECS
            && self.eye.distance(eye) < self.reach
            && edits().is_some_and(|e| self.of == (world.id, center, radius, culling, e))
            && self.view.holds(view)
    }
}

/// Kutunun ekranda kapladigi dortgen (-1..1); gorunmuyorsa None. Dalga suyun
/// yuzunu oynatir: kutu biraz buyutulur.
fn box_on_screen(view: Mat4, [lo, hi]: [Vec3; 2]) -> Option<[f32; 4]> {
    let (lo, hi) = (lo - 0.6, hi + 0.6);
    let mut area = [1.0f32, 1.0, -1.0, -1.0];
    for i in 0..8 {
        let p = view * vec4([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2], 1.0);
        // Goz kutunun icinde ya da yaninda: her yere dusebilir
        if p.w < 0.05 {
            return Some([-1.0, -1.0, 1.0, 1.0]);
        }
        let (x, y) = ((p.x / p.w).clamp(-1.0, 1.0), (p.y / p.w).clamp(-1.0, 1.0));
        area = [area[0].min(x), area[1].min(y), area[2].max(x), area[3].max(y)];
    }
    (area[0] < area[2] && area[1] < area[3]).then_some(area)
}

/// Bolgenin gorunen karelerine degen ve `seen` olan parcalari `picked`e toplar
fn pick(picked: &mut Picked, mesh: &GpuMesh, tiles: u64, seen: impl Fn(&TileRange) -> bool) {
    picked.ranges.clear();
    for t in mesh.tiles.iter().filter(|t| t.tiles & tiles != 0 && seen(t)) {
        match picked.ranges.iter_mut().rev().find(|r| r.2 == t.water) {
            Some(r) if t.start - r.0 - r.1 <= TILE_GAP => r.1 = t.start + t.count - r.0,
            _ => picked.ranges.push((t.start, t.count, t.water)),
        }
    }
}

/// Yuzlerin yonu (`chunk_face_hidden` sirasiyla)
const FACING: [Vec3; 6] = [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];

/// Gorunen chunk'lari secer, siralar ve GPU'da cizer.
///
/// * Opak chunk'lar YAKINDAN UZAGA cizilir: ekran karti onde kalan yuzeyin
///   arkasindaki pikselleri (derinlik testiyle) boyamadan atar.
/// * Her chunk'in geometrisi tek tamponda; gorunen yonler arka arkaya geliyorsa
///   tek cagriyla cizilir (tampon chunk basina bir kez baglanir).
/// * `view_proj` ve `camera` NEYIN cizilecegini, `render` (matris, cizim koku,
///   goz) nereden cizilecegini soyler: oyun dondurulunca ayrilirlar.
/// * Su ve eriyen arazi burada CIZILMEZ, sirali doner: su, icindeki karakter,
///   esya ve bloklarin ustunu ortsun diye onlardan sonra (bkz. app/draw.rs).
pub fn draw_chunks<'a>(
    world: &'a World,
    renderer: &ChunkRenderer,
    atlas: &BlockAtlas,
    pass: Option<miniquad::RenderPass>,
    target_size: (u32, u32),
    view_proj: Mat4,
    render: (Mat4, Vec3, Vec3),
    camera: Vec3,
    center: (i32, i32),
    radius: i32,
    culling: Culling,
    occluded: &Hidden,
    probe: &mut Probe,
    light: &crate::render::SceneLight,
    shadow: &ShadowFrame,
    kept: &mut Option<Selection>,
) -> (RenderStats, LateItems<'a>) {
    let area = |boxes: &[[Vec3; 2]]| {
        boxes.iter().filter_map(|b| box_on_screen(render.0, b.map(|p| p - render.1))).reduce(|a, b| {
            [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
        })
    };
    if let Some(k) = kept {
        crate::render::timing::mark("arazi");
        for (batch, layer) in [(&k.opaque, ChunkPass::Opaque), (&k.cut, ChunkPass::Cut)] {
            renderer.draw(pass, target_size, render.0, render.1, atlas, Pieces::Kept(batch), layer, light, shadow, render.2, probe);
        }
        return (k.stats, LateItems { water: Vec::new(), fading: Vec::new(), fading_water: Vec::new(), water_area: area(&k.water_boxes), kept: true });
    }
    let mut stats = RenderStats::default();
    let (frustum, screen) = (Frustum::wider(view_proj), Frustum::from_matrix(view_proj));
    let radius_sq = radius * radius;
    let cam_x = camera.x - 8.0;
    let cam_z = camera.z - 8.0;

    // (kameraya uzaklik^2, chunk konumu, en yuksek nokta, mesh, bolgenin gorunen kareleri, detay gecisi, butunuyle ekranda mi)
    let mut visible: Vec<(f32, (i32, i32), i32, &GpuMesh, u64, f32, bool)> = Vec::with_capacity(world.chunks.len() / 2);
    for (&(cx, cz), c) in world.chunks.iter() {
        let Some(mesh) = c.mesh.as_ref() else {
            continue;
        };
        if !c.has_mesh() {
            continue;
        }
        // Ucuz testler once (uzaklik, frustum, occlusion); bolge aramalari
        // (iki HashMap aramasi) sadece onlardan gecen chunk'lar icin
        if chunk_d2(cx - center.0, cz - center.1) > radius_sq {
            continue;
        }
        let min = vec3(cx as f32 * 16.0 - 3.0, -1.0, cz as f32 * 16.0 - 3.0);
        let max = vec3(min.x + 21.0, c.max_y as f32 + 2.0, min.z + 21.0);
        let Some(crossed) = frustum.crossed(min, max).or((!culling.frustum).then_some(u8::MAX)) else {
            continue;
        };
        let whole = crossed == 0 && screen.aabb_inside(min, max);
        if culling.occlusion && occluded.chunks.contains(&(cx, cz)) {
            continue;
        }
        // Yerini hazir bir uzak bolge mesh'i aldiysa (silinmeyi bekliyor) cizme
        let taken = world.chunk_taken(cx, cz);
        if taken >= 1.0 {
            continue;
        }
        stats.chunks += 1;
        stats.lod_counts[(c.mesh_lod as usize).min(3)] += 1;
        let ddx = cx as f32 * 16.0 - cam_x;
        let ddz = cz as f32 * 16.0 - cam_z;
        visible.push((ddx * ddx + ddz * ddz, (cx, cz), c.max_y, mesh, 0, fade_value(world.fade.progress(c.born), taken), whole));
    }
    // Uzak arazi bolgeleri: aktif olanlar ve oyuncu yaklastiginda chunk'lari
    // hazirlanana kadar pasif olanlar. Yerini hazir buyuk bolgesi alan kucuk
    // bolge (silinmeyi bekliyor) cizilmez.
    for (&rk, r) in world.regions.iter() {
        let Some(mesh) = r.mesh.as_ref() else {
            continue;
        };
        let (rx, rz) = (rk.0, rk.1);
        let size = region_span(rk) as f32 * 16.0;
        let (x0, z0) = (rx as f32 * size, rz as f32 * size);
        let (min, max) = (vec3(x0 - 3.0, -1.0, z0 - 3.0), vec3(x0 + size + 3.0, r.max_y as f32 + 2.0, z0 + size + 3.0));
        let Some(crossed) = frustum.crossed(min, max).or((!culling.frustum).then_some(u8::MAX)) else {
            continue;
        };
        let taken = world.region_taken(rk);
        if taken >= 1.0 {
            continue;
        }
        let mut tiles = !occluded.regions.get(&rk).copied().filter(|_| culling.occlusion).unwrap_or(0);
        // Butunuyle ekranda olan bolgenin karelerine tek tek bakilmaz
        let whole = crossed == 0 && screen.aabb_inside(min, max);
        if culling.frustum && crossed != 0 {
            let step = size / REGION_TILES as f32;
            for i in 0..REGION_TILES * REGION_TILES {
                let (x, z) = (x0 + (i % REGION_TILES) as f32 * step, z0 + (i / REGION_TILES) as f32 * step);
                if tiles >> i & 1 == 1 && !frustum.visible_past(crossed, vec3(x - 3.0, -1.0, z - 3.0), vec3(x + step + 3.0, r.max_y as f32 + 2.0, z + step + 3.0)) {
                    tiles &= !(1 << i);
                }
            }
        }
        if tiles == 0 {
            continue;
        }
        stats.regions += 1;
        let ddx = x0 + size * 0.5 - camera.x;
        let ddz = z0 + size * 0.5 - camera.z;
        // Bolge mesh'inin yonu karisiktir (255): yon culling'i uygulanmaz
        visible.push((ddx * ddx + ddz * ddz, (rx, rz), r.max_y, mesh, tiles, fade_value(world.fade.progress(r.born), taken), whole));
    }
    // Yerini yenisi alan, erimekte olan mesh'ler
    for g in &world.ghosts {
        let (x0, z0, size) = (g.corner.0 as f32, g.corner.1 as f32, g.size as f32);
        let (min, max) = (vec3(x0 - 3.0, -1.0, z0 - 3.0), vec3(x0 + size + 3.0, g.max_y as f32 + 2.0, z0 + size + 3.0));
        if culling.frustum && !frustum.aabb_visible(min, max) {
            continue;
        }
        let d = vec2(x0 + size * 0.5 - camera.x, z0 + size * 0.5 - camera.z);
        let at = (g.corner.0.div_euclid(16), g.corner.1.div_euclid(16));
        visible.push((d.length_squared(), at, g.max_y, &g.mesh, u64::MAX, fade_value(1.0, world.fade.progress(g.born)), false));
    }
    visible.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut opaque: Vec<DrawItem> = Vec::with_capacity(visible.len() * 2);
    let mut water: Vec<DrawItem> = Vec::new();
    let mut unseen_any = false;
    for &(near, (cx, cz), max_y, mesh, tiles, fade, whole) in &visible {
        // Sayim sirasi gelen mesh'in butun parcalari ayri cizilir; obur
        // karelerde yalnizca gorunenler. Ekrandan tasanin gorunmeyen yani da
        // olabilir: sayilmaz.
        let half = if mesh.tiles.is_empty() { 8.0 } else { 64.0 };
        let gap = (near.sqrt() - half * std::f32::consts::SQRT_2).max(0.0);
        let every = if mesh.tiles.is_empty() { NEAR_EVERY } else { FAR_EVERY };
        // Su varliklardan sonra cizilir, onunden gecen bir hayvan sonucu degistirir:
        // hep sorulur. Opak araziyi yalnizca arazi orter: cevap belliyse sorulmaz.
        let due = whole && fade == 0.0 && probe.turn(mesh.id, every, gap);
        let ask = due && probe.unsettled(mesh.id, every);
        let part = |start: u32, len: u32, cut: bool, probe: bool| DrawItem { mesh, start, count: len, fade, probe, cut };
        let unseen = probe.unseen(mesh.id, gap);
        unseen_any |= unseen.near(camera);
        let seen = |d: &DrawItem| d.probe || fade > 0.0 || !unseen.hide(d, camera);
        if !mesh.tiles.is_empty() {
            if !due && fade == 0.0 {
                let mut picked = mesh.picked.borrow_mut();
                let fresh = picked.tiles == tiles && picked.unseen == unseen.version && (unseen.version == 0 || picked.eye.distance_squared(camera) < 0.0001);
                if !fresh {
                    pick(&mut picked, mesh, tiles, |t| !unseen.hide(&part(t.start, t.count, false, false), camera));
                    (picked.tiles, picked.unseen, picked.eye) = (tiles, unseen.version, camera);
                }
                for &(start, count, is_water) in &picked.ranges {
                    let list = if is_water { &mut water } else { &mut opaque };
                    list.push(part(start, count, mesh.cut && !is_water, false));
                }
                continue;
            }
            for t in mesh.tiles.iter().filter(|t| t.tiles & tiles != 0) {
                let item = part(t.start, t.count, mesh.cut && !t.water, if t.water { due } else { ask });
                if !seen(&item) {
                    continue;
                }
                let list = if t.water { &mut water } else { &mut opaque };
                match list.last_mut().filter(|_| !item.probe) {
                    Some(d) if std::ptr::eq(d.mesh, mesh) && t.start - d.start - d.count <= TILE_GAP => d.count = t.start + t.count - d.start,
                    _ => list.push(item),
                }
            }
            continue;
        }
        water.extend(mesh.water.map(|r| part(r.start, r.count, false, due)).filter(seen));
        // Gorunen yonleri topla; arka arkaya gelen araliklar birlesir
        let mut pending: Option<DrawItem> = None;
        for r in &mesh.opaque {
            if r.dir == SPRIG_DIR && (!culling.sprigs || near > SPRIG_DISTANCE * SPRIG_DISTANCE) {
                continue;
            }
            let hidden = culling.backface && r.dir < 6 && chunk_face_hidden(r.dir, cx, cz, max_y, camera + FACING[r.dir as usize] * KEEP_MOVE);
            if hidden {
                continue;
            }
            match &mut pending {
                Some(d) if d.start + d.count == r.start && d.cut == r.cut => d.count += r.count,
                _ => opaque.extend(pending.replace(part(r.start, r.count, r.cut, ask)).filter(seen)),
            }
        }
        opaque.extend(pending.filter(seen));
    }
    water.reverse();

    for item in opaque.iter().chain(water.iter()) {
        stats.draw_calls += 1;
        stats.triangles += item.count as usize / 3;
    }
    let (fading, opaque): (Vec<DrawItem>, Vec<DrawItem>) = opaque.into_iter().partition(|i| i.fade > 0.0);
    let (cut, opaque): (Vec<DrawItem>, Vec<DrawItem>) = opaque.into_iter().partition(|i| i.cut);
    stats.vertices = visible.iter().map(|v| v.3.vertex_count).sum();
    // Gorunurluk mutlak matrisle; cizim kameraya yakin koke gore (bkz. ChunkRenderer::draw)
    crate::render::timing::mark("arazi");
    let [opaque, cut] = [(&opaque, ChunkPass::Opaque), (&cut, ChunkPass::Cut)]
        .map(|(items, layer)| renderer.draw(pass, target_size, render.0, render.1, atlas, Pieces::Fresh(items), layer, light, shadow, render.2, probe));
    let (fading_water, water): (Vec<DrawItem>, Vec<DrawItem>) = water.into_iter().partition(|i| i.fade > 0.0);
    let water_boxes: Vec<[Vec3; 2]> = water.iter().filter_map(|i| i.mesh.water_box).collect();
    let water_area = area(&water_boxes);
    *kept = edits().filter(|_| fading.is_empty() && fading_water.is_empty()).map(|e| Selection {
        view: frustum,
        eye: camera,
        reach: if unseen_any { KEEP_MOVE_UNSEEN } else { KEEP_MOVE },
        time: get_time(),
        of: (world.id, center, radius, culling, e),
        stats,
        opaque,
        cut,
        water: Batch::default(),
        water_boxes,
    });
    (stats, LateItems { water, fading, fading_water, water_area, kept: false })
}

/// Golge haritasinin kapsadigi butun mesh'ler (kamera arkasindakiler ve
/// gorunmeyenler de golge dusurur). `rel`: cizim koku.
pub fn draw_chunk_shadows(
    world: &World,
    renderer: &ChunkRenderer,
    atlas: &BlockAtlas,
    pass: miniquad::RenderPass,
    frame: &ShadowFrame,
    rel: Vec3,
) {
    for cascade in frame.bare() {
        crate::render::timing::mark(if cascade == 0 { "golge_uzak" } else { "golge_yakin" });
        let frustum = Frustum::from_matrix(frame.cascade(cascade));
        let mut meshes: Vec<&GpuMesh> = Vec::new();
        let inside = |x0: f32, z0: f32, size: f32, max_y: i32| {
            let min = vec3(x0 - 3.0, -1.0, z0 - 3.0) - rel;
            frustum.aabb_visible(min, vec3(x0 + size + 3.0, max_y as f32 + 2.0, z0 + size + 3.0) - rel)
        };
        for (&(cx, cz), c) in world.chunks.iter() {
            // Uzak arazinin (dusuk detay) yuzleri golge dusurmez
            if let Some(mesh) = c.mesh.as_ref().filter(|m| m.casts && c.has_mesh()) {
                if inside(cx as f32 * 16.0, cz as f32 * 16.0, 16.0, c.max_y) && !world.region_covers(cx, cz) {
                    meshes.push(mesh);
                }
            }
        }
        renderer.draw_shadow(pass, frame, rel, atlas, &meshes, cascade);
    }
}
