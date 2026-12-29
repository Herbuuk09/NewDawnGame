//! 3B dunya sahnesinin cizimi: gorunen chunk'larin secilmesi (culling),
//! siralanmasi ve GPU'da cizilmesi.
use super::render::{BlockAtlas, ChunkPass, ChunkRenderer, DrawItem, Frustum, GpuMesh, ShadowFrame};
use super::world::{chunk_face_hidden, compute_occlusion, region_span, FastSet, World, SPRIG_DIR};
use macroquad::miniquad;
use macroquad::prelude::*;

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
#[derive(Clone, Copy)]
pub struct Culling {
    pub frustum: bool,
    pub backface: bool,
    pub occlusion: bool,
    /// Yaprak bloklarinin yuzundeki yapraklar (yaprak kalitesi)
    pub sprigs: bool,
}

/// Yapraklar bu uzakliktan (blok) sonra cizilmez: pikselden ince kalirlar
const SPRIG_DISTANCE: f32 = 64.0;

/// Tepelerin arkasinda kalan chunk listesi. Her karede degil, kamera
/// belirgin hareket edince ya da yarim saniyede bir yeniden hesaplanir.
pub struct OcclusionCache {
    pub hidden: FastSet<(i32, i32)>,
    eye: Vec3,
    timer: f32,
}

impl OcclusionCache {
    pub fn new() -> Self {
        OcclusionCache {
            hidden: FastSet::default(),
            eye: Vec3::ZERO,
            timer: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.hidden.clear();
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
            self.hidden.clear();
            return;
        }
        self.timer += dt;
        if self.timer > 0.5 || (eye - self.eye).length() > 2.0 {
            self.hidden = compute_occlusion(world, eye, center.0, center.1, radius);
            self.eye = eye;
            self.timer = 0.0;
        }
    }
}

