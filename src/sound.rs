//! Oyun sesleri (cpal): kisa sesleri varsayilan hoparlorden calar. Hata oyunu
//! durdurmaz; cihaz acilamazsa ses cikmaz.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// Sesin yeri
#[derive(Clone, Copy, PartialEq)]
pub enum Pan {
    Center,
    /// Calarken soldan saga kayar (acilis yazilari)
    Sweep,
    /// 0 sol, 1 sag
    At(f32),
}

/// Calan bir ses
struct Playing {
    clip: usize,
    pan: Pan,
    at: f32,
    speed: f32,
    gain: f32,
    /// Tizleri kisan suzgecin gecirgenligi (1 = suzulmez) ve son degeri
    open: f32,
    last: f32,
}

struct Mix {
    clips: Vec<Clip>,
    playing: Vec<Playing>,
    /// Hepsinin sesi; `fading` ise saniyede `FADE` kadar azalir
    level: f32,
    fading: bool,
}

const FADE: f32 = 1.6;
/// Toprak altindan gelen sesin suzgeci (48 kHz'de ~500 Hz)
const MUFFLED: f32 = 0.065;

impl Mix {
    /// Siradaki ornek (sol, sag)
    fn next(&mut self, out_rate: f32) -> (f32, f32) {
        if self.fading {
            self.level = (self.level - FADE / out_rate).max(0.0);
        }
        let (mut l, mut r) = (0.0, 0.0);
        for p in &mut self.playing {
            let clip = &self.clips[p.clip];
            let s = &clip.samples;
            let i = p.at as usize;
            if i + 1 < s.len() {
                let v = (s[i] + (s[i + 1] - s[i]) * p.at.fract()) * p.gain * self.level;
                p.last += (v - p.last) * p.open;
                let v = p.last;
                let pan = match p.pan {
                    Pan::Center => 0.5,
                    Pan::Sweep => 0.2 + 0.6 * p.at / s.len() as f32,
                    Pan::At(side) => side,
                };
                l += v * (1.0 - pan).sqrt();
                r += v * pan.sqrt();
            }
            p.at += p.speed * clip.rate / out_rate;
        }
        (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
    }
}

/// Seslerin calicisi; birakilinca cihaz kapanir
pub struct Player {
    mix: Arc<Mutex<Mix>>,
    /// Cihaz koptu (kulaklik cikti vb.)
    lost: Arc<AtomicBool>,
    _stream: cpal::Stream,
}

impl Player {
    pub fn open(wavs: &[&[u8]]) -> Result<Player, String> {
        let clips = wavs.iter().map(|w| parse_wav(w)).collect::<Option<Vec<_>>>().ok_or("ses dosyası okunamadı")?;
        let lost = Arc::new(AtomicBool::new(false));
        let mix = Arc::new(Mutex::new(Mix { clips, playing: Vec::new(), level: 1.0, fading: false }));
        let device = cpal::default_host().default_output_device().ok_or("ses çıkışı bulunamadı")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, mix.clone(), lost.clone()),
            SampleFormat::I16 => build::<i16>(&device, config, mix.clone(), lost.clone()),
            SampleFormat::I32 => build::<i32>(&device, config, mix.clone(), lost.clone()),
            other => return Err(format!("desteklenmeyen ses çıkışı biçimi: {other:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Player { mix, lost, _stream: stream })
    }

    /// `open`daki `clip` numarali sesi bastan calar (oncekiler surer).
    /// `speed`: 1 oldugu gibi
    pub fn play(&self, clip: usize, gain: f32, speed: f32, pan: Pan) {
        self.start(Playing { clip, pan, at: 0.0, speed, gain, open: 1.0, last: 0.0 });
    }

    fn start(&self, p: Playing) {
        if let Ok(mut m) = self.mix.lock() {
            let Mix { clips, playing, .. } = &mut *m;
            playing.retain(|q| q.at < clips[q.clip].samples.len() as f32);
            playing.push(p);
        }
    }

    /// Calanlari yumusakca susturur
    pub fn fade_out(&self) {
        if let Ok(mut m) = self.mix.lock() {
            m.fading = true;
        }
    }
}

/// Oyun icindeki sesler; sira `WAVS` ile ayni
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sound {
    /// Kirilan tas ve maden
    Stone,
    /// Yaprak ve bitki
    Leaves,
    /// Oduna inen balta
    Knock,
    /// Devrilen govdenin gicirdamasi
    Creak,
    /// Agacin yere carpmasi: govde ve ezilen yapraklar
    Crash,
    Cow,
    Sheep,
    Zombie,
}

const WAVS: [&[u8]; 8] = [
    include_bytes!("../assets/sounds/tas.wav"),
    include_bytes!("../assets/sounds/yaprak.wav"),
    include_bytes!("../assets/sounds/balta.wav"),
    include_bytes!("../assets/sounds/gicirti.wav"),
    include_bytes!("../assets/sounds/devrilme.wav"),
    include_bytes!("../assets/sounds/inek.wav"),
    include_bytes!("../assets/sounds/koyun.wav"),
    include_bytes!("../assets/sounds/zombi.wav"),
];

impl Sound {
    /// Yakindaki sesin yuksekligi ve duyulmaz oldugu uzaklik (blok)
    pub fn reach(self) -> (f32, f32) {
        match self {
            Sound::Stone | Sound::Leaves => (0.6, 24.0),
            Sound::Knock => (0.7, 24.0),
            Sound::Creak => (0.75, 48.0),
            Sound::Crash => (0.95, 64.0),
            Sound::Cow | Sound::Sheep | Sound::Zombie => (0.55, 32.0),
        }
    }
}

/// Blok ve agac sesleri; cihaz ilk seste acilir
#[derive(Default)]
pub struct BlockSounds {
    player: Option<Player>,
    /// Cihaz acilamadi: her seste yeniden denenmez
    silent: bool,
    count: usize,
}

/// Baltanin tak diye vurdugu bloklar
pub fn is_wooden(block: u8) -> bool {
    use crate::blocks::{is_branch, CRAFTING_TABLE, LADDER, PLANKS, WOOD};
    matches!(block, WOOD | PLANKS | CRAFTING_TABLE | LADDER) || is_branch(block)
}

/// Kirilan blogun sesi
fn break_sound(block: u8) -> Option<Sound> {
    use crate::blocks::{is_plant, COAL_BLOCK, COAL_ORE, COBBLESTONE, FURNACE, IRON_ORE, LEAVES, STONE};
    match block {
        STONE | COBBLESTONE | COAL_ORE | COAL_BLOCK | IRON_ORE | FURNACE => Some(Sound::Stone),
        LEAVES => Some(Sound::Leaves),
        _ if is_plant(block) => Some(Sound::Leaves),
        _ if is_wooden(block) => Some(Sound::Knock),
        _ => None,
    }
}

impl BlockSounds {
    /// `block` kirildi, oyuncudan `distance` blok uzakta
    pub fn broken(&mut self, block: u8, distance: f32) {
        if let Some(sound) = break_sound(block) {
            self.play(sound, distance);
        }
    }

