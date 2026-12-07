use mj_llm_core::capability::{Operation, Support};
use mj_llm_n0::report::*;
use serde_json::{Value, json};

fn text(value: &str) -> Text {
    value.to_owned().try_into().unwrap()
}
fn hash() -> String {
    "a".repeat(64)
}
fn evidence() -> Value {
    json!({"path":"logs/device.json","sha256":hash()})
}
fn metric(unit: &str) -> Value {
    json!({"value":10.0,"reason":null,"unit":unit,"scope":"adapter-call","tool":"harness-v1"})
}

// Synthetic evidence exercises record validation only; it makes no device claim.
fn record() -> RecordV2 {
    let mut declarations = serde_json::Map::new();
    let mut observations = serde_json::Map::new();
    for op in Operation::ALL {
        let name = serde_json::to_value(op)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        let case = match op {
            Operation::Load | Operation::Unload => "C02",
            Operation::EmbedText | Operation::EmbedImage => "C03",
            Operation::Generate | Operation::StreamTokens => "C06",
            Operation::Cancel | Operation::Deadline => "C07",
            Operation::EmbedAudio | Operation::EmbedVideo => "C05",
        };
        let status = if op.required_in_n0() {
            "supported"
        } else {
            "unsupported"
        };
        declarations.insert(
            name.clone(),
            json!({"status":status,"basis":"pinned SDK reference","case_ids":[]}),
        );
        observations.insert(
            name,
            json!({"status":status,"basis":"synthetic test evidence","case_ids":[case]}),
        );
    }
    let mut fixtures = Vec::new();
    let mut cases = Vec::new();
    for (index, id) in CaseId::ALL.into_iter().enumerate() {
        let metrics: &[(&str, &str)] = match id {
            CaseId::C01 => &[("verify_ms", "ms")],
            CaseId::C02 | CaseId::C08 => &[("load_ms", "ms"), ("unload_ms", "ms")],
            CaseId::C03 => &[("embed_ms", "ms")],
            CaseId::C04 => &[("retrieval_score", "ratio")],
            CaseId::C06 => &[("generation_ttft_ms", "ms"), ("generation_total_ms", "ms")],
            CaseId::C07 => &[("cancel_ack_ms", "ms")],
            CaseId::C09 => &[
                ("baseline_rss_bytes", "bytes"),
                ("peak_rss_bytes", "bytes"),
                ("post_unload_rss_bytes", "bytes"),
            ],
            CaseId::C05 | CaseId::C10 => &[],
        };
        let budgets: Vec<_> = metrics.iter().map(|(name, unit)| json!({
            "metric":name,"unit":unit,"min":0.0,"max":100.0,"basis":"predeclared fixture budget"
        })).collect();
        fixtures.push(json!({"id":id,"fixture_id":"synthetic-v1","sha256":hash(),
            "timeout_ms":1000,"tolerance":{"cosine":0.0001},
            "required_metrics":metrics.iter().map(|(name,_)| name).collect::<Vec<_>>(),"budgets":budgets}));
        let attempts: Vec<_> = (0..3).map(|repeat| {
            let values: serde_json::Map<String,Value> = metrics.iter().map(|(name,unit)| ((*name).into(),metric(unit))).collect();
            json!({"attempt_id":format!("case-{index}-{repeat}"),"status":"passed","warmup":false,
                "reason":null,"metrics":values,"quality":"fixture assertions passed",
                "terminal_count":1,"sdk_stopped":true})
        }).collect();
        cases.push(
            json!({"id":id,"required":true,"status":"passed","reason":null,"error_code":null,
            "evidence":[evidence()],"attempts":attempts}),
        );
    }
    let artifact = |role| {
        json!({"role":role,"repository":"owner/model","revision":"pinned-commit",
        "file_sha256":hash(),"bytes":1024,"license_ref":"model-card-license"})
    };
    let profile = |role| {
        json!({"role":role,"id":"profile-v1","settings":{"preprocessing":"fixed","prefix":"fixed","sampler":"fixed","template":"fixed"},
        "sha256":hash(),"embedding_space_id":"space-v1","dimension":768,"context_limit":512,"output_limit":32})
    };
    let value = json!({
        "schema_version":2,"run_id":"synthetic-validator-test","recorded_at":"2026-12-07T01:02:03Z",
        "execution_kind":"device","source":{"commit":"pinned-source","dirty":false,"patch_sha256":null,
            "source_sha256":{},"cargo_lock_sha256":hash(),"binary_sha256":hash()},
        "environment":{"os":"test-os","os_build":"test-build","architecture":"arm64","hardware":"test-device",
            "ram_bytes":1024,"cpu":"test-cpu","gpu":"none","power":"ac","thermal":"nominal",
            "background_load":"idle","toolchain":"pinned-rust","compiler":"pinned-clang","build_profile":"release","features":[]},
        "adapter":{"id":"test-adapter","revision":"pinned-adapter","sdk_version":"test-sdk","sdk_revision":"pinned-sdk",
            "library_sha256":hash(),"headers_sha256":{"engine.h":hash()},"backend":"cpu","threads":2,"bridge_abi_revision":"v1"},
        "artifacts":[artifact("embedding"),artifact("generation")],
        "profiles":[profile("embedding"),profile("generation")],
        "fixtures":{"revision":"fixture-v1","manifest_sha256":hash(),"origin":"synthetic test only","cases":fixtures},
        "capabilities":{"declared":declarations,"observed":observations,"dimensions":[768],"context_limit":512,
            "input_limit":512,"output_limit":32,"backends":["cpu"],"thread_policy":"thread-confined","unsupported_operation_error":"unsupported_operation"},
        "protocol":{"mode":"cold_process","warmup_count":0,"repetitions":3,"cache_settings":"disabled",
            "page_cache_state":"unknown","concurrency":1,"metrics_revision":"n0-v2"},
        "cases":cases,"summary":[],"decision":{"status":"accepted","incomplete_cases":[],"reason":"synthetic validator fixture",
            "reviewer":"test harness","evidence":[evidence()]},
        "reproduction":{"command":"test harness","settings":"synthetic","package_sha256":hash(),
            "measurement_tools":{"clock":"v1"},"logs":[evidence()]}
    });
    let mut record: RecordV2 = serde_json::from_value(value).unwrap();
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    record
}

