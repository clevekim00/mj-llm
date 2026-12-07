//! A bounded current-process RSS sampler. It never owns or calls an inference handle.
use crate::report::{MemoryObservation, MissingReason, RssSample};
use mj_llm_runtime_litert::RssReadError;
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) const INTERVAL_MS: u64 = 10;
const SAMPLE_LIMIT: usize = 60_000;

fn reason(error: RssReadError) -> MissingReason {
    match error {
        RssReadError::Unsupported => MissingReason::Unsupported,
        RssReadError::PermissionDenied => MissingReason::PermissionDenied,
        RssReadError::Failed => MissingReason::Failed,
    }
}

pub(crate) fn read(
    started: Instant,
    reader: &mut impl FnMut() -> Result<u64, RssReadError>,
) -> RssSample {
    let result = reader();
    let (value, missing) = match result {
        Ok(bytes) if bytes > 0 => (Some(bytes), None),
        Ok(_) => (None, Some(MissingReason::Failed)),
        Err(error) => (None, Some(reason(error))),
    };
    RssSample {
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
        value,
        reason: missing,
    }
}

pub(crate) struct MemorySession {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<MemoryObservation>>,
    interval_ms: u64,
    limit: usize,
}
impl MemorySession {
    pub(crate) fn start() -> Self {
        Self::with_reader(
            INTERVAL_MS,
            SAMPLE_LIMIT,
            mj_llm_runtime_litert::resident_set_bytes,
        )
    }

    fn with_reader(
        interval_ms: u64,
        limit: usize,
        mut reader: impl FnMut() -> Result<u64, RssReadError> + Send + 'static,
    ) -> Self {
        let (stop, receiver) = mpsc::channel();
        let (ready, ready_receiver) = mpsc::sync_channel(0);
        let thread = thread::Builder::new()
            .name("n0-rss".into())
            .spawn(move || {
                let started = Instant::now();
                let mut samples = vec![read(started, &mut reader)];
                // The caller cannot start verification/load before the baseline has been read.
                let _ = ready.send(());
                let mut sampler_error = None;
                loop {
                    if samples.len() >= limit {
                        sampler_error = Some(MissingReason::Failed);
                        let _ = receiver.recv();
                        break;
                    }
                    match receiver.recv_timeout(Duration::from_millis(interval_ms)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            samples.push(read(started, &mut reader))
                        }
                        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                // stop is sent only after the owning model operation has returned and unloaded.
                samples.push(read(started, &mut reader));
                MemoryObservation {
                    process_id: std::process::id(),
                    sampling_interval_ms: interval_ms,
                    sample_limit: limit,
                    samples,
                    sampler_error,
                }
            })
            .ok();
        if thread.is_some() {
            let _ = ready_receiver.recv();
        }
        Self {
            stop: Some(stop),
            thread,
            interval_ms,
            limit,
        }
    }

    pub(crate) fn finish(mut self) -> MemoryObservation {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.thread
            .take()
            .and_then(|thread| thread.join().ok())
            .unwrap_or_else(|| MemoryObservation {
                process_id: std::process::id(),
                sampling_interval_ms: self.interval_ms,
                sample_limit: self.limit,
                samples: Vec::new(),
                sampler_error: Some(MissingReason::Failed),
            })
    }
}
impl Drop for MemorySession {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn baseline_and_post_are_real_reads_and_finish_joins_sampler() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let session = MemorySession::with_reader(10_000, 100, move || {
            Ok(100 + count.fetch_add(1, Ordering::SeqCst) as u64)
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let observation = session.finish();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(observation.readings()[0].1, Some(100));
        assert_eq!(observation.readings()[1].1, Some(101));
        assert_eq!(observation.readings()[2].1, Some(101));
    }

    #[test]
    fn unavailable_samples_remain_null_with_reason() {
        let session =
            MemorySession::with_reader(10_000, 100, || Err(RssReadError::PermissionDenied));
        let observation = session.finish();
        assert!(
            observation
                .readings()
                .iter()
                .all(|(_, value, missing)| value.is_none()
                    && *missing == Some(MissingReason::PermissionDenied))
        );
    }

    #[test]
    fn drop_stops_and_joins_the_thread() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let session = MemorySession::with_reader(10_000, 100, move || {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(100)
        });
        drop(session);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn sample_limit_marks_peak_incomplete_and_preserves_endpoints() {
        let (sender, receiver) = mpsc::channel();
        let mut calls = 0;
        let session = MemorySession::with_reader(1, 2, move || {
            calls += 1;
            if calls == 2 {
                let _ = sender.send(());
            }
            Ok(100 * calls)
        });
        receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        let observation = session.finish();
        assert_eq!(observation.samples.len(), 3);
        assert_eq!(observation.sampler_error, Some(MissingReason::Failed));
        assert_eq!(observation.readings()[1].1, None);
        assert_eq!(observation.readings()[2].1, Some(300));
    }
}
