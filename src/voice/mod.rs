//! Sesli sohbet (P ile mikrofon ac / kapa).
//!
//! Akis: mikrofon (cpal, cihaz hizi) -> mono -> 16 kHz (`dsp::Resampler`) ->
//! 20 ms kareler -> ses kapisi (`dsp::VoiceGate`, sessizlik gonderilmez) ->
//! IMA ADPCM (`codec`, 163 bayt / kare, ~65 kbit/sn) -> `Msg::Voice`
//! (guvenilmez kanal, sira numarali). Host / dedicated sunucu kareyi
//! gonderen disindaki herkese dagitir (bkz. protocol::forward_voice).
//!
//! Alici: `receive` -> cozulur -> konusmacinin titreme tamponu (`jitter`) ->
//! hoparlor geri cagrisinda karistirilir (`mixer`), uzakliga gore kazancla
//! (`distance_gain`: 16 bloga kadar tam, sonra azalir ama hic susmaz).
//!
//! Ses cihazi yoksa / bozulursa oyun durmaz: bir kez yazilir, cihaz birakilir
//! ve 2 sn sonra yeniden denenir (or. varsayilan cikis degisti).
//! Olcum modunda (`--bench`) tamamen kapali.
pub mod codec;
pub mod dsp;
pub mod io;
pub mod jitter;
pub mod mixer;

use codec::{Encoder, FRAME_SAMPLES, SAMPLE_RATE};
use dsp::{sensitivity_threshold, Resampler, VoiceGate};
use io::{AudioStream, CaptureQueue};
use mixer::Mixer;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bu uzakliga (blok) kadar ses tam duyulur
pub const FULL_VOLUME_DISTANCE: f32 = 16.0;
/// En uzaktaki oyuncunun sesi bile bu kazancin altina dusmez (hic susmaz)
pub const MIN_DISTANCE_GAIN: f32 = 0.15;
/// Son karesinden bu kadar sn sonrasina kadar oyuncu "konusuyor" gorunur
const SPEAKING_HOLD_SECS: f64 = 0.3;

/// Uzakliga gore kazanc: 16 bloga kadar 1, sonra yavasca azalir
/// (40 blokta ~0.5, 100 blokta ~0.22), en az MIN_DISTANCE_GAIN.
pub fn distance_gain(distance: f32) -> f32 {
    if !distance.is_finite() {
        return MIN_DISTANCE_GAIN;
    }
    let over = (distance - FULL_VOLUME_DISTANCE).max(0.0);
    (1.0 / (1.0 + over / 24.0)).max(MIN_DISTANCE_GAIN)
}

/// Kopan / acilamayan cihaz bu kadar bekledikten sonra yeniden denenir
const RETRY_COOLDOWN: Duration = Duration::from_secs(2);
/// Tam sifir mikrofon sesi bu kadar surerse uyarilir (sn)
const ZERO_WARN_SECS: usize = 2;
/// Cok kisik (ama sifir olmayan) mikrofon sesi bu kadar surerse uyarilir (sn)
const QUIET_WARN_SECS: usize = 5;
/// Bu tepe degerinin altindaki mikrofon sesi "cok kisik" sayilir (~-66 dBFS)
const QUIET_PEAK: f32 = 0.0005;
/// Mikrofon uyarilarina eklenen ipucu
const MIC_HINT: &str = "[Ses] Dizüstünde mikrofon kapatma tuşuna (Fn) bakın; Windows Ses > Giriş seviyesini ya da Realtek konsolunu kontrol edin";

pub struct VoiceChat {
    /// Olcum modu ya da kalici hata: hicbir cihaz acilmaz
    enabled: bool,
    mic_on: bool,
    mixer: Arc<Mutex<Mixer>>,
    output: Option<AudioStream>,
    /// Hoparlor koptu / acilamadi: bu andan once yeniden denenmez
    output_retry_at: Option<Instant>,
    /// Hoparlor sorunu yazildi (duzelene kadar tekrar yazilmaz)
    output_down: bool,
    input: Option<AudioStream>,
    /// Mikrofon calisirken koptu: mikrofon acik kalir, bu anda yeniden acilir
    input_retry_at: Option<Instant>,
    /// P bir harekete atanmis uyarisi yazildi mi
    p_hint_shown: bool,
    capture: CaptureQueue,
    resampler: Option<Resampler>,
    /// 16 kHz'e donusmus, kareye tamamlanmayi bekleyen ornekler
    pending: Vec<f32>,
    gate: VoiceGate,
    encoder: Encoder,
    seq: u32,
    /// Son kare gonderildi mi (HUD'daki mikrofon parlar)
    transmitting: bool,
    /// Konusmacinin son karesinin geldigi an (isim etiketindeki isaret)
    last_heard: HashMap<u64, f64>,
    /// Sohbete yazilmayi bekleyen satirlar (hata, durum)
    messages: VecDeque<String>,
    /// Ust uste gelen tam sifir mikrofon ornegi (cihaz hizinda)
    silent_samples: usize,
    /// Ust uste gelen cok kisik (QUIET_PEAK alti) mikrofon ornegi
    quiet_samples: usize,
    /// "Mikrofondan ses gelmiyor" / "cok kisik" bu acilista yazildi mi
    silent_warned: bool,
}

