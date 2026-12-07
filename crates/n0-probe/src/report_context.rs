//! Build provenance is captured at compilation; device metadata is captured before measurement.
use crate::{
    report::*,
    runner::{self, ProbeKind},
};
use mj_llm_core::{
    capability::{Operation, Support},
    embedding::EmbeddingSpace,
    integrity::sha256_reader,
    pin::n0_pin,
};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Cursor,
    time::{SystemTime, UNIX_EPOCH},
};

fn hash_bytes(bytes: &[u8]) -> String {
    sha256_reader(Cursor::new(bytes)).expect("hash memory").1
}
fn file_hash(path: &std::path::Path) -> Result<String, String> {
    sha256_reader(File::open(path).map_err(|_| "cannot open report provenance file")?)
        .map(|(_, hash)| hash)
        .map_err(|_| "cannot hash report provenance file".into())
}

#[cfg(target_os = "macos")]
fn system_value(program: &str, args: &[&str]) -> Result<String, MissingReason> {
    let result = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::PermissionDenied {
                MissingReason::PermissionDenied
            } else {
                MissingReason::Failed
            }
        })?;
    if !result.status.success() {
        return Err(
            if String::from_utf8_lossy(&result.stderr).contains("Operation not permitted") {
                MissingReason::PermissionDenied
            } else {
                MissingReason::Failed
            },
        );
    }
    let value = String::from_utf8(result.stdout).map_err(|_| MissingReason::Failed)?;
    if value.trim().is_empty() {
        return Err(MissingReason::Failed);
    }
    Ok(value.trim().into())
}