#[test]
fn accepted_record_round_trips_and_legacy_record_is_not_upgraded() {
    let record = record();
    let json = record.to_json().unwrap();
    assert_eq!(RecordV2::from_json(&json).unwrap(), record);
    assert!(
        RecordV2::from_json(include_str!(
            "../../../docs/n0-results/macos-arm64-cpu.json"
        ))
        .is_err()
    );
}

#[test]
fn rejects_incomplete_or_fabricated_acceptance() {
    let mutations: &[fn(&mut RecordV2)] = &[
        |r| r.schema_version = 3,
        |r| {
            r.cases.pop();
            r.summary.pop();
        },
        |r| r.cases[0].required = false,
        |r| r.cases[0].status = CaseStatus::NotApplicable,
        |r| r.cases[0].status = CaseStatus::Blocked,
        |r| r.execution_kind = ExecutionKind::Simulator,
        |r| r.environment.build_profile = text("debug"),
        |r| {
            r.capabilities
                .observed
                .get_mut(&Operation::Cancel)
                .unwrap()
                .status = Support::Unverified
        },
        |r| {
            r.capabilities.declared.remove(&Operation::EmbedImage);
        },
        |r| {
            r.capabilities
                .observed
                .get_mut(&Operation::Generate)
                .unwrap()
                .case_ids = vec!["C99".into()]
        },
        |r| r.cases[0].attempts.clear(),
        |r| r.cases[0].evidence.clear(),
        |r| {
            r.cases[0].attempts[0]
                .metrics
                .get_mut("verify_ms")
                .unwrap()
                .value = None
        },
        |r| {
            let m = r.cases[0].attempts[0].metrics.get_mut("verify_ms").unwrap();
            m.value = None;
            m.reason = Some(MissingReason::NotInstrumented);
        },
        |r| r.fixtures.cases[0].required_metrics.clear(),
        |r| r.fixtures.cases[3].budgets.clear(),
        |r| r.cases[5].attempts[0].terminal_count = Some(2),
        |r| r.cases[6].attempts[0].sdk_stopped = Some(false),
        |r| r.source.dirty = true,
        |r| r.protocol.repetitions = 1,
        |r| r.reproduction.package_sha256 = None,
        |r| r.summary[0].metrics.get_mut("verify_ms").unwrap().median = 999.0,
        |r| r.cases[0].evidence[0].path = text("../secret"),
        |r| r.cases[0].evidence[0].path = text("C:\\secret"),
        |r| r.recorded_at = text("2026-02-30T00:00:00Z"),
    ];
    for (index, mutate) in mutations.iter().enumerate() {
        let mut record = record();
        mutate(&mut record);
        assert!(record.to_json().is_err(), "mutation {index} passed");
    }
}

