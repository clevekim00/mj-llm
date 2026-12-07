//! Common synchronous phase collection. A successful substep does not pass a full N0 case.
use crate::{export::ReportFile, report::*, report_context};
use mj_llm_runtime_litert::RuntimeError;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, time::Instant};

pub(crate) const FIXTURE_JSON: &str = include_str!("../../../fixtures/n0/smoke.json");
#[derive(Deserialize)]
pub(crate) struct SmokeFixture {
    pub revision: String,
    pub query: String,
    pub positive: String,
    pub negative: String,
    pub generation_prompt: String,
    pub repeat_cosine_min: f64,
    pub embedding_load_cycles: usize,
    pub image_sha256: String,
}
pub(crate) fn fixture() -> SmokeFixture {
    serde_json::from_str(FIXTURE_JSON).expect("checked-in smoke fixture")
}
pub(crate) fn text(value: impl Into<String>) -> Text {
    value
        .into()
        .try_into()
        .expect("nonempty internal report text")
}

#[derive(Debug, Clone, Copy)]
pub enum ProbeKind {
    Embedding,
    Generation,
}
impl ProbeKind {
    pub fn command(self) -> &'static str {
        match self {
            Self::Embedding => "probe",
            Self::Generation => "generate-probe",
        }
    }
}

#[derive(Default)]
pub struct Runner {
    cases: BTreeMap<CaseId, CaseResult>,
    sample: Option<SampleContext>,
    resources: bool,
    pub(crate) namespace: String,
    pub(crate) conditioning: bool,
}
impl Runner {
    pub(crate) fn with_resources() -> Self {
        Self {
            resources: true,
            ..Self::default()
        }
    }

    pub(crate) fn load<T>(
        &mut self,
        sample: &str,
        scope: &str,
        operation: impl FnOnce(&mut mj_llm_runtime_litert::load::LoadTimings) -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        let mut timings = mj_llm_runtime_litert::load::LoadTimings::default();
        let result = self.measure(CaseId::C02, sample, "load_and_reverify_ms", scope, || {
            operation(&mut timings)
        });
        let missing = if matches!(&result, Err(RuntimeError::Unavailable)) {
            MissingReason::Unsupported
        } else {
            MissingReason::Failed
        };
        for (name, value, scope) in [
            (
                "reverify_ms",
                timings.reverify,
                "mandatory pre-load path/size/SHA-256 re-verification",
            ),
            (
                "load_prepare_ms",
                timings.prepare,
                "Rust cache directory preparation, canonicalization and C string conversion",
            ),
            (
                "load_ms",
                timings.native_load,
                "C ABI open entry to return, including SDK model creation; excludes Rust verification and preparation",
            ),
        ] {
            self.attempt(CaseId::C02, sample).metrics.insert(
                name.into(),
                Measurement {
                    value: value.map(|elapsed| elapsed.as_secs_f64() * 1000.0),
                    reason: value.is_none().then_some(missing),
                    unit: Unit::Ms,
                    scope: text(scope),
                    tool: text("std::time::Instant"),
                },
            );
        }
        if let Some(phase) = timings.failed_phase {
            self.attempt(CaseId::C02, sample).quality = text(format!(
                "load failed at {phase:?}; attempted phase durations retained"
            ));
        }
        result
    }

    /// The closure owns its engines, so both return and unwind drop them before sampling stops.
    pub(crate) fn model_session(
        &mut self,
        label: &str,
        memory_sample: Option<SampleContext>,
        operation: impl FnOnce(&mut Self) -> Result<Value, RuntimeError>,
    ) -> Result<Value, RuntimeError> {
        if !self.resources {
            return operation(self);
        }
        let memory = crate::memory::MemorySession::start();
        let result = operation(self);
        let observation = memory.finish();
        let end_sample = self.sample.take();
        self.sample = memory_sample;
        let readings = observation.readings();
        let complete = readings.iter().all(|(_, value, _)| value.is_some());
        let attempt = self.attempt(CaseId::C09, label);
        for (name, value, reason) in readings {
            let scope = match name {
                "baseline_rss_bytes" => {
                    "current process RSS before model verification/load; sampler thread included"
                }
                "peak_rss_bytes" => {
                    "observed maximum RSS over the complete model session, including warmup and unload; sampled lower bound"
                }
                _ => {
                    "current process RSS after the synchronous session returned and all engine handles were dropped; sampler thread still present"
                }
            };
            attempt.metrics.insert(
                name.into(),
                Measurement {
                    value: value.map(|bytes| bytes as f64),
                    reason,
                    unit: Unit::Bytes,
                    scope: text(scope),
                    tool: text("mach task_info(MACH_TASK_BASIC_INFO).resident_size"),
                },
            );
        }
        let max_gap = observation
            .samples
            .windows(2)
            .map(|pair| pair[1].elapsed_ms - pair[0].elapsed_ms)
            .reduce(f64::max);
        for (name, value, unit) in [
            (
                "rss_sample_count",
                Some(observation.samples.len() as f64),
                Unit::Count,
            ),
            (
                "rss_sampling_interval_ms",
                Some(observation.sampling_interval_ms as f64),
                Unit::Ms,
            ),
            ("rss_max_sample_gap_ms", max_gap, Unit::Ms),
        ] {
            attempt.metrics.insert(name.into(),Measurement {value,reason:value.is_none().then_some(MissingReason::Failed),unit,
                scope:text("RSS sampling window metadata; includes baseline and post-unload endpoint reads"),tool:text("std::time::Instant / mpsc::recv_timeout")});
        }
        attempt.status = if result.is_err() {
            CaseStatus::Failed
        } else if complete {
            CaseStatus::Passed
        } else {
            CaseStatus::Blocked
        };
        attempt.reason = if result.is_err() {
            Some(text("model session failed; observed RSS retained"))
        } else if !complete {
            Some(text(
                "RSS observation incomplete; see null reasons and sample errors",
            ))
        } else {
            None
        };
        attempt.memory = Some(observation);
        if result.is_err() {
            let case = self.cases.get_mut(&CaseId::C09).unwrap();
            case.status = CaseStatus::Failed;
            case.reason = Some(text(
                "model session failed; full resource conformance remains unverified",
            ));
        }
        self.sample = end_sample;
        result
    }

