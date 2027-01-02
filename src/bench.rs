//! Performans olcumu: `NewDawn.exe --bench 60 --bench-out sonuc.txt`
//!
//! Sabit seed'li yeni bir dunyada, sabit hizla ve sabit rotada ucar (yeni
//! chunk'lar surekli yuklenir, bakis yonu salinir: culling de denenir).
//! Kare surelerini ve bellegi toplar, sonucu dosyaya yazar ve oyunu kapatir.
//! Hicbir sey kaydedilmez. Ayni komut her zaman ayni isi yapar: optimizasyon
//! oncesi/sonrasi sayilar karsilastirilabilir.
//! `--bench-shot inventory|back|front|settings|outline`: gorsel kontrol icin o gorunum
//! olcum boyunca acik kalir (FPS sayilari o zaman `world` ile karsilastirilamaz).
//! `--bench-survival`: yaratici mod kapali (can cubugu gorunur), hasar alinmaz.
//! `--bench-mobs sayi:yaricap`: oyuncunun cevresine canli dagitir.
//! `--width 1920 --height 1080`: pencere boyu (varsayilan 1280x720).
//! `--bench-max`: en agir ayarlar tek bayrakla (bkz. paths::BenchArgs::max).
pub use crate::paths::BenchShot;
use crate::paths::BenchArgs;
use crate::mobs::{MobKind, SavedMob};
use crate::scene::RenderStats;
use crate::world::{hash2, terrain_height, Terrain};
use crate::Cell;
use macroquad::prelude::*;
use std::time::Instant;

pub const SEED: u32 = 20_261_128;
/// Ilk saniyeler (yukleme patlamasi) ayri raporlanir
const WARMUP_SECS: f32 = 5.0;
const FLY_SPEED: f32 = 10.0;
const FLY_HEIGHT: f32 = 62.0;
/// `--bench-shot outline`: gozun test blogunun merkezine gore yeri
pub const OUTLINE_EYE_OFFSET: Vec3 = Vec3::new(-1.9, 1.1, -1.3);
/// `--bench-shot outline`: ekran goruntusundeki sahte kirma ilerlemesi
pub const OUTLINE_BREAK_PROGRESS: f32 = 0.5;

pub struct Bench {
    args: BenchArgs,
    started: Option<Instant>,
    last: Option<Instant>,
    /// (gecen sure, kare suresi ms)
    frames: Vec<(f32, f32)>,
    peak_ws: f64,
    peak_private: f64,
    next_sample: f32,
    gpu: String,
    /// Bolum bazinda islemci suresi (toplam sn) ve karenin toplam CPU suresi
    sections: [f64; SECTIONS.len()],
    frame_cpu: f64,
    cpu_frames: u32,
    shots_taken: u8,
    /// --bench-mobs verilmedi
    wild: bool,
    /// --bench-shot outline: test blogu dunyaya kondu mu
    pub outline_ready: bool,
    /// --bench-shot water: sahnenin yeri (x, z) ve kuruldu mu
    pub water_site: Option<(i32, i32)>,
    pub water_ready: bool,
    /// --bench-shot fell: agac kesildi mi
    felled: bool,
}

/// `--bench-shot fell` agaci bu anda keser (sn): dunya yuklenmis olsun
const FELL_AT: f32 = 5.0;

/// Olculen bolumler (main.rs'de `bench.add(i, ...)`)
pub const SECTIONS: [&str; 6] = ["chunk_isci", "occlusion", "cizim_chunk", "kare_cpu", "canli", "canli_cizim"];
pub const S_CHUNKS: usize = 0;
pub const S_OCCLUSION: usize = 1;
pub const S_DRAW: usize = 2;
pub const S_FRAME: usize = 3;
pub const S_MOBS: usize = 4;
pub const S_MOB_DRAW: usize = 5;

pub struct Report<'a> {
    pub stats: &'a RenderStats,
    pub loaded_chunks: usize,
    pub full_chunks: usize,
    pub stored_chunks: usize,
    pub regions: usize,
    /// Dunyadaki toplam geometri: (mesh, vertex, indeks)
    pub geometry: (usize, usize, usize),
    /// Vertex dagilimi: (tam detay chunk, LOD chunk, bolge)
    pub split: (usize, usize, usize),
}