#[test]
fn nonfinite_negative_and_mismatched_measurements_are_rejected() {
    for value in [f64::NAN, f64::INFINITY, -1.0] {
        let mut record = record();
        record.cases[0].attempts[0]
            .metrics
            .get_mut("verify_ms")
            .unwrap()
            .value = Some(value);
        assert!(record.validate().is_err());
    }
    let mut record = record();
    record.cases[0].attempts[0]
        .metrics
        .get_mut("verify_ms")
        .unwrap()
        .unit = Unit::Bytes;
    assert!(record.validate().is_err());
}

#[test]
fn unexecuted_record_and_null_optional_metrics_round_trip() {
    let mut record = record();
    record.cases.clear();
    record.summary.clear();
    record.capabilities.observed.values_mut().for_each(|e| {
        e.status = Support::Unverified;
        e.case_ids.clear();
    });
    record.decision.status = DecisionStatus::Unverified;
    record.decision.incomplete_cases = CaseId::ALL.to_vec();
    assert!(RecordV2::from_json(&record.to_json().unwrap()).is_ok());
    record.decision.status = DecisionStatus::Accepted;
    assert!(record.validate().is_err());
}

#[test]
fn failed_attempts_and_warmups_are_preserved_but_excluded_from_metrics() {
    let mut record = record();
    let case = &mut record.cases[0];
    case.attempts[0].warmup = true;
    case.attempts[1].status = CaseStatus::Failed;
    case.attempts[1].reason = Some(text("SDK error"));
    case.attempts[2].metrics.get_mut("verify_ms").unwrap().value = Some(30.0);
    let summary = case.summarize();
    assert_eq!(
        (
            summary.total,
            summary.successful,
            summary.failed,
            summary.warmup
        ),
        (3, 1, 1, 1)
    );
    assert_eq!(summary.metrics["verify_ms"].median, 30.0);
    assert_eq!(summary.exclusions.len(), 2);
    record.summary[0] = summary;
    record.decision.status = DecisionStatus::DeviceTested;
    assert!(record.validate().is_ok());
}

#[test]
fn raw_json_rejects_wrong_types_missing_fields_and_unknown_fields() {
    let original = serde_json::to_value(record()).unwrap();
    let bad_values = [json!(3), json!("2"), Value::Null];
    for value in bad_values {
        let mut input = original.clone();
        input["schema_version"] = value;
        assert!(RecordV2::from_json(&input.to_string()).is_err());
    }
    let mut input = original.clone();
    input.as_object_mut().unwrap().remove("protocol");
    assert!(RecordV2::from_json(&input.to_string()).is_err());
    let mut input = original.clone();
    input["protocol"]["unknown"] = json!(true);
    assert!(RecordV2::from_json(&input.to_string()).is_err());
    let mut input = original;
    input["source"]["binary_sha256"] = json!("not-a-hash");
    assert!(RecordV2::from_json(&input.to_string()).is_err());
}

#[test]
fn warm_protocol_and_optional_unobserved_metrics_are_supported() {
    let mut record = record();
    record.protocol.mode = Mode::WarmModel;
    record.protocol.repetitions = 5;
    record.protocol.warmup_count = 1;
    for case in &mut record.cases {
        for index in 3..6 {
            let mut attempt = case.attempts[0].clone();
            attempt.attempt_id = text(&format!("{:?}-{index}", case.id));
            attempt.warmup = index == 5;
            case.attempts.push(attempt);
        }
        case.attempts[0].metrics.insert(
            "gpu_allocation_bytes".into(),
            Measurement {
                value: None,
                reason: Some(MissingReason::Unsupported),
                unit: Unit::Bytes,
                scope: text("gpu"),
                tool: text("harness-v1"),
            },
        );
    }
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    assert!(RecordV2::from_json(&record.to_json().unwrap()).is_ok());
}

