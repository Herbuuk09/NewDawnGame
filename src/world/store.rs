use super::*;
use super::terrain::{chunk_bounds, chunk_used_len, grow_chunk};

// ======================= SIKISTIRMA (RLE) =======================
// Kayit dosyasi ve bellekte tutulan degistirilmis chunk'lar icin. Bir chunk
// cogunlukla uzun ayni-blok dizilerinden olustugu icin 16 KB -> ~1-3 KB olur.
pub fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    let mut i = 0;
    while i < data.len() {
        let v = data[i];
        let mut run = 1usize;
        while i + run < data.len() && data[i + run] == v && run < u16::MAX as usize {
            run += 1;
        }
        out.push(v);
        out.extend_from_slice(&(run as u16).to_le_bytes());
        i += run;
    }
    out
}

pub fn rle_decode(data: &[u8], expected: usize) -> Option<Vec<u8>> {
    rle_decode_upto(data, expected).filter(|out| out.len() == expected)
}

/// En fazla `max` bayta acar (once toplam uzunluk hesaplanir: tam boy ayrilir).
fn rle_decode_upto(data: &[u8], max: usize) -> Option<Vec<u8>> {
    if !data.len().is_multiple_of(3) {
        return None;
    }
    let mut total = 0usize;
    for c in data.chunks_exact(3) {
        total += u16::from_le_bytes([c[1], c[2]]) as usize;
        if total > max {
            return None;
        }
    }
    let mut out = Vec::with_capacity(total);
    for c in data.chunks_exact(3) {
        let run = u16::from_le_bytes([c[1], c[2]]) as usize;
        out.resize(out.len() + run, c[0]);
    }
    Some(out)
}

/// Chunk blok dizisini RLE'ye cevirir. Ustteki bos dilimler yazilmaz (en az
/// GEN_HEIGHT kalir: 64'luk chunk eski surumlerin okudugu bicimle ayni).
pub fn rle_encode_chunk(blocks: &[u8]) -> Vec<u8> {
    rle_encode(&blocks[..chunk_used_len(blocks)])
}

/// Kayittan / agdan gelen chunk RLE'sini acar. Uzunluk SECTION katmanin kati
/// ve en fazla CHUNK_VOLUME olmali. Kisa (eski 64'luk ya da daha az) veri
/// GEN_HEIGHT'e kadar havayla tamamlanir; ustu zaten hava sayilir.
pub fn rle_decode_chunk(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = rle_decode_upto(data, CHUNK_VOLUME)?;
    if out.is_empty() || out.len() % (SECTION as usize * LAYER) != 0 {
        return None;
    }
    if out.len() < GEN_VOLUME {
        out.resize(GEN_VOLUME, AIR);
    }
    Some(out)
}

// ======================= CHUNK =======================
pub struct Chunk {
    /// Bos ise "uzak" chunk: sadece LOD mesh'i var, blok verisi bellekte tutulmaz.
    pub blocks: Vec<u8>,
    pub max_y: i32,
    /// Her sutunda y=0..=min_solid kesin kati (occlusion icin). -1 = bilinmiyor.
    pub min_solid: i32,
    /// Butun geometri tek tamponda; yonler (0=ust 1=alt 2=+x 3=-x 4=+z 5=-z,
    /// 255 = karisik) ve su ayri araliklar. Bos chunk'ta (hep hava) None.
    pub mesh: Option<GpuMesh>,
    /// Mesh'lerin uretildigi LOD seviyesi (NO_MESH = yok)
    pub mesh_lod: u8,
    pub dirty: bool,
    /// Uretilen dunyadan farkli mi? (sadece bunlar kaydedilir)
    pub modified: bool,
    /// Her blok degisikliginde artar; eski arka plan sonuclarini ayiklamak icin.
    pub version: u32,
    pub mesh_pending: bool,
    /// Son tam detay mesh'indeki isik (16 x 16 x yukseklik; bkz. light).
    /// Hayvan / oyuncu / esya cizimi kendi hucresinin isigini buradan alir.
    pub light: Vec<u8>,
    /// Kurulu detayin belirmeye basladigi an (bkz. fade.rs)
    pub born: f64,
    /// Ayri cizilen bloklar (mesale, kapi; son tam detay mesh'inden)
    pub specials: Vec<Cell>,
}

