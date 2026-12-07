//! Fixed cold-process and resident-model protocols over the same smoke workloads.
use crate::{
    export::ReportFile,
    report::*,
    report_context,
    runner::{self, ProbeKind, Runner},
};
use mj_llm_core::pin::{VerifiedGenerationModel, VerifiedModel};
use mj_llm_runtime_litert::{EmbeddingEngine, RuntimeError, generation::GenerationEngine};
use serde_json::Value;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

const COLD_REPETITIONS: u32 = 3;
const WARMUP_COUNT: u32 = 1;
const WARM_REPETITIONS: u32 = 5;

fn configure(record: &mut RecordV2, kind: ProbeKind, mode: Mode) {
    record.protocol.mode = mode;
    record.protocol.repetitions = match mode {
        Mode::Sequential => unreachable!("sequential uses a separate runner"),
        Mode::ColdProcess => COLD_REPETITIONS,
        Mode::WarmModel => WARM_REPETITIONS,
    };
    record.protocol.warmup_count = match mode {
        Mode::Sequential => unreachable!("sequential uses a separate runner"),
        Mode::ColdProcess => 0,
        Mode::WarmModel => WARMUP_COUNT,
    };
    record.protocol.metrics_revision = runner::text("n0-benchmark-rss-v2-1");
    record.protocol.cache_settings = runner::text(
        "caller SDK cache shared across repetitions; OS page cache unknown; no cache purge",
    );
    record.reproduction.command = runner::text(format!(
        "mj-llm-n0 {} MODEL CACHE_DIR --benchmark {} --report REPORT_PATH",
        kind.command(),
        match mode {
            Mode::Sequential => unreachable!("sequential uses a separate runner"),
            Mode::ColdProcess => "cold_process",
            Mode::WarmModel => "warm_model",
        }
    ));
    record.reproduction.settings = runner::text(
        "one model load per process/session; each iteration runs one fixed fixture; stdout is the last successful measured v1 result; setup/teardown/warmup are retained and excluded from warm statistics",
    );
    for fixture in &mut record.fixtures.cases {
        let metrics: &[&str] = match fixture.id {
            CaseId::C01 => &["verify_ms"],
            CaseId::C02 if mode == Mode::ColdProcess => &[
                "load_and_reverify_ms",
                "reverify_ms",
                "load_prepare_ms",
                "load_ms",
                "unload_ms",
            ],
            CaseId::C03 => &[
                "query_embed_ms",
                "positive_document_embed_ms",
                "negative_document_embed_ms",
                "image_embed_ms",
                "repeat_query_embed_ms",
            ],
            CaseId::C06 => &["generation_total_ms"],
            _ => &[],
        };
        fixture.required_metrics = metrics.iter().map(|name| runner::text(*name)).collect();
    }
}

fn sample(runner: &mut Runner, phase: SamplePhase, iteration: u32) -> SampleContext {
    let context = SampleContext {
        process_id: std::process::id(),
        iteration,
        phase,
        residency_id: runner::text(format!("{}-model-0", std::process::id())),
    };
    runner.set_sample(context.clone());
    context
}

