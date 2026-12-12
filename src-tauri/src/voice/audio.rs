//! Audio in the shape Whisper reads: 16 kHz mono `f32`.
//!
//! Files are decoded with Symphonia one packet at a time, so a long
//! recording never sits in memory whole.

use anyhow::{anyhow, Result};
use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

pub const SAMPLE_RATE: u32 = 16_000;

/// A file whose container or codec this build can't decode (Opus, ALAC).
#[derive(Debug)]
pub struct UnsupportedAudio;

impl std::fmt::Display for UnsupportedAudio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unsupported audio format")
    }
}

impl std::error::Error for UnsupportedAudio {}

/// Turns one channel at any rate into 16 kHz. Each output sample is the
/// mean of the input it covers, a plain low-pass that keeps speech clear
/// when going down from 44.1 or 48 kHz; going up repeats samples.
pub struct Resampler {
    step: f64,
    edge: f64,
    pos: f64,
    sum: f32,
    count: u32,
    last: f32,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let step = f64::from(rate.max(1)) / f64::from(SAMPLE_RATE);
        Self {
            step,
            edge: step,
            pos: 0.0,
            sum: 0.0,
            count: 0,
            last: 0.0,
        }
    }

    pub fn push(&mut self, mono: &[f32], out: &mut Vec<f32>) {
        for &sample in mono {
            self.pos += 1.0;
            self.sum += sample;
            self.count += 1;
            self.last = sample;
            while self.pos >= self.edge {
                out.push(if self.count > 0 {
                    self.sum / self.count as f32
                } else {
                    self.last
                });
                self.sum = 0.0;
                self.count = 0;
                self.edge += self.step;
            }
        }
    }
}

/// Average interleaved frames into one channel.
pub fn mix_to_mono(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    let channels = channels.max(1);
    out.clear();
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32),
    );
}

/// An audio file being decoded to 16 kHz mono.
pub struct AudioReader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    time_base: Option<TimeBase>,
    resampler: Option<Resampler>,
    interleaved: Vec<f32>,
    mono: Vec<f32>,
    /// Length in seconds, when the container says.
    pub duration: Option<f64>,
}

impl AudioReader {
    pub fn open(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        let stream = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(unsupported)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(UnsupportedAudio)?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or(UnsupportedAudio)?
            .clone();
        let duration = match (track.num_frames, params.sample_rate) {
            (Some(frames), Some(rate)) if rate > 0 => Some(frames as f64 / f64::from(rate)),
            _ => None,
        };
        let time_base = track.time_base;
        let track = track.id;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(unsupported)?;
        Ok(Self {
            format,
            decoder,
            track,
            time_base,
            resampler: None,
            interleaved: Vec::new(),
            mono: Vec::new(),
            duration,
        })
    }

    /// Append the next packet's 16 kHz samples to `out`; false at the end.
    pub fn next_samples(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(false),
                Err(SymphoniaError::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false)
                }
                Err(error) => return Err(anyhow!(error)),
            };
            if packet.track_id != self.track {
                continue;
            }
            let buffer = match self.decoder.decode(&packet) {
                Ok(buffer) => buffer,
                // A damaged packet costs a few milliseconds, not the file.
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(error) => return Err(anyhow!(error)),
            };
            let rate = buffer.spec().rate();
            let channels = buffer.spec().channels().count();
            buffer.copy_to_vec_interleaved(&mut self.interleaved);
            mix_to_mono(&self.interleaved, channels, &mut self.mono);
            self.resampler
                .get_or_insert_with(|| Resampler::new(rate))
                .push(&self.mono, out);
            return Ok(true);
        }
    }
}

/// A short local preview, starting three seconds before the quoted cue.
/// Keep the original file and its path out of the webview's media loader.
pub fn clip_wav(path: &Path, at_ms: u64) -> Result<Vec<u8>> {
    let mut reader = AudioReader::open(path)?;
    anyhow::ensure!(
        at_ms <= i64::MAX as u64 / 1_000_000,
        "invalid audio position"
    );
    let start = at_ms.saturating_sub(3000);
    let mut skip = start as f64 / 1000.;
    if skip > 0. {
        if let Some(base) = reader.time_base {
            match reader.format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from_millis_u64(start),
                    track_id: Some(reader.track),
                },
            ) {
                Ok(position) => {
                    reader.decoder.reset();
                    let actual = base
                        .calc_time(position.actual_ts)
                        .ok_or_else(|| anyhow!("unknown audio position"))?;
                    skip -= actual.as_secs_f64();
                }
                // Some containers can only be decoded from the beginning.
                Err(SymphoniaError::SeekError(_)) | Err(SymphoniaError::Unsupported(_)) => {
                    reader = AudioReader::open(path)?
                }
                Err(err) => return Err(err.into()),
            }
        }
    }
    let mut skip = (skip * f64::from(SAMPLE_RATE)).round() as usize;
    let max = SAMPLE_RATE as usize * 24 * 2;
    let mut data = Vec::with_capacity(max);
    let mut samples = Vec::new();
    while data.len() < max && reader.next_samples(&mut samples)? {
        let from = skip.min(samples.len());
        skip -= from;
        for value in samples[from..].iter().take((max - data.len()) / 2) {
            data.extend_from_slice(
                &((value.clamp(-1., 1.) * i16::MAX as f32) as i16).to_le_bytes(),
            );
        }
        samples.clear();
    }
    anyhow::ensure!(!data.is_empty(), "audio position beyond end");
    Ok(wav_pcm16(SAMPLE_RATE, 1, &data))
}