impl VoiceChat {
    pub fn new(enabled: bool) -> Self {
        VoiceChat {
            enabled,
            mic_on: false,
            mixer: Arc::new(Mutex::new(Mixer::default())),
            output: None,
            output_retry_at: None,
            output_down: false,
            input: None,
            input_retry_at: None,
            p_hint_shown: false,
            capture: Arc::new(Mutex::new(Default::default())),
            resampler: None,
            pending: Vec::new(),
            gate: VoiceGate::default(),
            encoder: Encoder::default(),
            seq: 0,
            transmitting: false,
            last_heard: HashMap::new(),
            messages: VecDeque::new(),
            silent_samples: 0,
            quiet_samples: 0,
            silent_warned: false,
        }
    }

    pub fn mic_on(&self) -> bool {
        self.mic_on
    }

    /// Su an ses gonderiliyor mu (mikrofon acik ve kapi acik)
    pub fn transmitting(&self) -> bool {
        self.mic_on && self.transmitting
    }

    /// Mikrofonu ac / kapa. Acilamazsa kapali kalir ve hata bir kez yazilir.
    pub fn set_mic(&mut self, on: bool) {
        if on == self.mic_on {
            return;
        }
        if !on || !self.enabled {
            self.mic_on = false;
            self.input = None;
            self.input_retry_at = None;
            self.transmitting = false;
            return;
        }
        match self.open_mic() {
            Ok(()) => self.mic_on = true,
            Err(e) => {
                eprintln!("Sesli sohbet: {e}");
                self.messages.push_back(format!("[Ses] {e}"));
            }
        }
    }

    /// Mikrofon akisini acar ve isleme durumunu sifirlar
    fn open_mic(&mut self) -> Result<(), String> {
        if let Ok(mut q) = self.capture.lock() {
            q.clear();
        }
        let stream = io::open_input(Arc::clone(&self.capture))?;
        self.resampler = Some(Resampler::new(stream.rate, SAMPLE_RATE));
        self.input = Some(stream);
        self.input_retry_at = None;
        self.pending.clear();
        self.gate.reset();
        self.silent_samples = 0;
        self.quiet_samples = 0;
        self.silent_warned = false;
        Ok(())
    }

    /// P ile ac / kapa; durum sohbete yazilir (acilamazsa sadece hata yazilir)
    pub fn toggle_mic(&mut self) {
        let was = self.mic_on;
        self.set_mic(!was);
        if self.mic_on != was {
            let line = if self.mic_on { "[Ses] Mikrofon açık (P)" } else { "[Ses] Mikrofon kapalı (P)" };
            self.messages.push_back(line.to_string());
        }
    }

    /// P bir harekete atandigi icin mikrofon P ile acilamiyor: bir kez anlatilir
    pub fn hint_p_bound(&mut self) {
        if !self.enabled || self.p_hint_shown {
            return;
        }
        self.p_hint_shown = true;
        self.messages.push_back(
            "[Ses] P tuşu bir harekete atanmış, mikrofon P ile açılamaz. Ayarlar > Kontroller'den o tuşu değiştirin"
                .to_string(),
        );
    }

    /// Hoparloru ac (cok oyunculu oturum varken). Acilamazsa / koparsa bir kez
    /// yazilir ve RETRY_COOLDOWN sonra yeniden denenir (or. kulaklik takildi).
    pub fn ensure_output(&mut self) {
        if !self.enabled || self.output.is_some() {
            return;
        }
        if self.output_retry_at.is_some_and(|t| Instant::now() < t) {
            return;
        }
        match io::open_output(Arc::clone(&self.mixer)) {
            Ok(stream) => {
                self.output = Some(stream);
                self.output_retry_at = None;
                if std::mem::take(&mut self.output_down) {
                    self.messages.push_back("[Ses] Ses çıkışı yeniden bağlandı".to_string());
                }
            }
            Err(e) => {
                self.output_retry_at = Some(Instant::now() + RETRY_COOLDOWN);
                if !self.output_down {
                    self.output_down = true;
                    eprintln!("Sesli sohbet: {e}");
                    self.messages.push_back(format!("[Ses] {e}"));
                }
            }
        }
    }