#[test]
fn transitions_preserve_run_identity_and_attempt_history() {
    let mut previous = record();
    previous.decision.status = DecisionStatus::Building;
    let mut next = previous.clone();
    next.decision.status = DecisionStatus::DeviceTested;
    next.validate_successor(&previous).unwrap();
    let mut accepted = next.clone();
    accepted.decision.status = DecisionStatus::Accepted;
    accepted.validate_successor(&next).unwrap();
    assert!(accepted.validate_successor(&previous).is_err());
    assert!(next.validate_successor(&accepted).is_err());
    next.cases[0].attempts[0]
        .metrics
        .get_mut("verify_ms")
        .unwrap()
        .value = Some(11.0);
    next.summary = next.cases.iter().map(CaseResult::summarize).collect();
    assert!(next.validate_successor(&previous).is_err());
    next = previous.clone();
    next.run_id = text("another-run");
    assert!(next.validate_successor(&previous).is_err());
}

#[test]
fn capability_evidence_cannot_point_to_an_unrelated_passed_case() {
    let mut record = record();
    record
        .capabilities
        .observed
        .get_mut(&Operation::Cancel)
        .unwrap()
        .case_ids = vec!["C01".into()];
    assert!(record.validate().is_err());
    record = self::record();
    record
        .capabilities
        .declared
        .get_mut(&Operation::Cancel)
        .unwrap()
        .status = Support::Unsupported;
    assert!(record.validate().is_err());
}

#[test]
fn fractional_measurements_and_even_sample_medians_survive_json_round_trip() {
    let mut record = record();
    record.decision.status = DecisionStatus::DeviceTested;
    let mut extra = record.cases[0].attempts[0].clone();
    extra.attempt_id = text("fractional-fourth-attempt");
    record.cases[0].attempts.push(extra);
    let mut state = 123456789_u64;
    for _ in 0..64 {
        for attempt in &mut record.cases[0].attempts {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            attempt.metrics.get_mut("verify_ms").unwrap().value =
                Some((state % 10000000) as f64 / 100001.0);
        }
        record.summary = record.cases.iter().map(CaseResult::summarize).collect();
        let encoded = record.to_json().unwrap();
        RecordV2::from_json(&encoded).unwrap();
    }
}

fn partial_context() -> RecordV2 {
    let mut record = record();
    record.cases.clear();
    record.summary.clear();
    record.decision.status = DecisionStatus::Blocked;
    record.decision.incomplete_cases = CaseId::ALL.to_vec();
    for fixture in &mut record.fixtures.cases {
        fixture.required_metrics.clear();
        fixture.budgets.clear();
    }
    for observation in record.capabilities.observed.values_mut() {
        observation.status = Support::Unverified;
        observation.case_ids.clear();
    }
    record
}

#[test]
fn runner_groups_phases_preserves_failures_and_never_accepts_partial_smoke() {
    use mj_llm_n0::runner::Runner;
    use mj_llm_runtime_litert::RuntimeError;
    let mut runner = Runner::default();
    runner
        .measure(
            CaseId::C02,
            "cycle-0",
            "load_and_reverify_ms",
            "load",
            || Ok(()),
        )
        .unwrap();
    runner
        .measure(CaseId::C02, "cycle-0", "unload_ms", "unload", || Ok(()))
        .unwrap();
    runner
        .measure(
            CaseId::C03,
            "image-0",
            "image_embed_ms",
            "one image",
            || Ok(()),
        )
        .unwrap();
    assert!(
        runner
            .measure::<()>(
                CaseId::C03,
                "image-1",
                "image_embed_ms",
                "one image",
                || Err(RuntimeError::InvalidInput)
            )
            .is_err()
    );
    let record = runner.finish(partial_context()).unwrap();
    assert_eq!(record.cases[1].attempts.len(), 1);
    assert_eq!(record.cases[1].attempts[0].metrics.len(), 2);
    assert_eq!(record.cases[1].status, CaseStatus::Blocked);
    assert_eq!(record.cases[2].status, CaseStatus::Failed);
    assert_eq!(
        (record.summary[2].successful, record.summary[2].failed),
        (1, 1)
    );
    assert_eq!(record.cases[9].status, CaseStatus::NotRun);
    assert_eq!(record.decision.incomplete_cases, CaseId::ALL);
    assert!(RecordV2::from_json(&record.to_json().unwrap()).is_ok());
}

