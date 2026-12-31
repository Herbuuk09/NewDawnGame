//! Detay gecisi: once yeni mesh eskisinin ustunde seffaftan belirir, tamamlaninca
//! eskisi eriyip gider. Her an biri opaktir: arada delik kalmaz.
use super::{big_region_of, region_of, region_span, RegionKey, World};
use crate::render::GpuMesh;

/// Gecisin suresi (sn)
pub const FADE_SECS: f64 = 1.2;

/// Gecislerin saati. Suresi 0 ise (dunya yuklenirken) gecis aninda biter.
#[derive(Clone, Copy, Default)]
pub struct FadeClock {
    now: f64,
    secs: f64,
    /// Baslamis gecislerin sonuncusu ne zaman biter (0: gecis yok)
    end: f64,
}

impl FadeClock {
    /// Simdi bir gecis baslar; baslangic anini verir
    pub(super) fn begin(&mut self) -> f64 {
        self.end = self.now + self.secs;
        self.now
    }

    /// Ilerleme 0..1
    pub fn progress(&self, born: f64) -> f32 {
        if self.secs <= 0.0 {
            return 1.0;
        }
        ((self.now - born) / self.secs).clamp(0.0, 1.0) as f32
    }

    pub(super) fn done(&self, born: f64) -> bool {
        self.progress(born) >= 1.0
    }
}

/// Yerini yenisi alan, erimekte olan mesh
pub struct Ghost {
    pub mesh: GpuMesh,
    /// Kosesi ve kenari (blok), en yuksek noktasi
    pub corner: (i32, i32),
    pub size: i32,
    pub max_y: i32,
    pub born: f64,
}

impl World {
    /// Her karede: gecislerin saati ilerler
    pub fn set_fade_time(&mut self, now: f64) {
        self.fade.now = now;
        self.fade.secs = FADE_SECS;
    }

    /// Suren gecis var mi: arkasindakini gosteren yari saydam mesh'ler olabilir
    pub fn fading(&self) -> bool {
        self.fade.end > 0.0 || !self.ghosts.is_empty()
    }

    /// Biten gecisleri birakir. `true`: son gecis yeni bitti, yeri dolan
    /// chunk ve bolgeler artik silinebilir.
    pub(super) fn finish_fades(&mut self) -> bool {
        let fade = self.fade;
        self.ghosts.retain(|g| !fade.done(g.born));
        let over = fade.end > 0.0 && fade.now >= fade.end;
        if over {
            self.fade.end = 0.0;
        }
        over
    }

    pub(super) fn leave_ghost(&mut self, mesh: Option<GpuMesh>, corner: (i32, i32), size: i32, max_y: i32) {
        if let Some(mesh) = mesh.filter(|_| self.fade.secs > 0.0) {
            let born = self.fade.begin();
            self.ghosts.push(Ghost { mesh, corner, size, max_y, born });
        }
    }

    /// Bolge silinirken: yerini alanlarin ustunden eriyerek kalkar
    pub(super) fn melt_region(&mut self, rk: RegionKey) {
        if let Some(r) = self.regions.remove(&rk) {
            let size = region_span(rk) * 16;
            self.leave_ghost(r.mesh, (rk.0 * size, rk.1 * size), size, r.max_y);
        }
    }

    /// Hazir bolge mesh'i yerini ne kadar aldi (0: hic, 1: tamamen)
    fn taken_by(&self, rk: RegionKey) -> f32 {
        self.regions.get(&rk).filter(|r| r.active && r.is_built()).map_or(0.0, |r| self.fade.progress(r.ready))
    }

    pub fn chunk_taken(&self, cx: i32, cz: i32) -> f32 {
        self.taken_by(region_of(cx, cz)).max(self.taken_by(big_region_of(cx, cz)))
    }

    pub fn region_taken(&self, rk: RegionKey) -> f32 {
        if rk.2 == 0 { self.taken_by(super::region_parent(rk)) } else { 0.0 }
    }
}

/// Cizimde kullanilan saydamlik (`DrawItem::fade`; 0: opak). `shown`: kendi
/// ilerlemesi (ilk yarida belirir), `taken`: yerini alaninki (ikinci yarida erir).
pub fn fade_value(shown: f32, taken: f32) -> f32 {
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    if taken > 0.5 {
        (1.0 - smooth(taken * 2.0 - 1.0)).max(0.002)
    } else if shown < 0.5 {
        smooth(shown * 2.0).max(0.002)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{jobs::RegionJob, lod::build_region, stream};

    fn mesh() -> crate::render::PackedGeometry {
        let job = RegionJob { world_id: 0, terrain: 5.into(), rk: (0, 0, 0), version: 1, lod: 3, leaf_quality: 1, modified: vec![] };
        build_region(&job).0
    }

    #[test]
    fn new_detail_fades_in_over_the_old_one() {
        let mut w = World::new(5);
        w.chunks.insert((0, 0), crate::world::Chunk::new_far());
        // Yuklenirken gecis yok
        w.install_mesh(0, 0, mesh(), 2);
        assert!(w.ghosts.is_empty() && w.fade.progress(w.chunks[&(0, 0)].born) == 1.0);
        w.set_fade_time(10.0);
        assert_eq!(w.fade.progress(w.chunks[&(0, 0)].born), 1.0, "yuklenmis chunk erimez");
        w.install_mesh(0, 0, mesh(), 1);
        assert_eq!(w.ghosts.len(), 1);
        // Ayni detayda yeniden kurulan (blok kirildi) aninda degisir
        w.install_mesh(0, 0, mesh(), 1);
        assert_eq!(w.ghosts.len(), 1);
        w.set_fade_time(10.0 + FADE_SECS * 0.5);
        let t = w.fade.progress(w.chunks[&(0, 0)].born);
        assert!((t - 0.5).abs() < 1e-4 && !w.finish_fades());
        assert_eq!((fade_value(0.25, 0.0), fade_value(1.0, 0.75)), (0.5, 0.5));
        // Her an biri opak
        assert!((0..=20).map(|i| i as f32 / 20.0).all(|t| fade_value(t, 0.0) == 0.0 || fade_value(1.0, t) == 0.0));
        w.set_fade_time(10.1 + FADE_SECS);
        assert!(w.finish_fades() && w.ghosts.is_empty());
        assert!(!w.finish_fades(), "bir kez haber verir");
        assert_eq!(fade_value(w.fade.progress(w.chunks[&(0, 0)].born), 0.0), 0.0);
    }

    /// Chunk'lar, ustlerine gelen bolge tamamen belirene kadar kalir
    #[test]
    fn chunks_stay_until_the_region_has_faded_in() {
        let mut w = World::new(5);
        w.set_fade_time(10.0);
        w.chunks.insert((1, 1), crate::world::Chunk::new_far());
        w.install_mesh(1, 1, mesh(), 1);
        stream::activate(&mut w, (0, 0, 0), 3);
        assert_eq!(w.chunk_taken(1, 1), 0.0, "mesh'i yokken yer almaz");
        let version = w.regions[&(0, 0, 0)].version;
        w.set_fade_time(20.0);
        w.install_region((0, 0, 0), version, 3, mesh(), (40, Vec::new()));
        w.set_fade_time(20.0 + FADE_SECS * 0.5);
        assert!((w.chunk_taken(1, 1) - 0.5).abs() < 1e-4 && !w.region_covers(1, 1));
        w.set_fade_time(20.1 + FADE_SECS);
        assert!(w.region_covers(1, 1));
        w.melt_region((0, 0, 0));
        assert_eq!((w.ghosts.len(), w.ghosts[0].size, w.regions.len()), (1, 128, 0));
    }
}
