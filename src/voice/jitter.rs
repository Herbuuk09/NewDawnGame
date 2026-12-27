//! Konusmaci basina titreme (jitter) tamponu: agdan karisik sirayla / gec
//! gelen kareleri sira numarasina (seq) gore dizer, hoparlor her 20 ms'de bir
//! kare ceker.
//!
//! - Konusma baslarken START_DEPTH kare (60 ms) birikince calmaya baslar
//!   (ya da MAX_WAIT_PULLS cekis beklediyse elindekiyle).
//! - Kaybolan kare yerine sessizlik calinir, sira ilerler.
//! - Calinmis siradan eski (gec gelen) kare atilir; tampon MAX_DEPTH'i
//!   asarsa en eskiler atilir (gecikme birikmesin).
//! - Tampon bosalinca (konusma bitti) yeniden "bekleme"ye doner: sonraki
//!   konusma (ya da yeniden baglanip sayaci sifirlanan oyuncu) temiz baslar.
use std::collections::BTreeMap;

/// Calmaya baslamak icin biriken kare (3 x 20 ms = 60 ms gecikme)
pub const START_DEPTH: usize = 3;
/// Tamponda en fazla bu kadar kare (240 ms); fazlasi en eskiden atilir
pub const MAX_DEPTH: usize = 12;
/// Az kareyle bu kadar cekis beklendiyse yine de calmaya basla
pub const MAX_WAIT_PULLS: u32 = 3;
/// Calinan siradan bu kadar geride kalan kare "gec" degil, gonderenin sayaci
/// sifirlanmis demektir (yeniden baglandi): tampon sifirlanir
const RESET_GAP: u32 = 200;
/// Kayip bu kadar kareyi asarsa bosluk atlanir, siradaki mevcut kareye gecilir
const MAX_GAP: u32 = 5;

/// `a`, `b`'den once mi? (sarmali sayac)
fn seq_before(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

#[derive(Debug, Default)]
pub struct JitterBuffer {
    frames: BTreeMap<u32, Vec<i16>>,
    /// Calinacak siradaki kare; None: bekleniyor (calmiyor)
    next: Option<u32>,
    waited: u32,
}

impl JitterBuffer {
    /// Kareyi ekler. Gec gelen (calinmis siradan eski) ya da tekrarlanan
    /// kare atilir: false.
    pub fn push(&mut self, seq: u32, pcm: Vec<i16>) -> bool {
        if let Some(next) = self.next {
            if seq_before(seq, next) {
                if next.wrapping_sub(seq) < RESET_GAP {
                    return false; // gec geldi: calma sirasi gecti
                }
                self.reset();
            }
        }
        if self.frames.contains_key(&seq) {
            return false;
        }
        self.frames.insert(seq, pcm);
        while self.frames.len() > MAX_DEPTH {
            self.frames.pop_first();
            if self.next.is_some() {
                self.next = self.frames.keys().next().copied();
            }
        }
        true
    }

    /// Siradaki 20 ms. None: sessizlik (bekleniyor, kayip ya da bitti).
    pub fn pull(&mut self) -> Option<Vec<i16>> {
        let next = match self.next {
            Some(n) => n,
            None => {
                if self.frames.is_empty() {
                    self.waited = 0;
                    return None;
                }
                if self.frames.len() < START_DEPTH && self.waited < MAX_WAIT_PULLS {
                    self.waited += 1;
                    return None;
                }
                self.waited = 0;
                *self.frames.keys().next()?
            }
        };
        if let Some(pcm) = self.frames.remove(&next) {
            self.next = Some(next.wrapping_add(1));
            return Some(pcm);
        }
        // Kare yok: tampon bossa konusma bitti, degilse kayip
        match self.frames.keys().next().copied() {
            None => {
                self.next = None;
                self.waited = 0;
            }
            Some(first) if first.wrapping_sub(next) > MAX_GAP => self.next = Some(first),
            Some(_) => self.next = Some(next.wrapping_add(1)),
        }
        None
    }

    pub fn reset(&mut self) {
        self.frames.clear();
        self.next = None;
        self.waited = 0;
    }

    #[cfg(test)]
    pub fn queued(&self) -> usize {
        self.frames.len()
    }

    #[cfg(test)]
    pub fn is_playing(&self) -> bool {
        self.next.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: i16) -> Vec<i16> {
        vec![v; 4]
    }

    fn first(p: Option<Vec<i16>>) -> Option<i16> {
        p.map(|f| f[0])
    }

    #[test]
    fn reorders_and_waits_for_start_depth() {
        let mut jb = JitterBuffer::default();
        assert!(jb.push(11, frame(11)));
        assert_eq!(jb.pull(), None, "tek kareyle hemen calmaz");
        assert!(jb.push(10, frame(10)));
        assert!(jb.push(12, frame(12)));
        assert!(!jb.push(12, frame(12)), "tekrar atilir");
        // Ters gelse de sirayla calinir
        assert_eq!(first(jb.pull()), Some(10));
        assert_eq!(first(jb.pull()), Some(11));
        assert_eq!(first(jb.pull()), Some(12));
        // Bitti: bekleme durumuna doner
        assert_eq!(jb.pull(), None);
        assert!(!jb.is_playing());
    }

    #[test]
    fn late_frames_dropped_and_lost_frames_skipped() {
        let mut jb = JitterBuffer::default();
        for s in [1, 2, 3, 5] {
            jb.push(s, frame(s as i16));
        }
        assert_eq!(first(jb.pull()), Some(1));
        assert_eq!(first(jb.pull()), Some(2));
        assert!(!jb.push(1, frame(1)), "calinmis siradan eski kare atilir");
        assert_eq!(first(jb.pull()), Some(3));
        assert_eq!(jb.pull(), None, "4 kayip: sessizlik");
        assert!(!jb.push(4, frame(4)), "kaybin yerine gec gelen kare de atilir");
        assert_eq!(first(jb.pull()), Some(5));
    }

    #[test]
    fn overflow_drops_oldest_and_short_bursts_still_play() {
        let mut jb = JitterBuffer::default();
        for s in 0..(MAX_DEPTH as u32 + 5) {
            jb.push(s, frame(s as i16));
        }
        assert_eq!(jb.queued(), MAX_DEPTH);
        assert_eq!(first(jb.pull()), Some(5), "en eskiler atildi");
        // Kisa konusma (START_DEPTH'ten az): biraz bekleyip yine calar
        let mut jb = JitterBuffer::default();
        jb.push(100, frame(1));
        let mut got = None;
        for _ in 0..=MAX_WAIT_PULLS {
            got = got.or(first(jb.pull()));
        }
        assert_eq!(got, Some(1));
    }

    #[test]
    fn sender_restart_resets_and_big_gap_jumps() {
        let mut jb = JitterBuffer::default();
        for s in 5000..5003 {
            jb.push(s, frame(1));
        }
        jb.pull();
        // Gonderen yeniden baglandi: sayac 0'dan
        assert!(jb.push(0, frame(7)));
        assert!(jb.push(1, frame(8)));
        assert!(jb.push(2, frame(9)));
        assert_eq!(first(jb.pull()), Some(7));
        // Buyuk bosluk: beklemeden mevcut kareye atlanir
        jb.push(50, frame(50));
        jb.pull(); // 8
        jb.pull(); // 9
        assert_eq!(jb.pull(), None);
        assert_eq!(first(jb.pull()), Some(50));
    }
}
