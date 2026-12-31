use super::*;
use super::jobs::{mesh_full_sync, run_job, Job, JobResult, MeshJob, MeshSource, RegionJob};
use super::store::{next_region_version, Region};

/// Bolgenin detay seviyesi: en yakin chunk'inin LOD'u. 0 = bolge degil (icinde
/// tam detay chunk var ya da ufkun disinda): chunk'lar tek tek islenir.
fn region_lod(rk: RegionKey, pcx: i32, pcz: i32, p: &StreamParams) -> u8 {
    if !p.lod_enabled {
        return 0;
    }
    let d2 = region_near_d2(rk, pcx, pcz);
    if d2 > p.radius * p.radius {
        return 0;
    }
    lod_level(d2, p.view, true, p.lod_distance, p.detail_radius)
}

/// Buyuk bolge uzak halkada mi: butun chunk'lari en kaba LOD'da, tek mesh
fn big_active(bk: RegionKey, pcx: i32, pcz: i32, p: &StreamParams) -> bool {
    region_lod(bk, pcx, pcz, p) >= MAX_LOD
}

/// Kucuk bolge uzak arazide mi (tek mesh olarak cizilir). Buyuk bolgesi uzak
/// halkadaysa onun mesh'i cizer.
fn region_is_far(rk: RegionKey, pcx: i32, pcz: i32, p: &StreamParams) -> bool {
    region_lod(rk, pcx, pcz, p) > 0 && !big_active(region_parent(rk), pcx, pcz, p)
}

/// Chunk tek tek degil bir bolge mesh'iyle mi cizilir
fn chunk_in_region(cx: i32, cz: i32, pcx: i32, pcz: i32, p: &StreamParams) -> bool {
    region_is_far(region_of(cx, cz), pcx, pcz, p) || big_active(big_region_of(cx, cz), pcx, pcz, p)
}

/// Chunk'in bolge mesh'i yerine tek tek islenebilecegi en buyuk uzaklik (chunk).
/// Bolgenin en yakin chunk'i tam detay sinirini gectiyse bolge uzak sayilir;
/// bolgenin icinde chunk ile en yakin nokta arasi en fazla (REGION-1)*kok2.
fn chunk_scan_limit(p: &StreamParams) -> i32 {
    if p.lod_enabled {
        p.view + REGION + 2
    } else {
        i32::MAX
    }
}

/// Chunk akisi icin ayarlar
pub struct StreamParams {
    /// Tam detay yaricapi (chunk)
    pub view: i32,
    /// Toplam cizim yaricapi (tam detay + LOD halkasi)
    pub radius: i32,
    pub lod_enabled: bool,
    pub lod_distance: i32,
    /// Ekran cozunurlugune gore tam detayin anlamli oldugu yaricap
    /// (bkz. full_detail_radius): uzak LOD seviyeleri bunun katlarina gore secilir.
    pub detail_radius: i32,
    pub leaf_quality: usize,
    /// 0 = dusuk, 1 = orta, 2 = yuksek yukleme hizi
    pub loading_speed: usize,
}

/// Chunk'in hangi detayla cizilecegi: 0 = tam detay, 1..3 = giderek dusuk detay
/// Bir blogun ekranda en az kac piksel kaldigi yere kadar tam detay cizilir.
/// Daha kucukken (uzakta) tam detay ile LOD ayni gorunur ama tam detay mesh'i
/// cok daha fazla bellek ve cizim ister.
pub const DETAIL_MIN_PIXELS: f32 = 3.0;

/// Ic cizim yuksekligine (piksel) ve gorus acisina gore tam detayin anlamli
/// oldugu yaricap (chunk). 45 derecede: 720p'de 19, 1440p'de (Kalite) 37 chunk.
/// Gorus acisi genisledikce bloklar ekranda kuculur, yaricap da kisalir.
pub fn full_detail_radius(render_height: u32, fov_deg: f32) -> i32 {
    let fov = fov_deg.clamp(10.0, 170.0).to_radians();
    let blocks = render_height as f32 / (2.0 * (fov * 0.5).tan() * DETAIL_MIN_PIXELS);
    ((blocks / 16.0).ceil() as i32).max(8)
}