impl Bench {
    pub fn new(args: BenchArgs) -> Self {
        if args.stages {
            crate::render::timing::enable();
        }
        if args.still.is_some() {
            crate::clock::stop_at(100.0);
        }
        Bench {
            wild: args.mobs.is_none(),
            args,
            started: None,
            last: None,
            frames: Vec::with_capacity(20_000),
            peak_ws: 0.0,
            peak_private: 0.0,
            next_sample: 0.0,
            gpu: { let (card, maker) = crate::gpu::name(); format!("{card} / {maker}") },
            sections: [0.0; SECTIONS.len()],
            frame_cpu: 0.0,
            cpu_frames: 0,
            shots_taken: 0,
            outline_ready: false,
            water_site: None,
            water_ready: false,
            felled: false,
        }
    }

    /// Isinma bitti: olcum surer
    pub fn warm(&self) -> bool {
        self.elapsed() >= self.warmup()
    }

    fn warmup(&self) -> f32 {
        if self.args.still.is_some() { (self.args.seconds - 5.0).max(WARMUP_SECS) } else { WARMUP_SECS }
    }

    /// Bir bolumun bu karedeki suresini ekle (isinma sonrasi sayilir)
    pub fn add(&mut self, section: usize, started: Instant) {
        if self.warm() {
            let secs = started.elapsed().as_secs_f64();
            if section == S_FRAME {
                self.frame_cpu += secs;
                self.cpu_frames += 1;
            } else {
                self.sections[section] += secs;
            }
        }
    }

    /// `--bench-mobs sayi:yaricap`: karaya dagitilacak canlilar (bir kez)
    pub fn take_mobs(&mut self, terrain: Terrain, center: Vec3) -> Option<Vec<SavedMob>> {
        let (count, radius) = self.args.mobs.take()?;
        let mut list = Vec::with_capacity(count);
        for i in 0..count as i32 * 8 {
            let at = |salt: u32| (hash2(i, 77, salt) * 2.0 - 1.0) * radius;
            let (x, z) = ((center.x + at(1)).round(), (center.z + at(2)).round());
            let h = terrain_height(x as i32, z as i32, terrain);
            if h > crate::SEA && list.len() < count {
                let kind = if i % 2 == 0 { MobKind::Cow } else { MobKind::Sheep };
                let pos = vec3(x, h as f32 + 0.5, z);
                list.push(SavedMob { roams: true, moved: true, ..SavedMob::new(kind, pos, hash2(i, 78, 3) * 6.0 - 3.0, 4) });
            }
        }
        Some(list)
    }

    /// Gorsel kontrol icin haritayi ekran goruntusunden hemen once ac
    pub fn wants_map(&self) -> bool {
        self.args.map
    }

    /// `--bench-still`: kamera ve gorunen saat sabit
    pub fn still(&self) -> bool {
        self.args.still.is_some()
    }

    /// `--bench-hour`: sabit oyun saati
    pub fn hour(&self) -> Option<f32> {
        self.args.hour
    }

    /// `--bench-shot`: olcum boyunca acik tutulacak gorunum
    pub fn shot(&self) -> BenchShot {
        self.args.shot
    }

    /// `--bench-survival`: yaratici mod kapali gorunur (can cubugu), hasar alinmaz
    /// `--bench-shot mobs`: --bench-mobs verilmediyse dogal suruler cekilir
    pub fn wild_mobs(&self) -> bool {
        self.wild && self.args.shot == BenchShot::Mobs
    }

    pub fn survival(&self) -> bool {
        self.args.survival
    }

    /// Dunyada gecen sure (oyuna girmeden 0)
    pub fn elapsed(&self) -> f32 {
        self.started.map_or(0.0, |s| s.elapsed().as_secs_f32())
    }

    /// `--bench-shot outline`: hedef cercevesi kontrolu
    pub fn outline(&self) -> bool {
        self.args.outline
    }

    /// `--bench-shot outline`: kameranin baktigi test blogu (dogusa gore sabit)
    pub fn outline_target(&self, spawn: Vec3) -> Cell {
        let c = crate::world::cell_of(spawn);
        (c.0 + 3, c.1 + 1, c.2)
    }