    pub fn play(&mut self, sound: Sound, distance: f32) {
        self.play_at(sound, distance, 0.5, false);
    }

    /// `side`: 0 sol, 1 sag. `muffled`: arada toprak var, tizler gelmez
    pub fn play_at(&mut self, sound: Sound, distance: f32, side: f32, muffled: bool) {
        let (gain, hearing) = sound.reach();
        let near = 1.0 - distance / hearing;
        if near <= 0.0 || self.silent {
            return;
        }
        if self.player.as_ref().is_none_or(|p| p.lost.load(Ordering::Relaxed)) {
            self.player = Player::open(&WAVS).map_err(|e| eprintln!("Ses calinamadi: {e}")).ok();
            self.silent = self.player.is_none();
        }
        if let Some(p) = &self.player {
            // Her seferinde biraz farkli: ayni ses tekrarlaniyor gibi olmasin
            let speed = [1.0, 0.93, 1.06, 0.97, 1.03][self.count % 5];
            self.count += 1;
            let open = if muffled { MUFFLED } else { 1.0 };
            p.start(Playing { clip: sound as usize, pan: Pan::At(side), at: 0.0, speed, gain: gain * near * near, open, last: 0.0 });
        }
    }
}

fn build<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: StreamConfig, mix: Arc<Mutex<Mix>>, lost: Arc<AtomicBool>) -> Result<cpal::Stream, String> {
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
            move |e| {
                eprintln!("Ses cihazi hatasi: {e}");
                if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated) {
                    lost.store(true, Ordering::Relaxed);
                }
            },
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
        let mut m = Mix { clips: vec![clip], playing: vec![Playing { clip: 0, pan: Pan::Sweep, at: 0.0, speed: 1.0, gain: 1.0, open: 1.0, last: 0.0 }], level: 1.0, fading: false };
        let half = |m: &mut Mix| (0..(secs * 24000.0) as usize).map(|_| m.next(48000.0)).fold((0.0, 0.0), |a, v| (a.0 + v.0.abs(), a.1 + v.1.abs()));
        let (a, b) = (half(&mut m), half(&mut m));
        assert!(a.0 > a.1 && b.1 > b.0);
        for _ in 0..100 {
            m.next(48000.0);
        }
        assert_eq!(m.next(48000.0), (0.0, 0.0));
        assert!(parse_wav(b"RIFF").is_none());
    }

    #[test]
    fn game_sounds_are_short_and_match_their_blocks() {
        use crate::blocks::*;
        for (i, wav) in WAVS.iter().enumerate() {
            let c = parse_wav(wav).expect("wav");
            let secs = c.samples.len() as f32 / c.rate;
            let longest = if i >= Sound::Creak as usize { 4.0 } else { 1.2 };
            assert!((0.2..longest).contains(&secs), "{i}: {secs}");
        }
        assert_eq!((break_sound(STONE), break_sound(LEAVES), break_sound(TALL_GRASS)), (Some(Sound::Stone), Some(Sound::Leaves), Some(Sound::Leaves)));
        assert_eq!((break_sound(WOOD), break_sound(DIRT), break_sound(AIR)), (Some(Sound::Knock), None, None));
    }
}
