//! Voice: speech to text on this computer with whisper.cpp.
//!
//! One pinned multilingual model lives in the models folder, so it moves and
//! resets with the AI models. The model loads when dictation or an
//! audio file needs it and is dropped after a minute idle. Recordings and
//! decoded audio stay in memory and are gone once the text is written.

pub mod audio;
pub mod mic;

use anyhow::{anyhow, Context as _, Result};
use rebost_whisper::{language_code, language_id, Model, Session};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use crate::engine::download::PinnedFile;
use crate::ingest::extract::{self, Block, BlockKind, Extraction};
use audio::{AudioReader, SAMPLE_RATE};

/// whisper.cpp's own conversion, pinned to one commit.
pub const MODEL: PinnedFile = PinnedFile {
    id: "voice",
    name: "Whisper small",
    file: "ggml-small.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin",
    size: 487_601_967,
    sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
};

/// Read as audio while voice is on: MP3, M4A/AAC, WAV, FLAC and OGG.
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "m4a", "aac", "wav", "flac", "ogg", "oga"];

const IDLE: Duration = Duration::from_secs(60);
/// Files are transcribed this much at a time, which bounds memory and sets
/// how often progress moves.
const CHUNK_SECONDS: usize = 5 * 60;
/// Index the transcript in roughly minute-long groups, retaining each cue.
const MARK_EVERY_MS: u64 = 60_000;

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

/// whisper.cpp is built for AVX2/FMA/F16C on x86_64 (see `whisper/build.rs`);
/// an older processor would crash on the first instruction it lacks.
pub fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("fma")
            && std::is_x86_feature_detected!("f16c")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start_ms: u64,
    pub text: String,
}

pub struct Transcript {
    pub segments: Vec<Segment>,
    /// Whisper's language code, e.g. "es".
    pub language: Option<String>,
}

struct Loaded {
    model: Arc<Model>,
    used: Instant,
}

#[derive(Default)]
pub struct Voice {
    shutting_down: AtomicBool,
    sessions: RwLock<()>,
    model: Mutex<Option<Loaded>>,
    pub(crate) recording: Mutex<Option<mic::Recording>>,
}

impl Voice {
    fn model(&self, path: &Path) -> Result<Arc<Model>> {
        let mut slot = crate::core::mutex_lock(&self.model);
        if let Some(loaded) = slot.as_mut() {
            loaded.used = Instant::now();
            return Ok(loaded.model.clone());
        }
        let model = Arc::new(Model::load(path).context("load voice model")?);
        *slot = Some(Loaded {
            model: model.clone(),
            used: Instant::now(),
        });
        Ok(model)
    }

    /// Free the model once nothing has used it for a minute.
    pub fn drop_if_idle(&self) {
        let mut slot = crate::core::mutex_lock(&self.model);
        if slot
            .as_ref()
            .is_some_and(|l| l.used.elapsed() >= IDLE && Arc::strong_count(&l.model) == 1)
        {
            *slot = None;
            log::info!("voice model unloaded after a minute idle");
        }
    }

    pub fn unload(&self) {
        *crate::core::mutex_lock(&self.model) = None;
    }