#[test]
fn successful_synchronous_generation_substep_remains_blocked_without_stream_evidence() {
    let mut runner = mj_llm_n0::runner::Runner::default();
    runner
        .measure(
            CaseId::C06,
            "generation",
            "generation_total_ms",
            "synchronous generate",
            || Ok(()),
        )
        .unwrap();
    let mut record = runner.finish(partial_context()).unwrap();
    assert_eq!(record.cases[5].status, CaseStatus::Blocked);
    assert_eq!(record.cases[5].attempts[0].terminal_count, None);
    record.cases[5].status = CaseStatus::Passed;
    record.cases[5].reason = None;
    record.cases[5].evidence = vec![serde_json::from_value(evidence()).unwrap()];
    record
        .decision
        .incomplete_cases
        .retain(|id| *id != CaseId::C06);
    assert!(record.validate().is_err());
}

#[test]
fn unknown_ram_is_explicit_and_blocks_acceptance_while_numeric_v2_still_parses() {
    let mut record = record();
    record.environment.ram_bytes = None;
    record.environment.ram_bytes_reason = Some(MissingReason::PermissionDenied);
    assert!(record.validate().is_err());
    record.decision.status = DecisionStatus::DeviceTested;
    assert!(RecordV2::from_json(&record.to_json().unwrap()).is_ok());
    record.environment.ram_bytes_reason = None;
    assert!(record.validate().is_err());
}