    /// Oturum bitti: hoparlor kapanir, tamponlar silinir
    pub fn stop_output(&mut self) {
        self.output = None;
        self.output_retry_at = None;
        self.output_down = false;
        if let Ok(mut m) = self.mixer.lock() {
            m.clear();
        }
        self.last_heard.clear();
    }

    /// Sohbete yazilacak siradaki satir. Her kare cagrilir: kopan cihazlar
    /// burada birakilir, mikrofon bekleme suresi dolunca yeniden acilir.
    pub fn take_error(&mut self) -> Option<String> {
        if self.input.as_ref().is_some_and(|s| s.failed.load(Ordering::Relaxed)) {
            // Mikrofon acik kalir, biraz sonra yeniden denenir
            self.input = None;
            self.transmitting = false;
            self.input_retry_at = Some(Instant::now() + RETRY_COOLDOWN);
            self.messages.push_back("[Ses] Mikrofon bağlantısı koptu, yeniden deneniyor".to_string());
        }
        if self.mic_on && self.input.is_none() && self.input_retry_at.is_some_and(|t| Instant::now() >= t) {
            match self.open_mic() {
                Ok(()) => self.messages.push_back("[Ses] Mikrofon yeniden bağlandı".to_string()),
                Err(e) => {
                    eprintln!("Sesli sohbet: {e}");
                    self.input_retry_at = Some(Instant::now() + RETRY_COOLDOWN);
                }
            }
        }
        if self.output.as_ref().is_some_and(|s| s.failed.load(Ordering::Relaxed)) {
            // ensure_output bekleme suresinden sonra yeniden acar
            self.output = None;
            self.output_retry_at = Some(Instant::now() + RETRY_COOLDOWN);
            if !self.output_down {
                self.output_down = true;
                self.messages.push_back("[Ses] Ses çıkışı bağlantısı koptu, yeniden deneniyor".to_string());
            }
        }
        self.messages.pop_front()
    }