    /// t anindaki kamera: konum, yaw, pitch
    pub fn camera_at(&self, spawn: Vec3) -> (Vec3, f32, f32) {
        if let (BenchShot::River(inland), c) = (self.args.shot, crate::world::cell_of(spawn)) {
            if let Some((p, dir)) = crate::world::rivers::find_river(c.0, c.2, SEED.into(), inland as usize) {
                let eye = p - dir * 22.0;
                return (vec3(eye.x, crate::SEA as f32 + 17.0, eye.y), dir.y.atan2(dir.x), -0.55);
            }
        }
        if let (BenchShot::Tree(nth) | BenchShot::Fell(nth), c) = (self.args.shot, crate::world::cell_of(spawn)) {
            if let Some((x, y, z)) = crate::world::find_tree(c.0, c.2, SEED.into(), nth as usize) {
                let to = vec2(-0.8, 0.6);
                return (vec3(x as f32 - to.x * 14.0, y as f32 + 5.0, z as f32 - to.y * 14.0), to.y.atan2(to.x), 0.08);
            }
        }
        let spawn = spawn + self.args.origin.map_or(Vec3::ZERO, |(x, z)| vec3(x, 0.0, z));
        if self.args.outline {
            // Test bloguna yakindan, ust-on-capraz: ust, -x ve -z yuzleri ve
            // cercevenin 9 kenari gorunur
            let t = self.outline_target(spawn);
            let target = vec3(t.0 as f32, t.1 as f32, t.2 as f32);
            let eye = target + OUTLINE_EYE_OFFSET;
            let to = target - eye;
            let yaw = to.z.atan2(to.x);
            let pitch = (to.y / vec2(to.x, to.z).length()).atan();
            return (eye - vec3(0.0, 1.62, 0.0), yaw, pitch);
        }
        if let Some((x, z)) = self.water_site {
            return (vec3(x as f32 - 11.0, crate::SEA as f32 + 6.0, z as f32), 0.0, -0.6);
        }
        if matches!(self.args.shot, BenchShot::Poses(_)) {
            return (vec3(spawn.x, 90.0, spawn.z), 0.0, 0.0);
        }
        if self.args.shot == BenchShot::Clouds {
            return (vec3(spawn.x, 240.0, spawn.z), 0.33, -0.3);
        }
        let t = self.args.still.unwrap_or(self.elapsed());
        let pos = vec3(spawn.x + t * FLY_SPEED, FLY_HEIGHT, spawn.z + t * FLY_SPEED * 0.35);
        let yaw = 0.33 + (t * 0.4).sin() * 1.0;
        (pos, yaw, -0.28)
    }

    /// Gorsel kontrol: 4. saniyede (isinma icinde, olcumu bozmasin) ekran
    /// goruntusu, sonuc dosyasinin yanina
    /// `--bench-shot fell`: kesilecek agacin sirasi (bir kez; `--bench-shot-at` ile devrilmenin istenen ani cekilir)
    pub fn fell_now(&mut self) -> Option<usize> {
        let BenchShot::Fell(nth) = self.args.shot else {
            return None;
        };
        let due = !self.felled && self.elapsed() >= FELL_AT;
        self.felled |= due;
        due.then_some(nth as usize)
    }

    pub fn maybe_screenshot(&mut self) {
        let at = self.args.shot_at.unwrap_or(4.0);
        // Art arda iki kare (o.png, o.2.png): kareden kareye titreyen bir etki
        // tek goruntude belli olmaz
        if self.shots_taken < 2 && self.elapsed() >= at {
            self.shots_taken += 1;
            let path = self.args.out.with_extension(if self.shots_taken == 1 { "png" } else { "2.png" });
            get_screen_data().export_png(&path.to_string_lossy());
        }
    }

    /// Oyundaki her karede cagrilir. Sure dolduysa true.
    pub fn frame(&mut self) -> bool {
        let now = Instant::now();
        let started = *self.started.get_or_insert(now);
        if let Some(last) = self.last {
            let t = now.duration_since(started).as_secs_f32();
            self.frames.push((t, now.duration_since(last).as_secs_f32() * 1000.0));
        }
        self.last = Some(now);
        let t = now.duration_since(started).as_secs_f32();
        if t >= self.next_sample {
            self.next_sample = t + 0.5;
            let (ws, private, _) = crate::diagnostics::process_memory_mb();
            self.peak_ws = self.peak_ws.max(ws);
            self.peak_private = self.peak_private.max(private);
        }
        t >= self.args.seconds
    }