#[test]
fn exporter_publishes_valid_json_only_at_save_and_cleans_aborted_or_invalid_writes() {
    use mj_llm_n0::export::ReportFile;
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("result.json");
    let report = ReportFile::prepare(&destination).unwrap();
    assert!(!destination.exists());
    drop(report);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    let mut invalid = record();
    invalid.schema_version = 3;
    assert!(
        ReportFile::prepare(&destination)
            .unwrap()
            .save(&invalid)
            .is_err()
    );
    assert!(!destination.exists());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    let expected = record();
    ReportFile::prepare(&destination)
        .unwrap()
        .save(&expected)
        .unwrap();
    assert_eq!(
        RecordV2::from_json(&std::fs::read_to_string(&destination).unwrap()).unwrap(),
        expected
    );
    assert!(ReportFile::prepare(&destination).is_err());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn concurrent_exporters_cannot_overwrite_each_others_record() {
    use mj_llm_n0::export::ReportFile;
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("result.json");
    let first = ReportFile::prepare(&destination).unwrap();
    let second = ReportFile::prepare(&destination).unwrap();
    let first_record = record();
    let mut second_record = first_record.clone();
    second_record.run_id = text("second-run");
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let one = barrier.clone();
    let a = std::thread::spawn(move || {
        one.wait();
        first.save(&first_record)
    });
    let b = std::thread::spawn(move || {
        barrier.wait();
        second.save(&second_record)
    });
    let outcomes = [a.join().unwrap(), b.join().unwrap()];
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    let saved = RecordV2::from_json(&std::fs::read_to_string(destination).unwrap()).unwrap();
    assert!([text("synthetic-validator-test"), text("second-run")].contains(&saved.run_id));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn exporter_rejects_existing_and_broken_symlinks() {
    use mj_llm_n0::export::ReportFile;
    use std::os::unix::fs::symlink;
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("result.json");
    let target = directory.path().join("target.json");
    symlink(&target, &destination).unwrap();
    assert!(ReportFile::prepare(&destination).is_err());
    assert!(!target.exists());
    std::fs::write(&target, "previous evidence").unwrap();
    assert!(ReportFile::prepare(&destination).is_err());
    assert_eq!(
        std::fs::read_to_string(target).unwrap(),
        "previous evidence"
    );
}

fn measured_context(phase: SamplePhase, iteration: u32) -> SampleContext {
    SampleContext {
        process_id: 123,
        iteration,
        phase,
        residency_id: text("resident-123"),
    }
}

#[test]
fn warm_statistics_exclude_setup_warmup_and_teardown_and_validate_the_raw_context() {
    let mut record = partial_context();
    record.protocol.mode = Mode::WarmModel;
    record.protocol.repetitions = 5;
    record.protocol.warmup_count = 1;
    let mut case = self::record().cases[0].clone();
    case.status = CaseStatus::Blocked;
    case.reason = Some(text("partial fixture"));
    let mut attempts = Vec::new();
    let phases = [
        (SamplePhase::Setup, 0, 9000.0),
        (SamplePhase::Warmup, 0, 8000.0),
        (SamplePhase::Measured, 1, 1.0),
        (SamplePhase::Measured, 2, 2.0),
        (SamplePhase::Measured, 3, 3.0),
        (SamplePhase::Measured, 4, 4.0),
        (SamplePhase::Measured, 5, 5.0),
        (SamplePhase::Teardown, 6, 7000.0),
    ];
    for (index, (phase, iteration, value)) in phases.into_iter().enumerate() {
        let mut attempt = case.attempts[0].clone();
        attempt.attempt_id = text(&format!("sample-{index}"));
        attempt.sample = Some(measured_context(phase, iteration));
        attempt.warmup = phase == SamplePhase::Warmup;
        attempt.metrics.get_mut("verify_ms").unwrap().value = Some(value);
        attempts.push(attempt);
    }
    case.attempts = attempts;
    record.cases = vec![case];
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    assert_eq!(
        record.summary[0].metrics["verify_ms"],
        Statistics {
            samples: 5,
            min: 1.0,
            median: 3.0,
            max: 5.0
        }
    );
    assert_eq!(
        (
            record.summary[0].total,
            record.summary[0].successful,
            record.summary[0].warmup,
            record.summary[0].setup,
            record.summary[0].teardown
        ),
        (8, 5, 1, 1, 1)
    );
    assert_eq!(record.summary[0].exclusions.len(), 3);
    record.validate().unwrap();
    let mut changed = record.clone();
    changed.cases[0].attempts[2]
        .sample
        .as_mut()
        .unwrap()
        .process_id = 999;
    assert!(changed.validate().is_err());
    let mut changed = record.clone();
    changed.cases[0].attempts[2]
        .sample
        .as_mut()
        .unwrap()
        .residency_id = text("reloaded");
    assert!(changed.validate().is_err());
    let mut changed = record.clone();
    changed.cases[0].attempts[1].warmup = false;
    assert!(changed.validate().is_err());
    let mut changed = record.clone();
    changed.summary[0]
        .metrics
        .get_mut("verify_ms")
        .unwrap()
        .median = 8000.0;
    assert!(changed.validate().is_err());
    record.cases[0].attempts[3].status = CaseStatus::Failed;
    record.cases[0].attempts[3].reason = Some(text("measured failure"));
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    assert_eq!(record.summary[0].failed, 1);
    assert_eq!(record.summary[0].metrics["verify_ms"].samples, 4);
    assert_eq!(record.summary[0].metrics["verify_ms"].median, 3.5);
    record.validate().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn cold_worker_launch_and_early_exit_failures_are_saved_as_protocol_evidence() {
    use mj_llm_n0::{benchmark, runner::ProbeKind};
    for (executable, expected) in [
        ("/nonexistent-mj-n0-worker", "worker_launch_failed"),
        ("/usr/bin/false", "worker_report_missing"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let report = directory.path().join("result.json");
        let result = benchmark::run_with_report(
            ProbeKind::Embedding,
            Mode::ColdProcess,
            std::path::Path::new("model"),
            directory.path(),
            &report,
            std::path::Path::new(executable),
        );
        assert!(result.is_err());
        let record = RecordV2::from_json(&std::fs::read_to_string(report).unwrap()).unwrap();
        assert_eq!(record.protocol.workers.len(), 3);
        assert!(
            record
                .protocol
                .workers
                .iter()
                .all(|worker| worker.error_code == Some(text(expected)))
        );
        assert!(record.cases.iter().all(|case| case.attempts.is_empty()));
    }
}

#[test]
fn rss_observation_validates_raw_peak_endpoints_metadata_and_missing_values() {
    let mut record = partial_context();
    let mut case = self::record().cases[8].clone();
    case.status = CaseStatus::Blocked;
    case.reason = Some(text("resource pressure conformance pending"));
    case.attempts.truncate(1);
    let attempt = &mut case.attempts[0];
    attempt.memory = Some(MemoryObservation {
        process_id: 123,
        sampling_interval_ms: 10,
        sample_limit: 100,
        samples: vec![
            RssSample {
                elapsed_ms: 0.0,
                value: Some(100),
                reason: None,
            },
            RssSample {
                elapsed_ms: 12.0,
                value: Some(500),
                reason: None,
            },
            RssSample {
                elapsed_ms: 17.0,
                value: Some(200),
                reason: None,
            },
        ],
        sampler_error: None,
    });
    for (name, value, unit) in [
        ("baseline_rss_bytes", 100.0, Unit::Bytes),
        ("peak_rss_bytes", 500.0, Unit::Bytes),
        ("post_unload_rss_bytes", 200.0, Unit::Bytes),
        ("rss_sample_count", 3.0, Unit::Count),
        ("rss_sampling_interval_ms", 10.0, Unit::Ms),
        ("rss_max_sample_gap_ms", 12.0, Unit::Ms),
    ] {
        attempt.metrics.insert(
            name.into(),
            Measurement {
                value: Some(value),
                reason: None,
                unit,
                scope: text("current process RSS window"),
                tool: text("test reader"),
            },
        );
    }
    record.cases = vec![case];
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    RecordV2::from_json(&record.to_json().unwrap()).unwrap();
    let mutations: &[fn(&mut RecordV2)] = &[
        |r| {
            r.cases[0].attempts[0]
                .metrics
                .get_mut("peak_rss_bytes")
                .unwrap()
                .value = Some(999.0)
        },
        |r| {
            r.cases[0].attempts[0]
                .metrics
                .get_mut("rss_sample_count")
                .unwrap()
                .value = Some(999.0)
        },
        |r| r.cases[0].attempts[0].memory.as_mut().unwrap().samples[1].elapsed_ms = -1.0,
        |r| r.cases[0].attempts[0].memory.as_mut().unwrap().samples[1].value = Some(0),
    ];
    for mutate in mutations {
        let mut invalid = record.clone();
        mutate(&mut invalid);
        invalid.summary = invalid.cases.iter().map(CaseResult::summarize).collect();
        assert!(invalid.validate().is_err());
    }
    let attempt = &mut record.cases[0].attempts[0];
    let sample = &mut attempt.memory.as_mut().unwrap().samples[1];
    sample.value = None;
    sample.reason = Some(MissingReason::PermissionDenied);
    let peak = attempt.metrics.get_mut("peak_rss_bytes").unwrap();
    peak.value = None;
    peak.reason = Some(MissingReason::PermissionDenied);
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    assert!(record.validate().is_err());
    record.cases[0].attempts[0].status = CaseStatus::Blocked;
    record.cases[0].attempts[0].reason = Some(text("RSS gap"));
    record.summary = record.cases.iter().map(CaseResult::summarize).collect();
    assert!(record.validate().is_ok());
}

#[test]
fn historic_v2_smoke_and_benchmark_reports_remain_readable() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/n0-results");
    for path in [
        "2026-12-07-macos-arm64-cpu/embedding-v2.json",
        "2026-12-07-macos-arm64-cpu/generation-v2.json",
        "2026-12-07-macos-arm64-cpu-benchmark/embedding-cold_process-v2.json",
        "2026-12-07-macos-arm64-cpu-benchmark/generation-warm_model-v2.json",
    ] {
        RecordV2::from_json(&std::fs::read_to_string(root.join(path)).unwrap()).unwrap();
    }
}

#[test]
fn historical_single_replacement_v2_remains_readable() {
    for name in ["allowed", "denied", "handover-denied"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../docs/n0-results/2026-12-07-macos-arm64-cpu-sequential/{name}-v2.json"
        ));
        let record = RecordV2::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(record.retention.is_none());
        assert!(!record.sequential_admission.is_empty());
        RecordV2::from_json(&record.to_json().unwrap()).unwrap();
    }
}
