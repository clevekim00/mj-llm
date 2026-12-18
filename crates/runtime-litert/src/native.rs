use crate::{
    RuntimeError,
    load::{LoadPhase, LoadTimings},
};
use mj_llm_core::{
    embedding::{Embedding, EmbeddingSpace},
    pin::VerifiedModel,
};
use std::{
    ffi::{CString, c_char, c_void},
    marker::PhantomData,
    path::Path,
    ptr::NonNull,
    rc::Rc,
    time::Instant,
};

unsafe extern "C" {
    fn mj_embedding_open(model: *const c_char, cache: *const c_char, out: *mut *mut c_void) -> i32;
    fn mj_embedding_compute(
        handle: *mut c_void,
        kind: u32,
        data: *const u8,
        size: usize,
        output: *mut f32,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
    fn mj_embedding_close(handle: *mut c_void);
}

pub(super) struct NativeEngine {
    handle: NonNull<c_void>,
    _thread_confined: PhantomData<Rc<()>>,
}
impl NativeEngine {
    pub(super) fn load(
        model: &VerifiedModel,
        cache: &Path,
        timings: &mut LoadTimings,
    ) -> Result<Self, RuntimeError> {
        // Re-verify immediately before SDK load, including changes since proof creation.
        let model = timings.measure(LoadPhase::Reverify, || {
            VerifiedModel::open(model.path()).map_err(RuntimeError::from)
        })?;
        let (path, cache) = timings.measure(LoadPhase::Prepare, || {
            std::fs::create_dir_all(cache)?;
            let cache = cache.canonicalize()?;
            let to_c = |path: &Path| {
                CString::new(path.to_str().ok_or(RuntimeError::InvalidInput)?)
                    .map_err(|_| RuntimeError::InvalidInput)
            };
            let path = to_c(model.path())?;
            let cache = to_c(&cache)?;
            Ok((path, cache))
        })?;
        let mut raw = std::ptr::null_mut();
        let started = Instant::now();
        // SAFETY: both strings and writable out pointer live through this synchronous call.
        // C++ copies path settings; catches exceptions; transfers one owning opaque handle on success.
        let status = unsafe { mj_embedding_open(path.as_ptr(), cache.as_ptr(), &mut raw) };
        timings.native_load = Some(started.elapsed());
        if status != 0 {
            timings.failed_phase = Some(LoadPhase::NativeLoad);
            return Err(RuntimeError::Native(status));
        }
        let handle = NonNull::new(raw).ok_or_else(|| {
            timings.failed_phase = Some(LoadPhase::NativeLoad);
            RuntimeError::Native(4)
        })?;
        Ok(Self {
            handle,
            _thread_confined: PhantomData,
        })
    }
    pub(super) fn compute(&mut self, kind: u32, bytes: &[u8]) -> Result<Embedding, RuntimeError> {
        let space = EmbeddingSpace::n0();
        let mut output = vec![0.0; space.dimension()];
        let mut written = 0;
        // SAFETY: exclusive access prevents overlapping calls or destruction. Input is borrowed
        // for this call; C++ checks output capacity and copies values before freeing its response.
        let status = unsafe {
            mj_embedding_compute(
                self.handle.as_ptr(),
                kind,
                bytes.as_ptr(),
                bytes.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut written,
            )
        };
        if status != 0 {
            return Err(RuntimeError::Native(status));
        }
        if written != output.len() {
            return Err(RuntimeError::Native(4));
        }
        Ok(Embedding::new(space, output)?)
    }
}
impl Drop for NativeEngine {
    fn drop(&mut self) {
        // SAFETY: this is the unique owning handle, no asynchronous calls/callbacks exist,
        // and !Send/!Sync confines destruction to the SDK's owner thread.
        unsafe { mj_embedding_close(self.handle.as_ptr()) };
    }
}

unsafe extern "C" {
    fn mj_generation_open(
        model: *const c_char,
        cache: *const c_char,
        lora: *const c_char,
        rank: i32,
        out: *mut *mut c_void,
    ) -> i32;
    fn mj_generation_run(
        handle: *mut c_void,
        message: *const c_char,
        output: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
    fn mj_generation_close(handle: *mut c_void);
}

pub(crate) struct NativeGenerator {
    handle: NonNull<c_void>,
    _thread_confined: PhantomData<Rc<()>>,
}
impl NativeGenerator {
    pub(crate) fn load(
        model: &mj_llm_core::pin::VerifiedGenerationModel,
        cache: &Path,
        timings: &mut LoadTimings,
    ) -> Result<Self, RuntimeError> {
        let model = timings.measure(LoadPhase::Reverify, || {
            mj_llm_core::pin::VerifiedGenerationModel::open(model.path())
                .map_err(RuntimeError::from)
        })?;
        Self::open(model.path(), cache, None, timings)
    }
    pub(crate) fn open(
        model: &Path,
        cache: &Path,
        adapter: Option<(&Path, u16)>,
        timings: &mut LoadTimings,
    ) -> Result<Self, RuntimeError> {
        let (path, cache, lora, rank) = timings.measure(LoadPhase::Prepare, || {
            std::fs::create_dir_all(cache)?;
            let cache = cache.canonicalize()?;
            let to_c = |path: &Path| {
                CString::new(path.to_str().ok_or(RuntimeError::InvalidInput)?)
                    .map_err(|_| RuntimeError::InvalidInput)
            };
            let path = to_c(model)?;
            let cache = to_c(&cache)?;
            let (lora, rank) = match adapter {
                Some((file, rank)) => (Some(to_c(file)?), i32::from(rank)),
                None => (None, 0),
            };
            Ok((path, cache, lora, rank))
        })?;
        let mut raw = std::ptr::null_mut();
        let started = Instant::now();
        // SAFETY: synchronous C call receives valid strings and a writable handle slot.
        // Bridge catches exceptions and transfers unique ownership only on success.
        let status = unsafe {
            mj_generation_open(
                path.as_ptr(),
                cache.as_ptr(),
                lora.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                rank,
                &mut raw,
            )
        };
        timings.native_load = Some(started.elapsed());
        if status != 0 {
            timings.failed_phase = Some(LoadPhase::NativeLoad);
            return Err(RuntimeError::Native(status));
        }
        let handle = NonNull::new(raw).ok_or_else(|| {
            timings.failed_phase = Some(LoadPhase::NativeLoad);
            RuntimeError::Native(4)
        })?;
        Ok(Self {
            handle,
            _thread_confined: PhantomData,
        })
    }
    pub(crate) fn generate(&mut self, prompt: &str) -> Result<serde_json::Value, RuntimeError> {
        let message = serde_json::json!({"role":"user","content":[{"type":"text","text":prompt}]})
            .to_string();
        let message = CString::new(message).map_err(|_| RuntimeError::InvalidInput)?;
        let mut output = vec![0u8; 65536];
        let mut written = 0;
        // SAFETY: exclusive handle, live UTF-8 JSON, initialized writable output capacity.
        // Bridge copies JSON before freeing the response and returns only after generation ends.
        let status = unsafe {
            mj_generation_run(
                self.handle.as_ptr(),
                message.as_ptr(),
                output.as_mut_ptr(),
                output.len(),
                &mut written,
            )
        };
        if status != 0 {
            return Err(RuntimeError::Native(status));
        }
        if written == 0 || written > output.len() {
            return Err(RuntimeError::Native(4));
        }
        serde_json::from_slice(&output[..written]).map_err(|_| RuntimeError::Native(4))
    }
}
impl Drop for NativeGenerator {
    fn drop(&mut self) {
        // SAFETY: unique thread-confined owner; all generation calls are synchronous and finished.
        unsafe { mj_generation_close(self.handle.as_ptr()) };
    }
}

unsafe extern "C" {
    fn mj_process_rss(bytes: *mut u64) -> i32;
}

pub(crate) fn resident_set_bytes() -> Result<u64, crate::RssReadError> {
    let mut bytes = 0;
    // SAFETY: a valid writable u64 lives for the synchronous call. The bridge queries
    // only this process, retains no pointer and never touches inference handles.
    let status = unsafe { mj_process_rss(&mut bytes) };
    match status {
        0 if bytes > 0 => Ok(bytes),
        1 => Err(crate::RssReadError::PermissionDenied),
        _ => Err(crate::RssReadError::Failed),
    }
}

unsafe extern "C" {
    fn mj_memory_statistics(values: *mut u64, count: usize) -> i32;
    fn mj_allocator_relief(bytes: *mut u64) -> i32;
}
pub(crate) fn memory_statistics() -> Result<[u64; 13], crate::RssReadError> {
    let mut values = [0; 13];
    // SAFETY: fixed-size writable array lives through this synchronous call; no pointer is retained.
    let status = unsafe { mj_memory_statistics(values.as_mut_ptr(), values.len()) };
    match status {
        0 if values[0] > 0 => Ok(values),
        1 => Err(crate::RssReadError::PermissionDenied),
        _ => Err(crate::RssReadError::Failed),
    }
}
pub(crate) fn allocator_pressure_relief() -> Result<u64, crate::RssReadError> {
    let mut bytes = 0;
    // SAFETY: writable u64 lives through this synchronous process-local allocator call.
    // The bridge refuses intervention while any tracked model handle remains open.
    let status = unsafe { mj_allocator_relief(&mut bytes) };
    match status {
        0 => Ok(bytes),
        _ => Err(crate::RssReadError::Failed),
    }
}