impl Chunk {
    pub fn new_full(blocks: Vec<u8>, modified: bool) -> Self {
        let (max_y, min_solid) = chunk_bounds(&blocks);
        Chunk {
            blocks,
            max_y,
            min_solid,
            light: Vec::new(),
            specials: Vec::new(),
            born: 0.0,
            mesh: None,
            mesh_lod: NO_MESH,
            dirty: true,
            modified,
            version: 0,
            mesh_pending: false,
        }
    }

    pub fn new_far() -> Self {
        Chunk {
            blocks: Vec::new(),
            max_y: CH - 1,
            min_solid: -1,
            light: Vec::new(),
            specials: Vec::new(),
            born: 0.0,
            mesh: None,
            mesh_lod: NO_MESH,
            dirty: true,
            modified: false,
            version: 0,
            mesh_pending: false,
        }
    }

    pub fn is_full(&self) -> bool {
        !self.blocks.is_empty()
    }

    pub fn has_mesh(&self) -> bool {
        self.mesh_lod != NO_MESH
    }
}

/// Uzak arazi bolgesi (bkz. REGION)
pub struct Region {
    pub mesh: Option<GpuMesh>,
    /// Su an uzak halkada mi: icindeki chunk'lar yerine bolge mesh'i cizilir.
    /// Oyuncu yaklasinca false olur; chunk'lar hazirlanana kadar mesh'i cizilmeye
    /// devam eder (bosluk gorunmesin), sonra bolge silinir.
    pub active: bool,
    pub pending: bool,
    /// Icerik surumu: icindeki bir chunk degisince artar
    pub version: u32,
    /// Kurulu mesh'in surumu (None = henuz yok)
    pub built: Option<u32>,
    pub max_y: i32,
    /// Karelerin yukseklikleri (occlusion icin)
    pub tiles: Vec<TileBounds>,
    /// Istenen detay seviyesi (1..MAX_LOD, uzakliga gore) ve kurulu mesh'inki
    pub lod: u8,
    pub built_lod: u8,
    /// Kurulu detayin belirmeye basladigi an ve icindekilerin yerini almaya
    /// basladigi an (etkin degilken sonsuz; bkz. fade.rs)
    pub born: f64,
    pub ready: f64,
}

impl Region {
    pub fn is_built(&self) -> bool {
        self.built.is_some()
    }
}

static NEXT_REGION_VERSION: AtomicU32 = AtomicU32::new(1);

pub(super) fn next_region_version() -> u32 {
    NEXT_REGION_VERSION.fetch_add(1, Ordering::Relaxed)
}

// ======================= DUNYA =======================
static NEXT_WORLD_ID: AtomicU32 = AtomicU32::new(1);

pub struct World {
    pub chunks: FastMap<(i32, i32), Chunk>,
    /// Bellekte tam blok verisi olmayan (uzak / yuklenmemis) ama oyuncu tarafindan
    /// DEGISTIRILMIS chunk'larin RLE sikistirilmis verisi. Boylece uzaklasinca
    /// yapilar kaybolmaz ve kayit dosyasi sadece bunlari icerir.
    pub stored: FastMap<(i32, i32), Vec<u8>>,
    pub seed: u32,
    /// Nehirli arazi (bkz. Terrain)
    pub rivers: bool,
    /// Uzun agaclar (bkz. Terrain)
    pub tall_trees: bool,
    /// Cimende yetisen otlar (bkz. Terrain::wild_grass)
    pub wild_grass: bool,
    pub id: u32,
    /// Son kayittan beri degisiklik var mi?
    pub unsaved_changes: bool,
    /// Zamanlayicinin tekrar taramasi gerekiyor mu?
    pub changed: bool,
    /// Dunyadaki firinlarin icerigi (konum -> firin)
    pub furnaces: FastMap<Cell, survival::Furnace>,
    /// Sandiklarin icerigi (kayitla birlikte; agda Msg::Chest ile eslenir)
    pub chests: FastMap<Cell, survival::Chest>,
    /// Olen oyuncularin cesetleri, eskiden yeniye (agda Msg::Corpse)
    pub corpses: Vec<survival::Corpse>,
    /// Buyumekte olan ekinler (`set` kendisi isler; istemcide buyutulmez)
    pub crops: crate::protocol::Crops,
    /// Safak Saati (0..20), dunya ile birlikte kaydedilir
    pub time_of_day: f32,
    /// Dunyada gecen gun sayisi (1'den baslar)
    pub day: u32,
    /// Mesh'i yeni kurulan, GPU'ya yuklenmeyi bekleyen chunk'lar
    uploads: Vec<(i32, i32)>,
    /// Uzak arazi bolgeleri (bkz. REGION)
    pub regions: FastMap<RegionKey, Region>,
    region_uploads: Vec<RegionKey>,
    /// Detay gecisleri: saat ve erimekte olan eski mesh'ler
    pub fade: FadeClock,
    pub ghosts: Vec<Ghost>,
    /// Kac kez yeni mesh kuruldu: kapattigi yer acilmis olabilir
    pub remeshed: u32,
    /// Oyuncunun kesfettigi yerler (M haritasi); dunyayla birlikte kaydedilir
    pub map: crate::map::ExploredMap,
    /// Blok yonleri, chunk'a gore: chunk -> (konum -> donme 1..3; 0 =
    /// donmemis, saklanmaz). Koyulan HER blogun yonu saklanir; mesh yalnizca
    /// yanlari farkli (yonlu) bloklarda kullanir. Paket sonradan bir bloga on
    /// yuz verirse eskiden koyulanlar da dogru doner. Blok degisince silinir.
    facing: FastMap<(i32, i32), FastMap<Cell, u8>>,
    /// Akinti, dalga ve halkalar (kaydedilmez)
    pub water: super::water::Water,
}

