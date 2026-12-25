//! Speech to text with whisper.cpp, compiled in from `whisper.cpp/`
//! (`scripts/vendor-whisper.sh` moves it to another release).

use anyhow::{ensure, Context as _, Result};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct RawModel(c_void);
#[repr(C)]
struct RawSession(c_void);

type Stopped = unsafe extern "C" fn(*mut c_void) -> bool;
type Log = unsafe extern "C" fn(c_int, *const c_char, *mut c_void);

extern "C" {
    fn rebost_whisper_load(path: *const c_char) -> *mut RawModel;
    fn rebost_whisper_transcribe(
        model: *mut RawModel,
        session: *mut RawSession,
        samples: *const f32,
        count: c_int,
        language: *const c_char,
        threads: c_int,
        stopped: Stopped,
        stopped_data: *mut c_void,
    ) -> c_int;

    fn whisper_log_set(log: Log, data: *mut c_void);
    fn whisper_free(model: *mut RawModel);
    fn whisper_init_state(model: *mut RawModel) -> *mut RawSession;
    fn whisper_free_state(session: *mut RawSession);
    fn whisper_pcm_to_mel_with_state(
        model: *mut RawModel,
        session: *mut RawSession,
        samples: *const f32,
        count: c_int,
        threads: c_int,
    ) -> c_int;
    fn whisper_lang_auto_detect_with_state(
        model: *mut RawModel,
        session: *mut RawSession,
        offset_ms: c_int,
        threads: c_int,
        probabilities: *mut f32,
    ) -> c_int;
    fn whisper_full_n_segments_from_state(session: *mut RawSession) -> c_int;
    fn whisper_full_get_segment_text_from_state(
        session: *mut RawSession,
        segment: c_int,
    ) -> *const c_char;
    fn whisper_full_get_segment_t0_from_state(session: *mut RawSession, segment: c_int) -> i64;
    fn whisper_full_lang_id_from_state(session: *mut RawSession) -> c_int;
    fn whisper_lang_max_id() -> c_int;
    fn whisper_lang_id(language: *const c_char) -> c_int;
    fn whisper_lang_str(id: c_int) -> *const c_char;
}

/// Whisper's number for a language code such as "es".
pub fn language_id(code: &str) -> Option<i32> {
    let code = CString::new(code).ok()?;
    // SAFETY: `code` is a C string that outlives the call.
    let id = unsafe { whisper_lang_id(code.as_ptr()) };
    (id >= 0).then_some(id)
}

/// The language code for one of Whisper's numbers.
pub fn language_code(id: i32) -> Option<&'static str> {
    // SAFETY: whisper.cpp returns null or a static ASCII string.
    unsafe {
        let code = whisper_lang_str(id);
        (!code.is_null()).then(|| CStr::from_ptr(code).to_str().unwrap_or_default())
    }
}

/// whisper.cpp describes every layer it loads. Only its problems reach the log.
unsafe extern "C" fn log_problems(level: c_int, text: *const c_char, _: *mut c_void) {
    const WARN: c_int = 3;
    const ERROR: c_int = 4;
    if matches!(level, WARN | ERROR) {
        // SAFETY: whisper.cpp passes a C string that lives for this call.
        let text = unsafe { CStr::from_ptr(text) }.to_string_lossy();
        log::warn!("whisper.cpp: {}", text.trim_end());
    }
}

/// A Whisper model in memory.
pub struct Model(NonNull<RawModel>);

// SAFETY: whisper.cpp only reads the model once it is loaded. What changes
// during a transcription lives in the session.
unsafe impl Send for Model {}
// SAFETY: as above.
unsafe impl Sync for Model {}

