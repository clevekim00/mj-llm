#![cfg(feature = "native-macos")]

#[test]
#[ignore = "requires pinned SDK and MJ_N0_MODEL; performs real native inference"]
fn pinned_model_loads_embeds_text_and_image_then_reloads() {
    let model = std::env::var_os("MJ_N0_MODEL").expect("set MJ_N0_MODEL to pinned model path");
    let cache = tempfile::tempdir().unwrap();
    let report_path = cache.path().join("embedding-report.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .arg("probe")
        .arg(&model)
        .arg(cache.path())
        .arg("--report")
        .arg(&report_path)
        .output()
        .expect("native CLI");
    assert!(output.status.success(), "native CLI with report failed");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let record =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(&report_path).unwrap())
            .unwrap();
    assert_eq!(record.schema_version, 2);
    assert_eq!(record.cases[1].attempts.len(), 2);
    assert_eq!(record.cases[2].attempts.len(), 10);
    assert_eq!(record.summary[2].metrics["image_embed_ms"].samples, 2);
    assert_eq!(
        record.decision.status,
        mj_llm_n0::report::DecisionStatus::Blocked
    );
    assert_eq!(report["status"], "embedding_smoke_passed");
    assert_eq!(report["runs"].as_array().unwrap().len(), 2);
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[test]
#[ignore = "requires pinned SDK and MJ_N0_MODEL; exercises real SDK failures"]
fn native_errors_do_not_poison_the_engine() {
    use mj_llm_core::{embedding::TextTask, pin::VerifiedModel};
    use mj_llm_runtime_litert::EmbeddingEngine;
    let path = std::env::var_os("MJ_N0_MODEL").expect("MJ_N0_MODEL");
    let model = VerifiedModel::open(path).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut engine = EmbeddingEngine::load(&model, cache.path()).unwrap();
    assert!(engine.embed_image(b"not a PNG or JPEG").is_err());
    assert!(
        engine
            .embed_text(TextTask::Query, &"cat ".repeat(1500))
            .is_err(),
        "SDK must reject token overflow, never silently truncate"
    );
    let valid = engine.embed_text(TextTask::Query, "hello").unwrap();
    assert_eq!(valid.values().len(), 768);
    assert!(
        engine
            .embed_image(include_bytes!("../../../fixtures/n0/red.png"))
            .is_ok()
    );
}

#[test]
#[ignore = "requires pinned SDK and MJ_N0_GENERATION_MODEL; real CPU generation"]
fn pinned_generation_model_returns_content_and_unloads() {
    let model = std::env::var_os("MJ_N0_GENERATION_MODEL").expect("MJ_N0_GENERATION_MODEL");
    let cache = tempfile::tempdir().unwrap();
    let report_path = cache.path().join("generation-report.json");
    let report = mj_llm_n0::runner::run_with_report(
        mj_llm_n0::runner::ProbeKind::Generation,
        std::path::Path::new(&model),
        cache.path(),
        &report_path,
    )
    .expect("native generator with atomic report");
    let record =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(&report_path).unwrap())
            .unwrap();
    assert_eq!(
        record.cases[5].status,
        mj_llm_n0::report::CaseStatus::Blocked
    );
    assert!(
        record.cases[5].attempts[0].metrics["generation_total_ms"]
            .value
            .is_some()
    );
    assert_eq!(
        record.cases[5].attempts[0].metrics["generation_ttft_ms"].value,
        None
    );
    assert_eq!(report["status"], "generation_smoke_passed");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[test]
#[ignore = "requires both pinned models; runs cold 3 and warmup 1 + warm 5 through the CLI"]
fn benchmark_protocols_use_fresh_processes_and_one_resident_warm_model() {
    use mj_llm_n0::report::{CaseId, CaseStatus, Mode, RecordV2, SamplePhase};
    let temporary = tempfile::tempdir().unwrap();
    // Optional test-only destinations keep the actual CLI evidence for a requested verification run.
    let reports = std::env::var_os("MJ_N0_BENCHMARK_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temporary.path().join("reports"));
    let caches = std::env::var_os("MJ_N0_BENCHMARK_CACHE_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temporary.path().join("caches"));
    std::fs::create_dir_all(&reports).unwrap();
    for (name, command, model_env, target, metric) in [
        (
            "embedding",
            "probe",
            "MJ_N0_MODEL",
            CaseId::C03,
            "image_embed_ms",
        ),
        (
            "generation",
            "generate-probe",
            "MJ_N0_GENERATION_MODEL",
            CaseId::C06,
            "generation_total_ms",
        ),
    ] {
        let model = std::env::var_os(model_env).expect("set pinned model paths");
        for (mode, label) in [
            (Mode::ColdProcess, "cold_process"),
            (Mode::WarmModel, "warm_model"),
        ] {
            let path = reports.join(format!("{name}-{label}-v2.json"));
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
                .arg(command)
                .arg(&model)
                .arg(caches.join(format!("{name}-cache")))
                .args(["--benchmark", label, "--report"])
                .arg(&path)
                .output()
                .unwrap();
            std::fs::write(
                reports.join(format!("{name}-{label}-stdout.json")),
                &output.stdout,
            )
            .unwrap();
            std::fs::write(
                reports.join(format!("{name}-{label}-stderr.log")),
                &output.stderr,
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{name} {label} CLI failed; inspect test report directory"
            );
            let legacy: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(legacy["schema_version"], 1);
            assert!(legacy.get("protocol").is_none());
            let record = RecordV2::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(record.protocol.mode, mode);
            let case = record.cases.iter().find(|case| case.id == target).unwrap();
            let summary = record
                .summary
                .iter()
                .find(|summary| summary.case_id == target)
                .unwrap();
            assert!(
                case.attempts
                    .iter()
                    .all(|attempt| attempt.status == CaseStatus::Passed)
            );
            let expected = if mode == Mode::ColdProcess { 3 } else { 5 };
            assert_eq!(summary.metrics[metric].samples, expected);
            assert_eq!(summary.successful, expected);
            let mut raw: Vec<_> = case
                .attempts
                .iter()
                .filter(|attempt| !attempt.warmup)
                .map(|attempt| attempt.metrics[metric].value.unwrap())
                .collect();
            raw.sort_by(f64::total_cmp);
            assert_eq!(summary.metrics[metric].median, raw[expected / 2]);
            assert_eq!(summary.metrics[metric].min, raw[0]);
            assert_eq!(summary.metrics[metric].max, raw[expected - 1]);
            for attempt in &record.cases[1].attempts {
                if let Some(combined) = attempt.metrics.get("load_and_reverify_ms") {
                    let sum: f64 = ["reverify_ms", "load_prepare_ms", "load_ms"]
                        .iter()
                        .map(|metric| {
                            attempt.metrics[*metric]
                                .value
                                .expect("successful profiled load")
                        })
                        .sum();
                    assert!(combined.value.unwrap() + 0.01 >= sum);
                }
            }
            let resources = &record.cases[8];
            assert_eq!(resources.id, CaseId::C09);
            assert_eq!(
                resources.attempts.len(),
                if mode == Mode::ColdProcess { 3 } else { 1 }
            );
            for attempt in &resources.attempts {
                assert_eq!(attempt.status, CaseStatus::Passed);
                let memory = attempt.memory.as_ref().expect("sampled RSS window");
                assert_eq!(memory.sampling_interval_ms, 10);
                assert!(memory.sampler_error.is_none());
                assert!(memory.samples.len() >= 2);
                let maximum = memory
                    .samples
                    .iter()
                    .map(|sample| sample.value.unwrap())
                    .max()
                    .unwrap();
                assert_eq!(
                    attempt.metrics["baseline_rss_bytes"].value,
                    Some(memory.samples[0].value.unwrap() as f64)
                );
                assert_eq!(
                    attempt.metrics["peak_rss_bytes"].value,
                    Some(maximum as f64)
                );
                assert_eq!(
                    attempt.metrics["post_unload_rss_bytes"].value,
                    Some(memory.samples.last().unwrap().value.unwrap() as f64)
                );
                assert_eq!(
                    attempt.sample.as_ref().unwrap().process_id,
                    memory.process_id
                );
            }
            if mode == Mode::ColdProcess {
                assert_eq!(record.protocol.workers.len(), 3);
                let pids: std::collections::BTreeSet<_> = record
                    .protocol
                    .workers
                    .iter()
                    .map(|worker| worker.process_id.unwrap())
                    .collect();
                assert_eq!(pids.len(), 3);
                assert_eq!(case.attempts.len(), 3);
                assert_eq!(summary.warmup, 0);
                assert!(
                    record
                        .protocol
                        .workers
                        .iter()
                        .all(|worker| worker.status == CaseStatus::Passed)
                );
            } else {
                assert!(record.protocol.workers.is_empty());
                assert_eq!(case.attempts.len(), 6);
                assert_eq!(summary.warmup, 1);
                let sessions: std::collections::BTreeSet<_> = case
                    .attempts
                    .iter()
                    .map(|attempt| {
                        let sample = attempt.sample.as_ref().unwrap();
                        (sample.process_id, String::from(sample.residency_id.clone()))
                    })
                    .collect();
                assert_eq!(sessions.len(), 1);
                assert_eq!(
                    case.attempts[0].sample.as_ref().unwrap().phase,
                    SamplePhase::Warmup
                );
                let load = &record.cases[1];
                assert_eq!(load.attempts.len(), 2);
                assert_eq!(
                    load.attempts[0].sample.as_ref().unwrap().phase,
                    SamplePhase::Setup
                );
                assert_eq!(
                    load.attempts[1].sample.as_ref().unwrap().phase,
                    SamplePhase::Teardown
                );
                assert_eq!(record.summary[1].setup, 1);
                assert_eq!(record.summary[1].teardown, 1);
                assert!(record.summary[1].metrics.is_empty());
            }
        }
    }
}

#[test]
#[ignore = "requires pinned models; checks mandatory re-verification before native load"]
fn profiled_load_rejects_changed_artifacts_before_cache_or_sdk_open() {
    use mj_llm_runtime_litert::{
        EmbeddingEngine,
        generation::GenerationEngine,
        load::{LoadPhase, LoadTimings},
    };
    for (index, variable) in ["MJ_N0_MODEL", "MJ_N0_GENERATION_MODEL"]
        .into_iter()
        .enumerate()
    {
        let original =
            std::path::PathBuf::from(std::env::var_os(variable).expect("set pinned model paths"));
        let temporary = tempfile::tempdir_in(original.parent().unwrap()).unwrap();
        let mutable = temporary.path().join("immutable-proof-test.litertlm");
        std::fs::hard_link(&original, &mutable).unwrap();
        let cache = temporary.path().join("cache");
        let mut timings = LoadTimings::default();
        let rejected = if index == 0 {
            let proof = mj_llm_core::pin::VerifiedModel::open(&mutable).unwrap();
            std::fs::remove_file(&mutable).unwrap();
            std::fs::write(&mutable, b"replaced after verification").unwrap();
            EmbeddingEngine::load_profiled(&proof, &cache, &mut timings).is_err()
        } else {
            let proof = mj_llm_core::pin::VerifiedGenerationModel::open(&mutable).unwrap();
            std::fs::remove_file(&mutable).unwrap();
            std::fs::write(&mutable, b"replaced after verification").unwrap();
            GenerationEngine::load_profiled(&proof, &cache, &mut timings).is_err()
        };
        assert!(rejected);
        assert!(timings.reverify.is_some());
        assert_eq!(timings.failed_phase, Some(LoadPhase::Reverify));
        assert_eq!(timings.prepare, None);
        assert_eq!(timings.native_load, None);
        assert!(!cache.exists());
    }
}

#[test]
#[ignore = "requires pinned SDK and both fixed models; same-process replacement"]
fn sequential_replacement_and_admission() {
    use mj_llm_n0::report::{CaseId, RecordV2};
    let embedding = std::env::var_os("MJ_N0_MODEL").unwrap();
    let generation = std::env::var_os("MJ_N0_GENERATION_MODEL").unwrap();
    let temporary = tempfile::tempdir().unwrap();
    let root = std::env::var_os("MJ_N0_SEQUENTIAL_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temporary.path().to_owned());
    std::fs::create_dir_all(&root).unwrap();
    let cache = std::env::var_os("MJ_N0_BENCHMARK_CACHE_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("cache"));
    for (label, limit, success, steps, admitted) in [
        ("allowed", "4294967296", true, 3, 3),
        ("denied", "1", false, 1, 0),
        ("handover-denied", "2147483648", false, 2, 1),
    ] {
        let path = root.join(format!("{label}-v2.json"));
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
            .arg("sequential-probe")
            .arg(&embedding)
            .arg(&generation)
            .arg(&cache)
            .arg("--report")
            .arg(&path)
            .arg("--rss-limit-bytes")
            .arg(limit)
            .output()
            .unwrap();
        std::fs::write(root.join(format!("{label}-stdout.json")), &output.stdout).unwrap();
        std::fs::write(root.join(format!("{label}-stderr.log")), &output.stderr).unwrap();
        assert_eq!(
            output.status.success(),
            success,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let record = RecordV2::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(record.sequential_admission.len(), steps);
        for (index, a) in record.sequential_admission.iter().enumerate() {
            assert_eq!(a.admitted, index < admitted);
            assert_eq!(a.completed, index < admitted);
        }
        let windows = &record
            .cases
            .iter()
            .find(|c| c.id == CaseId::C09)
            .unwrap()
            .attempts;
        assert_eq!(windows.len(), admitted);
        if success {
            let pid = record.sequential_admission[0].process_id;
            assert!(
                windows
                    .iter()
                    .all(|a| a.memory.as_ref().unwrap().process_id == pid)
            );
            assert_eq!(record.summary[1].metrics["load_ms"].samples, 3);
            let mut corrupt = record.clone();
            corrupt.sequential_admission[1].process_id += 1;
            assert!(corrupt.validate().is_err());
            let mut corrupt = record.clone();
            corrupt.sequential_admission[0].projected_bytes = Some(1);
            assert!(corrupt.validate().is_err());
        } else if admitted == 0 {
            assert!(record.cases.iter().all(|c| c.attempts.is_empty()));
        } else {
            assert_eq!(record.summary[1].metrics["load_ms"].samples, 1);
            assert!(
                record
                    .cases
                    .iter()
                    .find(|c| c.id == CaseId::C06)
                    .unwrap()
                    .attempts
                    .is_empty()
            );
        }
    }
}

#[test]
#[ignore = "requires fixed SDK/models; 1 conditioning + 10 same-process E/G/E rounds"]
fn repeated_replacement_retention() {
    use mj_llm_n0::{
        report::{CaseId, RecordV2},
        retention::Verdict,
    };
    let temporary = tempfile::tempdir().unwrap();
    let directory = std::env::var_os("MJ_N0_RETENTION_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temporary.path().to_owned());
    std::fs::create_dir_all(&directory).unwrap();
    let cache = std::env::var_os("MJ_N0_BENCHMARK_CACHE_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| directory.join("cache"));
    let report = directory.join("retention-v2.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .arg("sequential-soak")
        .arg(std::env::var_os("MJ_N0_MODEL").unwrap())
        .arg(std::env::var_os("MJ_N0_GENERATION_MODEL").unwrap())
        .arg(cache)
        .arg("--report")
        .arg(&report)
        .args(["--rss-limit-bytes", "4294967296"])
        .output()
        .unwrap();
    std::fs::write(directory.join("stdout.json"), &output.stdout).unwrap();
    std::fs::write(directory.join("stderr.log"), &output.stderr).unwrap();
    let record = RecordV2::from_json(&std::fs::read_to_string(report).unwrap()).unwrap();
    let retention = record.retention.as_ref().unwrap();
    assert_eq!(record.sequential_admission.len(), 33);
    assert!(record.sequential_admission.iter().all(|a| a.completed));
    assert_eq!(retention.checkpoints.len(), 11);
    assert_eq!(retention.evaluation, retention.evaluate());
    let windows = &record
        .cases
        .iter()
        .find(|c| c.id == CaseId::C09)
        .unwrap()
        .attempts;
    assert_eq!(windows.len(), 33);
    assert_eq!(record.summary[8].warmup, 3);
    assert_eq!(
        record.summary[8].metrics["post_unload_rss_bytes"].samples,
        30
    );
    for window in windows {
        assert_eq!(
            window.memory.as_ref().unwrap().process_id,
            record.sequential_admission[0].process_id
        );
    }
    assert_eq!(
        output.status.success(),
        retention.evaluation.verdict == Verdict::Passed
    );
    for corrupt in 0..5 {
        let mut bad = record.clone();
        let r = bad.retention.as_mut().unwrap();
        match corrupt {
            0 => r.evaluation.max_growth_bytes = Some(1.0),
            1 => r.max_growth_limit_bytes += 1,
            2 => r.checkpoints[1].process_id += 1,
            3 => {
                r.checkpoints.remove(4);
            }
            _ => r.checkpoints[1].samples[0].elapsed_ms = 0.0,
        };
        assert!(bad.validate().is_err());
    }
    println!("retention verdict: {:?}", retention.evaluation);
}

#[test]
#[ignore = "fixed SDK/models; serial memory attribution controls (several minutes)"]
fn memory_attribution_controls() {
    use mj_llm_n0::{
        attribution::{Control, STAT_KEYS},
        report::RecordV2,
        retention::Verdict,
    };
    let tmp = tempfile::tempdir().unwrap();
    let directory = std::env::var_os("MJ_N0_ATTRIBUTION_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| tmp.path().to_owned());
    let cache = std::env::var_os("MJ_N0_BENCHMARK_CACHE_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| directory.join("cache"));
    std::fs::create_dir_all(&directory).unwrap();
    let mut pids = std::collections::BTreeSet::new();
    for label in [
        "harness",
        "ege",
        "embedding",
        "generation",
        "load_only",
        "fresh_ege-1",
        "fresh_ege-2",
        "fresh_ege-3",
    ] {
        let mode = if label.starts_with("fresh_ege-") {
            "fresh_ege"
        } else {
            label
        };
        let report = directory.join(format!("{label}-v2.json"));
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
            .arg("memory-control")
            .arg(std::env::var_os("MJ_N0_MODEL").unwrap())
            .arg(std::env::var_os("MJ_N0_GENERATION_MODEL").unwrap())
            .arg(&cache)
            .arg("--report")
            .arg(&report)
            .arg("--control")
            .arg(mode)
            .stdout(std::fs::File::create(directory.join(format!("{label}-stdout.json"))).unwrap())
            .stderr(std::fs::File::create(directory.join(format!("{label}-stderr.log"))).unwrap())
            .status()
            .unwrap();
        let record = RecordV2::from_json(&std::fs::read_to_string(&report).unwrap()).unwrap();
        let a = record.attribution.as_ref().unwrap();
        assert!(pids.insert(a.process_id));
        assert_eq!(a.rounds.len(), if mode == "fresh_ege" { 1 } else { 11 });
        assert_eq!(a.retention.checkpoints.len(), a.rounds.len());
        assert_eq!(a.admissions.len(), a.rounds.len() * 3);
        assert_eq!(a.tail.len(), 3);
        assert!(a.relief_released_bytes.is_some());
        assert_eq!(a.effects, a.effects());
        assert!(a.baseline.statistics.is_some());
        for s in a.rounds.iter().chain(&a.tail) {
            let m = s.statistics.as_ref().unwrap();
            assert_eq!(m.len(), STAT_KEYS.len());
            assert_eq!(m["embedding_opened"], m["embedding_closed"]);
            assert_eq!(m["generation_opened"], m["generation_closed"]);
        }
        assert_eq!(
            output.success(),
            a.control != Control::Ege || a.retention.evaluation.verdict == Verdict::Passed
        );
        for change in 0..4 {
            let mut bad = record.clone();
            let a = bad.attribution.as_mut().unwrap();
            match change {
                0 => a.effects.insert("growth_rss_bytes".into(), Some(-1.0)),
                1 => {
                    a.retention.max_growth_limit_bytes += 1;
                    None
                }
                2 => {
                    a.rounds[0]
                        .statistics
                        .as_mut()
                        .unwrap()
                        .insert("embedding_opened".into(), 1000);
                    None
                }
                _ => {
                    a.tail[0].elapsed_ms = 0.0;
                    None
                }
            };
            assert!(bad.validate().is_err());
        }
        println!(
            "completed {label}: {:?}; effects {:?}",
            a.retention.evaluation, a.effects
        );
    }
}
