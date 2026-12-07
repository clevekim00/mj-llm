//! One process, one synchronous engine owner at a time: embedding -> generation -> embedding.
use crate::{
    export::ReportFile,
    report::*,
    report_context,
    runner::{ProbeKind, Runner},
};
use serde_json::{Value, json};
use std::path::Path;

pub fn run(
    embedding: &Path,
    generation: &Path,
    cache: &Path,
    destination: &Path,
    limit: u64,
) -> Result<Value, String> {
    run_internal(embedding, generation, cache, destination, limit, false)
}

pub fn soak(
    embedding: &Path,
    generation: &Path,
    cache: &Path,
    destination: &Path,
    limit: u64,
) -> Result<Value, String> {
    run_internal(embedding, generation, cache, destination, limit, true)
}

fn run_internal(
    embedding: &Path,
    generation: &Path,
    cache: &Path,
    destination: &Path,
    limit: u64,
    soak: bool,
) -> Result<Value, String> {
    if limit == 0 {
        return Err("process RSS limit must be positive".into());
    }
    let report = ReportFile::prepare(destination)?;
    let mut context = report_context::capture(ProbeKind::Embedding)?;
    context.reproduction.command = crate::runner::text(
        "mj-llm-n0 sequential-probe EMBEDDING GENERATION CACHE --report REPORT --rss-limit-bytes LIMIT",
    );
    context.reproduction.settings = crate::runner::text(
        "n0-sequential-admission-v1; E->G->E; one engine owner; embedding 1GiB / generation 2GiB incremental RSS allowances; reserve 512MiB; pending 0; experimental process envelope, not available RAM guarantee",
    );
    context.protocol.metrics_revision = crate::runner::text("n0-sequential-rss-v2-1");
    if soak {
        context.protocol.mode = Mode::Sequential;
        context.protocol.warmup_count = 1;
        context.protocol.repetitions = 10;
        context.retention = Some(crate::retention::Retention::default());
        context.protocol.metrics_revision = crate::runner::text("n0-soak-rss-v2-1");
        context.reproduction.command = crate::runner::text(
            "mj-llm-n0 sequential-soak EMBEDDING GENERATION CACHE --report REPORT --rss-limit-bytes LIMIT",
        );
        context.reproduction.settings = crate::runner::text(
            "n0-retention-v1; conditioning 1 + measured 10 E/G/E rounds; settle 250ms then 3 RSS reads 100ms apart; max growth <=128MiB from conditioning; final-first measured <=64MiB; OLS slope <=4MiB/round; includes retained harness allocations; admission v1 unchanged",
        );
    }
    let run_started = std::time::Instant::now();
    let mut runner = Runner::with_resources();
    let mut outputs = Vec::new();
    let mut first_embedding = None;
    let mut failure = None;
    let rounds = if soak {
        crate::retention::TOTAL_ROUNDS
    } else {
        1
    };
    'rounds: for round in 0..rounds {
        // Keep legacy output bounded; v2 retains every phase and RSS sample.
        outputs.clear();
        runner.conditioning = soak && round == 0;
        for (stage, role) in [Role::Embedding, Role::Generation, Role::Embedding]
            .into_iter()
            .enumerate()
        {
            let index = round * 3 + stage;
            let mut admission = runner.admit(role, limit);
            if !admission.admitted {
                context.sequential_admission.push(admission);
                failure = Some(
                    "memory admission denied before verification/load; no engine opened".to_owned(),
                );
                break 'rounds;
            }
            runner.namespace = format!("replacement-{index}-{role:?}");
            let result = runner.model_session("replacement", None, |runner| match role {
                Role::Embedding => embedding_step(
                    embedding,
                    &cache.join("embedding-cache"),
                    runner,
                    &mut first_embedding,
                    true,
                ),
                Role::Generation => {
                    generation_step(generation, &cache.join("generation-cache"), runner, true)
                }
            });
            admission.observed_peak_bytes = runner.last_session_peak();
            admission.completed = result.is_ok()
                && admission
                    .observed_peak_bytes
                    .is_some_and(|peak| peak <= limit);
            let resource_ok = admission.completed;
            context.sequential_admission.push(admission);
            if result.is_ok() && !resource_ok {
                failure = Some("model operation returned but sampled RSS was incomplete or exceeded the process envelope; replacement stopped after unload".into());
                break 'rounds;
            }
            match result {
                Ok(value) => outputs.push(value),
                Err(e) => {
                    failure = Some(e.to_string());
                    break 'rounds;
                }
            }
        }
        if let Some(retention) = &mut context.retention {
            retention
                .checkpoints
                .push(runner.retention_checkpoint(round, run_started));
            retention.evaluation = retention.evaluate();
            if retention.checkpoints.last().unwrap().rss().is_none() {
                failure = Some(
                    "retention RSS checkpoint unavailable; stopped at unloaded round boundary"
                        .into(),
                );
                break 'rounds;
            }
        }
    }
    if let Some(retention) = &context.retention {
        if retention.evaluation.verdict != crate::retention::Verdict::Passed && failure.is_none() {
            failure =
                Some("retention criterion failed or evidence incomplete; see report v2".into());
        }
        runner.retention_outcome(retention.evaluation.verdict);
    }
    let record = runner.finish(context)?;
    report.save(&record)?;
    if let Some(error) = failure {
        return Err(error);
    }
    Ok(
        json!({"schema_version":1,"status":if soak {"sequential_soak_passed"} else {"sequential_smoke_passed"},"product_verified":false,
        "process_id":std::process::id(),"runs":outputs}),
    )
}

