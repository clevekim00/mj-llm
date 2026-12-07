//! Explicit developer-only controls. Intervention never changes the retention policy or default probes.
use crate::{
    admission::Admission,
    export::ReportFile,
    report::*,
    report_context,
    retention::{Retention, Verdict},
    runner::{self, ProbeKind, Runner},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

pub const STAT_KEYS: [&str; 13] = [
    "rss_bytes",
    "phys_footprint_bytes",
    "internal_bytes",
    "external_bytes",
    "reusable_bytes",
    "compressed_bytes",
    "malloc_live_bytes",
    "malloc_reserved_bytes",
    "malloc_blocks",
    "embedding_opened",
    "embedding_closed",
    "generation_opened",
    "generation_closed",
];
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    Ege,
    Embedding,
    Generation,
    LoadOnly,
    Harness,
    FreshEge,
}
impl Control {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "ege" => Ok(Self::Ege),
            "embedding" => Ok(Self::Embedding),
            "generation" => Ok(Self::Generation),
            "load_only" => Ok(Self::LoadOnly),
            "harness" => Ok(Self::Harness),
            "fresh_ege" => Ok(Self::FreshEge),
            _ => Err("invalid memory control".into()),
        }
    }
    fn roles(self) -> [Option<Role>; 3] {
        use Role::*;
        match self {
            Self::Embedding => [Some(Embedding), None, Some(Embedding)],
            Self::Generation => [None, Some(Generation), None],
            Self::Harness => [None, None, None],
            _ => [Some(Embedding), Some(Generation), Some(Embedding)],
        }
    }
    fn rounds(self) -> usize {
        if self == Self::FreshEge { 1 } else { 11 }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub elapsed_ms: f64,
    pub statistics: Option<BTreeMap<String, u64>>,
    pub reason: Option<MissingReason>,
}
fn missing(error: mj_llm_runtime_litert::RssReadError) -> MissingReason {
    match error {
        mj_llm_runtime_litert::RssReadError::Unsupported => MissingReason::Unsupported,
        mj_llm_runtime_litert::RssReadError::PermissionDenied => MissingReason::PermissionDenied,
        mj_llm_runtime_litert::RssReadError::Failed => MissingReason::Failed,
    }
}
impl Snapshot {
    fn capture(start: Instant) -> Self {
        let (statistics, reason) = match mj_llm_runtime_litert::memory_statistics() {
            Ok(values) => (
                Some(
                    STAT_KEYS
                        .into_iter()
                        .zip(values)
                        .map(|(k, v)| (k.to_owned(), v))
                        .collect(),
                ),
                None,
            ),
            Err(e) => (None, Some(missing(e))),
        };
        Self {
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            statistics,
            reason,
        }
    }
    fn value(&self, key: &str) -> Option<u64> {
        self.statistics.as_ref()?.get(key).copied()
    }
    fn validate(&self) -> Result<(), String> {
        if !self.elapsed_ms.is_finite() || self.elapsed_ms < 0.0 {
            return Err("invalid diagnostic timestamp".into());
        }
        match (&self.statistics, self.reason) {
            (Some(s), None)
                if s.len() == 13
                    && STAT_KEYS.iter().all(|k| s.contains_key(*k))
                    && s["rss_bytes"] > 0
                    && s["embedding_opened"] >= s["embedding_closed"]
                    && s["generation_opened"] >= s["generation_closed"] =>
            {
                Ok(())
            }
            (
                None,
                Some(
                    MissingReason::Unsupported
                    | MissingReason::PermissionDenied
                    | MissingReason::Failed,
                ),
            ) => Ok(()),
            _ => Err("invalid diagnostic snapshot/null reason".into()),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attribution {
    pub revision: String,
    pub control: Control,
    pub process_id: u32,
    pub process_limit_bytes: u64,
    pub baseline: Snapshot,
    pub rounds: Vec<Snapshot>,
    pub admissions: Vec<Option<Admission>>,
    pub retention: Retention,
    pub tail: Vec<Snapshot>,
    pub relief_released_bytes: Option<u64>,
    pub relief_error: Option<MissingReason>,
    pub effects: BTreeMap<String, Option<f64>>,
}
impl Attribution {
    pub fn effects(&self) -> BTreeMap<String, Option<f64>> {
        let mut effects = BTreeMap::new();
        let last = self.rounds.last();
        for key in [
            "rss_bytes",
            "phys_footprint_bytes",
            "internal_bytes",
            "external_bytes",
            "reusable_bytes",
            "compressed_bytes",
            "malloc_live_bytes",
            "malloc_reserved_bytes",
        ] {
            effects.insert(
                format!("growth_{key}"),
                last.and_then(|s| Some(s.value(key)? as f64 - self.baseline.value(key)? as f64)),
            );
        }
        for (label, from, to, key) in [
            (
                "idle_rss_change_bytes",
                last,
                self.tail.first(),
                "rss_bytes",
            ),
            (
                "relief_rss_change_bytes",
                self.tail.first(),
                self.tail.get(1),
                "rss_bytes",
            ),
            (
                "relief_malloc_live_change_bytes",
                self.tail.first(),
                self.tail.get(1),
                "malloc_live_bytes",
            ),
            (
                "relief_malloc_reserved_change_bytes",
                self.tail.first(),
                self.tail.get(1),
                "malloc_reserved_bytes",
            ),
            (
                "post_relief_idle_rss_change_bytes",
                self.tail.get(1),
                self.tail.get(2),
                "rss_bytes",
            ),
        ] {
            effects.insert(
                label.into(),
                from.zip(to)
                    .and_then(|(a, b)| Some(b.value(key)? as f64 - a.value(key)? as f64)),
            );
        }
        effects
    }
    pub fn validate(&self, record: &RecordV2) -> Result<(), String> {
        self.retention.validate()?;
        self.baseline.validate()?;
        if self.revision != "n0-memory-attribution-v1"
            || self.process_id == 0
            || self.process_limit_bytes == 0
            || record.protocol.mode != Mode::Sequential
            || record.protocol.metrics_revision.as_str() != "n0-memory-attribution-v1"
            || record.protocol.warmup_count != 1
            || record.protocol.repetitions
                != if self.control == Control::FreshEge {
                    0
                } else {
                    10
                }
            || record.retention.is_some()
            || !record.sequential_admission.is_empty()
            || self.rounds.len() != self.retention.checkpoints.len()
            || self.rounds.len() > self.control.rounds()
            || self.admissions.len() > self.control.rounds() * 3
            || self.effects != self.effects()
        {
            return Err("invalid memory control plan/derived effects".into());
        }
        let windows = &record
            .cases
            .iter()
            .find(|c| c.id == CaseId::C09)
            .ok_or("missing control windows")?
            .attempts;
        let mut executed = 0;
        for (index, admission) in self.admissions.iter().enumerate() {
            let role = self.control.roles()[index % 3];
            let window = windows
                .iter()
                .find(|w| w.attempt_id.as_str() == format!("C09-control-{index}-slot"));
            let performed = match (role, admission) {
                (Some(role), Some(a)) => {
                    a.validate()?;
                    if a.role != role
                        || a.process_id != self.process_id
                        || a.process_limit_bytes != self.process_limit_bytes
                    {
                        return Err("control admission identity mismatch".into());
                    }
                    a.admitted
                }
                (None, None) => true,
                _ => return Err("control slot/admission mismatch".into()),
            };
            if performed != window.is_some() {
                return Err("missing or extra control window".into());
            }
            if let Some(w) = window {
                if w.warmup != (index < 3)
                    || w.memory
                        .as_ref()
                        .is_none_or(|m| m.process_id != self.process_id)
                {
                    return Err("control PID/warmup mismatch".into());
                }
                if let Some(a) = admission {
                    let peak = w.memory.as_ref().and_then(|m| {
                        m.readings()
                            .into_iter()
                            .find(|(name, _, _)| *name == "peak_rss_bytes")
                            .and_then(|(_, v, _)| v)
                    });
                    if a.observed_peak_bytes != peak
                        || (a.completed && w.status != CaseStatus::Passed)
                    {
                        return Err("control admission peak/result mismatch".into());
                    }
                }
                executed += 1;
            }
            if index + 1 < self.admissions.len() && admission.as_ref().is_some_and(|a| !a.completed)
            {
                return Err("continued after unsuccessful control stage".into());
            }
        }
        if executed != windows.len()
            || self.rounds.len()
                != self
                    .admissions
                    .iter()
                    .take_while(|a| a.as_ref().is_none_or(|a| a.completed))
                    .count()
                    / 3
        {
            return Err("control coverage mismatch".into());
        }
        let mut previous = self.baseline.elapsed_ms;
        for (index, snapshot) in self.rounds.iter().enumerate() {
            snapshot.validate()?;
            let checkpoint = &self.retention.checkpoints[index];
            if checkpoint.process_id != self.process_id
                || snapshot.elapsed_ms < checkpoint.completed_ms
                || snapshot.elapsed_ms < previous
            {
                return Err("control checkpoint identity/time mismatch".into());
            }
            if let Some(stats) = &snapshot.statistics {
                let e = self
                    .control
                    .roles()
                    .iter()
                    .filter(|r| **r == Some(Role::Embedding))
                    .count() as u64
                    * (index as u64 + 1);
                let g = self
                    .control
                    .roles()
                    .iter()
                    .filter(|r| **r == Some(Role::Generation))
                    .count() as u64
                    * (index as u64 + 1);
                if stats["embedding_opened"] != e || stats["generation_opened"] != g {
                    return Err("unbalanced native control handles".into());
                }
            }
            previous = snapshot.elapsed_ms;
        }
        if !self.tail.is_empty()
            && (self.rounds.len() != self.control.rounds() || self.tail.len() != 3)
        {
            return Err("tail controls require complete exposure".into());
        }
        for (i, s) in self.tail.iter().enumerate() {
            s.validate()?;
            if s.elapsed_ms < previous + if i == 1 { 0.0 } else { 5000.0 } {
                return Err("control idle interval shortened".into());
            }
            previous = s.elapsed_ms;
        }
        if self.tail.is_empty() {
            if self.relief_released_bytes.is_some() || self.relief_error.is_some() {
                return Err("relief without tail evidence".into());
            }
        } else if !matches!(
            (self.relief_released_bytes, self.relief_error),
            (Some(_), None)
                | (
                    None,
                    Some(
                        MissingReason::Unsupported
                            | MissingReason::PermissionDenied
                            | MissingReason::Failed
                    )
                )
        ) {
            return Err("invalid relief result/null reason".into());
        }
        Ok(())
    }
}

pub fn run(
    control: Control,
    embedding: &Path,
    generation: &Path,
    cache: &Path,
    destination: &Path,
) -> Result<Value, String> {
    let file = ReportFile::prepare(destination)?;
    let mut record = report_context::capture(ProbeKind::Embedding)?;
    record.protocol.mode = Mode::Sequential;
    record.protocol.warmup_count = 1;
    record.protocol.repetitions = if control == Control::FreshEge { 0 } else { 10 };
    record.protocol.metrics_revision = runner::text("n0-memory-attribution-v1");
    record.reproduction.command = runner::text(format!(
        "mj-llm-n0 memory-control EMBEDDING GENERATION CACHE --report REPORT --control {control:?}"
    ));
    record.reproduction.settings = runner::text(
        "diagnostic only; role-matched 3-slot rounds; original retention v1 unchanged; own VM + all malloc zones; after exposure wait5s -> malloc_zone_pressure_relief(NULL,0) -> wait5s; no intervening inference; no SDK ownership claim for process malloc stats",
    );
    record.adapter.bridge_abi_revision = runner::text("n0-sync-c-v3-memory-diagnostics");
    let started = Instant::now();
    let mut a = Attribution {
        revision: "n0-memory-attribution-v1".into(),
        control,
        process_id: std::process::id(),
        process_limit_bytes: 4294967296,
        baseline: Snapshot::capture(started),
        rounds: vec![],
        admissions: vec![],
        retention: Retention::default(),
        tail: vec![],
        relief_released_bytes: None,
        relief_error: None,
        effects: BTreeMap::new(),
    };
    let mut runner = Runner::with_resources();
    let mut first = None;
    let mut failure = None;
    'rounds: for round in 0..control.rounds() {
        runner.conditioning = round == 0;
        for (slot, role) in control.roles().into_iter().enumerate() {
            let index = round * 3 + slot;
            runner.namespace = format!("control-{index}");
            let mut admission = role.map(|role| runner.admit(role, a.process_limit_bytes));
            if admission.as_ref().is_some_and(|a| !a.admitted) {
                a.admissions.push(admission);
                failure = Some("control admission denied".into());
                break 'rounds;
            }
            let result = runner.model_session("slot", None, |r| match role {
                Some(Role::Embedding) => crate::sequential::embedding_step(
                    embedding,
                    &cache.join("embedding-cache"),
                    r,
                    &mut first,
                    control != Control::LoadOnly,
                ),
                Some(Role::Generation) => crate::sequential::generation_step(
                    generation,
                    &cache.join("generation-cache"),
                    r,
                    control != Control::LoadOnly,
                ),
                None => Ok(json!({"no_sdk_call":true})),
            });
            if let Some(admission) = &mut admission {
                admission.observed_peak_bytes = runner.last_session_peak();
                admission.completed = result.is_ok()
                    && admission
                        .observed_peak_bytes
                        .is_some_and(|p| p <= a.process_limit_bytes);
            }
            let ok = result.is_ok() && admission.as_ref().is_none_or(|a| a.completed);
            a.admissions.push(admission);
            if !ok {
                failure = Some("control model/RSS session failed".into());
                break 'rounds;
            }
        }
        a.retention
            .checkpoints
            .push(runner.retention_checkpoint(round, started));
        a.retention.evaluation = a.retention.evaluate();
        a.rounds.push(Snapshot::capture(started));
        eprintln!("memory-control {control:?} round {round} completed");
        if a.retention.checkpoints.last().unwrap().rss().is_none() {
            failure = Some("control RSS unavailable".into());
            break;
        }
    }
    if a.rounds.len() == control.rounds() {
        std::thread::sleep(Duration::from_secs(5));
        a.tail.push(Snapshot::capture(started));
        match mj_llm_runtime_litert::allocator_pressure_relief() {
            Ok(bytes) => a.relief_released_bytes = Some(bytes),
            Err(e) => a.relief_error = Some(missing(e)),
        }
        a.tail.push(Snapshot::capture(started));
        std::thread::sleep(Duration::from_secs(5));
        a.tail.push(Snapshot::capture(started));
    }
    a.effects = a.effects();
    if control == Control::Ege {
        runner.retention_outcome(a.retention.evaluation.verdict);
        if a.retention.evaluation.verdict != Verdict::Passed && failure.is_none() {
            failure = Some(
                "original retention criterion failed or incomplete; diagnostics preserved".into(),
            );
        }
    }
    record.attribution = Some(a);
    let record = runner.finish(record)?;
    file.save(&record)?;
    if let Some(e) = failure {
        return Err(e);
    }
    Ok(
        json!({"schema_version":1,"status":"memory_control_completed","product_verified":false,"control":control}),
    )
}