    pub fn set_volume(&mut self, volume: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.set_volume(volume);
        }
    }

    /// Konusmacilarin uzakliga gore kazanclari ve oyundan ayrilanlarin silinmesi
    pub fn update_speakers(&mut self, gains: &[(u64, f32)]) {
        if let Ok(mut m) = self.mixer.lock() {
            for &(id, gain) in gains {
                m.set_gain(id, gain);
            }
            m.retain(|id| gains.iter().any(|(g, _)| *g == id));
        }
        self.last_heard.retain(|id, _| gains.iter().any(|(g, _)| g == id));
    }

    /// Agdan gelen ses karesi. Bozuk kare atilir.
    pub fn receive(&mut self, id: u64, seq: u32, data: &[u8], gain: f32, now: f64) {
        if !self.enabled || self.output.is_none() {
            return;
        }
        let Some(pcm) = codec::decode(data) else {
            return;
        };
        if let Ok(mut m) = self.mixer.lock() {
            m.push(id, seq, pcm, gain);
        }
        self.last_heard.insert(id, now);
    }

    /// Bu oyuncu su an konusuyor mu (isim etiketindeki isaret)
    pub fn is_speaking(&self, id: u64, now: f64) -> bool {
        self.last_heard.get(&id).is_some_and(|t| now - *t <= SPEAKING_HOLD_SECS)
    }

    /// Mikrofondan biriken sesi kodlar: gonderilecek (seq, kare) listesi.
    /// Mikrofon kapaliysa bos. `sensitivity`: 0..100.
    pub fn poll(&mut self, sensitivity: f32) -> Vec<(u32, Vec<u8>)> {
        let mut out = Vec::new();
        if !self.mic_on {
            return out;
        }
        let raw: Vec<f32> = match self.capture.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => return out,
        };
        // Windows / surucu / Fn tusu mikrofonu kapattiysa akis acilir ama hep
        // tam sifir gelir (2 sn); cok kisik seviye ise 5 sn surerse yazilir.
        // Acilis basina bir kez.
        let peak = raw.iter().fold(0f32, |m, s| m.max(s.abs()));
        if peak == 0.0 {
            self.silent_samples += raw.len();
        } else {
            self.silent_samples = 0;
        }
        if peak < QUIET_PEAK {
            self.quiet_samples += raw.len();
        } else {
            self.quiet_samples = 0;
        }
        if !self.silent_warned {
            let rate = self.input.as_ref().map_or(48_000, |s| s.rate) as usize;
            let warning = if self.silent_samples >= rate * ZERO_WARN_SECS {
                Some("[Ses] Mikrofondan ses gelmiyor (sinyal tamamen sıfır: mikrofon kapalı ya da engelli)")
            } else if self.quiet_samples >= rate * QUIET_WARN_SECS {
                Some("[Ses] Mikrofon sesi çok kısık, konuşmanız duyulmayabilir")
            } else {
                None
            };
            if let Some(w) = warning {
                self.silent_warned = true;
                self.messages.push_back(w.to_string());
                self.messages.push_back(MIC_HINT.to_string());
            }
        }
        if let Some(r) = self.resampler.as_mut() {
            r.process(&raw, &mut self.pending);
        }
        let threshold = sensitivity_threshold(sensitivity);
        let mut used = 0;
        while self.pending.len() - used >= FRAME_SAMPLES {
            let frame = &self.pending[used..used + FRAME_SAMPLES];
            used += FRAME_SAMPLES;
            self.transmitting = self.gate.open(frame, threshold);
            if !self.transmitting {
                continue;
            }
            let mut pcm = [0i16; FRAME_SAMPLES];
            for (d, s) in pcm.iter_mut().zip(frame) {
                *d = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            out.push((self.seq, self.encoder.encode(&pcm)));
            self.seq = self.seq.wrapping_add(1);
        }
        self.pending.drain(..used);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_gain_full_near_quiet_far_never_silent() {
        assert_eq!(distance_gain(0.0), 1.0);
        assert_eq!(distance_gain(FULL_VOLUME_DISTANCE), 1.0);
        assert!((distance_gain(40.0) - 0.5).abs() < 0.01);
        assert!(distance_gain(100.0) < distance_gain(40.0));
        assert_eq!(distance_gain(100_000.0), MIN_DISTANCE_GAIN);
        assert_eq!(distance_gain(f32::NAN), MIN_DISTANCE_GAIN);
    }

    /// Elle: gercek ses cihazlariyla ac / kapa (cihaz yoksa hata metni, panik yok)
    #[test]
    #[ignore]
    fn real_devices_open_and_close() {
        let mut v = VoiceChat::new(true);
        v.ensure_output();
        v.set_mic(true);
        let (mut frames, mut raw) = (0, 0);
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            raw += v.capture.lock().map_or(0, |q| q.len());
            frames += v.poll(100.0).len();
        }
        println!(
            "cikis: {}, mikrofon: {}, ham ornek: {raw}, kare: {frames}, hata: {:?}",
            v.output.is_some(),
            v.mic_on(),
            v.take_error()
        );
        v.set_mic(false);
        v.stop_output();
    }

    /// Elle teshis: cihazlari listeler, hoparlorden 2 sn 440 Hz ton calarken
    /// mikrofonu dinler; sessizlik ve ton sirasindaki seviyeleri yazar.
    #[test]
    #[ignore]
    fn diag_mic_levels_with_tone() {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        println!("host: {:?}", host.id());
        let name = |d: &cpal::Device| d.description().map(|x| x.to_string()).unwrap_or_else(|e| format!("? ({e})"));
        if let Some(d) = host.default_input_device() {
            println!("varsayilan mikrofon: {} {:?}", name(&d), d.default_input_config());
        } else {
            println!("varsayilan mikrofon YOK");
        }
        if let Some(d) = host.default_output_device() {
            println!("varsayilan cikis: {} {:?}", name(&d), d.default_output_config());
        }
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                println!("  giris cihazi: {}", name(&d));
            }
        }
        let mut t = 0usize;
        let mut seq = 0u32;
        let mut measure = |v: &mut VoiceChat, ms: u64, tone: bool| {
            let mut all = Vec::new();
            for _ in 0..ms / 20 {
                if tone {
                    let pcm: Vec<i16> = (0..FRAME_SAMPLES)
                        .map(|_| {
                            t += 1;
                            ((t as f32 * 440.0 * std::f32::consts::TAU / SAMPLE_RATE as f32).sin() * 12000.0) as i16
                        })
                        .collect();
                    if let Ok(mut m) = v.mixer.lock() {
                        m.push(7, seq, pcm, 1.0);
                    }
                    seq += 1;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
                if let Ok(mut q) = v.capture.lock() {
                    all.extend(q.drain(..));
                }
            }
            let rms = (all.iter().map(|x| x * x).sum::<f32>() / all.len().max(1) as f32).sqrt();
            let peak = all.iter().fold(0f32, |m, x| m.max(x.abs()));
            let zeros = all.iter().filter(|x| **x == 0.0).count();
            (all.len(), rms, peak, zeros)
        };
        let mut v = VoiceChat::new(true);
        v.set_mic(true);
        println!("mikrofon acik: {}, hata: {:?}", v.mic_on(), v.messages);
        let (n, rms, peak, zeros) = measure(&mut v, 1500, false);
        println!("SESSIZ: ornek {n}, rms {rms:.6} ({:.1} dBFS), tepe {peak:.6}, tam sifir {zeros}", 20.0 * rms.max(1e-9).log10());
        // Ton: 16 kHz kareleri dogrudan karistiriciya
        v.ensure_output();
        println!("cikis acik: {}", v.output.is_some());
        let (n, rms, peak, zeros) = measure(&mut v, 2000, true);
        println!("TON: ornek {n}, rms {rms:.6} ({:.1} dBFS), tepe {peak:.6}, tam sifir {zeros}", 20.0 * rms.max(1e-9).log10());
        v.set_mic(false);
        v.stop_output();
    }

    /// Uctan uca (cihazsiz): 48 kHz mikrofon sesi -> kapi -> ADPCM -> Msg::Voice
    /// ikili bicim -> forward_voice -> alicinin karistiricisi -> 44.1 kHz hoparlor.
    /// Sessizlik hic kare uretmez; 440 Hz ton ayni frekans ve seviyede cikar.
    #[test]
    fn end_to_end_tone_survives_whole_pipeline() {
        use crate::protocol::{decode, encode, forward_voice, Msg};
        let mut tx = VoiceChat::new(true);
        // Mikrofon acilmis gibi (cihaz yerine kuyruga elle yazilir)
        tx.mic_on = true;
        tx.resampler = Some(Resampler::new(48_000, SAMPLE_RATE));
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let (amp, freq) = (0.3f32, 440.0f32);
        let mut t = 0usize;
        let (mut sent, mut out) = (0usize, Vec::<f32>::new());
        for step in 0..150 {
            // 20 ms mikrofon: ilk 25 adim sessiz, sonra ton
            let tone = step >= 25;
            if let Ok(mut q) = tx.capture.lock() {
                for _ in 0..960 {
                    t += 1;
                    let s = if tone { (t as f32 * freq * std::f32::consts::TAU / 48_000.0).sin() * amp } else { 0.0 };
                    q.push_back(s);
                }
            }
            let frames = tx.poll(50.0);
            if !tone {
                assert!(frames.is_empty(), "sessizlik gonderildi");
            }
            for (seq, data) in frames {
                sent += 1;
                // Istemci -> host: ikili mesaj, host gondereni kendisi yazar
                let wire = encode(&Msg::Voice { id: 0, seq, data });
                let Some(Msg::Voice { seq, data, .. }) = decode(&wire) else { panic!("cozulemedi") };
                let forwarded = forward_voice(42, seq, data).expect("host aktarmadi");
                let Some(Msg::Voice { id, seq, data }) = decode(&encode(&forwarded)) else { panic!() };
                assert_eq!(id, 42);
                let pcm = codec::decode(&data).expect("kare bozuk");
                mixer.lock().unwrap().push(id, seq, pcm, 1.0);
            }
            // Hoparlor geri cagrisi: 20 ms = 2 x 441 ornek (44.1 kHz)
            for _ in 0..2 {
                mixer.lock().unwrap().render(44_100, 441, |_, v| out.push(v));
            }
        }
        assert!(sent >= 120, "ton kareleri gonderilmedi: {sent}");
        // Son 2 sn (ton suruyor): seviye ve frekans
        let tail = &out[out.len() - 88_200..];
        let rms = (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt();
        let want = amp / 2f32.sqrt();
        assert!((rms - want).abs() < want * 0.15, "seviye {rms} (beklenen {want})");
        let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / 2.0;
        assert!((crossings - freq).abs() < 5.0, "frekans {crossings} Hz");
        // Gecikme: tonun ilk duyuldugu an (ton 0.5 sn'de basladi)
        let first = out.iter().position(|v| v.abs() > 0.05).unwrap() as f32 / 44_100.0;
        let latency_ms = (first - 0.5) * 1000.0;
        assert!((0.0..150.0).contains(&latency_ms), "gecikme {latency_ms} ms");
        println!("gonderilen kare {sent}, rms {rms:.3}/{want:.3}, frekans {crossings} Hz, gecikme {latency_ms:.0} ms");
    }

    #[test]
    fn all_zero_mic_warns_once() {
        let mut v = VoiceChat::new(true);
        v.mic_on = true;
        v.resampler = Some(Resampler::new(48_000, SAMPLE_RATE));
        let feed = |v: &mut VoiceChat, s: f32, n: usize| {
            v.capture.lock().unwrap().extend(std::iter::repeat(s).take(n));
            v.poll(50.0);
        };
        feed(&mut v, 0.0, 48_000);
        assert!(v.take_error().is_none(), "1 sn erken");
        feed(&mut v, 0.0, 48_000);
        let first = v.take_error().unwrap();
        assert!(first.starts_with("[Ses] Mikrofondan ses gelmiyor") && first.contains("sıfır"), "{first}");
        assert!(v.take_error().unwrap().contains("(Fn)"), "ipucu satiri");
        feed(&mut v, 0.0, 96_000);
        feed(&mut v, 0.0, 200_000);
        assert!(v.take_error().is_none(), "bir kez yazilir");
        // Gercek (kisik bile olsa) sinyal sayaci sifirlar
        let mut w = VoiceChat::new(true);
        w.mic_on = true;
        w.resampler = Some(Resampler::new(48_000, SAMPLE_RATE));
        feed(&mut w, 0.0, 60_000);
        feed(&mut w, 1e-6, 10);
        feed(&mut w, 0.0, 60_000);
        assert!(w.take_error().is_none());
        // Sifir degil ama cok kisik: 5 sn sonra ayri uyari
        let mut q = VoiceChat::new(true);
        q.mic_on = true;
        q.resampler = Some(Resampler::new(48_000, SAMPLE_RATE));
        feed(&mut q, 1e-4, 48_000 * 4);
        assert!(q.take_error().is_none(), "4 sn erken");
        feed(&mut q, 1e-4, 48_000);
        assert!(q.take_error().unwrap().contains("çok kısık"));
        assert!(q.take_error().unwrap().contains("Realtek"));
        // Normal seviye kisik sayacini sifirlar
        let mut n = VoiceChat::new(true);
        n.mic_on = true;
        n.resampler = Some(Resampler::new(48_000, SAMPLE_RATE));
        feed(&mut n, 1e-4, 48_000 * 4);
        feed(&mut n, 0.05, 480);
        feed(&mut n, 1e-4, 48_000 * 4);
        assert!(n.take_error().is_none());
    }

    #[test]
    fn toggle_messages_and_p_hint() {
        // Cihazsiz: kapatma mesaji (acma gercek cihaz ister, burada denenmez)
        let mut v = VoiceChat::new(true);
        v.mic_on = true;
        v.toggle_mic();
        assert!(!v.mic_on());
        assert_eq!(v.take_error().as_deref(), Some("[Ses] Mikrofon kapalı (P)"));
        v.hint_p_bound();
        assert!(v.take_error().unwrap().contains("Kontroller"));
        v.hint_p_bound();
        assert!(v.take_error().is_none(), "ipucu bir kez");
    }

    #[test]
    fn stop_output_resets_retry_state() {
        let mut v = VoiceChat::new(true);
        v.output_down = true;
        v.output_retry_at = Some(Instant::now() + Duration::from_secs(60));
        v.stop_output();
        assert!(!v.output_down && v.output_retry_at.is_none());
    }

    #[test]
    fn disabled_voice_never_opens_devices() {
        // Olcum modu: P'ye basilsa da mikrofon acilmaz, hata da olmaz
        let mut v = VoiceChat::new(false);
        v.toggle_mic();
        assert!(!v.mic_on());
        v.ensure_output();
        assert!(v.output.is_none());
        assert!(v.take_error().is_none());
        assert!(v.poll(50.0).is_empty());
        v.receive(1, 0, &[0; codec::FRAME_BYTES], 1.0, 0.0);
        assert!(!v.is_speaking(1, 0.0));
    }
}