/// Tam detay yaricapini ekranda gorulebilen detayla sinirlar; kesilen kisim
/// LOD halkasina eklenir: ufuk (toplam gorus) hic degismez.
/// LOD kapaliysa oyuncunun secimine dokunulmaz.
pub fn cap_full_detail(view: i32, lod: i32, lod_enabled: bool, render_height: u32, fov_deg: f32) -> (i32, i32) {
    if !lod_enabled {
        // LOD olmadan her chunk tam detay: 256'lik gorus 200 bin chunk demek.
        // Eski en buyuk deger (64) ust sinir.
        return (view.min(MAX_FULL_WITHOUT_LOD), lod);
    }
    let full = view.min(full_detail_radius(render_height, fov_deg));
    (full, lod + (view - full))
}

/// Ekrana gore kabalasan LOD seviyeleri bu toplam yaricaptan (chunk) sonra
/// devreye girer (eski normal en buyuk ayar: 32 + 32)
pub const PIXEL_LOD_FROM_RADIUS: i32 = 64;

/// LOD kapaliyken tam detay yaricapinin ust siniri (chunk)
pub const MAX_FULL_WITHOUT_LOD: i32 = 64;

/// Chunk'in hangi detayla cizilecegi: 0 = tam detay, 1..MAX_LOD giderek dusuk.
/// LOD halkasi uce bolunur (1..3). Ayrica bir hucre (2^k blok) ekranda, tam
/// detay sinirindaki bir bloktan (`detail_r`, bkz. full_detail_radius) buyuk
/// gorunmeyecek kadar uzaktaysa daha kaba seviyeye gecilir; en kaba (MAX_LOD,
/// 16'lik hucre) sadece bu yolla. Bu kural sadece toplam yaricap
/// PIXEL_LOD_FROM_RADIUS'u gecince uygulanir: normal mesafelerde (32 + 32'ye
/// kadar) davranis eskisiyle birebir ayni. Cok buyuk LOD mesafesinde (256)
/// halkanin ilk ucte biri yuzlerce chunk boyunca 2'lik hucreyle cizilip
/// GB'larca bellek istiyordu.
pub fn lod_level(distance_sq: i32, full_radius: i32, lod_enabled: bool, lod_distance: i32, detail_r: i32) -> u8 {
    if !lod_enabled || distance_sq <= full_radius * full_radius {
        return 0;
    }
    let d = (distance_sq as f32).sqrt();
    let extra = d - full_radius as f32;
    let part = (lod_distance.max(1) as f32 / 3.0).max(1.0);
    let by_ring = if extra <= part {
        1
    } else if extra <= part * 2.0 {
        2
    } else {
        3
    };
    if full_radius + lod_distance <= PIXEL_LOD_FROM_RADIUS {
        return by_ring;
    }
    let base = detail_r.max(1) as f32;
    let by_pixels = if d <= base * 2.0 {
        1
    } else if d <= base * 4.0 {
        2
    } else if d <= base * 8.0 {
        3
    } else {
        MAX_LOD
    };
    by_ring.max(by_pixels)
}

/// Bolge uzak halkaya girer (yoksa eklenir)
pub(super) fn activate(world: &mut World, rk: RegionKey, lod: u8) {
    let r = world.regions.entry(rk).or_insert_with(|| Region {
        mesh: None,
        active: false,
        pending: false,
        version: next_region_version(),
        built: None,
        max_y: CH - 1,
        tiles: Vec::new(),
        lod,
        built_lod: 0,
        born: 0.0,
        ready: f64::INFINITY,
    });
    r.active = true;
    if r.ready == f64::INFINITY {
        r.ready = world.fade.begin();
    }
    r.lod = lod;
}