pub(crate) fn embedding_step(
    model: &Path,
    cache: &Path,
    runner: &mut Runner,
    first: &mut Option<mj_llm_core::embedding::Embedding>,
    infer: bool,
) -> Result<Value, mj_llm_runtime_litert::RuntimeError> {
    use mj_llm_runtime_litert::{EmbeddingEngine, RuntimeError};
    let fixture = crate::runner::fixture();
    let started = std::time::Instant::now();
    let verified = runner.measure(
        CaseId::C01,
        "embedding",
        "verify_ms",
        "sequential fixed artifact verification",
        || mj_llm_core::pin::VerifiedModel::open(model).map_err(RuntimeError::from),
    )?;
    let verify_ms = started.elapsed().as_millis();
    let mut engine = runner.load(
        "embedding",
        "sequential native load including mandatory artifact re-verification",
        |timings| EmbeddingEngine::load_profiled(&verified, cache, timings),
    )?;
    let observation = if infer {
        crate::embedding_iteration(&mut engine, &fixture, runner, "embedding", first)?
    } else {
        json!({"load_only":true})
    };
    runner.measure(
        CaseId::C02,
        "embedding",
        "unload_ms",
        "sequential handle destruction before next admission",
        || {
            engine.unload();
            Ok(())
        },
    )?;
    Ok(crate::embedding_report(verify_ms, vec![observation]))
}

pub(crate) fn generation_step(
    model: &Path,
    cache: &Path,
    runner: &mut Runner,
    infer: bool,
) -> Result<Value, mj_llm_runtime_litert::RuntimeError> {
    use mj_llm_runtime_litert::{RuntimeError, generation::GenerationEngine};
    let verified = runner.measure(
        CaseId::C01,
        "generation",
        "verify_ms",
        "sequential fixed artifact verification",
        || mj_llm_core::pin::VerifiedGenerationModel::open(model).map_err(RuntimeError::from),
    )?;
    let started = std::time::Instant::now();
    let mut engine = runner.load(
        "generation",
        "sequential native load including mandatory artifact re-verification",
        |timings| GenerationEngine::load_profiled(&verified, cache, timings),
    )?;
    let load_ms = started.elapsed().as_millis();
    let (response, generation_ms) = if infer {
        crate::generation_iteration(&mut engine, &crate::runner::fixture(), runner)?
    } else {
        (json!({"load_only":true}), 0)
    };
    let started = std::time::Instant::now();
    runner.measure(
        CaseId::C02,
        "generation",
        "unload_ms",
        "sequential handle destruction before next admission",
        || {
            engine.unload();
            Ok(())
        },
    )?;
    Ok(crate::generation_report(
        load_ms,
        generation_ms,
        started.elapsed().as_millis(),
        response,
    ))
}
