//! Microphone capture for dictation.
//!
//! The stream lives on its own thread (cpal streams can't move between
//! threads on every platform). Samples go straight to 16 kHz mono in memory;
//! nothing is written to disk.

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Data, FromSample, SampleFormat, SizedSample};
use serde_json::json;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::audio::{mix_to_mono, Resampler, SAMPLE_RATE};
use crate::core::Events;

/// Dictation stops listening after this long.
const MAX_SECONDS: usize = 10 * 60;
const LEVEL_EVERY: Duration = Duration::from_millis(60);

pub struct Recording {
    stop: mpsc::Sender<()>,
    thread: std::thread::JoinHandle<Vec<f32>>,
}

impl Recording {
    /// Stop listening and hand back what was heard.
    pub fn finish(self) -> Vec<f32> {
        let _ = self.stop.send(());
        self.thread.join().unwrap_or_default()
    }
}

/// Start listening on the default microphone. Fails with `mic-denied` when
/// the system refuses access and `mic-missing` when there is no microphone.
pub fn start(events: Arc<dyn Events>) -> Result<Recording> {
    let (stop, stopped) = mpsc::channel::<()>();
    let (ready, started) = mpsc::channel::<Result<()>>();
    let thread = std::thread::Builder::new()
        .name("rebost-mic".into())
        .spawn(move || {
            let samples = Arc::new(Mutex::new(Vec::new()));
            let stream = match open(samples.clone(), events) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = ready.send(Err(error));
                    return Vec::new();
                }
            };
            let _ = ready.send(Ok(()));
            let _ = stopped.recv();
            drop(stream);
            let heard = std::mem::take(&mut *crate::core::mutex_lock(&samples));
            heard
        })?;
    started
        .recv()
        .unwrap_or_else(|_| Err(anyhow!("mic-missing")))?;
    Ok(Recording { stop, thread })
}

fn open(samples: Arc<Mutex<Vec<f32>>>, events: Arc<dyn Events>) -> Result<cpal::Stream> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| anyhow!("mic-missing"))?;
    let supported = device.default_input_config().map_err(mic_error)?;
    let format = supported.sample_format();
    let config = supported.config();
    let channels = usize::from(config.channels);
    let mut resampler = Resampler::new(config.sample_rate);
    let mut mono = Vec::new();
    let mut resampled = Vec::new();
    let mut last_level = Instant::now();
    let limit = MAX_SECONDS * SAMPLE_RATE as usize;
    let stream = device
        .build_input_stream_raw(
            config,
            format,
            move |data: &Data, _| {
                let Some(interleaved) = to_f32(data) else {
                    return;
                };
                mix_to_mono(&interleaved, channels, &mut mono);
                resampled.clear();
                resampler.push(&mono, &mut resampled);
                {
                    let mut kept = crate::core::mutex_lock(&samples);
                    let room = limit.saturating_sub(kept.len());
                    kept.extend_from_slice(&resampled[..resampled.len().min(room)]);
                }
                if last_level.elapsed() >= LEVEL_EVERY && !mono.is_empty() {
                    last_level = Instant::now();
                    let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
                    events.emit("rebost://voice-level", json!({ "level": level(rms) }));
                }
            },
            |error| log::warn!("microphone: {error}"),
            None,
        )
        .map_err(mic_error)?;
    stream.play().map_err(mic_error)?;
    Ok(stream)
}

/// 0–1 on a log scale, so quiet speech still moves the meter.
fn level(rms: f32) -> f32 {
    let db = 20.0 * rms.max(1e-6).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn mic_error(error: cpal::Error) -> anyhow::Error {
    log::warn!("microphone: {error}");
    match error.kind() {
        cpal::ErrorKind::PermissionDenied => anyhow!("mic-denied"),
        _ => anyhow!("mic-missing"),
    }
}

fn to_f32(data: &Data) -> Option<Vec<f32>> {
    fn convert<T: SizedSample>(data: &Data) -> Option<Vec<f32>>
    where
        f32: FromSample<T>,
    {
        data.as_slice::<T>()
            .map(|samples| samples.iter().map(|s| f32::from_sample_(*s)).collect())
    }
    match data.sample_format() {
        SampleFormat::F32 => convert::<f32>(data),
        SampleFormat::F64 => convert::<f64>(data),
        SampleFormat::I16 => convert::<i16>(data),
        SampleFormat::I32 => convert::<i32>(data),
        SampleFormat::U16 => convert::<u16>(data),
        SampleFormat::U8 => convert::<u8>(data),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_maps_silence_to_zero_and_full_scale_to_one() {
        assert_eq!(level(0.0), 0.0);
        assert!((level(1.0) - 1.0).abs() < 1e-6);
        assert!(level(0.03) > 0.4 && level(0.03) < 0.6);
    }
}