impl World {
    /// Butun chunk mesh'lerini yeniden uret (modlar/doku atlasi degisince).
    /// Eski mesh'ler yenisi gelene kadar cizilmeye devam eder; yarim kalan
    /// isler `version` degistigi icin atilir.
    pub fn remesh_all(&mut self) {
        for c in self.chunks.values_mut() {
            c.dirty = true;
            c.version = c.version.wrapping_add(1);
        }
        self.invalidate_regions();
        self.changed = true;
    }

    /// Butun uzak bolgeler yeniden uretilsin (surum degisir; yarim isler atilir)
    pub(super) fn invalidate_regions(&mut self) {
        for r in self.regions.values_mut() {
            r.version = next_region_version();
        }
    }

    /// Uzak bir chunk degisti: icinde bulundugu bolgeler yeniden uretilsin
    fn touch_region(&mut self, key: (i32, i32)) {
        for rk in [region_of(key.0, key.1), big_region_of(key.0, key.1)] {
            if let Some(r) = self.regions.get_mut(&rk) {
                r.version = next_region_version();
            }
        }
    }

    /// Bolge uzak halkada ve mesh'i tamamen belirmis mi
    fn region_ready(&self, rk: RegionKey) -> bool {
        self.regions.get(&rk).is_some_and(|r| r.active && r.is_built() && self.fade.done(r.ready))
    }

    /// Chunk'in yerini hazir bir uzak bolge mesh'i (kucuk ya da buyuk) aldi mi
    pub fn region_covers(&self, cx: i32, cz: i32) -> bool {
        self.region_ready(region_of(cx, cz)) || self.region_ready(big_region_of(cx, cz))
    }

    /// Kucuk bolgenin yerini hazir bir buyuk bolge aldi mi (cizilmez, silinir)
    pub fn region_replaced(&self, rk: RegionKey) -> bool {
        rk.2 == 0 && self.region_ready(region_parent(rk))
    }

    /// Arka planda uretilen bolge mesh'ini kurar (surumu guncelse)
    pub(super) fn install_region(&mut self, rk: RegionKey, version: u32, lod: u8, geometry: PackedGeometry, (max_y, tiles): (i32, Vec<TileBounds>)) {
        let Some(r) = self.regions.get_mut(&rk) else {
            return;
        };
        r.pending = false;
        if r.version != version {
            return; // bu arada icindeki bir chunk degisti; tekrar uretilecek
        }
        self.remeshed = self.remeshed.wrapping_add(1);
        let old = std::mem::replace(&mut r.mesh, (!geometry.is_empty()).then(|| GpuMesh::new(geometry)));
        let old_y = std::mem::replace(&mut r.max_y, max_y);
        let changed = r.built.is_none() || r.built_lod != lod;
        if changed {
            r.born = self.fade.begin();
            if r.built.is_none() && r.active {
                r.ready = r.born;
            }
        }
        r.built = Some(version);
        r.built_lod = lod;
        r.tiles = tiles;
        self.region_uploads.push(rk);
        if changed {
            let size = region_span(rk) * 16;
            self.leave_ghost(old, (rk.0 * size, rk.1 * size), size, old_y);
        }
    }

