//! Karistirici: her konusmacinin titreme tamponundan 16 kHz kare ceker,
//! uzakliga gore kazancla toplar ve hoparlorun hizina donusturur. Hoparlor
//! (cpal cikis) geri cagrisi `render`'i cagirir; oyun tarafi kareleri `push`
//! ile ekler ve kazanclari `set_gain` ile gunceller.
use super::codec::{FRAME_SAMPLES, SAMPLE_RATE};
use super::jitter::JitterBuffer;
use std::collections::HashMap;

/// Kazanc degisimi yumusatma katsayisi (ornek basina): ani ses sicramasi olmasin
const GAIN_SMOOTH: f32 = 0.002;

#[derive(Debug)]
struct Speaker {
    buffer: JitterBuffer,
    /// Hedef kazanc (uzakliga gore) ve su anki (yumusatilmis) kazanc
    gain: f32,
    current: f32,
    frame: Vec<i16>,
    pos: usize,
}

impl Speaker {
    fn new(gain: f32) -> Self {
        Speaker {
            buffer: JitterBuffer::default(),
            gain,
            current: gain,
            frame: vec![0; FRAME_SAMPLES],
            pos: FRAME_SAMPLES,
        }
    }

    fn next(&mut self) -> f32 {
        if self.pos >= self.frame.len() {
            match self.buffer.pull() {
                Some(pcm) if !pcm.is_empty() => self.frame = pcm,
                _ => {
                    self.frame.clear();
                    self.frame.resize(FRAME_SAMPLES, 0);
                }
            }
            self.pos = 0;
        }
        let s = self.frame[self.pos] as f32 / 32768.0;
        self.pos += 1;
        self.current += (self.gain - self.current) * GAIN_SMOOTH;
        s * self.current
    }
}

#[derive(Debug)]
pub struct Mixer {
    speakers: HashMap<u64, Speaker>,
    /// Genel ses seviyesi (ayar; 1 = %100)
    volume: f32,
    /// 16 kHz -> cihaz hizi aradegeri
    phase: f64,
    prev: f32,
    next: f32,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer { speakers: HashMap::new(), volume: 1.0, phase: 1.0, prev: 0.0, next: 0.0 }
    }
}

impl Mixer {
    /// Cozulmus kare. Konusmaci yoksa acilir (kazanc `gain`).
    pub fn push(&mut self, id: u64, seq: u32, pcm: Vec<i16>, gain: f32) -> bool {
        self.speakers
            .entry(id)
            .or_insert_with(|| Speaker::new(gain))
            .buffer
            .push(seq, pcm)
    }

    pub fn set_gain(&mut self, id: u64, gain: f32) {
        if let Some(s) = self.speakers.get_mut(&id) {
            s.gain = gain.clamp(0.0, 4.0);
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = if volume.is_finite() { volume.clamp(0.0, 4.0) } else { 1.0 };
    }

    /// Oyundan ayrilanlarin tamponlari silinir
    pub fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.speakers.retain(|id, _| keep(*id));
    }

    pub fn clear(&mut self) {
        self.speakers.clear();
    }

    /// Bir 16 kHz ornek: butun konusmacilarin toplami
    fn next_sample(&mut self) -> f32 {
        let sum: f32 = self.speakers.values_mut().map(Speaker::next).sum();
        (sum * self.volume).clamp(-1.0, 1.0)
    }

    /// Cihaz hizinda `frames` kadar mono ornek uretir (her biri `write`'a gider)
    pub fn render(&mut self, device_rate: u32, frames: usize, mut write: impl FnMut(usize, f32)) {
        let step = SAMPLE_RATE as f64 / device_rate.max(1) as f64;
        for i in 0..frames {
            while self.phase >= 1.0 {
                self.prev = self.next;
                self.next = self.next_sample();
                self.phase -= 1.0;
            }
            let v = self.prev + (self.next - self.prev) * self.phase as f32;
            write(i, v);
            self.phase += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_speakers_with_gain_and_resamples() {
        let mut m = Mixer::default();
        for seq in 0..3 {
            m.push(1, seq, vec![16384; FRAME_SAMPLES], 1.0);
            m.push(2, seq, vec![8192; FRAME_SAMPLES], 0.5);
        }
        // 48 kHz'de 60 ms = 2880 ornek; ilk aradeger orneginden sonra sabit
        let mut out = vec![0.0f32; 2880];
        m.render(48_000, out.len(), |i, v| out[i] = v);
        let expect = 0.5 + 0.25 * 0.5;
        assert!(out[100..2800].iter().all(|v| (v - expect).abs() < 1e-3), "{}", out[100]);
        // Kareler bitti: sessizlik
        let mut tail = vec![1.0f32; 960];
        m.render(48_000, tail.len(), |i, v| tail[i] = v);
        assert!(tail[10..].iter().all(|v| v.abs() < 1e-6));
        m.retain(|id| id == 1);
        assert_eq!(m.speakers.len(), 1);
    }
}