    /// Only called at an unloaded synchronous boundary; unreadable RSS fails closed.
    pub(crate) fn admit(&self, role: Role, limit: u64) -> crate::admission::Admission {
        let rss = mj_llm_runtime_litert::resident_set_bytes().map_err(|error| match error {
            mj_llm_runtime_litert::RssReadError::Unsupported => MissingReason::Unsupported,
            mj_llm_runtime_litert::RssReadError::PermissionDenied => {
                MissingReason::PermissionDenied
            }
            mj_llm_runtime_litert::RssReadError::Failed => MissingReason::Failed,
        });
        crate::admission::Admission::evaluate(role, limit, rss)
    }

    pub(crate) fn retention_outcome(&mut self, verdict: crate::retention::Verdict) {
        if verdict == crate::retention::Verdict::Failed
            && let Some(case) = self.cases.get_mut(&CaseId::C09)
        {
            case.status = CaseStatus::Failed;
            case.reason = Some(text(
                "fixed post-unload RSS retention criterion exceeded; see retention raw checkpoints",
            ));
        }
    }

    pub(crate) fn retention_checkpoint(
        &self,
        round: usize,
        run_started: Instant,
    ) -> crate::retention::Checkpoint {
        let started = Instant::now();
        let started_ms = run_started.elapsed().as_secs_f64() * 1000.0;
        std::thread::sleep(std::time::Duration::from_millis(250));
        let mut samples = Vec::with_capacity(3);
        for index in 0..3 {
            if index > 0 {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            samples.push(crate::memory::read(
                started,
                &mut mj_llm_runtime_litert::resident_set_bytes,
            ));
        }
        let retained_sample_capacity_bytes = self
            .cases
            .values()
            .flat_map(|c| &c.attempts)
            .filter_map(|a| a.memory.as_ref())
            .map(|m| m.samples.capacity() as u64 * std::mem::size_of::<RssSample>() as u64)
            .sum();
        crate::retention::Checkpoint {
            round,
            conditioning: round == 0,
            process_id: std::process::id(),
            after_stage: round * 3 + 2,
            started_ms,
            completed_ms: run_started.elapsed().as_secs_f64() * 1000.0,
            retained_sample_capacity_bytes,
            samples,
        }
    }

    pub(crate) fn last_session_peak(&self) -> Option<u64> {
        self.cases
            .get(&CaseId::C09)?
            .attempts
            .last()?
            .memory
            .as_ref()?
            .readings()
            .into_iter()
            .find(|(name, _, _)| *name == "peak_rss_bytes")?
            .1
    }

    pub(crate) fn set_sample(&mut self, sample: SampleContext) {
        self.sample = Some(sample);
    }

    pub(crate) fn merge_cases(&mut self, cases: Vec<CaseResult>) {
        for mut incoming in cases {
            if incoming.attempts.is_empty() {
                continue;
            }
            match self.cases.entry(incoming.id) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(incoming);
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    let current = entry.get_mut();
                    if incoming.status == CaseStatus::Failed {
                        current.status = incoming.status;
                        current.reason = incoming.reason;
                        current.error_code = incoming.error_code;
                    }
                    current.attempts.append(&mut incoming.attempts);
                }
            }
        }
    }

    /// Each sample groups the phases belonging to one attempt of a partial case.
    pub fn measure<T>(
        &mut self,
        id: CaseId,
        sample: &str,
        metric: &str,
        scope: &str,
        operation: impl FnOnce() -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        let started = Instant::now();
        let result = operation();
        let duration = started.elapsed().as_secs_f64() * 1000.0;
        let attempt = self.attempt(id, sample);
        attempt.metrics.insert(
            metric.into(),
            Measurement {
                value: Some(duration),
                reason: None,
                unit: Unit::Ms,
                scope: text(scope),
                tool: text("std::time::Instant"),
            },
        );
        if let Err(error) = &result {
            self.fail(id, sample, error);
        }
        result
    }

    pub(crate) fn unobserved(
        &mut self,
        id: CaseId,
        sample: &str,
        metric: &str,
        unit: Unit,
        reason: MissingReason,
        scope: &str,
    ) {
        self.attempt(id, sample).metrics.insert(
            metric.into(),
            Measurement {
                value: None,
                reason: Some(reason),
                unit,
                scope: text(scope),
                tool: text("not_instrumented"),
            },
        );
    }

    pub fn fail(&mut self, id: CaseId, sample: &str, error: &RuntimeError) {
        let attempt = self.attempt(id, sample);
        attempt.status = CaseStatus::Failed;
        attempt.reason = Some(text(error.to_string()));
        let case = self.cases.get_mut(&id).unwrap();
        case.status = CaseStatus::Failed;
        case.reason = Some(text(error.to_string()));
        case.error_code = Some(text(match error {
            RuntimeError::Unavailable => "native_unavailable",
            RuntimeError::InvalidInput => "invalid_input",
            RuntimeError::Native(_) => "native_error",
            RuntimeError::Io(_) => "local_io_error",
            RuntimeError::Embedding(_) => "embedding_validation_error",
        }));
    }

    fn attempt(&mut self, id: CaseId, sample: &str) -> &mut Attempt {
        let case = self.cases.entry(id).or_insert_with(|| CaseResult {
            id,
            required: true,
            status: CaseStatus::Blocked,
            reason: Some(text(
                "partial synchronous smoke; full case requirements remain unverified",
            )),
            error_code: None,
            evidence: Vec::new(),
            attempts: Vec::new(),
        });
        let attempt_id = match &self.sample {
            Some(context) => text(format!(
                "{id:?}-{}-{}-{:?}",
                context.process_id, context.iteration, context.phase
            )),
            None if self.namespace.is_empty() => text(format!("{id:?}-{sample}")),
            None => text(format!("{id:?}-{}-{sample}", self.namespace)),
        };
        let index = case
            .attempts
            .iter()
            .position(|a| a.attempt_id == attempt_id)
            .unwrap_or_else(|| {
                case.attempts.push(Attempt {
                    attempt_id,
                    status: CaseStatus::Passed,
                    warmup: self.conditioning
                        || self
                            .sample
                            .as_ref()
                            .is_some_and(|sample| sample.phase == SamplePhase::Warmup),
                    sample: self.sample.clone(),
                    memory: None,
                    reason: None,
                    metrics: BTreeMap::new(),
                    quality: text("partial synchronous smoke operation"),
                    terminal_count: None,
                    sdk_stopped: None,
                });
                case.attempts.len() - 1
            });
        &mut case.attempts[index]
    }

    /// Preserve non-executed cases and all failed attempts in the report.
    pub fn finish(self, mut record: RecordV2) -> Result<RecordV2, String> {
        record.cases = CaseId::ALL
            .into_iter()
            .map(|id| {
                self.cases.get(&id).cloned().unwrap_or_else(|| CaseResult {
                    id,
                    required: true,
                    status: CaseStatus::NotRun,
                    reason: Some(text("not exercised by this smoke probe")),
                    error_code: None,
                    evidence: Vec::new(),
                    attempts: Vec::new(),
                })
            })
            .collect();
        record.summary = record.cases.iter().map(CaseResult::summarize).collect();
        record.validate()?;
        Ok(record)
    }
}

/// Persist both successful and failed smoke measurements before returning legacy output.
/// The destination is reserved before metadata collection or native inference begins.
pub fn run_with_report(
    kind: ProbeKind,
    model: &Path,
    cache: &Path,
    destination: &Path,
) -> Result<Value, String> {
    let report = ReportFile::prepare(destination)?;
    let context = report_context::capture(kind)?;
    let mut runner = Runner::with_resources();
    let result = runner.model_session("probe", None, |runner| match kind {
        ProbeKind::Embedding => crate::probe_recorded(model, cache, runner),
        ProbeKind::Generation => crate::generation_probe_recorded(model, cache, runner),
    });
    let record = runner.finish(context)?;
    if let Err(export_error) = report.save(&record) {
        return Err(match result {
            Ok(_) => export_error,
            Err(error) => format!("{error}; report export failed: {export_error}"),
        });
    }
    result.map_err(|error| error.to_string())
}
