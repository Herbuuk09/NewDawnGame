//! Ses kodlayici: IMA ADPCM, 4 bit / ornek (saf Rust, bagimliliksiz).
//!
//! Bir kare = 20 ms, 16 kHz mono = 320 ornek. Bicim (FRAME_BYTES = 163):
//! `[ilk ornek i16 LE (2)] [adim numarasi (1)] [320 x 4 bit]` (her baytta
//! once dusuk yarim: ornek 2k, sonra yuksek yarim: ornek 2k+1).
//! Her kare kendi basligini tasir: kaybolan kare sonrakileri bozmaz.
//! Bit hizi: 163 bayt x 50 kare/sn = ~65 kbit/sn.

/// Ornekleme hizi (Hz)
pub const SAMPLE_RATE: u32 = 16_000;
/// Bir karedeki ornek sayisi (20 ms)
pub const FRAME_SAMPLES: usize = 320;
/// Kodlanmis karenin bayt sayisi
pub const FRAME_BYTES: usize = 3 + FRAME_SAMPLES / 2;

// Ag protokolu (sunucu da bilir) ayni boyutu bekler
const _: () = assert!(FRAME_BYTES == crate::protocol::VOICE_FRAME_BYTES);
const _: () = assert!(STEP_TABLE.len() == crate::protocol::VOICE_MAX_STEP_INDEX as usize + 1);

const INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

const STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80,
    88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544,
    598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749,
    3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635,
    13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Kodlayici ve cozucunun ortak durumu (tahmin ve adim numarasi)
#[derive(Clone, Copy, Debug)]
struct State {
    predictor: i32,
    index: i32,
}

impl State {
    /// Bir 4 bitlik kodu uygular (kodlayici da ayni yolla ilerler: ikisi ayrismaz)
    fn apply(&mut self, code: u8) -> i16 {
        let step = STEP_TABLE[self.index as usize];
        let mut diff = step >> 3;
        if code & 4 != 0 {
            diff += step;
        }
        if code & 2 != 0 {
            diff += step >> 1;
        }
        if code & 1 != 0 {
            diff += step >> 2;
        }
        if code & 8 != 0 {
            self.predictor -= diff;
        } else {
            self.predictor += diff;
        }
        self.predictor = self.predictor.clamp(i16::MIN as i32, i16::MAX as i32);
        self.index = (self.index + INDEX_TABLE[code as usize]).clamp(0, 88);
        self.predictor as i16
    }

    fn encode_sample(&mut self, sample: i16) -> u8 {
        let step = STEP_TABLE[self.index as usize];
        let mut diff = sample as i32 - self.predictor;
        let mut code = 0u8;
        if diff < 0 {
            code = 8;
            diff = -diff;
        }
        if diff >= step {
            code |= 4;
            diff -= step;
        }
        if diff >= step >> 1 {
            code |= 2;
            diff -= step >> 1;
        }
        if diff >= step >> 2 {
            code |= 1;
        }
        self.apply(code);
        code
    }
}

/// Kodlayici: adim numarasi kareden kareye tasinir (ses seviyesine hizli uyar)
#[derive(Debug, Default)]
pub struct Encoder {
    index: i32,
}

impl Encoder {
    pub fn encode(&mut self, pcm: &[i16; FRAME_SAMPLES]) -> Vec<u8> {
        let mut st = State { predictor: pcm[0] as i32, index: self.index };
        let mut out = Vec::with_capacity(FRAME_BYTES);
        out.extend_from_slice(&pcm[0].to_le_bytes());
        out.push(st.index as u8);
        for pair in pcm.chunks_exact(2) {
            let lo = st.encode_sample(pair[0]);
            let hi = st.encode_sample(pair[1]);
            out.push(lo | (hi << 4));
        }
        self.index = st.index;
        out
    }
}

/// Kareyi cozer. Boyutu ya da basligi bozuksa None.
pub fn decode(data: &[u8]) -> Option<Vec<i16>> {
    if data.len() != FRAME_BYTES || data[2] as usize >= STEP_TABLE.len() {
        return None;
    }
    let mut st = State {
        predictor: i16::from_le_bytes([data[0], data[1]]) as i32,
        index: data[2] as i32,
    };
    let mut out = Vec::with_capacity(FRAME_SAMPLES);
    for &b in &data[3..] {
        out.push(st.apply(b & 0x0F));
        out.push(st.apply(b >> 4));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frame: usize, amp: f32, hz: f32) -> [i16; FRAME_SAMPLES] {
        let mut pcm = [0i16; FRAME_SAMPLES];
        for (i, s) in pcm.iter_mut().enumerate() {
            let t = (frame * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
            *s = (amp * (t * hz * std::f32::consts::TAU).sin()) as i16;
        }
        pcm
    }

    #[test]
    fn roundtrip_error_is_small() {
        let mut enc = Encoder::default();
        for (amp, hz) in [(8000.0, 440.0), (20000.0, 1200.0), (2000.0, 300.0)] {
            let mut enc_frames = Vec::new();
            for f in 0..10 {
                let pcm = sine(f, amp, hz);
                let data = enc.encode(&pcm);
                assert_eq!(data.len(), FRAME_BYTES);
                enc_frames.push((pcm, data));
            }
            // Ilk kareler adim uyumu icin; sonrakilerde hata kucuk olmali
            for (pcm, data) in enc_frames.iter().skip(2) {
                let out = decode(data).unwrap();
                assert_eq!(out.len(), FRAME_SAMPLES);
                let (mut err2, mut sig2) = (0.0f64, 0.0f64);
                for (a, b) in pcm.iter().zip(&out) {
                    let e = (*a as f64) - (*b as f64);
                    err2 += e * e;
                    sig2 += (*a as f64) * (*a as f64);
                }
                let snr_db = 10.0 * (sig2 / err2.max(1.0)).log10();
                assert!(snr_db > 20.0, "SNR {snr_db:.1} dB (genlik {amp}, {hz} Hz)");
                let max_err = pcm.iter().zip(&out).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                assert!(max_err < (amp as i32) / 4, "en buyuk hata {max_err}");
            }
        }
    }

    #[test]
    fn silence_stays_silent_and_bad_frames_rejected() {
        let mut enc = Encoder::default();
        let data = enc.encode(&[0; FRAME_SAMPLES]);
        let out = decode(&data).unwrap();
        assert!(out.iter().all(|s| s.abs() <= 8), "sessizlik sessiz kalmali");
        assert!(decode(&data[..FRAME_BYTES - 1]).is_none());
        let mut bad = data.clone();
        bad[2] = 89;
        assert!(decode(&bad).is_none());
        // Tam olcek kare tasmadan kodlanir
        let loud = [i16::MAX; FRAME_SAMPLES];
        let out = decode(&enc.encode(&loud)).unwrap();
        assert!(out[FRAME_SAMPLES - 1] > 30_000);
    }
}