fn iterations<T>(
    runner: &mut Runner,
    mode: Mode,
    mut operation: impl FnMut(&mut Runner) -> Result<T, RuntimeError>,
) -> Result<T, RuntimeError> {
    if mode == Mode::ColdProcess {
        return operation(runner);
    }
    for index in 0..WARMUP_COUNT {
        sample(runner, SamplePhase::Warmup, index);
        operation(runner)?;
    }
    let mut last = None;
    let mut first_error = None;
    for index in WARMUP_COUNT..WARMUP_COUNT + WARM_REPETITIONS {
        sample(runner, SamplePhase::Measured, index);
        match operation(runner) {
            Ok(value) => last = Some(value),
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(last.expect("fixed positive measurement count"))
}

fn run_sample(
    kind: ProbeKind,
    mode: Mode,
    index: u32,
    model: &Path,
    cache: &Path,
    runner: &mut Runner,
) -> Result<Value, RuntimeError> {
    let mut context = sample(
        runner,
        if mode == Mode::WarmModel {
            SamplePhase::Setup
        } else {
            SamplePhase::Measured
        },
        index,
    );
    context.phase = SamplePhase::Measured;
    if mode == Mode::WarmModel {
        context.iteration = WARMUP_COUNT;
    }
    runner.model_session("model", Some(context), |runner| {
        run_sample_inner(kind, mode, model, cache, runner)
    })
}

fn run_sample_inner(
    kind: ProbeKind,
    mode: Mode,
    model: &Path,
    cache: &Path,
    runner: &mut Runner,
) -> Result<Value, RuntimeError> {
    let fixture = runner::fixture();
    match kind {
        ProbeKind::Embedding => {
            let started = Instant::now();
            let model = runner.measure(
                CaseId::C01,
                "model",
                "verify_ms",
                "embedding artifact verification",
                || VerifiedModel::open(model).map_err(RuntimeError::from),
            )?;
            let verify_ms = started.elapsed().as_millis();
            let started = Instant::now();
            let mut engine = runner.load(
                "model",
                "embedding native load including artifact re-verification and cache setup",
                |timings| EmbeddingEngine::load_profiled(&model, cache, timings),
            )?;
            let load_ms = started.elapsed().as_millis();
            let mut first = None;
            let result = iterations(runner, mode, |runner| {
                crate::embedding_iteration(&mut engine, &fixture, runner, "model", &mut first)
            });
            if mode == Mode::WarmModel {
                sample(
                    runner,
                    SamplePhase::Teardown,
                    WARMUP_COUNT + WARM_REPETITIONS,
                );
            }
            let started = Instant::now();
            runner.measure(
                CaseId::C02,
                "model",
                "unload_ms",
                "synchronous embedding handle destruction",
                || {
                    engine.unload();
                    Ok(())
                },
            )?;
            let unload_ms = started.elapsed().as_millis();
            let mut observation = result?;
            observation["load_and_reverify_ms"] = serde_json::json!(load_ms);
            observation["unload_ms"] = serde_json::json!(unload_ms);
            Ok(crate::embedding_report(verify_ms, vec![observation]))
        }
        ProbeKind::Generation => {
            let model = runner.measure(
                CaseId::C01,
                "model",
                "verify_ms",
                "generation artifact verification",
                || VerifiedGenerationModel::open(model).map_err(RuntimeError::from),
            )?;
            let started = Instant::now();
            let mut engine = runner.load(
                "model",
                "generation native load including artifact re-verification and cache setup",
                |timings| GenerationEngine::load_profiled(&model, cache, timings),
            )?;
            let load_ms = started.elapsed().as_millis();
            let result = iterations(runner, mode, |runner| {
                crate::generation_iteration(&mut engine, &fixture, runner)
            });
            if mode == Mode::WarmModel {
                sample(
                    runner,
                    SamplePhase::Teardown,
                    WARMUP_COUNT + WARM_REPETITIONS,
                );
            }
            let started = Instant::now();
            runner.measure(
                CaseId::C02,
                "model",
                "unload_ms",
                "synchronous generation handle destruction",
                || {
                    engine.unload();
                    Ok(())
                },
            )?;
            let unload_ms = started.elapsed().as_millis();
            let (response, generation_ms) = result?;
            Ok(crate::generation_report(
                load_ms,
                generation_ms,
                unload_ms,
                response,
            ))
        }
    }
}

fn save(
    report: ReportFile,
    record: RecordV2,
    result: Result<Value, String>,
) -> Result<Value, String> {
    if let Err(export_error) = report.save(&record) {
        return Err(match result {
            Ok(_) => export_error,
            Err(error) => format!("{error}; report export failed: {export_error}"),
        });
    }
    result
}

/// Internal subprocess entry point. The CLI parent launches exactly three fresh workers.
#[doc(hidden)]
pub fn cold_worker(
    kind: ProbeKind,
    index: u32,
    model: &Path,
    cache: &Path,
    destination: &Path,
) -> Result<Value, String> {
    if index >= COLD_REPETITIONS {
        return Err("cold worker iteration out of range".into());
    }
    let report = ReportFile::prepare(destination)?;
    let mut context = report_context::capture(kind)?;
    configure(&mut context, kind, Mode::ColdProcess);
    let mut runner = Runner::with_resources();
    let result = run_sample(kind, Mode::ColdProcess, index, model, cache, &mut runner)
        .map_err(|error| error.to_string());
    save(report, runner.finish(context)?, result)
}

/// Benchmark CLI entry point. `executable` must be the current mj-llm-n0 binary.
pub fn run_with_report(
    kind: ProbeKind,
    mode: Mode,
    model: &Path,
    cache: &Path,
    destination: &Path,
    executable: &Path,
) -> Result<Value, String> {
    if mode == Mode::Sequential {
        return Err("use sequential-soak for sequential retention".into());
    }
    let report = ReportFile::prepare(destination)?;
    let mut context = report_context::capture(kind)?;
    configure(&mut context, kind, mode);
    let mut runner = Runner::with_resources();
    let result = match mode {
        Mode::Sequential => unreachable!("checked before preparing report"),
        Mode::ColdProcess => {
            cold_processes(&mut runner, &mut context, kind, model, cache, executable)
        }
        Mode::WarmModel => {
            run_sample(kind, mode, 0, model, cache, &mut runner).map_err(|error| error.to_string())
        }
    };
    save(report, runner.finish(context)?, result)
}

fn cold_processes(
    runner: &mut Runner,
    context: &mut RecordV2,
    kind: ProbeKind,
    model: &Path,
    cache: &Path,
    executable: &Path,
) -> Result<Value, String> {
    let temporary =
        tempfile::tempdir().map_err(|_| "cannot create cold worker report directory")?;
    let mut last = None;
    let mut failed = false;
    for index in 0..COLD_REPETITIONS {
        let report_path = temporary.path().join(format!("worker-{index}.json"));
        let mut worker = WorkerAttempt {
            iteration: index,
            process_id: None,
            status: CaseStatus::Failed,
            exit_code: None,
            error_code: Some(runner::text("worker_launch_failed")),
        };
        let mut command = Command::new(executable);
        command
            .arg("__n0-cold-worker")
            .arg(kind.command())
            .arg(model)
            .arg(cache)
            .arg(&report_path)
            .arg(worker.iteration.to_string());
        let result = run_worker(
            &mut worker,
            context,
            kind,
            &mut command,
            &report_path,
            runner,
        );
        match result {
            Ok(value) => {
                last = Some(value);
                worker.status = CaseStatus::Passed;
                worker.error_code = None;
            }
            Err(code) => {
                failed = true;
                worker.error_code = Some(runner::text(code));
            }
        }
        context.protocol.workers.push(worker);
    }
    if failed {
        return Err(
            "cold process benchmark failed; see report worker observations and raw attempts".into(),
        );
    }
    last.ok_or_else(|| "cold process benchmark produced no measured output".into())
}

fn run_worker(
    worker: &mut WorkerAttempt,
    context: &RecordV2,
    kind: ProbeKind,
    command: &mut Command,
    report_path: &Path,
    runner: &mut Runner,
) -> Result<Value, &'static str> {
    // A file avoids pipe deadlock while the parent waits, and permits kill+wait on wait failure.
    let mut stdout = tempfile::tempfile().map_err(|_| "worker_output_file_failed")?;
    let output = stdout
        .try_clone()
        .map_err(|_| "worker_output_file_failed")?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(output))
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "worker_launch_failed")?;
    worker.process_id = Some(child.id());
    let status = match child.wait() {
        Ok(status) => status,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("worker_wait_failed");
        }
    };
    worker.exit_code = status.code();
    let json = fs::read_to_string(report_path).map_err(|_| "worker_report_missing")?;
    let record = RecordV2::from_json(&json).map_err(|_| "worker_report_invalid")?;
    if record.source != context.source
        || record.adapter != context.adapter
        || record.artifacts != context.artifacts
        || record.profiles != context.profiles
        || record.fixtures != context.fixtures
        || record.protocol.mode != Mode::ColdProcess
        || record.protocol.repetitions != COLD_REPETITIONS
        || record
            .cases
            .iter()
            .flat_map(|case| &case.attempts)
            .any(|attempt| {
                attempt.sample.as_ref().is_none_or(|sample| {
                    Some(sample.process_id) != worker.process_id
                        || sample.iteration != worker.iteration
                })
            })
    {
        return Err("worker_identity_mismatch");
    }
    let complete = [
        CaseId::C01,
        CaseId::C02,
        match kind {
            ProbeKind::Embedding => CaseId::C03,
            ProbeKind::Generation => CaseId::C06,
        },
    ]
    .iter()
    .all(|id| {
        record.cases.iter().any(|case| {
            case.id == *id
                && case.attempts.len() == 1
                && case.attempts[0].status == CaseStatus::Passed
        })
    });
    runner.merge_cases(record.cases);
    if !status.success() {
        return Err("worker_exit_failed");
    }
    if !complete {
        return Err("worker_measurement_incomplete");
    }
    if stdout
        .metadata()
        .map_err(|_| "worker_output_invalid")?
        .len()
        > 1024 * 1024
    {
        return Err("worker_output_invalid");
    }
    stdout
        .seek(SeekFrom::Start(0))
        .map_err(|_| "worker_output_invalid")?;
    let mut output = String::new();
    stdout
        .read_to_string(&mut output)
        .map_err(|_| "worker_output_invalid")?;
    serde_json::from_str(&output).map_err(|_| "worker_output_invalid")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measured_failure_keeps_remaining_iterations() {
        let mut runner = Runner::default();
        let mut calls = 0;
        let result = iterations(&mut runner, Mode::WarmModel, |runner| {
            calls += 1;
            runner.measure(
                CaseId::C06,
                "model",
                "generation_total_ms",
                "fixed request",
                || {
                    if calls == 3 {
                        Err(RuntimeError::Native(2))
                    } else {
                        Ok(calls)
                    }
                },
            )
        });
        assert!(result.is_err());
        assert_eq!(calls, 6);
    }
    #[test]
    fn failed_warmup_does_not_fabricate_measured_attempts() {
        let mut runner = Runner::default();
        let mut calls = 0;
        let result = iterations::<()>(&mut runner, Mode::WarmModel, |_| {
            calls += 1;
            Err(RuntimeError::Native(2))
        });
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }
}