impl Model {
    pub fn load(path: &Path) -> Result<Self> {
        let path = CString::new(path.to_str().context("the path is not Unicode")?)?;
        // SAFETY: the callback is a plain function, and `path` outlives the call.
        let model = unsafe {
            whisper_log_set(log_problems, std::ptr::null_mut());
            rebost_whisper_load(path.as_ptr())
        };
        NonNull::new(model)
            .map(Self)
            .context("whisper.cpp could not read the model")
    }

    pub fn session(&self) -> Result<Session<'_>> {
        // SAFETY: the model is valid while `self` lives.
        NonNull::new(unsafe { whisper_init_state(self.0.as_ptr()) })
            .map(|raw| Session { model: self, raw })
            .context("whisper.cpp could not start")
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: sessions borrow the model, so none is left.
        unsafe { whisper_free(self.0.as_ptr()) }
    }
}

/// One transcription's working memory. Audio is 16 kHz mono.
pub struct Session<'a> {
    model: &'a Model,
    raw: NonNull<RawSession>,
}

impl Session<'_> {
    /// How likely each language is, by Whisper's number for it, and the
    /// likeliest one.
    pub fn detect_language(&mut self, samples: &[f32], threads: i32) -> Option<(i32, Vec<f32>)> {
        let (model, session) = (self.model.0.as_ptr(), self.raw.as_ptr());
        // SAFETY: both pointers are valid, `samples` outlives the call, and
        // whisper.cpp writes one probability per language.
        unsafe {
            let count = samples.len().try_into().ok()?;
            if whisper_pcm_to_mel_with_state(model, session, samples.as_ptr(), count, threads) != 0
            {
                return None;
            }
            let mut probabilities = vec![0.0; whisper_lang_max_id() as usize + 1];
            let top = whisper_lang_auto_detect_with_state(
                model,
                session,
                0,
                threads,
                probabilities.as_mut_ptr(),
            );
            (top >= 0).then_some((top, probabilities))
        }
    }

    /// Blocks until the text is ready or `stop` turns true. Without a
    /// `language`, Whisper works it out.
    pub fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&str>,
        threads: i32,
        stop: &AtomicBool,
    ) -> Result<()> {
        unsafe extern "C" fn stopped(stop: *mut c_void) -> bool {
            // SAFETY: `stop` is the flag borrowed for the call below.
            unsafe { &*stop.cast::<AtomicBool>() }.load(Ordering::Acquire)
        }
        let language = language.map(CString::new).transpose()?;
        // SAFETY: every pointer is valid until the call returns, and
        // `stopped` only reads the flag.
        let status = unsafe {
            rebost_whisper_transcribe(
                self.model.0.as_ptr(),
                self.raw.as_ptr(),
                samples.as_ptr(),
                samples.len().try_into()?,
                language.as_ref().map_or(std::ptr::null(), |l| l.as_ptr()),
                threads,
                stopped,
                std::ptr::from_ref(stop).cast_mut().cast(),
            )
        };
        ensure!(status == 0, "whisper.cpp stopped with {status}");
        Ok(())
    }

    /// The transcribed passages: where each starts, in milliseconds, and its text.
    pub fn segments(&self) -> impl Iterator<Item = (u64, String)> + '_ {
        let session = self.raw.as_ptr();
        // SAFETY: the session is valid, and the text is copied before it changes.
        let count = unsafe { whisper_full_n_segments_from_state(session) };
        (0..count).map(move |i| unsafe {
            let centiseconds = whisper_full_get_segment_t0_from_state(session, i).max(0) as u64;
            let text = CStr::from_ptr(whisper_full_get_segment_text_from_state(session, i));
            (centiseconds * 10, text.to_string_lossy().into_owned())
        })
    }

    /// The language the last transcription was in.
    pub fn language(&self) -> Option<&'static str> {
        // SAFETY: the session is valid while `self` lives.
        language_code(unsafe { whisper_full_lang_id_from_state(self.raw.as_ptr()) })
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // SAFETY: nothing else holds this session.
        unsafe { whisper_free_state(self.raw.as_ptr()) }
    }
}