    pub(crate) fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    /// Release every Whisper session and its model before Metal tears down the device.
    pub(crate) fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        let _exclusive = crate::core::write_lock(&self.sessions);
        self.unload();
    }

    /// Transcribe 16 kHz mono samples. Blocking.
    fn transcribe(
        &self,
        model: &Path,
        samples: &[f32],
        language: Option<&str>,
        offset_ms: u64,
    ) -> Result<Transcript> {
        let _session = crate::core::read_lock(&self.sessions);
        if self.is_shutting_down() {
            return Err(anyhow!("voice stopped"));
        }
        let model = self.model(model)?;
        let mut session = model.session()?;
        let language = language.or_else(|| heard_language(&mut session, samples));
        session.transcribe(samples, language, threads(), &self.shutting_down)?;
        let segments = session
            .segments()
            .filter_map(|(start_ms, text)| {
                let text = text.trim();
                let marker = text.starts_with('[') && text.ends_with(']');
                (!text.is_empty() && !marker).then(|| Segment {
                    start_ms: offset_ms + start_ms,
                    text: text.to_owned(),
                })
            })
            .collect();
        let language = session.language().map(String::from);
        if let Some(loaded) = crate::core::mutex_lock(&self.model).as_mut() {
            loaded.used = Instant::now();
        }
        Ok(Transcript { segments, language })
    }

    /// Dictation: the words in a recording, or `nothing-heard`. Blocking.
    pub fn dictate(&self, model: &Path, samples: &[f32], language: Option<&str>) -> Result<String> {
        if !heard_something(samples) {
            return Err(anyhow!("nothing-heard"));
        }
        let text = self
            .transcribe(model, samples, language, 0)?
            .segments
            .into_iter()
            .map(|s| s.text)
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            return Err(anyhow!("nothing-heard"));
        }
        Ok(text)
    }

    /// Transcribe an audio file a few minutes at a time. `progress` gets
    /// minutes done and total; `wanted` stops early when it turns false.
    /// Blocking.
    pub fn transcribe_file(
        &self,
        model: &Path,
        path: &Path,
        language: Option<&str>,
        progress: impl Fn(u32, u32),
        wanted: impl Fn() -> bool,
    ) -> Result<Transcript> {
        let mut reader = AudioReader::open(path)?;
        let total = reader.duration.map(|s| (s / 60.0).ceil() as u32);
        let chunk = CHUNK_SECONDS * SAMPLE_RATE as usize;
        let mut transcript = Transcript {
            segments: Vec::new(),
            language: language.map(String::from),
        };
        let mut samples = Vec::with_capacity(chunk);
        let mut offset_ms = 0u64;
        loop {
            let more = reader.next_samples(&mut samples)?;
            if samples.len() < chunk && more {
                continue;
            }
            if !wanted() {
                return Err(anyhow!("stopped"));
            }
            if heard_something(&samples) {
                let part =
                    self.transcribe(model, &samples, transcript.language.as_deref(), offset_ms)?;
                transcript.language = transcript.language.or(part.language);
                transcript.segments.extend(part.segments);
            }
            offset_ms += samples.len() as u64 * 1000 / u64::from(SAMPLE_RATE);
            samples.clear();
            if let Some(total) = total {
                progress(((offset_ms / 60_000) as u32).min(total), total);
            }
            if !more {
                return Ok(transcript);
            }
        }
    }
}

/// Whisper small gives Catalan speech to Spanish about half the time, at
/// around 0.4 for Catalan, and then writes it in Spanish. Spanish speech
/// scores Catalan near zero, so this much Catalan means Catalan.
const CATALAN_OVER_SPANISH: f32 = 0.2;

/// The language Whisper hears in `samples`, as its code.
fn heard_language(session: &mut Session, samples: &[f32]) -> Option<&'static str> {
    let (top, probabilities) = session.detect_language(samples, threads())?;
    language_code(likely_language(top, &probabilities))
}

fn likely_language(top: i32, probabilities: &[f32]) -> i32 {
    let (Some(catalan), Some(spanish)) = (language_id("ca"), language_id("es")) else {
        return top;
    };
    let catalan_heard = probabilities.get(catalan as usize).copied().unwrap_or(0.0);
    if top == spanish && catalan_heard >= CATALAN_OVER_SPANISH {
        catalan
    } else {
        top
    }
}

fn threads() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get().min(8) as i32)
        .unwrap_or(4)
}