    pub fn terrain(&self) -> Terrain {
        Terrain { seed: self.seed, rivers: self.rivers, tall_trees: self.tall_trees, wild_grass: self.wild_grass }
    }

    pub fn new(seed: u32) -> Self {
        World {
            chunks: FastMap::default(),
            stored: FastMap::default(),
            seed,
            rivers: true,
            tall_trees: true,
            wild_grass: true,
            remeshed: 0,
            id: NEXT_WORLD_ID.fetch_add(1, Ordering::Relaxed),
            unsaved_changes: false,
            changed: true,
            furnaces: FastMap::default(),
            chests: FastMap::default(),
            corpses: Vec::new(),
            crops: Default::default(),
            time_of_day: daytime::START_HOUR,
            day: 1,
            uploads: Vec::new(),
            regions: FastMap::default(),
            region_uploads: Vec::new(),
            fade: FadeClock::default(),
            ghosts: Vec::new(),
            map: crate::map::ExploredMap::default(),
            facing: FastMap::default(),
            water: Default::default(),
        }
    }

    /// Blogun yonunu ayarlar (0: donmemis; 4 yalnizca duvar mesalesi, bkz.
    /// physics::torch_wall). Chunk yeniden mesh'lenir.
    pub fn set_facing(&mut self, x: i32, y: i32, z: i32, rot: u8) {
        if self.facing_of(x, y, z) == rot {
            return;
        }
        self.store_facing(x, y, z, rot);
        if let Some(c) = self.chunks.get_mut(&(x.div_euclid(16), z.div_euclid(16))) {
            c.dirty = true;
            c.version = c.version.wrapping_add(1);
        }
        self.unsaved_changes = true;
        self.changed = true;
    }

    /// Saklanan yon (mesh'e bakmadan; 0 = donmemis)
    pub fn facing_of(&self, x: i32, y: i32, z: i32) -> u8 {
        let key = (x.div_euclid(16), z.div_euclid(16));
        self.facing.get(&key).and_then(|m| m.get(&(x, y, z))).copied().unwrap_or(0)
    }

    /// Yonu saklar / siler; mesh'e dokunmaz (kayit yuklenirken)
    pub fn store_facing(&mut self, x: i32, y: i32, z: i32, rot: u8) {
        let key = (x.div_euclid(16), z.div_euclid(16));
        if rot == 0 || rot > crate::protocol::MAX_FACING {
            if let Some(m) = self.facing.get_mut(&key) {
                m.remove(&(x, y, z));
                if m.is_empty() {
                    self.facing.remove(&key);
                }
            }
        } else {
            self.facing.entry(key).or_default().insert((x, y, z), rot);
        }
    }

    /// Butun saklanan yonler (kayit / yeni gelen oyuncu icin)
    pub fn facing_list(&self) -> Vec<(i32, i32, i32, u8)> {
        self.facing.values().flat_map(|m| m.iter().map(|(&(x, y, z), &r)| (x, y, z, r))).collect()
    }

    /// Bir chunk'taki yonlu bloklar (chunk ici koordinatla), mesh icin.
    /// Yalnizca yan yuzleri farkli bloklar: ayni yuzlu bloklar donmus gibi
    /// gorunmez, greedy birlestirmeden cikmasinlar.
    pub fn chunk_facings(&self, cx: i32, cz: i32) -> super::mesh::Facings {
        let Some(m) = self.facing.get(&(cx, cz)) else {
            return Default::default();
        };
        let oriented = crate::resource_packs::oriented_blocks();
        m.iter()
            .filter(|(&(x, y, z), _)| oriented.contains(&self.get(x, y, z)))
            .map(|(&(x, y, z), &r)| ((x.rem_euclid(16), y, z.rem_euclid(16)), r))
            .collect()
    }

    /// Oyuncunun cevresini haritaya isle (bkz. map.rs)
    pub fn explore_map(&mut self, pcx: i32, pcz: i32, dt: f32) {
        // Yeni yer kesfedildiyse otomatik kayit haritayi da yazsin
        if self.map.explore(&self.chunks, pcx, pcz, dt) {
            self.unsaved_changes = true;
        }
    }