#[cfg(target_os = "macos")]
fn environment(build: &Value) -> Result<(Value, String), String> {
    let sysctl = |name| system_value("/usr/sbin/sysctl", &["-n", name]);
    let (ram, ram_reason) = match sysctl("hw.memsize") {
        Ok(value) => match value.parse::<u64>().ok().filter(|n| *n > 0) {
            Some(bytes) => (Some(bytes), None),
            None => (None, Some(MissingReason::Failed)),
        },
        Err(reason) => (None, Some(reason)),
    };
    let timestamp = system_value("/bin/date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .map_err(|_| "cannot read UTC report clock")?;
    let observed = |value: Result<String, MissingReason>| {
        value.unwrap_or_else(|reason| format!("not_observed: {reason:?}"))
    };
    Ok((
        json!({"os":"macos","os_build":observed(system_value("/usr/bin/sw_vers", &["-buildVersion"])),
        "architecture":std::env::consts::ARCH,"hardware":observed(sysctl("hw.model")),"ram_bytes":ram,
        "ram_bytes_reason":ram_reason,"cpu":observed(sysctl("machdep.cpu.brand_string")),"gpu":"not_observed; CPU adapter",
        "power":"not_observed","thermal":"not_observed","background_load":"not_observed",
        "toolchain":build["toolchain"],"compiler":build["compiler"],"build_profile":build["build_profile"],
        "features":if cfg!(feature="native-macos") {vec!["native-macos"]} else {Vec::<&str>::new()}}),
        timestamp,
    ))
}
#[cfg(not(target_os = "macos"))]
fn environment(_build: &Value) -> Result<(Value, String), String> {
    Err("report device metadata currently requires macOS".into())
}

pub(crate) fn capture(kind: ProbeKind) -> Result<RecordV2, String> {
    let mut build: Value =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/provenance.json")))
            .map_err(|_| "invalid embedded build provenance")?;
    build["source"]["binary_sha256"] = json!(file_hash(
        &std::env::current_exe().map_err(|_| "cannot locate probe binary")?
    )?);
    let (environment, timestamp) = environment(&build)?;
    let pin = n0_pin();
    let fixture = runner::fixture();
    if hash_bytes(include_bytes!("../../../fixtures/n0/red.png")) != fixture.image_sha256 {
        return Err("smoke fixture image hash mismatch".into());
    }
    let fixture_hash = hash_bytes(runner::FIXTURE_JSON.as_bytes());
    let embedding_settings = json!({"preprocessing":pin.profile.preprocessing,
        "prefix":json!({"query":pin.profile.query_prefix,"document":pin.profile.document_prefix}).to_string(),
        "activation":"float32","threads":"2","normalization":"L2","overflow":"error"});
    let generation_settings = json!({"template":"artifact embedded","sampler":"top_p_sampler,k=1,p=1,temperature=1,seed=0",
        "thinking":"false","threads":"2"});
    let artifact = |role: &str, model: &mj_llm_core::pin::Model| {
        json!({"role":role,"repository":model.repository,"revision":model.revision,
            "file_sha256":model.sha256,"bytes":model.bytes,
            "license_ref":format!("https://huggingface.co/{}/tree/{}",model.repository,model.revision)})
    };
    let profile = |role,
                   settings: &Value,
                   id: &str,
                   space: Option<&str>,
                   dimension: Option<usize>,
                   output| {
        json!({"role":role,"id":id,"settings":settings,"sha256":hash_bytes(settings.to_string().as_bytes()),
            "embedding_space_id":space,"dimension":dimension,"context_limit":512,"output_limit":output})
    };
    let native = cfg!(all(feature = "native-macos", target_os = "macos"));
    let mut declared = serde_json::Map::new();
    let mut observed = serde_json::Map::new();
    for operation in Operation::ALL {
        let name = serde_json::to_value(operation)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        let supported = native
            && matches!(
                operation,
                Operation::Load
                    | Operation::Unload
                    | Operation::EmbedText
                    | Operation::EmbedImage
                    | Operation::Generate
            );
        declared.insert(name.clone(),json!({"status":if supported {Support::Supported} else {Support::Unsupported},
            "basis":"current CPU synchronous bridge and pinned SDK; see build source hashes","case_ids":[]}));
        observed.insert(name,json!({"status":Support::Unverified,
            "basis":"smoke substeps do not establish complete C01-C10 capability evidence","case_ids":[]}));
    }
    let fixtures: Vec<_> = CaseId::ALL.into_iter().map(|id| json!({"id":id,
        "fixture_id":fixture.revision,"sha256":fixture_hash,"timeout_ms":300000,
        "tolerance":if id==CaseId::C03 {json!({"repeat_cosine_min":fixture.repeat_cosine_min})} else {json!({})},
        "required_metrics":[],"budgets":[]})).collect();
    let run_id = format!(
        "n0-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "system clock predates Unix epoch")?
            .as_nanos()
    );
    let value = json!({
        "schema_version": 2,
        "run_id": run_id,
        "recorded_at": timestamp,
        "execution_kind": if native { "device" } else { "host_test" },
        "source": build["source"],
        "environment": environment,
        "adapter": {
            "id": "litert-macos-cpu-synchronous",
            "revision": build["source"]["source_sha256"]["crates/runtime-litert/native/bridge.cc"],
            "sdk_version": pin.sdk.version,
            "sdk_revision": pin.sdk.revision,
            "library_sha256": pin.sdk.macos_library_sha256,
            "headers_sha256": pin.sdk.macos_headers,
            "backend": "cpu",
            "threads": 2,
            "bridge_abi_revision": "n0-sync-c-v3-memory-diagnostics"
        },
        "artifacts": [artifact("embedding", &pin.model), artifact("generation", &pin.generation_model)],
        "profiles": [
            profile("embedding", &embedding_settings, &pin.profile.id,
                Some(EmbeddingSpace::n0().id()), Some(pin.profile.dimension), 768),
            profile("generation", &generation_settings, "n0-qwen3-06b-cpu-sync-v1", None, None, 32)
        ],
        "fixtures": {
            "revision": fixture.revision,
            "manifest_sha256": fixture_hash,
            "origin": "repository-authored synthetic image and fixed text; manifests describe partial smoke only",
            "cases": fixtures
        },
        "capabilities": {
            "declared": declared,
            "observed": observed,
            "dimensions": [pin.profile.dimension],
            "context_limit": 512,
            "input_limit": 512,
            "output_limit": 32,
            "backends": ["cpu"],
            "thread_policy": "thread-confined synchronous",
            "unsupported_operation_error": "Unavailable or explicit unsupported native error"
        },
        "protocol": {
            "mode": "cold_process",
            "warmup_count": 0,
            "repetitions": 1,
            "cache_settings": "caller-provided SDK cache; contents unknown; embedding reloads occur within the same process",
            "page_cache_state": "unknown",
            "concurrency": 1,
            "metrics_revision": "n0-sync-rss-v2-1"
        },
        "cases": [],
        "summary": [],
        "decision": {
            "status": "blocked",
            "incomplete_cases": CaseId::ALL,
            "reason": "partial synchronous smoke; full conformance, streaming, cancellation, resource and quality gates remain open",
            "reviewer": "automatic smoke runner; acceptance review pending",
            "evidence": []
        },
        "reproduction": {
            "command": format!("mj-llm-n0 {} MODEL CACHE_DIR --report REPORT_PATH", kind.command()),
            "settings": format!("probe_kind={}; both catalog roles are included but only the selected artifact is opened; unobserved metadata is explicit; timeout is a planned case budget, not an enforced native deadline", kind.command()),
            "package_sha256": null,
            "measurement_tools": {
                "std::time::Instant": build["toolchain"],
                "device_metadata": "macOS sysctl/sw_vers/date; before measurement",
                "rss": "mach task_info(MACH_TASK_BASIC_INFO).resident_size; 10ms target; per-process sampled window"
            },
            "logs": []
        }
    });
    let record: RecordV2 = serde_json::from_value(value)
        .map_err(|error| format!("invalid report metadata: {error}"))?;
    record.validate()?;
    Ok(record)
}
