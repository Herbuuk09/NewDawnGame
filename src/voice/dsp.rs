//! Kucuk ses isleme parcalari: ornekleme hizi donusturucu ve ses kapisi.

/// Dogrusal aradegerli ornekleme hizi donusturucu (akis halinde). Hiz
/// dusurulurken once iki kademeli alcak geciren suzgec uygulanir (ortusme /
/// aliasing azalsin).
#[derive(Debug, Clone)]
pub struct Resampler {
    /// Giris ornegi basina cikis adimi (giris hizi / cikis hizi)
    step: f64,
    pos: f64,
    prev: f32,
    lp: [f32; 2],
    lp_a: f32,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let in_rate = in_rate.max(1) as f32;
        let out_rate = out_rate.max(1) as f32;
        // Kesim: cikis Nyquist'inin ~%80'i (16 kHz icin ~6.4 kHz)
        let lp_a = if in_rate > out_rate {
            let fc = out_rate * 0.4;
            1.0 - (-std::f32::consts::TAU * fc / in_rate).exp()
        } else {
            1.0
        };
        Resampler { step: in_rate as f64 / out_rate as f64, pos: 0.0, prev: 0.0, lp: [0.0; 2], lp_a }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for &x in input {
            let x = if self.lp_a < 1.0 {
                self.lp[0] += self.lp_a * (x - self.lp[0]);
                self.lp[1] += self.lp_a * (self.lp[0] - self.lp[1]);
                self.lp[1]
            } else {
                x
            };
            while self.pos < 1.0 {
                out.push(self.prev + (x - self.prev) * self.pos as f32);
                self.pos += self.step;
            }
            self.pos -= 1.0;
            self.prev = x;
        }
    }
}

/// Konusma bittikten sonra kapinin acik kaldigi kare (15 x 20 ms = 300 ms):
/// kelime sonlari ve kisa duraklamalar kesilmesin
pub const HANGOVER_FRAMES: u32 = 15;

/// Hassasiyet (0..100) -> RMS esigi. 100: en hassas (~-66 dBFS, neredeyse hep
/// acik), 50: ~-45 dBFS (sessiz dizustu mikrofonlari da gecer), 0: ~-34 dBFS.
pub fn sensitivity_threshold(sensitivity: f32) -> f32 {
    let s = (sensitivity / 100.0).clamp(0.0, 1.0);
    0.0005 + 0.02 * (1.0 - s) * (1.0 - s)
}

/// Basit ses kapisi: karenin RMS'i esigi gecince acilir, sustuktan sonra
/// HANGOVER_FRAMES kare daha acik kalir. Kapali iken hic kare gonderilmez.
#[derive(Debug, Default)]
pub struct VoiceGate {
    hang: u32,
}

impl VoiceGate {
    pub fn open(&mut self, frame: &[f32], threshold: f32) -> bool {
        if frame.is_empty() {
            return false;
        }
        let rms = (frame.iter().map(|x| x * x).sum::<f32>() / frame.len() as f32).sqrt();
        if rms >= threshold {
            self.hang = HANGOVER_FRAMES;
            true
        } else if self.hang > 0 {
            self.hang -= 1;
            true
        } else {
            false
        }
    }

    pub fn reset(&mut self) {
        self.hang = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_rates_and_dc() {
        let mut r = Resampler::new(48_000, 16_000);
        let mut out = Vec::new();
        r.process(&vec![0.5; 48_000], &mut out);
        assert!((out.len() as i32 - 16_000).abs() <= 1, "{}", out.len());
        // Sabit sinyal (suzgec oturduktan sonra) korunur
        assert!(out[1000..].iter().all(|v| (v - 0.5).abs() < 1e-3));
        let mut up = Resampler::new(16_000, 44_100);
        let mut out = Vec::new();
        up.process(&vec![0.25; 16_000], &mut out);
        assert!((out.len() as i32 - 44_100).abs() <= 2, "{}", out.len());
    }

    #[test]
    fn gate_opens_and_hangs_over() {
        let mut g = VoiceGate::default();
        let th = sensitivity_threshold(50.0);
        assert!(!g.open(&[0.0; 320], th), "sessizlik gonderilmez");
        assert!(g.open(&[0.2; 320], th));
        for _ in 0..HANGOVER_FRAMES {
            assert!(g.open(&[0.0; 320], th), "kisa duraklama kesilmez");
        }
        assert!(!g.open(&[0.0; 320], th));
        assert!(sensitivity_threshold(100.0) < sensitivity_threshold(0.0));
    }

    #[test]
    fn default_sensitivity_passes_quiet_mic() {
        // Sessiz dizustu mikrofonu: ~-40 dBFS konusma varsayilan (50) ile gecer
        let mut g = VoiceGate::default();
        let quiet = 0.01f32; // RMS -40 dBFS
        assert!(g.open(&[quiet; 320], sensitivity_threshold(50.0)));
        // Ama gurultu tabani (-70 dBFS) kapiyi acmaz
        let mut g = VoiceGate::default();
        assert!(!g.open(&[0.0003; 320], sensitivity_threshold(50.0)));
        assert!(!g.open(&[0.0003; 320], sensitivity_threshold(100.0)));
    }
}
