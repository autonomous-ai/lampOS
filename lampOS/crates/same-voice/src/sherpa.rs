//! Pinned sherpa-onnx 2.0.3 speaker extractor. See its c-api/c-api.h and
//! docs/same-voice.md. Only the dedicated, ordinary-priority child loads it.
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr;
use std::time::Instant;

#[repr(C)]
struct Config {
    model: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
}

type Handle = *const c_void;
type Version = unsafe extern "C" fn() -> *const c_char;
type Create = unsafe extern "C" fn(*const Config) -> Handle;
type Destroy = unsafe extern "C" fn(Handle);
type Dimension = unsafe extern "C" fn(Handle) -> i32;
type Stream = unsafe extern "C" fn(Handle) -> Handle;
type Accept = unsafe extern "C" fn(Handle, i32, *const f32, i32);
type Ready = unsafe extern "C" fn(Handle, Handle) -> i32;
type Compute = unsafe extern "C" fn(Handle, Handle) -> *const f32;
type Free = unsafe extern "C" fn(*const f32);

pub(super) struct Extractor {
    handle: Handle,
    destroy: Destroy,
    stream: Stream,
    accept: Accept,
    finish: Destroy,
    ready: Ready,
    compute: Compute,
    free: Free,
    destroy_stream: Destroy,
    _library: Library,
}

const DIM: usize = 192;

impl Extractor {
    pub(super) fn load(model: &Path) -> Result<Self, String> {
        let parent = model.parent().ok_or("the caller model has no directory")?;
        let library = parent.join(libloading::library_filename("sherpa-onnx-c-api"));
        let path = CString::new(model.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: private, hash-pinned native library. These signatures and
        // Config's layout match the v2.0.3 C header. All symbols are resolved
        // before acquiring a native resource; the Library outlives every call.
        unsafe {
            let lib = Library::new(&library).map_err(|e| format!("{}: {e}", library.display()))?;
            macro_rules! symbol {
                ($name:literal, $ty:ty) => {
                    *lib.get::<$ty>(concat!("SherpaOnnx", $name, "\0").as_bytes())
                        .map_err(|e| e.to_string())?
                };
            }
            let version = symbol!("GetVersionStr", Version)();
            if version.is_null() || CStr::from_ptr(version) != c"2.0.3" {
                return Err("the caller model needs sherpa-onnx 2.0.3".into());
            }
            let create = symbol!("CreateSpeakerEmbeddingExtractor", Create);
            let dim = symbol!("SpeakerEmbeddingExtractorDim", Dimension);
            let mut extractor = Self {
                handle: ptr::null(),
                destroy: symbol!("DestroySpeakerEmbeddingExtractor", Destroy),
                stream: symbol!("SpeakerEmbeddingExtractorCreateStream", Stream),
                accept: symbol!("OnlineStreamAcceptWaveform", Accept),
                finish: symbol!("OnlineStreamInputFinished", Destroy),
                ready: symbol!("SpeakerEmbeddingExtractorIsReady", Ready),
                compute: symbol!("SpeakerEmbeddingExtractorComputeEmbedding", Compute),
                free: symbol!("SpeakerEmbeddingExtractorDestroyEmbedding", Free),
                destroy_stream: symbol!("DestroyOnlineStream", Destroy),
                _library: lib,
            };
            extractor.handle = create(&Config {
                model: path.as_ptr(),
                num_threads: 1,
                debug: 0,
                provider: c"cpu".as_ptr(),
            });
            if extractor.handle.is_null() || dim(extractor.handle) != DIM as i32 {
                return Err("could not load the 192-dimensional CAM++ caller model".into());
            }
            Ok(extractor)
        }
    }

    fn segment(&self, samples: &[f32]) -> Result<Vec<f32>, String> {
        let started = Instant::now();
        // SAFETY: the stream belongs to this live extractor. PCM stays
        // allocated for accept, and the output is copied before either the
        // output or the stream is freed by its matching allocator.
        unsafe {
            let stream = (self.stream)(self.handle);
            if stream.is_null() {
                return Err("could not allocate a caller stream".into());
            }
            (self.accept)(
                stream,
                lamp_same_voice::RATE as i32,
                samples.as_ptr(),
                samples.len() as i32,
            );
            (self.finish)(stream);
            let output = if (self.ready)(self.handle, stream) != 0 {
                (self.compute)(self.handle, stream)
            } else {
                ptr::null()
            };
            let result = if output.is_null() {
                Err("no speaker embedding for the segment".into())
            } else {
                let values = std::slice::from_raw_parts(output, DIM).to_vec();
                (self.free)(output);
                Ok(values)
            };
            (self.destroy_stream)(stream);
            eprintln!(
                "lamp-same-voice caller: {} samples, {} us on CPU",
                samples.len(),
                started.elapsed().as_micros()
            );
            result
        }
    }

    /// Bound the graph's working memory to 3 s. For longer speech include
    /// every sample, using a little overlap for a tail shorter than 1.5 s.
    /// Only the new samples weight each segment in the line's unit-vector mean.
    pub(super) fn embedding(&self, samples: &[f32]) -> Result<Vec<f32>, String> {
        let max = lamp_same_voice::MOST_SAMPLES;
        if samples.len() < lamp_same_voice::RATE as usize / 2 {
            return Err("caller speech shorter than 0.5 s".into());
        }
        if samples.len() <= max {
            return self.segment(samples);
        }
        let mut sum = vec![0.0f64; DIM];
        for offset in (0..samples.len()).step_by(max) {
            let end = (offset + max).min(samples.len());
            let start = offset.min(end.saturating_sub(max / 2));
            let print = self.segment(&samples[start..end])?;
            let norm = print
                .iter()
                .map(|&x| f64::from(x).powi(2))
                .sum::<f64>()
                .sqrt();
            if !norm.is_finite() || norm == 0.0 {
                return Err("invalid speaker embedding".into());
            }
            for (total, value) in sum.iter_mut().zip(print) {
                *total += f64::from(value) * (end - offset) as f64 / norm;
            }
        }
        Ok(sum
            .into_iter()
            .map(|x| (x / samples.len() as f64) as f32)
            .collect())
    }
}

impl Drop for Extractor {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: this is the unique handle returned by create, and
            // the library remains loaded through this destructor.
            unsafe { (self.destroy)(self.handle) };
        }
    }
}
