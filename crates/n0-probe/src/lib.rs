//! Reproducible N0 smoke fixtures. Success is embedding feasibility, not product acceptance.
pub mod admission;
pub mod attribution;
pub mod benchmark;
pub mod export;
mod memory;
pub mod report;
mod report_context;
pub mod retention;
pub mod runner;
pub mod sequential;

use mj_llm_core::{
    embedding::{Embedding, EmbeddingSpace, TextTask},
    pin::{VerifiedModel, n0_pin},
};
use mj_llm_runtime_litert::{EmbeddingEngine, RuntimeError};
use report::CaseId;
use runner::Runner;
use serde_json::{Value, json};
use std::{path::Path, time::Instant};

pub fn probe(model_path: &Path, cache: &Path) -> Result<Value, RuntimeError> {
    probe_recorded(model_path, cache, &mut Runner::default())
}

pub(crate) fn probe_recorded(
    model_path: &Path,
    cache: &Path,
    runner: &mut Runner,
) -> Result<Value, RuntimeError> {
    let fixture = runner::fixture();
    let started = Instant::now();
    let model = runner.measure(
        CaseId::C01,
        "embedding",
        "verify_ms",
        "embedding artifact verification",
        || VerifiedModel::open(model_path).map_err(RuntimeError::from),
    )?;
    let verify_ms = started.elapsed().as_millis();
    let mut runs = Vec::new();
    let mut first = None;
    for iteration in 0..fixture.embedding_load_cycles {
        let cycle = format!("embedding-{iteration}");
        let started = Instant::now();
        let mut engine = runner.load(
            &cycle,
            "embedding native load including artifact re-verification and cache setup",
            |timings| EmbeddingEngine::load_profiled(&model, cache, timings),
        )?;
        let load_ms = started.elapsed().as_millis();
        let mut observation =
            embedding_iteration(&mut engine, &fixture, runner, &cycle, &mut first)?;
        let started = Instant::now();
        runner.measure(
            CaseId::C02,
            &cycle,
            "unload_ms",
            "synchronous embedding handle destruction",
            || {
                engine.unload();
                Ok(())
            },
        )?;
        observation["load_and_reverify_ms"] = json!(load_ms);
        observation["unload_ms"] = json!(started.elapsed().as_millis());
        runs.push(observation);
    }
    Ok(embedding_report(verify_ms, runs))
}

pub(crate) fn embedding_report(verify_ms: u128, runs: Vec<Value>) -> Value {
    let pin = n0_pin();
    json!({
        "schema_version":1,"status":"embedding_smoke_passed","product_verified":false,
        "os":std::env::consts::OS,"architecture":std::env::consts::ARCH,
        "sdk_revision":pin.sdk.revision,"sdk_version":pin.sdk.version,
        "artifact_revision":pin.model.revision,"artifact_sha256":pin.model.sha256,
        "profile":pin.profile.id,"profile_quality_status":pin.profile.quality_status,
        "embedding_space_id":EmbeddingSpace::n0().id(),"dimension":768,
        "backend":"cpu","fixture":"n0-synthetic-v1","verification_ms":verify_ms,"runs":runs,
        "remaining":["cancellation","retrieval quality corpus","resource pressure", "other platform devices"]
    })
}

pub fn generation_probe(model_path: &Path, cache: &Path) -> Result<Value, RuntimeError> {
    generation_probe_recorded(model_path, cache, &mut Runner::default())
}

pub(crate) fn generation_probe_recorded(
    model_path: &Path,
    cache: &Path,
    runner: &mut Runner,
) -> Result<Value, RuntimeError> {
    let fixture = runner::fixture();
    let model = runner.measure(
        CaseId::C01,
        "generation",
        "verify_ms",
        "generation artifact verification",
        || mj_llm_core::pin::VerifiedGenerationModel::open(model_path).map_err(RuntimeError::from),
    )?;
    let started = Instant::now();
    let mut engine = runner.load(
        "generation",
        "generation native load including artifact re-verification and cache setup",
        |timings| {
            mj_llm_runtime_litert::generation::GenerationEngine::load_profiled(
                &model, cache, timings,
            )
        },
    )?;
    let load_ms = started.elapsed().as_millis();
    let (response, generation_ms) = generation_iteration(&mut engine, &fixture, runner)?;
    let started = Instant::now();
    runner.measure(
        CaseId::C02,
        "generation",
        "unload_ms",
        "synchronous generation handle destruction",
        || {
            engine.unload();
            Ok(())
        },
    )?;
    Ok(generation_report(
        load_ms,
        generation_ms,
        started.elapsed().as_millis(),
        response,
    ))
}

