use super::*;
use super::lod::{build_lod_mesh, build_region};
use super::mesh::{build_full_mesh_facing, pack_geometry, Facings};
use super::terrain::{chunk_bounds, procedural_bounds};

/// Oyuncu baslarken etrafini senkron hazirla (dusmesin / duvara gomulmesin)
pub fn prepare_area(
    world: &mut World,
    pcx: i32,
    pcz: i32,
    r: i32,
) {
    for dz in -(r + 1)..=(r + 1) {
        for dx in -(r + 1)..=(r + 1) {
            let (cx, cz) = (pcx + dx, pcz + dz);
            if !world.is_full(cx, cz) {
                let data = gen_chunk_data(cx, cz, world.terrain());
                world.accept_generated(cx, cz, data.blocks);
            }
        }
    }
    for dz in -r..=r {
        for dx in -r..=r {
            mesh_full_sync(world, pcx + dx, pcz + dz);
        }
    }
}

/// `prepare_area` ile ayni isi kare kare yapar: yukleme ekrani ilerleme
/// cubugunu gosterebilsin ve pencere donmasin.
pub struct AreaLoader {
    generate: Vec<(i32, i32)>,
    mesh: Vec<(i32, i32)>,
    total: usize,
    done: usize,
}

impl AreaLoader {
    pub fn new(pcx: i32, pcz: i32, r: i32) -> Self {
        let ring = |r: i32| {
            let mut cells: Vec<(i32, i32)> = (-r..=r)
                .flat_map(|dz| (-r..=r).map(move |dx| (pcx + dx, pcz + dz)))
                .collect();
            // Ortadan disa dogru: ilk once oyuncunun durdugu yer hazir olsun
            cells.sort_by_key(|(x, z)| (x - pcx).abs().max((z - pcz).abs()));
            cells
        };
        let generate = ring(r + 1);
        let mesh = ring(r);
        let total = generate.len() + mesh.len();
        AreaLoader {
            generate,
            mesh,
            total,
            done: 0,
        }
    }

    /// `budget` suresince calisir. Bittiyse true.
    pub fn step(
        &mut self,
        world: &mut World,
        budget: std::time::Duration,
    ) -> bool {
        let started = std::time::Instant::now();
        while started.elapsed() < budget {
            if self.done < self.generate.len() {
                let (cx, cz) = self.generate[self.done];
                if !world.is_full(cx, cz) {
                    let data = gen_chunk_data(cx, cz, world.terrain());
                    world.accept_generated(cx, cz, data.blocks);
                }
            } else if self.done < self.total {
                let (cx, cz) = self.mesh[self.done - self.generate.len()];
                mesh_full_sync(world, cx, cz);
            } else {
                return true;
            }
            self.done += 1;
        }
        self.done >= self.total
    }

    pub fn progress(&self) -> f32 {
        if self.total == 0 {
            1.0
        } else {
            self.done as f32 / self.total as f32
        }
    }

    /// Ekranda gosterilecek asama
    pub fn phase(&self) -> &'static str {
        if self.done < self.generate.len() {
            "Arazi üretiliyor"
        } else if self.done < self.total {
            "Bloklar yerleştiriliyor"
        } else {
            "Hazır"
        }
    }
}

/// Tam detay mesh'ini ana thread'de hemen uret (blok kirma/koyma geri bildirimi icin)
pub fn mesh_full_sync(
    world: &mut World,
    cx: i32,
    cz: i32,
) -> bool {
    let Some(vol) = world.padded_volume(cx, cz) else {
        return false;
    };
    let max_y = world.chunks[&(cx, cz)].max_y;
    let facing = world.chunk_facings(cx, cz);
    let geometry = pack_geometry(build_full_mesh_facing(&vol, cx, cz, max_y, &facing, world.terrain()));
    world.install_mesh(cx, cz, geometry, 0);
    true
}

