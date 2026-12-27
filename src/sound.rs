//! Oyun sesleri (cpal): kisa sesleri varsayilan hoparlorden calar. Hata oyunu
//! durdurmaz; cihaz acilamazsa ses cikmaz.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::{Arc, Mutex};

/// Bellekteki ses: tek kanal, 16 bit
struct Clip {
    rate: f32,
    samples: Vec<f32>,
}

/// 16 bit tek kanalli wav okur
fn parse_wav(bytes: &[u8]) -> Option<Clip> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut rate) = (12, None);
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_le_bytes(head[4..8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..at + 8 + len)?;
        match &head[0..4] {
            b"fmt " => {
                let u16_at = |i: usize| body.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
                if (u16_at(0)?, u16_at(2)?, u16_at(14)?) != (1, 1, 16) {
                    return None;
                }
                rate = Some(u32::from_le_bytes(body.get(4..8)?.try_into().ok()?) as f32);
            }
            b"data" => {
                let samples = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                return Some(Clip { rate: rate?, samples });
            }
            _ => {}
        }
        at += 8 + len + len % 2;
    }
    None
}

/// Calan bir ses
struct Playing {
    at: f32,
    speed: f32,
    gain: f32,
}

struct Mix {
    clip: Clip,
    playing: Vec<Playing>,
    /// Hepsinin sesi; `fading` ise saniyede `FADE` kadar azalir
    level: f32,
    fading: bool,
}

const FADE: f32 = 1.6;

impl Mix {
    /// Siradaki ornek (sol, sag). Ses calarken soldan saga kayar.
    fn next(&mut self, out_rate: f32) -> (f32, f32) {
        if self.fading {
            self.level = (self.level - FADE / out_rate).max(0.0);
        }
        let s = &self.clip.samples;
        let (mut l, mut r) = (0.0, 0.0);
        for p in &mut self.playing {
            let i = p.at as usize;
            if i + 1 < s.len() {
                let v = (s[i] + (s[i + 1] - s[i]) * p.at.fract()) * p.gain * self.level;
                let pan = 0.2 + 0.6 * p.at / s.len() as f32;
                l += v * (1.0 - pan).sqrt();
                r += v * pan.sqrt();
            }
            p.at += p.speed * self.clip.rate / out_rate;
        }
        (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
    }
}

/// Bir sesin calicisi; birakilinca cihaz kapanir
pub struct Player {
    mix: Arc<Mutex<Mix>>,
    _stream: cpal::Stream,
}

impl Player {
    pub fn open(wav: &[u8]) -> Result<Player, String> {
        let clip = parse_wav(wav).ok_or("ses dosyası okunamadı")?;
        let mix = Arc::new(Mutex::new(Mix { clip, playing: Vec::new(), level: 1.0, fading: false }));
        let device = cpal::default_host().default_output_device().ok_or("ses çıkışı bulunamadı")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, mix.clone()),
            SampleFormat::I16 => build::<i16>(&device, config, mix.clone()),
            SampleFormat::I32 => build::<i32>(&device, config, mix.clone()),
            other => return Err(format!("desteklenmeyen ses çıkışı biçimi: {other:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Player { mix, _stream: stream })
    }

    /// Sesi bastan calar (oncekiler surer). `speed`: 1 oldugu gibi
    pub fn play(&self, gain: f32, speed: f32) {
        if let Ok(mut m) = self.mix.lock() {
            let len = m.clip.samples.len() as f32;
            m.playing.retain(|p| p.at < len);
            m.playing.push(Playing { at: 0.0, speed, gain });
        }
    }

    /// Calanlari yumusakca susturur
    pub fn fade_out(&self) {
        if let Ok(mut m) = self.mix.lock() {
            m.fading = true;
        }
    }
}

fn build<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: StreamConfig, mix: Arc<Mutex<Mix>>) -> Result<cpal::Stream, String> {
    let rate = config.sample_rate as f32;
    let channels = config.channels.max(1) as usize;
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _| {
                let Ok(mut m) = mix.lock() else {
                    return data.fill(T::EQUILIBRIUM);
                };
                for frame in data.chunks_mut(channels) {
                    let (l, r) = m.next(rate);
                    for (c, out) in frame.iter_mut().enumerate() {
                        *out = T::from_sample(match c {
                            _ if channels == 1 => (l + r) * 0.5,
                            0 => l,
                            1 => r,
                            _ => 0.0,
                        });
                    }
                }
            },
            |e| eprintln!("Ses cihazi hatasi: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_moves_left_to_right_and_ends() {
        let clip = parse_wav(crate::intro::SWOOSH).expect("wav");
        let secs = clip.samples.len() as f32 / clip.rate;
        assert!((2.5..4.0).contains(&secs), "{secs}");
        let mut m = Mix { clip, playing: vec![Playing { at: 0.0, speed: 1.0, gain: 1.0 }], level: 1.0, fading: false };
        let half = |m: &mut Mix| (0..(secs * 24000.0) as usize).map(|_| m.next(48000.0)).fold((0.0, 0.0), |a, v| (a.0 + v.0.abs(), a.1 + v.1.abs()));
        let (a, b) = (half(&mut m), half(&mut m));
        assert!(a.0 > a.1 && b.1 > b.0);
        for _ in 0..100 {
            m.next(48000.0);
        }
        assert_eq!(m.next(48000.0), (0.0, 0.0));
        assert!(parse_wav(b"RIFF").is_none());
    }
}
