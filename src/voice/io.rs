//! Ses cihazlari (cpal): mikrofon ve hoparlor akislari.
//!
//! Hatalar asla oyunu durdurmaz: akis acilamazsa `Err(metin)`, calisirken
//! cihaz koparsa `failed` bayragi kalkar ve oyun tarafi akisi birakip biraz
//! sonra yeniden acmayi dener (zararsiz xrun'lar yok sayilir).
use super::mixer::Mixer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, Sample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Mikrofondan gelip henuz islenmemis ornekler (cihaz hizinda, mono)
pub type CaptureQueue = Arc<Mutex<VecDeque<f32>>>;

/// Acik bir akis; birakilinca (drop) cihaz kapanir
pub struct AudioStream {
    _stream: cpal::Stream,
    pub rate: u32,
    pub failed: Arc<AtomicBool>,
}

/// Akis hata geri cagrisi. Xrun (tampon tasmasi / bosalmasi) zararsizdir,
/// akis surer: yok sayilir. Diger hatalar (cihaz koptu, akis gecersiz)
/// `flag`'i kaldirir; sadece ilki yazilir.
fn error_handler(flag: Arc<AtomicBool>) -> impl FnMut(cpal::Error) + Send + 'static {
    move |e: cpal::Error| {
        if e.kind() == cpal::ErrorKind::Xrun {
            return;
        }
        if !flag.swap(true, Ordering::Relaxed) {
            eprintln!("Ses cihazi hatasi: {e}");
        }
    }
}

/// Mikrofon tamponu icin istenen sure: ~100 ms (kisa takilmalarda ornek kaybolmasin)
const INPUT_BUFFER_SECS: f32 = 0.1;

/// Mikrofonu acar: ornekler mono'ya indirilip `queue`'ya eklenir (en fazla 1 sn).
pub fn open_input(queue: CaptureQueue) -> Result<AudioStream, String> {
    let host = cpal::default_host();
    let device = host.default_input_device().ok_or("mikrofon bulunamadı")?;
    let supported = device.default_input_config().map_err(|e| format!("mikrofon ayarı okunamadı: {e}"))?;
    let config: StreamConfig = supported.config();
    let rate = config.sample_rate;
    let channels = config.channels.max(1) as usize;
    let format = supported.sample_format();
    let open = |config: StreamConfig| -> Result<(cpal::Stream, Arc<AtomicBool>), String> {
        let failed = Arc::new(AtomicBool::new(false));
        let q = Arc::clone(&queue);
        let on_error = error_handler(Arc::clone(&failed));
        let stream = match format {
            SampleFormat::F32 => build_input::<f32>(&device, config, channels, rate, q, on_error),
            SampleFormat::F64 => build_input::<f64>(&device, config, channels, rate, q, on_error),
            SampleFormat::I8 => build_input::<i8>(&device, config, channels, rate, q, on_error),
            SampleFormat::I16 => build_input::<i16>(&device, config, channels, rate, q, on_error),
            SampleFormat::I24 => build_input::<cpal::I24>(&device, config, channels, rate, q, on_error),
            SampleFormat::I32 => build_input::<i32>(&device, config, channels, rate, q, on_error),
            SampleFormat::U8 => build_input::<u8>(&device, config, channels, rate, q, on_error),
            SampleFormat::U16 => build_input::<u16>(&device, config, channels, rate, q, on_error),
            other => return Err(format!("desteklenmeyen mikrofon biçimi: {other:?}")),
        }?;
        stream.play().map_err(|e| format!("mikrofon başlatılamadı: {e}"))?;
        Ok((stream, failed))
    };
    // Cihazin izin verdigi araliktaysa daha buyuk tampon istenir; olmazsa varsayilan
    let wanted = (rate as f32 * INPUT_BUFFER_SECS) as u32;
    let fixed = match *supported.buffer_size() {
        SupportedBufferSize::Range { min, max } if min <= max && max > 0 => Some(wanted.clamp(min.max(1), max)),
        _ => None,
    };
    let (stream, failed) = match fixed {
        Some(frames) => open(StreamConfig { buffer_size: BufferSize::Fixed(frames), ..config }).or_else(|e| {
            eprintln!("Sesli sohbet: {frames} karelik tampon olmadi ({e}), varsayilan deneniyor");
            open(config)
        })?,
        None => open(config)?,
    };
    Ok(AudioStream { _stream: stream, rate, failed })
}