pub struct ChunkWorker {
    job_tx: Sender<Job>,
    result_rx: Receiver<JobResult>,
    pub threads: usize,
    in_flight: usize,
    gen_pending: FastSet<(i32, i32)>,
    world_id: u32,
    /// Merkezden uzakliga gore sirali (dx, dz, d2)
    offsets: Vec<(i32, i32, i32)>,
    offsets_radius: i32,
    last_center: (i32, i32),
    last_params: (i32, i32, bool, i32, usize, i32),
    settled: bool,
    pub last_generation_ms: f32,
    pub last_mesh_ms: f32,
}

impl ChunkWorker {
    pub fn new() -> Self {
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (result_tx, result_rx) = mpsc::channel::<JobResult>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let threads = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .saturating_sub(1)
            .clamp(1, 6);
        for i in 0..threads {
            let rx = Arc::clone(&job_rx);
            let tx = result_tx.clone();
            thread::Builder::new()
                .name(format!("chunk-worker-{}", i))
                .spawn(move || loop {
                    let job = match rx.lock() {
                        Ok(guard) => guard.recv(),
                        Err(_) => break,
                    };
                    let Ok(job) = job else {
                        break;
                    };
                    if tx.send(run_job(job)).is_err() {
                        break;
                    }
                })
                .expect("chunk worker thread baslatilamadi");
        }
        Self {
            job_tx,
            result_rx,
            threads,
            in_flight: 0,
            gen_pending: FastSet::default(),
            world_id: 0,
            offsets: Vec::new(),
            offsets_radius: -1,
            last_center: (i32::MIN, i32::MIN),
            last_params: (0, 0, false, 0, 0, 0),
            settled: false,
            last_generation_ms: 0.0,
            last_mesh_ms: 0.0,
        }
    }

    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// Biten isleri dunyaya uygula. Ana thread'i bloklamamak icin zaman sinirli.
    pub fn apply_results(&mut self, world: &mut World) -> usize {
        let started = Instant::now();
        let mut count = 0;
        self.last_generation_ms = 0.0;
        self.last_mesh_ms = 0.0;
        while let Ok(result) = self.result_rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            count += 1;
            match result {
                JobResult::Gen {
                    world_id,
                    cx,
                    cz,
                    blocks,
                    ms,
                } => {
                    self.last_generation_ms += ms;
                    if world_id == self.world_id {
                        self.gen_pending.remove(&(cx, cz));
                    }
                    if world_id == world.id {
                        world.accept_generated(cx, cz, blocks);
                    }
                }
                JobResult::Mesh {
                    world_id,
                    cx,
                    cz,
                    version,
                    lod,
                    output,
                    bounds,
                    ms,
                } => {
                    self.last_mesh_ms += ms;
                    if world_id != world.id {
                        continue;
                    }
                    let Some(c) = world.chunks.get_mut(&(cx, cz)) else {
                        continue;
                    };
                    c.mesh_pending = false;
                    if c.version != version {
                        continue; // bu arada blok degisti; tekrar planlanacak
                    }
                    if let Some((max_y, min_solid)) = bounds {
                        if !c.is_full() {
                            c.max_y = max_y;
                            c.min_solid = min_solid;
                        }
                    }
                    world.install_mesh(cx, cz, output, lod);
                }
                JobResult::Region {
                    world_id,
                    rk,
                    version,
                    lod,
                    output,
                    bounds,
                    ms,
                } => {
                    self.last_mesh_ms += ms;
                    if world_id == world.id {
                        world.install_region(rk, version, lod, output, bounds);
                    }
                }
            }
            if started.elapsed().as_secs_f32() > 0.004 {
                break;
            }
        }
        if count > 0 {
            self.settled = false;
        }
        count
    }

    fn send(&mut self, job: Job) -> bool {
        if self.job_tx.send(job).is_ok() {
            self.in_flight += 1;
            true
        } else {
            false
        }
    }

    fn dispatch_gen(&mut self, world: &World, key: (i32, i32)) {
        if self.send(Job::Gen {
            world_id: world.id,
            terrain: world.terrain(),
            cx: key.0,
            cz: key.1,
        }) {
            self.gen_pending.insert(key);
        }
    }

    fn dispatch_mesh(&mut self, world: &mut World, key: (i32, i32), lod: u8, leaf_quality: usize, source: MeshSource) {
        let terrain = world.terrain();
        let Some(c) = world.chunks.get_mut(&key) else {
            return;
        };
        let job = MeshJob {
            world_id: world.id,
            terrain,
            cx: key.0,
            cz: key.1,
            version: c.version,
            lod,
            max_y: c.max_y,
            leaf_quality,
            source,
        };
        c.mesh_pending = true;
        if !self.send(Job::Mesh(job)) {
            if let Some(c) = world.chunks.get_mut(&key) {
                c.mesh_pending = false;
            }
        }
    }

    /// Hangi bolgeler uzak halkada: bayraklari gunceller, yeni bolgeleri ekler.
    /// Once buyuk bolgeler: tamami en kaba LOD'daysa tek mesh; degilse icindeki
    /// kucuk bolgeler tek tek.
    fn update_region_flags(world: &mut World, pcx: i32, pcz: i32, p: &StreamParams) {
        for r in world.regions.values_mut() {
            if !r.active {
                r.ready = f64::INFINITY;
            }
            r.active = false;
        }
        if !p.lod_enabled {
            return;
        }
        let radius_sq = p.radius * p.radius;
        let reach = p.radius / (REGION * BIG_REGION) + 2;
        let (pbx, pbz, _) = big_region_of(pcx, pcz);
        for bz in pbz - reach..=pbz + reach {
            for bx in pbx - reach..=pbx + reach {
                let bk = (bx, bz, 1);
                if region_near_d2(bk, pcx, pcz) > radius_sq {
                    continue;
                }
                if big_active(bk, pcx, pcz, p) {
                    activate(world, bk, MAX_LOD);
                    continue;
                }
                for rk in region_children(bk) {
                    let lod = region_lod(rk, pcx, pcz, p);
                    if lod > 0 {
                        activate(world, rk, lod);
                    }
                }
            }
        }
    }

    /// Mesh'i eksik / eski bolgelere is dagitir. Yapilacak is kaldiysa true.
    fn dispatch_regions(&mut self, world: &mut World, p: &StreamParams, free: &mut usize) -> bool {
        let mut todo: Vec<(RegionKey, u32)> = world
            .regions
            .iter()
            .filter(|(_, r)| r.active && !r.pending && (r.built != Some(r.version) || r.built_lod != r.lod))
            .map(|(rk, r)| (*rk, r.version))
            .collect();
        if todo.is_empty() {
            return false;
        }
        // Yakindan uzaga
        let (pcx, pcz) = self.last_center;
        todo.sort_by_key(|(rk, _)| region_near_d2(*rk, pcx, pcz));
        for (rk, version) in &todo {
            if *free == 0 {
                return true;
            }
            let modified: Vec<((i32, i32), Vec<u8>)> = region_chunks(*rk)
                .filter_map(|k| {
                    let data = world.stored.get(&k).cloned().or_else(|| {
                        world
                            .chunks
                            .get(&k)
                            .filter(|c| c.is_full() && c.modified)
                            .map(|c| rle_encode_chunk(&c.blocks))
                    })?;
                    Some((k, data))
                })
                .collect();
            let job = RegionJob {
                world_id: world.id,
                terrain: world.terrain(),
                rk: *rk,
                version: *version,
                lod: world.regions.get(rk).map_or(MAX_LOD, |r| r.lod),
                leaf_quality: p.leaf_quality,
                modified,
            };
            if self.send(Job::Region(job)) {
                if let Some(r) = world.regions.get_mut(rk) {
                    r.pending = true;
                }
                *free -= 1;
            }
        }
        false
    }

    /// Oyuncunun yaklastigi bolgeler: yerini alanlarin hepsi cizilebilir olunca
    /// silinir (o zamana kadar bolge mesh'i cizilir, bosluk olmaz). Kucuk bolgenin
    /// yerini chunk'lari ya da hazir buyuk bolgesi, buyuk bolgeninkini kucuk
    /// bolgeleri (ya da onlarin chunk'lari) alir. Menzilden cikanlar hemen silinir.
    fn drop_covered_regions(world: &mut World, pcx: i32, pcz: i32, radius: i32) {
        let radius_sq = radius * radius;
        let chunks_cover = |world: &World, rk: RegionKey| {
            region_chunks(rk).all(|(cx, cz)| {
                let (dx, dz) = (cx - pcx, cz - pcz);
                dx * dx + dz * dz > radius_sq || world.chunks.get(&(cx, cz)).is_some_and(|c| c.has_mesh())
            })
        };
        let mut gone: Vec<RegionKey> = Vec::new();
        let mut melted: Vec<RegionKey> = Vec::new();
        for (&rk, r) in world.regions.iter() {
            if r.active {
                continue;
            }
            let range = (radius + region_span(rk)) * (radius + region_span(rk));
            if region_near_d2(rk, pcx, pcz) > range || !r.is_built() {
                gone.push(rk);
                continue;
            }
            let covered = if rk.2 == 0 {
                chunks_cover(world, rk)
            } else {
                region_children(rk).all(|ck| {
                    region_near_d2(ck, pcx, pcz) > radius_sq
                        || world.regions.get(&ck).is_some_and(|c| c.active && c.is_built())
                        || chunks_cover(world, ck)
                })
            };
            if world.region_replaced(rk) {
                gone.push(rk);
            } else if covered {
                melted.push(rk);
            }
        }
        for rk in gone {
            world.regions.remove(&rk);
        }
        for rk in melted {
            world.melt_region(rk);
        }
    }

    /// Uzak chunk'lari bosalt: tam blok verisini birak ya da tamamen sil.
    /// Degistirilmis olanlar sikistirilip saklanir (kaybolmaz).
    ///
    /// Blok verisi (chunk basina 16 KB) sadece `block_r` icinde kalici tutulur.
    /// Disarida mesh'i hazir olan chunk'in verisi birakilir: cizim icin mesh
    /// yeter, mesh yeniden gerekirse veri seed'den (ya da kayittan) uretilir.
    fn evict(world: &mut World, pcx: i32, pcz: i32, block_r: i32, radius: i32) {
        // +1: sinirda gidip gelen oyuncu ayni chunk'i surekli uretip birakmasin
        let keep_blocks = (block_r + 1) * (block_r + 1);
        let keep_any = (radius.max(block_r) + 3) * (radius.max(block_r) + 3);
        let World {
            chunks,
            stored,
            regions,
            fade,
            ..
        } = world;
        chunks.retain(|&(cx, cz), c| {
            let dx = cx - pcx;
            let dz = cz - pcz;
            let d2 = dx * dx + dz * dz;
            // Yerini hazir bir uzak bolge mesh'i (kucuk ya da buyuk) aldi
            let ready = |rk: RegionKey| regions.get(&rk).is_some_and(|r| r.active && r.is_built() && fade.done(r.ready));
            let in_region = ready(region_of(cx, cz)) || ready(big_region_of(cx, cz));
            if d2 > keep_any || in_region {
                if c.is_full() && c.modified {
                    stored.insert((cx, cz), rle_encode_chunk(&c.blocks));
                }
                return false;
            }
            let mesh_ready = c.mesh_lod != NO_MESH && !c.dirty && !c.mesh_pending;
            if d2 > keep_blocks && c.is_full() && mesh_ready {
                if c.modified {
                    stored.insert((cx, cz), rle_encode_chunk(&c.blocks));
                }
                c.blocks = Vec::new();
            }
            true
        });
    }

    /// Her karede cagrilir; is yoksa neredeyse bedavadir.
    pub fn tick(
        &mut self,
        world: &mut World,
        pcx: i32,
        pcz: i32,
        p: &StreamParams,
    ) {
        if world.id != self.world_id {
            self.world_id = world.id;
            self.gen_pending.clear();
            self.last_center = (i32::MIN, i32::MIN);
            self.settled = false;
        }
        if world.finish_fades() {
            self.settled = false;
        }
        let full_r = p.view + 1;
        // Blok verisinin kalici tutuldugu yaricap (carpisma, kirma, betikler)
        let block_r = full_r.min(SIM_RADIUS);
        // Bolge mesh'leriyle cizilen uzak halka taranmaz: 256 + 256'da 820 bin
        // ofset yerine birkac bin
        let scan_r = p.radius.max(full_r).min(chunk_scan_limit(p));
        let params = (p.view, p.radius, p.lod_enabled, p.lod_distance, p.leaf_quality, p.detail_radius);
        let center_changed = (pcx, pcz) != self.last_center;
        if center_changed || params != self.last_params {
            if params.4 != self.last_params.4 {
                // Yaprak kalitesi LOD mesh'lerini etkiler
                for c in world.chunks.values_mut() {
                    if c.mesh_lod != 0 {
                        c.dirty = true;
                    }
                }
                // Uzak bolgeler de yaprak ayariyla uretilir: surum degisince yeniden kurulur
                world.invalidate_regions();
            }
            Self::evict(world, pcx, pcz, block_r, p.radius);
            self.last_center = (pcx, pcz);
            self.last_params = params;
            self.settled = false;
        }
        if world.changed {
            world.changed = false;
            self.settled = false;
        }
        if self.offsets_radius != scan_r {
            self.offsets.clear();
            for dz in -scan_r..=scan_r {
                for dx in -scan_r..=scan_r {
                    let d2 = dx * dx + dz * dz;
                    if d2 <= scan_r * scan_r {
                        self.offsets.push((dx, dz, d2));
                    }
                }
            }
            self.offsets.sort_by_key(|o| o.2);
            self.offsets_radius = scan_r;
        }

        // Oyuncunun hemen yanindaki degisiklikler ayni karede gorunsun.
        let mut sync_budget = 4;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let key = (pcx + dx, pcz + dz);
                let needs = world
                    .chunks
                    .get(&key)
                    .is_some_and(|c| c.dirty && c.is_full());
                if needs && sync_budget > 0 && mesh_full_sync(world, key.0, key.1) {
                    sync_budget -= 1;
                }
            }
        }

        if self.settled {
            return;
        }
        Self::update_region_flags(world, pcx, pcz, p);
        let capacity = self.threads * [2, 4, 8][p.loading_speed.min(2)];
        let mut free = capacity.saturating_sub(self.in_flight);
        if free == 0 {
            return;
        }

        let mut found_work = false;
        let radius_sq = p.radius * p.radius;
        let block_sq = block_r * block_r;
        for i in 0..self.offsets.len() {
            let (dx, dz, d2) = self.offsets[i];
            let key = (pcx + dx, pcz + dz);
            // Uzak bolgedeki chunk'lar tek tek tutulmaz (bolge mesh'i cizer)
            if chunk_in_region(key.0, key.1, pcx, pcz, p) {
                continue;
            }
            let in_view = d2 <= radius_sq;
            let desired = lod_level(d2, p.view, p.lod_enabled, p.lod_distance, p.detail_radius);
            // Blok verisi gerekli mi: yakindaysa her zaman; uzaktaysa sadece tam
            // detay mesh'i (yeniden) uretilecekse.
            let needs_full_mesh = desired == 0
                && in_view
                && world.chunks.get(&key).is_none_or(|c| c.dirty || c.mesh_lod != 0);
            let need_full = d2 <= block_sq || needs_full_mesh;

            let Some(c) = world.chunks.get(&key) else {
                if need_full {
                    if !self.gen_pending.contains(&key) {
                        found_work = true;
                        self.dispatch_gen(world, key);
                        free -= 1;
                    }
                } else if in_view {
                    found_work = true;
                    world.chunks.insert(key, Chunk::new_far());
                    let source = match world.stored.get(&key).and_then(|d| rle_decode_chunk(d)) {
                        Some(b) => MeshSource::Blocks(b),
                        None => MeshSource::Procedural,
                    };
                    self.dispatch_mesh(world, key, desired.max(1), p.leaf_quality, source);
                    free -= 1;
                }
                if free == 0 {
                    break;
                }
                continue;
            };

            let is_full = c.is_full();
            let wants_mesh = in_view && !c.mesh_pending && (c.dirty || c.mesh_lod != desired);
            let modified = c.modified;

            if need_full && !is_full && !self.gen_pending.contains(&key) {
                found_work = true;
                self.dispatch_gen(world, key);
                free -= 1;
                if free == 0 {
                    break;
                }
            }

            if wants_mesh {
                found_work = true;
                if desired == 0 {
                    // Tam detay icin chunk ve 4 komsusunun blok verisi lazim.
                    if let Some(vol) = world.padded_volume(key.0, key.1) {
                        let facing = world.chunk_facings(key.0, key.1);
                        self.dispatch_mesh(world, key, 0, p.leaf_quality, MeshSource::Padded(vol, facing));
                        free -= 1;
                    } else {
                        // Eksik komsulari uret (uzakta verisi birakilmis olabilir)
                        for nb in [
                            (key.0 + 1, key.1),
                            (key.0 - 1, key.1),
                            (key.0, key.1 + 1),
                            (key.0, key.1 - 1),
                        ] {
                            if free > 0 && !world.is_full(nb.0, nb.1) && !self.gen_pending.contains(&nb) {
                                self.dispatch_gen(world, nb);
                                free -= 1;
                            }
                        }
                    }
                } else {
                    let source = if is_full {
                        if modified {
                            MeshSource::Blocks(world.chunks[&key].blocks.clone())
                        } else {
                            MeshSource::Procedural
                        }
                    } else {
                        match world.stored.get(&key).and_then(|d| rle_decode_chunk(d)) {
                            Some(b) => MeshSource::Blocks(b),
                            None => MeshSource::Procedural,
                        }
                    };
                    self.dispatch_mesh(world, key, desired, p.leaf_quality, source);
                    free -= 1;
                }
                if free == 0 {
                    break;
                }
            }
        }
        // Kalan kapasiteyle uzak bolgeler (once yakindaki chunk'lar)
        found_work |= self.dispatch_regions(world, p, &mut free);
        Self::drop_covered_regions(world, pcx, pcz, p.radius);
        if !found_work {
            // Her sey hazir: sadece mesh icin uretilen uzak blok verilerini birak.
            // (Oyuncu dursa bile bellek boyle geri doner.)
            if self.in_flight == 0 {
                Self::evict(world, pcx, pcz, block_r, p.radius);
            }
            self.settled = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_detail_follows_screen_resolution_and_keeps_horizon() {
        // 720 / (2 * tan(22.5) * 3) = 289.7 blok = 18.1 -> 19 chunk
        assert_eq!(full_detail_radius(720, 45.0), 19);
        assert_eq!(full_detail_radius(1440, 45.0), 37);
        // 90 derecede bloklar ekranda ~2.4 kat kucuk: yaricap kisalir
        assert!(matches!(full_detail_radius(1440, 90.0), 15 | 16));
        // Gorus 64 + LOD 64, Kalite (1440p): tam detay 37'ye iner, ufuk 128 kalir
        assert_eq!(cap_full_detail(64, 64, true, 1440, 45.0), (37, 91));
        // Kucuk gorus mesafesine dokunulmaz
        assert_eq!(cap_full_detail(12, 16, true, 720, 45.0), (12, 16));
        // LOD kapaliysa oyuncunun secimi aynen kalir (en fazla 64)
        assert_eq!(cap_full_detail(64, 64, false, 1440, 45.0), (64, 64));
        assert_eq!(cap_full_detail(256, 256, false, 1440, 45.0), (64, 256));
        // 256 + 256: tam detay ekranla sinirli, ufuk 512 kalir
        assert_eq!(cap_full_detail(256, 256, true, 720, 45.0), (19, 493));
    }

    /// Normal mesafelerde (gorus ve LOD 8..32) LOD seviyeleri eskisiyle ayni;
    /// cok buyuk LOD'da uzak halka kabalasir (en uzakta MAX_LOD).
    #[test]
    fn lod_levels_unchanged_at_normal_distances() {
        let old = |d2: i32, full: i32, lod: i32| -> u8 {
            if d2 <= full * full {
                return 0;
            }
            let extra = (d2 as f32).sqrt() - full as f32;
            let part = (lod.max(1) as f32 / 3.0).max(1.0);
            if extra <= part {
                1
            } else if extra <= part * 2.0 {
                2
            } else {
                3
            }
        };
        for height in [540u32, 720, 1080, 1440] {
            let detail = full_detail_radius(height, 45.0);
            for view in 8..=32 {
                for lod in 1..=32 {
                    let (v, l) = cap_full_detail(view, lod, true, height, 45.0);
                    let r = v + l;
                    for d in 0..=r {
                        let d2 = d * d;
                        assert_eq!(lod_level(d2, v, true, l, detail), old(d2, v, l), "{height} {view}+{lod} d={d}");
                    }
                }
            }
        }
        // 256 + 256 (720p): 19..38 LOD 1, sonra her katta bir seviye, 152'den sonra en kaba
        let (v, l) = cap_full_detail(256, 256, true, 720, 45.0);
        assert_eq!(lod_level(30 * 30, v, true, l, 19), 1);
        assert_eq!(lod_level(60 * 60, v, true, l, 19), 2);
        assert_eq!(lod_level(120 * 120, v, true, l, 19), 3);
        assert_eq!(lod_level(500 * 500, v, true, l, 19), MAX_LOD);
    }

    /// 256 + 256'da bolge sayisi ve taranan chunk ofsetleri sinirli kalir
    #[test]
    fn huge_view_distance_stays_bounded() {
        let mut world = World::new(5);
        let p = StreamParams {
            view: 19,
            radius: 512,
            lod_enabled: true,
            lod_distance: 493,
            detail_radius: 19,
            leaf_quality: 1,
            loading_speed: 2,
        };
        ChunkWorker::update_region_flags(&mut world, 3, -2, &p);
        let big = world.regions.keys().filter(|k| k.2 == 1).count();
        let small = world.regions.len() - big;
        // Daire alani / bolge alani: ~800 buyuk, ~1000 kucuk (8x8'le 12 bin olurdu)
        assert!(big > 500 && big < 1100, "buyuk {big}");
        assert!(small > 500 && small < 1500, "kucuk {small}");
        // Hicbir chunk hem kucuk hem buyuk bolgede aktif degil
        for (&rk, r) in &world.regions {
            if rk.2 == 0 && r.active {
                assert!(!world.regions.get(&region_parent(rk)).is_some_and(|b| b.active), "{rk:?}");
            }
        }
        assert!(chunk_scan_limit(&p) < 40);
        let mut worker = ChunkWorker::new();
        worker.tick(&mut world, 3, -2, &p);
        assert!(worker.offsets.len() < 6000, "{}", worker.offsets.len());
    }

    #[test]
    fn edits_survive_eviction() {
        let mut world = World::new(777);
        prepare_area(&mut world, 0, 0, 1);
        let h = terrain_height(3, 3, 777.into());
        world.set(3, h + 1, 3, PLANKS);
        ChunkWorker::evict(&mut world, 100, 100, 2, 4);
        assert!(world.chunks.is_empty());
        assert!(world.stored.contains_key(&(0, 0)));
        let data = gen_chunk_data(0, 0, 777.into()).blocks;
        world.accept_generated(0, 0, data);
        assert_eq!(world.get(3, h + 1, 3), PLANKS);
    }
}