    /// Hucrenin isigi (light::pack bicimi). Isigi henuz hesaplanmamis ya da
    /// yuklenmemis yer acik gokyuzu sayilir.
    pub fn light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if y >= CH {
            return super::light::pack(15, 0);
        }
        if y < 0 {
            return 0;
        }
        match self.chunks.get(&(x.div_euclid(16), z.div_euclid(16))) {
            Some(c) if !c.light.is_empty() => {
                *c.light.get(idx(x.rem_euclid(16), y, z.rem_euclid(16))).unwrap_or(&super::light::pack(15, 0))
            }
            _ => super::light::pack(15, 0),
        }
    }

    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 {
            return STONE;
        }
        if y >= CH {
            return AIR;
        }
        let key = (x.div_euclid(16), z.div_euclid(16));
        match self.chunks.get(&key) {
            // Dizinin ustu (chunk'in dolu yuksekliginin ustu) hava
            Some(c) if c.is_full() => *c.blocks.get(idx(x.rem_euclid(16), y, z.rem_euclid(16))).unwrap_or(&AIR),
            // Yuklenmemis yer duvar gibi davranir. Uretilen arazi GEN_HEIGHT'in
            // altinda kalir: degistirilmemis chunk'in ustu hava (ucan oyuncu
            // yuklenmemis chunk'larin ustunden gecebilsin, eskisi gibi);
            // degistirilmis (yuksek yapi olabilecek) chunk tavana kadar duvar.
            _ if y < GEN_HEIGHT || self.stored.contains_key(&key) => STONE,
            _ => AIR,
        }
    }

    fn touch_neighbor(&mut self, cx: i32, cz: i32) {
        if let Some(c) = self.chunks.get_mut(&(cx, cz)) {
            if c.is_full() {
                c.dirty = true;
                c.version = c.version.wrapping_add(1);
            }
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, b: u8) {
        if !(0..CH).contains(&y) {
            return;
        }
        // Yeni blok donmemis baslar (yonu koyan sonra set_facing ile verir)
        if !self.facing.is_empty() {
            self.store_facing(x, y, z, 0);
        }
        self.crops.note((x, y, z), b);
        let key = (x.div_euclid(16), z.div_euclid(16));
        let (lx, lz) = (x.rem_euclid(16), z.rem_euclid(16));
        let i = idx(lx, y, lz);

        if let Some(c) = self.chunks.get_mut(&key) {
            if c.is_full() {
                if c.blocks.get(i).copied().unwrap_or(AIR) == b {
                    return;
                }
                // Dizinin ustune blok: dizi havayla uzar (bkz. GEN_HEIGHT)
                grow_chunk(&mut c.blocks, y);
                c.blocks[i] = b;
                c.modified = true;
                c.dirty = true;
                c.version = c.version.wrapping_add(1);
                if b != AIR && y > c.max_y {
                    c.max_y = y;
                }
                if !is_solid(b) && y <= c.min_solid {
                    c.min_solid = y - 1;
                }
                self.unsaved_changes = true;
                self.changed = true;
                // Isik 15 blok yayilir: cevredeki 8 chunk da yeniden mesh'lenir
                // (kenar yuzleri icin dort komsu zaten gerekiyordu)
                let _ = (lx, lz);
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if (dx, dz) != (0, 0) {
                            self.touch_neighbor(key.0 + dx, key.1 + dz);
                        }
                    }
                }
                return;
            }
        }

        // Uzak ya da yuklenmemis chunk (or. cok oyunculuda uzaktaki bir oyuncunun
        // degisikligi): sikistirilmis kopyayi guncelle, kaybolmasin.
        let mut blocks = self
            .stored
            .get(&key)
            .and_then(|d| rle_decode_chunk(d))
            .unwrap_or_else(|| gen_chunk_data(key.0, key.1, self.terrain()).blocks);
        if blocks.get(i).copied().unwrap_or(AIR) == b {
            return;
        }
        grow_chunk(&mut blocks, y);
        blocks[i] = b;
        if let Some(c) = self.chunks.get_mut(&key) {
            let (max_y, min_solid) = chunk_bounds(&blocks);
            c.max_y = max_y;
            c.min_solid = min_solid;
            c.modified = true;
            c.dirty = true;
            c.version = c.version.wrapping_add(1);
        }
        self.stored.insert(key, rle_encode_chunk(&blocks));
        self.touch_region(key);
        self.unsaved_changes = true;
        self.changed = true;
    }

    pub fn is_full(&self, cx: i32, cz: i32) -> bool {
        self.chunks.get(&(cx, cz)).is_some_and(Chunk::is_full)
    }

    /// Chunk ve cevresindeki 8 chunk (PAD x yukseklik x PAD; bkz. pidx). Tam
    /// detay mesh'i ve isik bunu kullanir; boylece mesh uretimi dunyaya
    /// erismeden arka planda yapilabilir. Isik 15 blok yayildigi icin komsu
    /// chunk'lar tamamen alinir (bkz. light::LIGHT_PAD). Dort kenar komsusu
    /// yuklu olmali; kose komsusu yoksa yerine tas (karanlik) konur.
    /// Yukseklik = 3x3 chunk'in en yuksek dolu blogu + 1 (ustu hava).
    pub fn padded_volume(&self, cx: i32, cz: i32) -> Option<Vec<u8>> {
        let get = |dx: i32, dz: i32| self.chunks.get(&(cx + dx, cz + dz)).filter(|c| c.is_full());
        get(0, 0)?;
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            get(dx, dz)?;
        }
        let mut height = 1;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(c) = get(dx, dz) {
                    height = height.max((c.max_y + 1).clamp(1, chunk_height(&c.blocks)));
                }
            }
        }
        let mut vol = vec![STONE; (PAD * height * PAD) as usize];
        for dz in -1..=1 {
            for dx in -1..=1 {
                let chunk = get(dx, dz);
                for y in 0..height {
                    for z in 0..16 {
                        let dst = pidx(dx * 16, y, dz * 16 + z);
                        let row = &mut vol[dst..dst + 16];
                        match chunk {
                            Some(c) => {
                                let src = idx(0, y, z);
                                match c.blocks.get(src..src + 16) {
                                    Some(s) => row.copy_from_slice(s),
                                    None => row.fill(AIR),
                                }
                            }
                            // Yuklenmemis kose komsusu: arazi hizasinin ustu hava
                            None if y >= GEN_HEIGHT => row.fill(AIR),
                            None => {}
                        }
                    }
                }
            }
        }
        Some(vol)
    }

    /// Blok verisi gelen chunk'i dunyaya ekle (varsa kayitli degisiklikleri uygula)
    pub fn accept_generated(&mut self, cx: i32, cz: i32, generated: Vec<u8>) {
        let key = (cx, cz);
        if self.is_full(cx, cz) {
            return;
        }
        let (blocks, modified) = match self.stored.get(&key).and_then(|d| rle_decode_chunk(d)) {
            Some(saved) => {
                self.stored.remove(&key);
                (saved, true)
            }
            None => (generated, false),
        };
        match self.chunks.get_mut(&key) {
            Some(c) => {
                let (max_y, min_solid) = chunk_bounds(&blocks);
                c.blocks = blocks;
                c.max_y = max_y;
                c.min_solid = min_solid;
                c.modified = modified;
                // Mevcut LOD mesh'i ayni veriden uretildi, gecerli kalir.
            }
            None => {
                self.chunks.insert(key, Chunk::new_full(blocks, modified));
            }
        }
        self.changed = true;
    }

    /// Arka planda paketlenmis geometriyi chunk'a kurar (kopyalama yok).
    /// GPU'ya yukleme cizimden once `upload_pending` ile yapilir.
    pub fn install_mesh(&mut self, cx: i32, cz: i32, geometry: PackedGeometry, lod: u8) {
        let Some(c) = self.chunks.get_mut(&(cx, cz)) else {
            return;
        };
        self.remeshed = self.remeshed.wrapping_add(1);
        let mut geometry = geometry;
        c.light = std::mem::take(&mut geometry.light);
        c.specials = std::mem::take(&mut geometry.specials);
        let old = std::mem::replace(&mut c.mesh, (!geometry.is_empty()).then(|| GpuMesh::new(geometry)));
        let (changed, max_y) = (c.mesh_lod != lod, c.max_y);
        if changed {
            c.born = self.fade.begin();
        }
        c.mesh_lod = lod;
        c.dirty = false;
        c.mesh_pending = false;
        self.uploads.push((cx, cz));
        if changed {
            self.leave_ghost(old, (cx * 16, cz * 16), 16, max_y);
        }
    }

    /// Yeni kurulan mesh'leri GPU'ya yukler (ana thread, cizimden once).
    pub fn upload_pending(&mut self) {
        for key in std::mem::take(&mut self.uploads) {
            if let Some(mesh) = self.chunks.get_mut(&key).and_then(|c| c.mesh.as_mut()) {
                mesh.upload();
            }
        }
        for rk in std::mem::take(&mut self.region_uploads) {
            if let Some(mesh) = self.regions.get_mut(&rk).and_then(|r| r.mesh.as_mut()) {
                mesh.upload();
            }
        }
    }

    /// Cok oyunculuda host'tan gelen degistirilmis chunk'i uygula.
    pub fn apply_remote_chunk(&mut self, cx: i32, cz: i32, rle: Vec<u8>) {
        let Some(blocks) = rle_decode_chunk(&rle) else {
            return;
        };
        let key = (cx, cz);
        match self.chunks.get_mut(&key) {
            Some(c) if c.is_full() => {
                let (max_y, min_solid) = chunk_bounds(&blocks);
                c.blocks = blocks;
                c.max_y = max_y;
                c.min_solid = min_solid;
                c.modified = true;
                c.dirty = true;
                c.version = c.version.wrapping_add(1);
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    self.touch_neighbor(cx + dx, cz + dz);
                }
            }
            other => {
                if let Some(c) = other {
                    let (max_y, min_solid) = chunk_bounds(&blocks);
                    c.max_y = max_y;
                    c.min_solid = min_solid;
                    c.modified = true;
                    c.dirty = true;
                    c.version = c.version.wrapping_add(1);
                }
                self.stored.insert(key, rle);
                self.touch_region(key);
            }
        }
        self.changed = true;
        self.unsaved_changes = true;
    }

    /// Kaydedilecek (degistirilmis) chunk'lar, sikistirilmis halde
    pub fn modified_chunks(&self) -> Vec<((i32, i32), Vec<u8>)> {
        let mut out: Vec<((i32, i32), Vec<u8>)> = self
            .stored
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();
        for (k, c) in &self.chunks {
            if c.is_full() && c.modified {
                out.push((*k, rle_encode_chunk(&c.blocks)));
            }
        }
        out
    }

    pub fn full_chunk_count(&self) -> usize {
        self.chunks.values().filter(|c| c.is_full()).count()
    }
}