    pub fn write(&self, r: Report) {
        let (ws, private, peak_ws_os) = crate::diagnostics::process_memory_mb();
        let measure = |from: f32| -> (usize, f64, f64, f64) {
            let mut ms: Vec<f32> = self.frames.iter().filter(|f| f.0 >= from).map(|f| f.1).collect();
            if ms.is_empty() {
                return (0, 0.0, 0.0, 0.0);
            }
            let total: f64 = ms.iter().map(|&v| v as f64).sum();
            let avg_fps = ms.len() as f64 / (total / 1000.0);
            ms.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            let worst = (ms.len() / 100).max(1);
            let low1 = worst as f64 / (ms[..worst].iter().map(|&v| v as f64).sum::<f64>() / 1000.0);
            (ms.len(), avg_fps, low1, ms[0] as f64)
        };
        let (n_all, fps_all, low_all, max_all) = measure(0.0);
        let (n, fps, low, max) = measure(self.warmup());
        // Takilma: 30 FPS'in (33 ms) ve 60 FPS'in (16.7 ms) altina dusen kareler
        let slow = |limit: f32| {
            self.frames
                .iter()
                .filter(|f| f.0 >= self.warmup() && f.1 > limit)
                .count()
        };
        let (over33, over16) = (slow(33.3), slow(16.7));
        let text = format!(
            "gpu={}\n\
             ayar=gorus {} lod {} kalite {} {}x{} vsync kapali\n\
             sure_sn={:.1}\n\
             kare={} (tumu {})\n\
             fps_ort={:.1}\n\
             fps_1_dusuk={:.1}\n\
             en_uzun_kare_ms={:.1}\n\
             tumu_fps_ort={:.1}\n\
             tumu_fps_1_dusuk={:.1}\n\
             tumu_en_uzun_kare_ms={:.1}\n\
             ram_calisma_mb={:.0}\n\
             ram_private_mb={:.0}\n\
             ram_calisma_tepe_mb={:.0}\n\
             ram_private_tepe_mb={:.0}\n\
             chunk_yuklu={}\n\
             chunk_tam={}\n\
             chunk_saklanan={}\n\
             chunk_cizilen={}\n\
             bolge_yuklu={}\n\
             bolge_cizilen={}\n\
             draw_call={}\n\
             vertex={}\n\
             ucgen={}\n",
            self.gpu,
            self.args.view,
            self.args.lod,
            self.args.quality,
            screen_width(),
            screen_height(),
            self.elapsed(),
            n,
            n_all,
            fps,
            low,
            max,
            fps_all,
            low_all,
            max_all,
            ws,
            private,
            self.peak_ws.max(peak_ws_os),
            self.peak_private.max(private),
            r.loaded_chunks,
            r.full_chunks,
            r.stored_chunks,
            r.stats.chunks,
            r.regions,
            r.stats.regions,
            r.stats.draw_calls,
            r.stats.vertices,
            r.stats.triangles,
        );
        let mut text = text;
        text.push_str(&format!("takilma_33ms={}\ntakilma_16ms={}\n", over33, over16));
        text.push_str(&format!("bench_max={}\narazi_havuzu={}\n", self.args.max as u8, crate::render::pool::active() as u8));
        text.push_str(&format!(
            "vertex_tam_detay={}\nvertex_lod_chunk={}\nvertex_bolge={}\n",
            r.split.0, r.split.1, r.split.2
        ));
        // Indeksler artik mesh basina degil, ortak tamponda (bkz. render::mesh
        // shared_indices; u16 hali sabit 192 KB): gercek geometri = vertex tamponlari.
        // geometri_indeks = mesh'lerin cizdigi indeks sayisi (bilgi; bellekte yok).
        let (meshes, verts, idx) = r.geometry;
        text.push_str(&format!(
            "geometri_mesh={}\ngeometri_vertex={}\ngeometri_indeks={}\ngeometri_mb={:.1}\n",
            meshes,
            verts,
            idx,
            (verts * std::mem::size_of::<crate::render::ChunkVertex>()) as f64 / (1024.0 * 1024.0)
        ));
        let frames = self.cpu_frames.max(1) as f64;
        for (i, name) in SECTIONS.iter().enumerate() {
            let total = if i == S_FRAME { self.frame_cpu } else { self.sections[i] };
            text.push_str(&format!("cpu_ms_{}={:.3}\n", name, total * 1000.0 / frames));
        }
        // Asamalar ayrica istenir: aralarindaki bosaltmalar kareyi yavaslatir
        let stages = crate::render::timing::averages();
        let sum = stages.iter().fold((0.0, 0.0), |s, t| (s.0 + t.1, s.1 + t.2));
        text.push_str(&format!("asama islemci_ms ekran_karti_ms\ntoplam {:.3} {:.3}\n", sum.0, sum.1));
        for (name, cpu, gpu) in stages {
            text.push_str(&format!("{name} {cpu:.3} {gpu:.3}\n"));
        }
        let _ = std::fs::write(&self.args.out, text);
    }
}