pub(crate) fn generation_report(
    load_ms: u128,
    generation_ms: u128,
    unload_ms: u128,
    response: Value,
) -> Value {
    let pin = n0_pin();
    json!({"schema_version":1,"status":"generation_smoke_passed","product_verified":false,
        "os":std::env::consts::OS,"architecture":std::env::consts::ARCH,"backend":"cpu",
        "sdk_revision":pin.sdk.revision,"artifact_revision":pin.generation_model.revision,
        "artifact_sha256":pin.generation_model.sha256,"load_and_reverify_ms":load_ms,"generation_ms":generation_ms,
        "unload_ms":unload_ms,"max_output_tokens":32,"sampler":"top_p_sampler,k=1,p=1,temperature=1,seed=0", "context_tokens":512, "thinking":false,"response":response,
        "remaining":["streaming first-token timing","cancellation","generation quality corpus","other platform devices"]})
}

pub(crate) fn embedding_iteration(
    engine: &mut EmbeddingEngine,
    fixture: &runner::SmokeFixture,
    runner: &mut Runner,
    cycle: &str,
    first: &mut Option<Embedding>,
) -> Result<Value, RuntimeError> {
    let started = Instant::now();
    let query = runner.measure(
        CaseId::C03,
        &format!("{cycle}-query"),
        "query_embed_ms",
        "one synthetic text query including preprocessing",
        || engine.embed_text(TextTask::Query, &fixture.query),
    )?;
    let positive = runner.measure(
        CaseId::C03,
        &format!("{cycle}-positive"),
        "positive_document_embed_ms",
        "one synthetic positive document including preprocessing",
        || engine.embed_text(TextTask::Document, &fixture.positive),
    )?;
    let negative = runner.measure(
        CaseId::C03,
        &format!("{cycle}-negative"),
        "negative_document_embed_ms",
        "one synthetic negative document including preprocessing",
        || engine.embed_text(TextTask::Document, &fixture.negative),
    )?;
    let positive_score = query.cosine(&positive)?;
    let negative_score = query.cosine(&negative)?;
    if positive_score <= negative_score {
        let error = RuntimeError::Native(4);
        runner.fail(CaseId::C03, &format!("{cycle}-negative"), &error);
        return Err(error);
    }
    let image = runner.measure(
        CaseId::C03,
        &format!("{cycle}-image"),
        "image_embed_ms",
        "one synthetic 64x64 PNG; SDK decode, resize and embedding",
        || engine.embed_image(include_bytes!("../../../fixtures/n0/red.png")),
    )?;
    // Image smoke only: a synthetic solid color is not a semantic retrieval benchmark.
    let image_norm = image
        .values()
        .iter()
        .map(|&v| f64::from(v).powi(2))
        .sum::<f64>()
        .sqrt();
    let repeat = runner.measure(
        CaseId::C03,
        &format!("{cycle}-repeat"),
        "repeat_query_embed_ms",
        "one repeated synthetic query including preprocessing",
        || engine.embed_text(TextTask::Query, &fixture.query),
    )?;
    let repeat_cosine = query.cosine(&repeat)?;
    if repeat_cosine < fixture.repeat_cosine_min {
        let error = RuntimeError::Native(4);
        runner.fail(CaseId::C03, &format!("{cycle}-repeat"), &error);
        return Err(error);
    }
    if let Some(previous) = first.as_ref()
        && query.cosine(previous)? < fixture.repeat_cosine_min
    {
        let error = RuntimeError::Native(4);
        runner.fail(CaseId::C03, &format!("{cycle}-query"), &error);
        return Err(error);
    }
    *first = Some(query);
    let inference_ms = started.elapsed().as_millis();
    Ok(json!({
        "inference_ms": inference_ms,
        "positive_cosine": positive_score,
        "negative_cosine": negative_score,
        "repeat_cosine": repeat_cosine,
        "image_norm": image_norm
    }))
}

pub(crate) fn generation_iteration(
    engine: &mut mj_llm_runtime_litert::generation::GenerationEngine,
    fixture: &runner::SmokeFixture,
    runner: &mut Runner,
) -> Result<(Value, u128), RuntimeError> {
    runner.unobserved(
        CaseId::C06,
        "generation",
        "generation_ttft_ms",
        report::Unit::Ms,
        report::MissingReason::Unsupported,
        "synchronous SDK wrapper has no token callbacks",
    );
    runner.unobserved(
        CaseId::C06,
        "generation",
        "decode_tokens_per_second",
        report::Unit::TokensPerSecond,
        report::MissingReason::Unsupported,
        "synchronous SDK wrapper has no per-token timing or tokenizer output counts",
    );
    let started = Instant::now();
    let response = runner.measure(CaseId::C06, "generation", "generation_total_ms",
        "synchronous generate call including conversation creation and bounded SDK response copy; no token callbacks", ||
        engine.generate(&fixture.generation_prompt))?;
    let generation_ms = started.elapsed().as_millis();
    let content = response.get("content").and_then(Value::as_array);
    if !content.is_some_and(|content| {
        content.iter().any(|part| {
            part.get("text")
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty())
        })
    }) {
        let error = RuntimeError::Native(4);
        runner.fail(CaseId::C06, "generation", &error);
        return Err(error);
    }
    Ok((response, generation_ms))
}
