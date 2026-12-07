use std::process::Command;

#[test]
fn pin_is_machine_readable_without_an_sdk() {
    let out = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .arg("pin")
        .output()
        .unwrap();
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        value,
        serde_json::to_value(mj_llm_core::pin::n0_pin()).unwrap()
    );
}
#[test]
fn invalid_artifact_exits_nonzero_and_never_claims_inference() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), b"corrupted").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .arg("verify")
        .arg(file.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let value: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(value["status"], "failed");
    assert_eq!(value["product_verified"], false);
    assert!(!String::from_utf8_lossy(&out.stderr).contains(&file.path().display().to_string()));
}
#[test]
fn rejects_unknown_and_incomplete_commands() {
    for args in [
        vec![],
        vec!["probe"],
        vec!["verify"],
        vec!["pin", "extra"],
        vec!["unknown"],
    ] {
        assert!(
            !Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn explicit_report_saves_v2_failure_without_changing_legacy_error_output() {
    for command in ["probe", "generate-probe"] {
        let directory = tempfile::tempdir().unwrap();
        let model = directory.path().join("private-model-name");
        std::fs::write(&model, b"corrupted").unwrap();
        let cache = directory.path().join("private-cache-name");
        let destination = directory.path().join("reports/result.json");
        let baseline = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
            .arg(command)
            .arg(&model)
            .arg(&cache)
            .output()
            .unwrap();
        let reported = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
            .arg(command)
            .arg(&model)
            .arg(&cache)
            .arg("--report")
            .arg(&destination)
            .output()
            .unwrap();
        assert_eq!(reported.status.code(), baseline.status.code());
        assert_eq!(reported.stdout, baseline.stdout);
        assert_eq!(reported.stderr, baseline.stderr);
        let json = std::fs::read_to_string(&destination).unwrap();
        let record = mj_llm_n0::report::RecordV2::from_json(&json).unwrap();
        assert_eq!(record.schema_version, 2);
        assert_eq!(
            record.cases[0].status,
            mj_llm_n0::report::CaseStatus::Failed
        );
        assert_eq!(record.summary[0].failed, 1);
        assert_eq!(record.summary[0].total, 1);
        assert_eq!(
            record.decision.status,
            mj_llm_n0::report::DecisionStatus::Blocked
        );
        assert_eq!(record.cases.len(), 10);
        assert!(!json.contains("private-model-name"));
        assert!(!json.contains("private-cache-name"));
        assert!(!json.contains(directory.path().to_str().unwrap()));
        assert_eq!(
            std::fs::read_dir(destination.parent().unwrap())
                .unwrap()
                .count(),
            1
        );
    }
}

#[test]
fn report_destination_is_checked_before_running_the_probe() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("existing.json");
    std::fs::write(&destination, b"existing evidence").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .args(["probe", "missing-model", "missing-cache", "--report"])
        .arg(&destination)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["message"], "report destination already exists");
    assert_eq!(std::fs::read(&destination).unwrap(), b"existing evidence");
}

#[test]
fn rejects_malformed_report_options_without_creating_files() {
    for args in [
        vec!["probe", "model", "cache", "--report"],
        vec!["generate-probe", "model", "cache", "--report"],
        vec!["pin", "--report", "result.json"],
        vec!["verify", "model", "--report", "result.json"],
        vec!["probe", "model", "cache", "--unknown", "result.json"],
        vec![
            "probe", "model", "cache", "--report", "one.json", "--report", "two.json",
        ],
    ] {
        let directory = tempfile::tempdir().unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
            .args(args)
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn cold_benchmark_records_three_distinct_failed_workers_and_all_raw_failures() {
    let directory = tempfile::tempdir().unwrap();
    let model = directory.path().join("private-corrupt-model");
    std::fs::write(&model, b"invalid").unwrap();
    let report = directory.path().join("cold.json");
    let output = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .arg("probe")
        .arg(&model)
        .arg(directory.path().join("cache"))
        .args(["--benchmark", "cold_process", "--report"])
        .arg(&report)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let json = std::fs::read_to_string(report).unwrap();
    let record = mj_llm_n0::report::RecordV2::from_json(&json).unwrap();
    assert_eq!(record.protocol.workers.len(), 3);
    let pids: std::collections::BTreeSet<_> = record
        .protocol
        .workers
        .iter()
        .map(|worker| worker.process_id.unwrap())
        .collect();
    assert_eq!(pids.len(), 3);
    assert!(
        record
            .protocol
            .workers
            .iter()
            .all(|worker| worker.status == mj_llm_n0::report::CaseStatus::Failed)
    );
    assert_eq!(record.cases[0].attempts.len(), 3);
    assert_eq!(record.summary[0].failed, 3);
    assert!(record.summary[0].metrics.is_empty());
    assert!(!json.contains("private-corrupt-model"));
}

#[cfg(target_os = "macos")]
#[test]
fn warm_benchmark_setup_failure_is_retained_without_fabricated_measurements() {
    let directory = tempfile::tempdir().unwrap();
    let report = directory.path().join("warm.json");
    let output = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .args(["generate-probe", "missing-model", "cache", "--report"])
        .arg(&report)
        .args(["--benchmark", "warm_model"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let record =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(report).unwrap()).unwrap();
    assert_eq!(record.protocol.repetitions, 5);
    assert_eq!(record.protocol.warmup_count, 1);
    assert_eq!(record.summary[0].setup, 1);
    assert_eq!(record.summary[0].failed, 1);
    assert_eq!(record.summary[5].total, 0);
    assert!(record.summary[0].metrics.is_empty());
}

#[test]
fn invalid_benchmark_options_never_create_report_files() {
    for options in [
        vec!["--benchmark", "warm_model"],
        vec!["--benchmark", "unknown", "--report", "out.json"],
        vec![
            "--benchmark",
            "cold_process",
            "--benchmark",
            "warm_model",
            "--report",
            "out.json",
        ],
        vec!["--report", "out.json", "--benchmark"],
    ] {
        let directory = tempfile::tempdir().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
            .args(["probe", "model", "cache"])
            .args(options)
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}

#[test]
fn sequential_admission_denies_before_opening_models_and_preserves_report() {
    let directory = tempfile::tempdir().unwrap();
    let report = directory.path().join("denied.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .args([
            "sequential-probe",
            "missing-embedding",
            "missing-generation",
        ])
        .arg(directory.path().join("cache"))
        .arg("--report")
        .arg(&report)
        .args(["--rss-limit-bytes", "1"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let record =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(record.sequential_admission.len(), 1);
    assert!(!record.sequential_admission[0].admitted);
    assert!(record.cases.iter().all(|case| case.attempts.is_empty()));
    assert!(!directory.path().join("cache").exists());
    let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["status"], "failed");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("admission denied")
    );
    let mut tampered = record.clone();
    tampered.sequential_admission[0].admitted = true;
    assert!(tampered.validate().is_err());
    let mut tampered = record;
    tampered.sequential_admission[0].rss_error = None;
    tampered.sequential_admission[0].current_rss_bytes = None;
    assert!(tampered.validate().is_err());
}

#[test]
fn soak_denial_preserves_incomplete_retention_without_inference() {
    let dir = tempfile::tempdir().unwrap();
    let report = dir.path().join("soak.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .args(["sequential-soak", "missing-embedding", "missing-generation"])
        .arg(dir.path().join("cache"))
        .arg("--report")
        .arg(&report)
        .args(["--rss-limit-bytes", "1"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let record =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(report).unwrap()).unwrap();
    let r = record.retention.as_ref().unwrap();
    assert_eq!(r.evaluation.verdict, mj_llm_n0::retention::Verdict::Blocked);
    assert!(r.checkpoints.is_empty());
    assert_eq!(record.sequential_admission.len(), 1);
    assert!(record.cases.iter().all(|c| c.attempts.is_empty()));
    assert!(!dir.path().join("cache").exists());
    let mut invalid = record.clone();
    invalid.retention.as_mut().unwrap().evaluation.verdict = mj_llm_n0::retention::Verdict::Passed;
    assert!(invalid.validate().is_err());
    let mut invalid = record;
    invalid.protocol.repetitions = 1;
    assert!(invalid.validate().is_err());
}

#[test]
fn unsupported_memory_control_retains_null_diagnostics_and_no_inference() {
    if cfg!(feature = "native-macos") {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("control.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .args(["memory-control", "missing-e", "missing-g"])
        .arg(directory.path().join("cache"))
        .arg("--report")
        .arg(&path)
        .args(["--control", "ege"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let r =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let a = r.attribution.as_ref().unwrap();
    assert!(a.baseline.statistics.is_none());
    assert!(a.baseline.reason.is_some());
    assert_eq!(a.admissions.len(), 1);
    assert!(a.rounds.is_empty());
    assert!(r.cases.iter().all(|c| c.attempts.is_empty()));
    let mut corrupt = r.clone();
    corrupt
        .attribution
        .as_mut()
        .unwrap()
        .effects
        .insert("growth_rss_bytes".into(), Some(0.0));
    assert!(corrupt.validate().is_err());
    let mut corrupt = r;
    corrupt.attribution.as_mut().unwrap().relief_released_bytes = Some(0);
    assert!(corrupt.validate().is_err());
}

#[test]
fn fresh_control_preserves_zero_measured_rounds_on_early_failure() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("fresh.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mj-llm-n0"))
        .args(["memory-control", "missing-e", "missing-g"])
        .arg(directory.path().join("cache"))
        .arg("--report")
        .arg(&path)
        .args(["--control", "fresh_ege"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let r =
        mj_llm_n0::report::RecordV2::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(r.protocol.repetitions, 0);
    let a = r.attribution.unwrap();
    assert!(a.retention.checkpoints.is_empty());
    assert_eq!(
        a.retention.evaluation.verdict,
        mj_llm_n0::retention::Verdict::Blocked
    );
}