/// More than a quarter second with something above a whisper.
fn heard_something(samples: &[f32]) -> bool {
    if samples.len() < SAMPLE_RATE as usize / 4 {
        return false;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    rms > 0.002
}

/// "4:05", or "1:02:03" past the hour.
pub fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Time mark at or just before a match inside a transcript.
pub(crate) fn cue_before(text: &str) -> Option<String> {
    let line = text.rsplit_once("## ")?.1.lines().next()?;
    (line.contains(':') && line.bytes().all(|b| b.is_ascii_digit() || b == b':'))
        .then(|| line.to_owned())
}

/// Use the same time marks for the readable transcript, search, and playback.
pub fn transcript_extraction(path: &Path, transcript: &Transcript) -> Extraction {
    let mut blocks: Vec<Block> = Vec::new();
    let mut mark: Option<u64> = None;
    for segment in &transcript.segments {
        if mark.is_none_or(|start| segment.start_ms >= start + MARK_EVERY_MS) {
            mark = Some(segment.start_ms);
            blocks.push(Block {
                kind: BlockKind::Heading { level: 2 },
                text: clock(segment.start_ms),
                page: None,
                page_end: None,
            });
            blocks.push(Block {
                kind: BlockKind::Paragraph,
                text: segment.text.clone(),
                page: None,
                page_end: None,
            });
        } else if let Some(last) = blocks.last_mut() {
            last.text
                .push_str(&format!("\n\n## {}\n\n", clock(segment.start_ms)));
            last.text.push_str(&segment.text);
        }
    }
    let content = extract::limit_extracted(
        blocks
            .iter()
            .map(|b| match b.kind {
                BlockKind::Heading { .. } => format!("## {}", b.text),
                _ => b.text.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    );
    let prose = transcript
        .segments
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let language = transcript
        .language
        .as_deref()
        .and_then(crate::search::normalize_lang);
    Extraction {
        title: extract::title_from_filename(path),
        language,
        language_tag: language.map(String::from).or(transcript.language.clone()),
        summary: extract::rank_summary(&prose, language),
        keywords: extract::keywords_for(&prose, language),
        outline: Vec::new(),
        page_count: None,
        ocr_used: false,
        partial: false,
        content,
        blocks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quitting_waits_for_active_sessions_and_blocks_future_model_loads() {
        let voice = Voice::default();
        std::thread::scope(|scope| {
            let session = crate::core::read_lock(&voice.sessions);
            let stop = scope.spawn(|| voice.shutdown());
            while !voice.is_shutting_down() {
                std::thread::yield_now();
            }
            assert!(!stop.is_finished());
            drop(session);
        });
        let result = voice.transcribe(Path::new("unused"), &[], None, 0);
        assert_eq!(result.err().unwrap().to_string(), "voice stopped");
    }

    #[test]
    fn spanish_with_this_much_catalan_is_catalan() {
        let catalan = language_id("ca").unwrap();
        let spanish = language_id("es").unwrap();
        let heard = |es: f32, ca: f32| {
            let mut probabilities = vec![0.0; 100];
            probabilities[spanish as usize] = es;
            probabilities[catalan as usize] = ca;
            likely_language(spanish, &probabilities)
        };
        // Measured with Whisper small on Catalan and on Spanish speech.
        assert_eq!(heard(0.505, 0.395), catalan);
        assert_eq!(heard(0.994, 0.001), spanish);
    }

    fn segment(start_ms: u64, text: &str) -> Segment {
        Segment {
            start_ms,
            text: text.into(),
        }
    }

    #[test]
    fn clock_reads_like_a_player() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(65_400), "1:05");
        assert_eq!(clock(3_723_000), "1:02:03");
    }

    #[test]
    fn transcript_marks_the_minute_each_passage_starts() {
        let transcript = Transcript {
            segments: vec![
                segment(0, "Good morning."),
                segment(20_000, "Budget first."),
                segment(61_000, "Then hiring."),
                segment(130_000, "Close."),
            ],
            language: Some("en".into()),
        };
        let extraction = transcript_extraction(Path::new("/x/standup-notes.m4a"), &transcript);
        assert_eq!(
            extraction.content,
            "## 0:00\n\nGood morning.\n\n## 0:20\n\nBudget first.\n\n## 1:01\n\nThen hiring.\n\n## 2:10\n\nClose."
        );
        assert_eq!(
            cue_before(&extraction.content[..extraction.content.find("Budget").unwrap()])
                .as_deref(),
            Some("0:20")
        );
        assert_eq!(extraction.language, Some("en"));
        let passages = crate::ingest::passages::build_passages(&extraction.blocks);
        assert!(passages
            .iter()
            .any(|p| p.section.as_deref() == Some("1:01") && p.body.contains("hiring")));
    }

    #[test]
    fn recognizes_audio_by_extension() {
        assert!(is_audio_file(Path::new("a/Memo.M4A")));
        assert!(is_audio_file(Path::new("call.ogg")));
        assert!(!is_audio_file(Path::new("notes.md")));
    }

    #[test]
    fn silence_is_not_speech() {
        assert!(!heard_something(&vec![0.0; 16_000]));
        assert!(!heard_something(&[0.3; 100]));
        assert!(heard_something(&vec![0.1; 16_000]));
    }
}