/// Bir karedeki (butun kanallar) mutlak degeri en buyuk ornek
fn loudest(frame: impl Iterator<Item = f32>) -> f32 {
    frame.fold(0.0f32, |m, v| if v.abs() > m.abs() { v } else { m })
}

fn build_input<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    rate: u32,
    queue: CaptureQueue,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let cap = rate as usize; // 1 sn
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                let Ok(mut q) = queue.lock() else {
                    return;
                };
                // Mono: karedeki en buyuk genlikli kanal (bir kanal sessizse
                // seviye yariya dusmesin)
                for frame in data.chunks(channels) {
                    q.push_back(loudest(frame.iter().map(|s| f32::from_sample(*s))));
                }
                let extra = q.len().saturating_sub(cap);
                q.drain(..extra);
            },
            on_error,
            None,
        )
        .map_err(|e| format!("mikrofon açılamadı: {e}"))
}

/// Hoparloru acar: karistirici her geri cagrida mono uretir, butun kanallara yazilir.
pub fn open_output(mixer: Arc<Mutex<Mixer>>) -> Result<AudioStream, String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("ses çıkışı bulunamadı")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("ses çıkışı ayarı okunamadı: {e}"))?;
    let config: StreamConfig = supported.config();
    let rate = config.sample_rate;
    let channels = config.channels.max(1) as usize;
    let failed = Arc::new(AtomicBool::new(false));
    let on_error = error_handler(Arc::clone(&failed));
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build_output::<f32>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::F64 => build_output::<f64>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::I8 => build_output::<i8>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::I16 => build_output::<i16>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::I24 => build_output::<cpal::I24>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::I32 => build_output::<i32>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::U8 => build_output::<u8>(&device, config, channels, rate, mixer, on_error),
        SampleFormat::U16 => build_output::<u16>(&device, config, channels, rate, mixer, on_error),
        other => return Err(format!("desteklenmeyen ses çıkışı biçimi: {other:?}")),
    }?;
    stream.play().map_err(|e| format!("ses çıkışı başlatılamadı: {e}"))?;
    Ok(AudioStream { _stream: stream, rate, failed })
}

fn build_output<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    rate: u32,
    mixer: Arc<Mutex<Mixer>>,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _| {
                let frames = data.len() / channels;
                match mixer.lock() {
                    Ok(mut m) => m.render(rate, frames, |i, v| {
                        let s = T::from_sample(v);
                        for out in &mut data[i * channels..(i + 1) * channels] {
                            *out = s;
                        }
                    }),
                    Err(_) => data.fill(T::EQUILIBRIUM),
                }
            },
            on_error,
            None,
        )
        .map_err(|e| format!("ses çıkışı açılamadı: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_keeps_loudest_channel() {
        // Bir kanal sessizse seviye yariya dusmez; isaret korunur
        assert_eq!(loudest([0.0, 0.4].into_iter()), 0.4);
        assert_eq!(loudest([0.1, -0.3].into_iter()), -0.3);
        assert_eq!(loudest([0.2].into_iter()), 0.2);
        assert_eq!(loudest(std::iter::empty()), 0.0);
    }

    #[test]
    fn xrun_does_not_fail_stream() {
        let flag = Arc::new(AtomicBool::new(false));
        let mut on_error = error_handler(Arc::clone(&flag));
        on_error(cpal::ErrorKind::Xrun.into());
        assert!(!flag.load(Ordering::Relaxed), "xrun akisi dusurmemeli");
        on_error(cpal::ErrorKind::StreamInvalidated.into());
        assert!(flag.load(Ordering::Relaxed));
    }
}