// ======================= ARKA PLAN ISCILERI =======================
pub enum MeshSource {
    /// Tam detay icin komsu kenarli hacim ve chunk'taki yonlu bloklar
    Padded(Vec<u8>, Facings),
    /// Degistirilmis chunk'in blok verisi (LOD icin)
    Blocks(Vec<u8>),
    /// Degistirilmemis chunk: yuzey seed'den hesaplanir
    Procedural,
}

pub struct MeshJob {
    pub(super) world_id: u32,
    pub(super) terrain: Terrain,
    pub(super) cx: i32,
    pub(super) cz: i32,
    pub(super) version: u32,
    pub(super) lod: u8,
    pub(super) max_y: i32,
    pub(super) leaf_quality: usize,
    pub(super) source: MeshSource,
}

/// Uzak arazi bolgesi: bolgenin butun chunk'larinin LOD mesh'i tek geometride
pub struct RegionJob {
    pub(super) world_id: u32,
    pub(super) terrain: Terrain,
    pub(super) rk: RegionKey,
    pub(super) version: u32,
    /// Detay seviyesi 1..MAX_LOD (LOD adimi 2 / 4 / 8 / 16 blok)
    pub(super) lod: u8,
    pub(super) leaf_quality: usize,
    /// Oyuncunun degistirdigi chunk'lar (RLE); digerleri seed'den
    pub(super) modified: Vec<((i32, i32), Vec<u8>)>,
}

pub(super) enum Job {
    Gen { world_id: u32, terrain: Terrain, cx: i32, cz: i32 },
    Mesh(MeshJob),
    Region(RegionJob),
}

pub(super) enum JobResult {
    Gen {
        world_id: u32,
        cx: i32,
        cz: i32,
        blocks: Vec<u8>,
        ms: f32,
    },
    Mesh {
        world_id: u32,
        cx: i32,
        cz: i32,
        version: u32,
        lod: u8,
        output: PackedGeometry,
        bounds: Option<(i32, i32)>,
        ms: f32,
    },
    Region {
        world_id: u32,
        rk: RegionKey,
        version: u32,
        lod: u8,
        output: PackedGeometry,
        /// En yuksek nokta ve karelerin yukseklikleri
        bounds: (i32, Vec<TileBounds>),
        ms: f32,
    },
}

pub(super) fn run_job(job: Job) -> JobResult {
    let started = Instant::now();
    match job {
        Job::Region(job) => {
            let (output, bounds) = build_region(&job);
            JobResult::Region {
                world_id: job.world_id,
                rk: job.rk,
                version: job.version,
                lod: job.lod,
                output,
                bounds,
                ms: started.elapsed().as_secs_f32() * 1000.0,
            }
        }
        Job::Gen {
            world_id,
            terrain,
            cx,
            cz,
        } => {
            let data = gen_chunk_data(cx, cz, terrain);
            JobResult::Gen {
                world_id,
                cx,
                cz,
                blocks: data.blocks,
                ms: started.elapsed().as_secs_f32() * 1000.0,
            }
        }
        Job::Mesh(job) => {
            let (output, bounds) = match (&job.source, job.lod) {
                (MeshSource::Padded(vol, facing), 0) => (build_full_mesh_facing(vol, job.cx, job.cz, job.max_y, facing, job.terrain), None),
                (source, lod) => {
                    let blocks = match source {
                        MeshSource::Blocks(b) => Some(b.as_slice()),
                        _ => None,
                    };
                    let step = LOD_STEPS[(lod as usize).clamp(1, MAX_LOD as usize)];
                    let output = build_lod_mesh(blocks, job.cx, job.cz, job.terrain, step, job.leaf_quality);
                    let bounds = match blocks {
                        Some(b) => chunk_bounds(b),
                        None => procedural_bounds(job.cx, job.cz, job.terrain),
                    };
                    (output, Some(bounds))
                }
            };
            JobResult::Mesh {
                world_id: job.world_id,
                cx: job.cx,
                cz: job.cz,
                version: job.version,
                lod: job.lod,
                // Paketleme burada (iscide): ana thread sadece GPU'ya yukler
                output: pack_geometry(output),
                bounds,
                ms: started.elapsed().as_secs_f32() * 1000.0,
            }
        }
    }
}