/// Toplam chunk + bolge geometrisi: (mesh sayisi, vertex, indeks)
pub fn geometry_totals(world: &World) -> (usize, usize, usize) {
    let meshes = world
        .chunks
        .values()
        .filter_map(|c| c.mesh.as_ref())
        .chain(world.regions.values().filter_map(|r| r.mesh.as_ref()));
    let (mut n, mut v, mut i) = (0, 0, 0);
    for m in meshes {
        n += 1;
        v += m.vertex_count;
        i += m.opaque.iter().chain(m.water.iter()).map(|r| r.count as usize).sum::<usize>();
    }
    (n, v, i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facings_are_kept_per_chunk_and_cleared_on_change() {
        let mut w = World::new(1);
        w.store_facing(5, 10, -3, 2);
        w.store_facing(-17, 10, 40, 1);
        w.store_facing(6, 10, -3, 0); // 0 saklanmaz
        assert_eq!(w.facing_of(5, 10, -3), 2);
        assert_eq!(w.facing_of(-17, 10, 40), 1);
        assert_eq!(w.facing_of(6, 10, -3), 0);
        let mut list = w.facing_list();
        list.sort();
        assert_eq!(list, vec![(-17, 10, 40, 1), (5, 10, -3, 2)]);
        // Blok degisince yon gider (bos chunk girdisi de)
        w.set(5, 10, -3, STONE);
        assert_eq!(w.facing_of(5, 10, -3), 0);
        assert!(!w.facing.contains_key(&(0, -1)));
        w.set_facing(-17, 10, 40, 0);
        assert!(w.facing_list().is_empty());
    }

    #[test]
    fn rle_roundtrip() {
        let data = gen_chunk_data(3, -7, 42.into()).blocks;
        let packed = rle_encode(&data);
        assert!(packed.len() < data.len() / 4);
        assert_eq!(rle_decode(&packed, GEN_VOLUME).unwrap(), data);
        assert_eq!(rle_decode_chunk(&packed).unwrap(), data);
        // Yanlis boy (SECTION katmanin kati degil) ya da CH'den uzun: reddedilir
        assert!(rle_decode_chunk(&rle_encode(&data[..GEN_VOLUME - 256])).is_none());
        assert!(rle_decode_chunk(&rle_encode(&vec![AIR; CHUNK_VOLUME + 16 * LAYER])).is_none());
        assert!(rle_decode_chunk(&[]).is_none());
    }

    /// Normal arazi 64 katmanlik dizide kalir; yuksege konan blok diziyi
    /// SECTION katina uzatir, kirilinca kayit yine 64'luk yazilir.
    #[test]
    fn tall_build_grows_chunk_only_where_used() {
        let mut world = World::new(11);
        for cz in -1..=1 {
            for cx in -1..=1 {
                world.accept_generated(cx, cz, gen_chunk_data(cx, cz, 11.into()).blocks);
            }
        }
        let c = &world.chunks[&(0, 0)];
        assert_eq!(c.blocks.len(), GEN_VOLUME, "uretilen chunk 64 katman");
        world.set(3, 300, 4, PLANKS);
        world.set(3, CH - 1, 4, STONE);
        world.set(3, CH, 4, STONE); // dunyanin disi: yok sayilir
        let c = &world.chunks[&(0, 0)];
        assert_eq!(c.blocks.len(), CHUNK_VOLUME);
        assert_eq!(c.max_y, CH - 1);
        assert_eq!(world.get(3, 300, 4), PLANKS);
        assert_eq!(world.get(3, CH - 1, 4), STONE);
        assert_eq!(world.get(3, 301, 4), AIR);
        assert_eq!(world.get(3, CH, 4), AIR);
        // Komsu chunk'ta dizinin ustu hava
        assert_eq!(world.get(20, 200, 4), AIR);
        // Tam detay mesh'i en ustteki blogu da cizer
        assert!(super::super::jobs::mesh_full_sync(&mut world, 0, 0));
        let mesh = world.chunks[&(0, 0)].mesh.as_ref().unwrap();
        assert!(mesh.vertex_count > 0);
        // Kayit: dolu kisim kadar; kirilinca 64'luk (eski surum de okur)
        let saved = world.modified_chunks();
        let back = rle_decode_chunk(&saved[0].1).unwrap();
        assert_eq!(back.len(), CHUNK_VOLUME);
        assert_eq!(back[idx(3, 300, 4)], PLANKS);
        world.set(3, CH - 1, 4, AIR);
        world.set(3, 300, 4, AIR);
        let saved = world.modified_chunks();
        assert_eq!(rle_decode(&saved[0].1, GEN_VOLUME).map(|b| b.len()), Some(GEN_VOLUME));
        // Uzak (blok verisi bellekte olmayan) chunk'a yuksek blok
        world.set(100, 400, 100, WOOD);
        let far = rle_decode_chunk(&world.stored[&(6, 6)]).unwrap();
        assert_eq!(far[idx(100 - 96, 400, 100 - 96)], WOOD);
        assert_eq!(chunk_height(&far), 416);
    }

    /// Yuklenmemis chunk: arazi yuksekligine kadar duvar, ustu hava (ucan
    /// oyuncu takilmaz); degistirilmis (yuksek yapi olabilecek) chunk tavana
    /// kadar duvar.
    #[test]
    fn unloaded_chunk_is_wall_only_where_blocks_can_be() {
        let mut world = World::new(4);
        assert_eq!(world.get(40, 0, 40), STONE);
        assert_eq!(world.get(40, GEN_HEIGHT - 1, 40), STONE);
        assert_eq!(world.get(40, GEN_HEIGHT, 40), AIR);
        assert_eq!(world.get(40, 300, 40), AIR);
        world.set(40, 300, 40, PLANKS); // uzak chunk'a yuksek blok: stored'a gider
        assert!(world.stored.contains_key(&(2, 2)));
        assert_eq!(world.get(40, 300, 40), STONE);
        assert_eq!(world.get(45, CH - 1, 33), STONE);
        assert_eq!(world.get(40, CH, 40), AIR);
    }
}