fn wav_pcm16(rate: u32, channels: u16, data: &[u8]) -> Vec<u8> {
    let block = channels as u32 * 2;
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * block).to_le_bytes());
    wav.extend_from_slice(&(block as u16).to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(data);
    wav
}

fn unsupported(error: SymphoniaError) -> anyhow::Error {
    match error {
        SymphoniaError::Unsupported(_) => anyhow!(UnsupportedAudio),
        SymphoniaError::IoError(error) => anyhow!(error),
        other => anyhow!(UnsupportedAudio).context(other.to_string()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 16-bit PCM WAV of a sine tone.
    pub(crate) fn write_wav(path: &Path, rate: u32, channels: u16, seconds: f32) {
        let frames = (rate as f32 * seconds) as usize;
        let mut data = Vec::with_capacity(frames * channels as usize * 2);
        for i in 0..frames {
            let t = i as f32 / rate as f32;
            let value = ((t * 440.0 * std::f32::consts::TAU).sin() * 0.5 * i16::MAX as f32) as i16;
            for _ in 0..channels {
                data.extend_from_slice(&value.to_le_bytes());
            }
        }
        std::fs::write(path, wav_pcm16(rate, channels, &data)).unwrap();
    }

    #[test]
    fn clips_are_seekable_mono_wav_bounded_by_duration_and_end_of_file() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("meeting.wav");
        write_wav(&original, 44_100, 2, 29.);
        let clip = dir.path().join("clip.wav");
        for (at, expected) in [(0, 24.), (28_000, 4.)] {
            std::fs::write(&clip, clip_wav(&original, at).unwrap()).unwrap();
            let (samples, duration) = decode_all(&clip);
            assert!((duration.unwrap() - expected).abs() < 0.01);
            assert!((samples.len() as f64 / 16_000. - expected).abs() < 0.01);
        }
        assert!(clip_wav(&original, u64::MAX).is_err());
    }

    fn decode_all(path: &Path) -> (Vec<f32>, Option<f64>) {
        let mut reader = AudioReader::open(path).unwrap();
        let mut samples = Vec::new();
        while reader.next_samples(&mut samples).unwrap() {}
        (samples, reader.duration)
    }

    #[test]
    fn decodes_stereo_44k_wav_to_16k_mono() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        write_wav(&path, 44_100, 2, 1.5);
        let (samples, duration) = decode_all(&path);
        assert!((duration.unwrap() - 1.5).abs() < 0.01);
        assert!(
            (samples.len() as i64 - 24_000).abs() <= 2,
            "{}",
            samples.len()
        );
        let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.4..=0.55).contains(&peak), "peak {peak}");
    }

    #[test]
    fn upsamples_8k_wav() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("phone.wav");
        write_wav(&path, 8_000, 1, 1.0);
        let (samples, _) = decode_all(&path);
        assert!(
            (samples.len() as i64 - 16_000).abs() <= 2,
            "{}",
            samples.len()
        );
    }

    #[test]
    fn resampler_is_exact_at_16k_and_averages_down() {
        let mut out = Vec::new();
        Resampler::new(16_000).push(&[0.1, 0.2, 0.3], &mut out);
        assert_eq!(out, vec![0.1, 0.2, 0.3]);
        out.clear();
        Resampler::new(32_000).push(&[1.0, 0.0, 0.5, 0.5], &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
    }

    #[test]
    fn mixes_channels() {
        let mut out = Vec::new();
        mix_to_mono(&[1.0, 0.0, 0.25, 0.75], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
    }

    #[test]
    fn rejects_files_that_are_not_audio() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fake.mp3");
        std::fs::write(&path, b"this is not audio at all").unwrap();
        let error = AudioReader::open(&path).err().unwrap();
        assert!(
            error.downcast_ref::<UnsupportedAudio>().is_some(),
            "{error:#}"
        );
    }
}