/// Gorunen chunk'lari secer, siralar ve GPU'da cizer.
///
/// * Opak chunk'lar YAKINDAN UZAGA cizilir: ekran karti onde kalan yuzeyin
///   arkasindaki pikselleri (derinlik testiyle) boyamadan atar.
/// * Her chunk'in geometrisi tek tamponda; gorunen yonler arka arkaya geliyorsa
///   tek cagriyla cizilir (tampon chunk basina bir kez baglanir).
/// * Su burada CIZILMEZ, uzaktan yakina sirali doner: icindeki karakter, esya
///   ve bloklarin ustunu ortmesi icin onlardan sonra cizilir (bkz. app/draw.rs).
pub fn draw_chunks<'a>(
    world: &'a World,
    renderer: &ChunkRenderer,
    atlas: &BlockAtlas,
    pass: Option<miniquad::RenderPass>,
    target_size: (u32, u32),
    view_proj: Mat4,
    render: (Mat4, Vec3),
    camera: Vec3,
    center: (i32, i32),
    radius: i32,
    culling: Culling,
    occluded: &FastSet<(i32, i32)>,
    light: &crate::render::SceneLight,
    shadow: &ShadowFrame,
) -> (RenderStats, Vec<DrawItem<'a>>) {
    let mut stats = RenderStats::default();
    let frustum = Frustum::from_matrix(view_proj);
    let radius_sq = radius * radius;
    let cam_x = camera.x - 8.0;
    let cam_z = camera.z - 8.0;

    // (kameraya uzaklik^2, chunk konumu, mesh)
    let mut visible: Vec<(f32, (i32, i32), i32, &GpuMesh)> = Vec::with_capacity(world.chunks.len() / 2);
    for (&(cx, cz), c) in world.chunks.iter() {
        let Some(mesh) = c.mesh.as_ref() else {
            continue;
        };
        if !c.has_mesh() {
            continue;
        }
        // Ucuz testler once (uzaklik, frustum, occlusion); bolge aramalari
        // (iki HashMap aramasi) sadece onlardan gecen chunk'lar icin
        let dx = cx - center.0;
        let dz = cz - center.1;
        if dx * dx + dz * dz > radius_sq {
            continue;
        }
        if culling.frustum {
            let min = vec3(cx as f32 * 16.0 - 3.0, -1.0, cz as f32 * 16.0 - 3.0);
            let max = vec3(
                cx as f32 * 16.0 + 18.0,
                c.max_y as f32 + 2.0,
                cz as f32 * 16.0 + 18.0,
            );
            if !frustum.aabb_visible(min, max) {
                continue;
            }
        }
        if culling.occlusion && occluded.contains(&(cx, cz)) {
            continue;
        }
        // Yerini hazir bir uzak bolge mesh'i aldiysa (silinmeyi bekliyor) cizme
        if world.region_covers(cx, cz) {
            continue;
        }
        stats.chunks += 1;
        stats.lod_counts[(c.mesh_lod as usize).min(3)] += 1;
        let ddx = cx as f32 * 16.0 - cam_x;
        let ddz = cz as f32 * 16.0 - cam_z;
        visible.push((ddx * ddx + ddz * ddz, (cx, cz), c.max_y, mesh));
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
        if culling.frustum {
            let min = vec3(x0 - 3.0, -1.0, z0 - 3.0);
            let max = vec3(x0 + size + 3.0, r.max_y as f32 + 2.0, z0 + size + 3.0);
            if !frustum.aabb_visible(min, max) {
                continue;
            }
        }
        if world.region_replaced(rk) {
            continue;
        }
        stats.regions += 1;
        let ddx = x0 + size * 0.5 - camera.x;
        let ddz = z0 + size * 0.5 - camera.z;
        // Bolge mesh'inin yonu karisiktir (255): yon culling'i uygulanmaz
        visible.push((ddx * ddx + ddz * ddz, (rx, rz), r.max_y, mesh));
    }
    visible.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut opaque: Vec<DrawItem> = Vec::with_capacity(visible.len() * 2);
    for &(near, (cx, cz), max_y, mesh) in &visible {
        // Gorunen yonleri topla; arka arkaya gelen araliklar birlesir
        let mut pending: Option<(u32, u32)> = None;
        for r in &mesh.opaque {
            if r.dir == SPRIG_DIR && (!culling.sprigs || near > SPRIG_DISTANCE * SPRIG_DISTANCE) {
                continue;
            }
            let hidden = culling.backface && r.dir < 6 && chunk_face_hidden(r.dir, cx, cz, max_y, camera);
            if hidden {
                continue;
            }
            pending = match pending {
                Some((start, count)) if start + count == r.start => Some((start, count + r.count)),
                Some((start, count)) => {
                    opaque.push(DrawItem { mesh, start, count });
                    Some((r.start, r.count))
                }
                None => Some((r.start, r.count)),
            };
        }
        if let Some((start, count)) = pending {
            opaque.push(DrawItem { mesh, start, count });
        }
    }
    let water: Vec<DrawItem> = visible
        .iter()
        .rev()
        .filter_map(|&(_, _, _, mesh)| {
            mesh.water.map(|r| DrawItem {
                mesh,
                start: r.start,
                count: r.count,
            })
        })
        .collect();

    for item in opaque.iter().chain(water.iter()) {
        stats.draw_calls += 1;
        stats.triangles += item.count as usize / 3;
    }
    stats.vertices = visible.iter().map(|v| v.3.vertex_count).sum();
    // Gorunurluk mutlak matrisle; cizim kameraya yakin koke gore (bkz. ChunkRenderer::draw)
    renderer.draw(pass, target_size, render.0, render.1, atlas, &opaque, ChunkPass::Opaque, light, shadow, camera - render.1);
    (stats, water)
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
    for cascade in 0..crate::render::CASCADES {
        let frustum = Frustum::from_matrix(frame.cascade(cascade));
        let mut meshes: Vec<&GpuMesh> = Vec::new();
        let inside = |x0: f32, z0: f32, size: f32, max_y: i32| {
            let min = vec3(x0 - 3.0, -1.0, z0 - 3.0) - rel;
            frustum.aabb_visible(min, vec3(x0 + size + 3.0, max_y as f32 + 2.0, z0 + size + 3.0) - rel)
        };
        for (&(cx, cz), c) in world.chunks.iter() {
            if let Some(mesh) = c.mesh.as_ref().filter(|_| c.has_mesh()) {
                if inside(cx as f32 * 16.0, cz as f32 * 16.0, 16.0, c.max_y) && !world.region_covers(cx, cz) {
                    meshes.push(mesh);
                }
            }
        }
        for (&rk, r) in world.regions.iter() {
            let size = region_span(rk) as f32 * 16.0;
            if let Some(mesh) = r.mesh.as_ref() {
                if inside(rk.0 as f32 * size, rk.1 as f32 * size, size, r.max_y) && !world.region_replaced(rk) {
                    meshes.push(mesh);
                }
            }
        }
        renderer.draw_shadow(pass, frame, rel, atlas, &meshes, cascade);
    }
}
