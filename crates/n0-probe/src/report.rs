//! Versioned N0 evidence records. These APIs do not change the legacy CLI output.
use mj_llm_core::capability::{CapabilityReport, Operation, Support};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Text(String);

impl Text {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Text {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.trim().is_empty() {
            return Err("text must not be empty".into());
        }
        Ok(Self(value))
    }
}
impl From<Text> for String {
    fn from(value: Text) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256(String);
impl TryFrom<String> for Sha256 {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("expected 64 hexadecimal SHA-256 characters".into());
        }
        Ok(Self(value.to_ascii_lowercase()))
    }
}
impl From<Sha256> for String {
    fn from(value: Sha256) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CaseId {
    C01,
    C02,
    C03,
    C04,
    C05,
    C06,
    C07,
    C08,
    C09,
    C10,
}
impl CaseId {
    pub const ALL: [Self; 10] = [
        Self::C01,
        Self::C02,
        Self::C03,
        Self::C04,
        Self::C05,
        Self::C06,
        Self::C07,
        Self::C08,
        Self::C09,
        Self::C10,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionKind {
    Device,
    Simulator,
    HostTest,
    CrossBuild,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseStatus {
    Passed,
    Failed,
    Blocked,
    NotRun,
    NotApplicable,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DecisionStatus {
    Unverified,
    Building,
    DeviceTested,
    Accepted,
    Blocked,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Sequential,
    ColdProcess,
    WarmModel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageCacheState {
    Warm,
    Cold,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingReason {
    Unsupported,
    NotInstrumented,
    PermissionDenied,
    Failed,
    NotApplicable,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Ms,
    Bytes,
    TokensPerSecond,
    Ratio,
    Count,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measurement {
    pub value: Option<f64>,
    pub reason: Option<MissingReason>,
    pub unit: Unit,
    pub scope: Text,
    pub tool: Text,
}
impl Measurement {
    fn validate(&self) -> Result<(), String> {
        match (self.value, self.reason) {
            (Some(value), None) if value.is_finite() && value >= 0.0 => Ok(()),
            (None, Some(_)) => Ok(()),
            _ => Err("measurement needs a finite nonnegative value or a missing reason".into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub commit: Text,
    pub dirty: bool,
    pub patch_sha256: Option<Sha256>,
    pub source_sha256: BTreeMap<String, Sha256>,
    pub cargo_lock_sha256: Sha256,
    pub binary_sha256: Sha256,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub os: Text,
    pub os_build: Text,
    pub architecture: Text,
    pub hardware: Text,
    pub ram_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ram_bytes_reason: Option<MissingReason>,
    pub cpu: Text,
    pub gpu: Text,
    pub power: Text,
    pub thermal: Text,
    pub background_load: Text,
    pub toolchain: Text,
    pub compiler: Text,
    pub build_profile: Text,
    pub features: Vec<Text>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adapter {
    pub id: Text,
    pub revision: Text,
    pub sdk_version: Text,
    pub sdk_revision: Text,
    pub library_sha256: Sha256,
    pub headers_sha256: BTreeMap<String, Sha256>,
    pub backend: Text,
    pub threads: u32,
    pub bridge_abi_revision: Text,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Embedding,
    Generation,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub role: Role,
    pub repository: Text,
    pub revision: Text,
    pub file_sha256: Sha256,
    pub bytes: u64,
    pub license_ref: Text,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub role: Role,
    pub id: Text,
    pub settings: BTreeMap<String, Text>,
    pub sha256: Sha256,
    pub embedding_space_id: Option<Text>,
    pub dimension: Option<u32>,
    pub context_limit: u32,
    pub output_limit: u32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub path: Text,
    pub sha256: Sha256,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub metric: Text,
    pub unit: Unit,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub basis: Text,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureCase {
    pub id: CaseId,
    pub fixture_id: Text,
    pub sha256: Sha256,
    pub timeout_ms: u64,
    pub tolerance: BTreeMap<String, f64>,
    pub required_metrics: Vec<Text>,
    pub budgets: Vec<Budget>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixtures {
    pub revision: Text,
    pub manifest_sha256: Sha256,
    pub origin: Text,
    pub cases: Vec<FixtureCase>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SamplePhase {
    Setup,
    Warmup,
    Measured,
    Teardown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SampleContext {
    pub process_id: u32,
    pub iteration: u32,
    pub phase: SamplePhase,
    pub residency_id: Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerAttempt {
    pub iteration: u32,
    pub process_id: Option<u32>,
    pub status: CaseStatus,
    pub exit_code: Option<i32>,
    pub error_code: Option<Text>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protocol {
    pub mode: Mode,
    pub warmup_count: u32,
    pub repetitions: u32,
    pub cache_settings: Text,
    pub page_cache_state: PageCacheState,
    pub concurrency: u32,
    pub metrics_revision: Text,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workers: Vec<WorkerAttempt>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RssSample {
    pub elapsed_ms: f64,
    pub value: Option<u64>,
    pub reason: Option<MissingReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryObservation {
    pub process_id: u32,
    pub sampling_interval_ms: u64,
    pub sample_limit: usize,
    pub samples: Vec<RssSample>,
    pub sampler_error: Option<MissingReason>,
}

impl MemoryObservation {
    pub(crate) fn readings(&self) -> [(&'static str, Option<u64>, Option<MissingReason>); 3] {
        let failure = self
            .sampler_error
            .or_else(|| self.samples.iter().find_map(|sample| sample.reason))
            .unwrap_or(MissingReason::Failed);
        let baseline = self.samples.first().and_then(|sample| sample.value);
        let post = if self.samples.len() >= 2 {
            self.samples.last().and_then(|sample| sample.value)
        } else {
            None
        };
        let peak = if self.sampler_error.is_none()
            && self.samples.len() >= 2
            && self.samples.iter().all(|sample| sample.value.is_some())
        {
            self.samples.iter().filter_map(|sample| sample.value).max()
        } else {
            None
        };
        [
            (
                "baseline_rss_bytes",
                baseline,
                baseline.is_none().then_some(
                    self.samples
                        .first()
                        .and_then(|sample| sample.reason)
                        .unwrap_or(failure),
                ),
            ),
            ("peak_rss_bytes", peak, peak.is_none().then_some(failure)),
            (
                "post_unload_rss_bytes",
                post,
                post.is_none().then_some(
                    self.samples
                        .last()
                        .and_then(|sample| sample.reason)
                        .unwrap_or(failure),
                ),
            ),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub attempt_id: Text,
    pub status: CaseStatus,
    pub warmup: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<SampleContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryObservation>,
    pub reason: Option<Text>,
    pub metrics: BTreeMap<String, Measurement>,
    pub quality: Text,
    pub terminal_count: Option<u32>,
    pub sdk_stopped: Option<bool>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseResult {
    pub id: CaseId,
    pub required: bool,
    pub status: CaseStatus,
    pub reason: Option<Text>,
    pub error_code: Option<Text>,
    pub evidence: Vec<Evidence>,
    pub attempts: Vec<Attempt>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Statistics {
    pub samples: usize,
    pub min: f64,
    pub median: f64,
    pub max: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    pub case_id: CaseId,
    pub total: usize,
    pub successful: usize,
    pub failed: usize,
    pub warmup: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub setup: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub teardown: usize,
    pub metrics: BTreeMap<String, Statistics>,
    pub exclusions: Vec<Text>,
    pub baseline_comparison: Option<Evidence>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub status: DecisionStatus,
    pub incomplete_cases: Vec<CaseId>,
    pub reason: Text,
    pub reviewer: Text,
    pub evidence: Vec<Evidence>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reproduction {
    pub command: Text,
    pub settings: Text,
    pub package_sha256: Option<Sha256>,
    pub measurement_tools: BTreeMap<String, Text>,
    pub logs: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordV2 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<crate::attribution::Attribution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention: Option<crate::retention::Retention>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sequential_admission: Vec<crate::admission::Admission>,
    pub schema_version: u32,
    pub run_id: Text,
    pub recorded_at: Text,
    pub execution_kind: ExecutionKind,
    pub source: Source,
    pub environment: Environment,
    pub adapter: Adapter,
    pub artifacts: Vec<Artifact>,
    pub profiles: Vec<Profile>,
    pub fixtures: Fixtures,
    pub capabilities: CapabilityReport,
    pub protocol: Protocol,
    pub cases: Vec<CaseResult>,
    pub summary: Vec<Summary>,
    pub decision: Decision,
    pub reproduction: Reproduction,
}

impl RecordV2 {
    /// Parsing includes semantic validation. Legacy CLI JSON is deliberately not upgraded.
    pub fn from_json(input: &str) -> Result<Self, String> {
        let record: Self = serde_json::from_str(input).map_err(|e| e.to_string())?;
        record.validate()?;
        Ok(record)
    }

    /// Validate before emitting JSON, including records constructed directly by a harness.
    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 2 {
            return Err("unsupported record schema_version".into());
        }
        if let Some(attribution) = &self.attribution {
            attribution.validate(self)?;
        }
        if let Some(retention) = &self.retention {
            retention.validate()?;
            if self.protocol.mode != Mode::Sequential
                || self.protocol.warmup_count != 1
                || self.protocol.repetitions != 10
                || self.protocol.metrics_revision.0 != "n0-soak-rss-v2-1"
            {
                return Err("invalid sequential retention protocol".into());
            }
            if retention.evaluation.verdict == crate::retention::Verdict::Failed
                && self
                    .cases
                    .iter()
                    .find(|c| c.id == CaseId::C09)
                    .is_none_or(|c| c.status != CaseStatus::Failed)
            {
                return Err("retention failure must fail C09".into());
            }
            if let Some(last) = retention.checkpoints.last()
                && last.rss().is_none()
                && self.sequential_admission.len() != last.after_stage + 1
            {
                return Err("replacement continued after unavailable retention checkpoint".into());
            }
            let completed = self
                .sequential_admission
                .iter()
                .take_while(|a| a.completed)
                .count();
            if retention.checkpoints.len() != completed / 3
                || retention.checkpoints.iter().any(|checkpoint| {
                    self.sequential_admission
                        .get(checkpoint.after_stage)
                        .is_none_or(|a| !a.completed || a.process_id != checkpoint.process_id)
                })
            {
                return Err(
                    "retention checkpoints must follow completed same-process rounds".into(),
                );
            }
        }
        if self.protocol.mode == Mode::Sequential
            && self.retention.is_none()
            && self.attribution.is_none()
        {
            return Err("sequential mode requires retention evidence".into());
        }
        for (index, admission) in self.sequential_admission.iter().enumerate() {
            admission.validate()?;
            let label = format!("C09-replacement-{index}-{:?}-replacement", admission.role);
            let window = self
                .cases
                .iter()
                .find(|case| case.id == CaseId::C09)
                .and_then(|case| {
                    case.attempts
                        .iter()
                        .find(|attempt| attempt.attempt_id.0 == label)
                });
            if self.retention.is_some() && window.is_some_and(|a| a.warmup != (index < 3)) {
                return Err("conditioning RSS windows must be marked warmup".into());
            }
            let peak = window.and_then(|a| a.memory.as_ref()).and_then(|m| {
                m.readings()
                    .into_iter()
                    .find(|(name, _, _)| *name == "peak_rss_bytes")
                    .and_then(|(_, value, _)| value)
            });
            if admission.observed_peak_bytes != peak
                || admission.admitted != window.is_some()
                || window.is_some_and(|attempt| {
                    attempt
                        .memory
                        .as_ref()
                        .is_none_or(|m| m.process_id != admission.process_id)
                })
                || (admission.completed
                    && window.is_some_and(|attempt| attempt.status == CaseStatus::Failed))
            {
                return Err(
                    "sequential admission must reference its own process RSS window".into(),
                );
            }

            if admission.process_id != self.sequential_admission[0].process_id
                || admission.role
                    != if index % 3 == 1 {
                        Role::Generation
                    } else {
                        Role::Embedding
                    }
                || (index > 0 && !self.sequential_admission[index - 1].completed)
                || index
                    >= if self.retention.is_some() {
                        crate::retention::TOTAL_ROUNDS * 3
                    } else {
                        3
                    }
            {
                return Err("invalid sequential replacement order or process".into());
            }
        }
        if let Some(last) = self.sequential_admission.last() {
            if self.protocol.metrics_revision.0
                != if self.retention.is_some() {
                    "n0-soak-rss-v2-1"
                } else {
                    "n0-sequential-rss-v2-1"
                }
            {
                return Err("sequential evidence requires its measurement revision".into());
            }
            let windows = self
                .cases
                .iter()
                .find(|c| c.id == CaseId::C09)
                .map_or(0, |c| c.attempts.len());
            if (self.retention.is_none() && last.completed && self.sequential_admission.len() != 3)
                || windows
                    != self
                        .sequential_admission
                        .iter()
                        .filter(|a| a.admitted)
                        .count()
            {
                return Err("sequential replacement evidence is incomplete".into());
            }
        }
        validate_timestamp(&self.recorded_at.0)?;
        self.capabilities.validate()?;
        if !matches!(
            (
                self.environment.ram_bytes,
                self.environment.ram_bytes_reason
            ),
            (Some(1..), None) | (None, Some(_))
        ) || self.adapter.threads == 0
            || self.adapter.headers_sha256.is_empty()
            || !self.capabilities.backends.contains(&self.adapter.backend.0)
            || (self.source.dirty
                && (self.source.patch_sha256.is_none() || self.source.source_sha256.is_empty()))
        {
            return Err("invalid source, environment or adapter metadata".into());
        }
        for role in [Role::Embedding, Role::Generation] {
            if self.artifacts.iter().filter(|a| a.role == role).count() != 1
                || self.profiles.iter().filter(|p| p.role == role).count() != 1
            {
                return Err("one artifact and profile per role required".into());
            }
        }
        for artifact in &self.artifacts {
            if artifact.bytes == 0 {
                return Err("artifact bytes must be positive".into());
            }
        }
        for profile in &self.profiles {
            let required_settings: &[&str] = match profile.role {
                Role::Embedding => &["preprocessing", "prefix"],
                Role::Generation => &["template", "sampler"],
            };
            if required_settings
                .iter()
                .any(|key| !profile.settings.contains_key(*key))
            {
                return Err(
                    "profile is missing preprocessing/prefix or template/sampler settings".into(),
                );
            }
            if profile.context_limit == 0
                || profile.output_limit == 0
                || profile.settings.is_empty()
                || (profile.role == Role::Embedding
                    && (profile.embedding_space_id.is_none()
                        || !profile
                            .dimension
                            .is_some_and(|d| self.capabilities.dimensions.contains(&d))))
            {
                return Err("invalid profile settings, limits or embedding space".into());
            }
        }
        if self.protocol.concurrency != 1
            || (self.protocol.repetitions == 0
                && !self
                    .attribution
                    .as_ref()
                    .is_some_and(|a| a.control == crate::attribution::Control::FreshEge))
        {
            return Err("N0 requires concurrency 1 and positive repetitions".into());
        }
        let fixture_ids: BTreeSet<_> = self.fixtures.cases.iter().map(|c| c.id).collect();
        if fixture_ids.len() != self.fixtures.cases.len() {
            return Err("duplicate fixture case".into());
        }
        for fixture in &self.fixtures.cases {
            validate_fixture(fixture)?;
        }
        let case_ids: BTreeSet<_> = self.cases.iter().map(|c| c.id).collect();
        if case_ids.len() != self.cases.len() {
            return Err("duplicate result case".into());
        }
        let mut attempt_ids = BTreeSet::new();
        for case in &self.cases {
            let fixture = self
                .fixtures
                .cases
                .iter()
                .find(|f| f.id == case.id)
                .ok_or("result case has no fixture")?;
            validate_case(case, fixture, &mut attempt_ids)?;
        }
        self.validate_samples()?;
        self.validate_observations()?;
        self.validate_summaries()?;
        let incomplete: BTreeSet<_> = CaseId::ALL
            .into_iter()
            .filter(|id| {
                !self
                    .cases
                    .iter()
                    .any(|c| c.id == *id && c.required && c.status == CaseStatus::Passed)
            })
            .collect();
        let declared_incomplete: BTreeSet<_> =
            self.decision.incomplete_cases.iter().copied().collect();
        if incomplete != declared_incomplete
            || declared_incomplete.len() != self.decision.incomplete_cases.len()
        {
            return Err("decision incomplete_cases must match required C01-C10 results".into());
        }
        if self.decision.status == DecisionStatus::Accepted {
            self.validate_acceptance(&incomplete)?;
        }
        if self.decision.status == DecisionStatus::DeviceTested
            && (self.execution_kind != ExecutionKind::Device
                || !self.cases.iter().any(|case| !case.attempts.is_empty())
                || self.decision.evidence.is_empty())
        {
            return Err("device-tested requires a device execution with attempt evidence".into());
        }
        for evidence in self
            .cases
            .iter()
            .flat_map(|c| &c.evidence)
            .chain(&self.decision.evidence)
            .chain(&self.reproduction.logs)
            .chain(
                self.summary
                    .iter()
                    .filter_map(|s| s.baseline_comparison.as_ref()),
            )
        {
            validate_evidence(evidence)?;
        }
        Ok(())
    }

    /// Check an update to the same run without discarding previous attempts.
    pub fn validate_successor(&self, previous: &Self) -> Result<(), String> {
        previous.validate()?;
        self.validate()?;
        let mut protocol = previous.protocol.clone();
        protocol.workers = self.protocol.workers.clone();
        if !self
            .protocol
            .workers
            .starts_with(&previous.protocol.workers)
        {
            return Err("previous worker attempts cannot be edited or removed".into());
        }
        let mut capabilities = previous.capabilities.clone();
        capabilities.observed = self.capabilities.observed.clone();
        if self.run_id != previous.run_id
            || self.source != previous.source
            || self.environment != previous.environment
            || self.adapter != previous.adapter
            || self.artifacts != previous.artifacts
            || self.profiles != previous.profiles
            || self.fixtures != previous.fixtures
            || self.protocol != protocol
            || self.execution_kind != previous.execution_kind
            || self.capabilities != capabilities
        {
            return Err("run identity and experiment configuration cannot change".into());
        }
        use DecisionStatus::*;
        let transition = (previous.decision.status, self.decision.status);
        if !matches!(
            transition,
            (Unverified, Building | Blocked)
                | (Building, DeviceTested | Blocked)
                | (DeviceTested, Accepted | Blocked)
        ) && previous.decision.status != self.decision.status
        {
            return Err("invalid decision transition".into());
        }
        if matches!(previous.decision.status, Accepted | Blocked) && self != previous {
            return Err("finalized runs are immutable; create a new run".into());
        }
        for old_case in &previous.cases {
            let new_case = self
                .cases
                .iter()
                .find(|case| case.id == old_case.id)
                .ok_or("previous case cannot be removed")?;
            if !new_case.attempts.starts_with(&old_case.attempts) {
                return Err("previous attempts cannot be edited or removed".into());
            }
        }
        Ok(())
    }

    fn validate_samples(&self) -> Result<(), String> {
        let protocol = &self.protocol;
        let mut worker_pids = BTreeSet::new();
        for (index, worker) in protocol.workers.iter().enumerate() {
            if protocol.mode != Mode::ColdProcess
                || worker.iteration as usize != index
                || worker.iteration >= protocol.repetitions
                || !matches!(worker.status, CaseStatus::Passed | CaseStatus::Failed)
                || (worker.status == CaseStatus::Passed
                    && (worker.exit_code != Some(0)
                        || worker.process_id.is_none()
                        || worker.error_code.is_some()))
                || (worker.status == CaseStatus::Failed && worker.error_code.is_none())
            {
                return Err("invalid cold worker observation".into());
            }
            if let Some(pid) = worker.process_id
                && (pid == 0 || !worker_pids.insert(pid))
            {
                return Err("cold workers must have distinct process IDs".into());
            }
        }
        let total = protocol
            .warmup_count
            .checked_add(protocol.repetitions)
            .ok_or("protocol iteration count overflow")?;
        let mut warm_residency = None;
        for case in &self.cases {
            let mut samples = BTreeSet::new();
            for attempt in &case.attempts {
                let Some(sample) = &attempt.sample else {
                    continue;
                };
                if sample.process_id == 0
                    || attempt.warmup != (sample.phase == SamplePhase::Warmup)
                    || !samples.insert((sample.process_id, sample.iteration, sample.phase))
                {
                    return Err("invalid or duplicate benchmark sample context".into());
                }
                match protocol.mode {
                    Mode::Sequential => return Err("sequential mode uses stage IDs and retention checkpoints, not benchmark samples".into()),
                    Mode::ColdProcess => {
                        if sample.phase != SamplePhase::Measured
                            || sample.iteration >= protocol.repetitions
                        {
                            return Err("invalid cold process sample phase or iteration".into());
                        }
                        if !protocol.workers.is_empty()
                            && !protocol.workers.iter().any(|worker| {
                                worker.iteration == sample.iteration
                                    && worker.process_id == Some(sample.process_id)
                            })
                        {
                            return Err("sample does not match its cold worker".into());
                        }
                    }
                    Mode::WarmModel => {
                        let valid = match sample.phase {
                            SamplePhase::Setup => sample.iteration == 0,
                            SamplePhase::Warmup => sample.iteration < protocol.warmup_count,
                            SamplePhase::Measured => {
                                sample.iteration >= protocol.warmup_count
                                    && sample.iteration < total
                            }
                            SamplePhase::Teardown => sample.iteration == total,
                        };
                        if !valid {
                            return Err("invalid warm model sample phase or iteration".into());
                        }
                        let identity = (sample.process_id, &sample.residency_id);
                        if warm_residency
                            .replace(identity)
                            .is_some_and(|old| old != identity)
                        {
                            return Err(
                                "warm model samples must share a process and residency".into()
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_observations(&self) -> Result<(), String> {
        for (operation, evidence) in &self.capabilities.observed {
            let expected_case = match operation {
                Operation::Load | Operation::Unload => "C02",
                Operation::EmbedText | Operation::EmbedImage => "C03",
                Operation::Generate | Operation::StreamTokens => "C06",
                Operation::Cancel | Operation::Deadline => "C07",
                Operation::EmbedAudio | Operation::EmbedVideo => "C05",
            };
            if evidence.status != Support::Unverified
                && !evidence.case_ids.iter().any(|id| id == expected_case)
            {
                return Err(format!(
                    "{operation:?} requires evidence from {expected_case}"
                ));
            }
            for id in &evidence.case_ids {
                let case = self
                    .cases
                    .iter()
                    .find(|c| format!("{:?}", c.id) == *id)
                    .ok_or("capability references a missing case")?;
                if evidence.status != Support::Unverified && case.status != CaseStatus::Passed {
                    return Err("observed capability requires a passed evidence case".into());
                }
            }
        }
        Ok(())
    }

    fn validate_summaries(&self) -> Result<(), String> {
        if self.summary.len() != self.cases.len() {
            return Err("one summary per result case required".into());
        }
        let mut seen = BTreeSet::new();
        for summary in &self.summary {
            if !seen.insert(summary.case_id) {
                return Err("duplicate summary case".into());
            }
            let case = self
                .cases
                .iter()
                .find(|c| c.id == summary.case_id)
                .ok_or("unknown summary case")?;
            let expected = case.summarize();
            if summary.total != expected.total
                || summary.successful != expected.successful
                || summary.failed != expected.failed
                || summary.warmup != expected.warmup
                || summary.setup != expected.setup
                || summary.teardown != expected.teardown
                || summary.metrics != expected.metrics
                || summary.exclusions != expected.exclusions
            {
                return Err("summary differs from raw attempts".into());
            }
        }
        Ok(())
    }

    fn validate_acceptance(&self, incomplete: &BTreeSet<CaseId>) -> Result<(), String> {
        if !incomplete.is_empty()
            || self.environment.ram_bytes.is_none()
            || self.execution_kind != ExecutionKind::Device
            || self.environment.build_profile.0 != "release"
            || self.reproduction.package_sha256.is_none()
            || self.decision.evidence.is_empty()
        {
            return Err("accepted requires complete release device and package evidence".into());
        }
        let (repetitions, warmups) = match self.protocol.mode {
            Mode::Sequential => {
                return Err("retention-only validation cannot accept full N0".into());
            }
            Mode::ColdProcess => (3, 0),
            Mode::WarmModel => (5, 1),
        };
        if self.protocol.repetitions < repetitions || self.protocol.warmup_count != warmups {
            return Err("accepted requires the minimum cold/warm repetition protocol".into());
        }
        for operation in Operation::ALL.into_iter().filter(|op| op.required_in_n0()) {
            if self.capabilities.declared[&operation].status != Support::Supported
                || self.capabilities.observed[&operation].status != Support::Supported
            {
                return Err(
                    "accepted requires supported declared and observed N0 capabilities".into(),
                );
            }
        }
        for case in &self.cases {
            let successful = case
                .attempts
                .iter()
                .filter(|a| !a.warmup && a.status == CaseStatus::Passed)
                .count();
            let warmup = case.attempts.iter().filter(|a| a.warmup).count();
            if successful < self.protocol.repetitions as usize || warmup != warmups as usize {
                return Err("accepted requires all repeated attempts and warmups".into());
            }
            let fixture = self
                .fixtures
                .cases
                .iter()
                .find(|f| f.id == case.id)
                .unwrap();
            for name in required_metrics(case.id) {
                if !fixture.required_metrics.iter().any(|m| m.0 == *name) {
                    return Err(format!("{:?}: missing mandatory metric {name}", case.id));
                }
            }
            for name in required_metrics(case.id) {
                if !fixture
                    .budgets
                    .iter()
                    .any(|budget| budget.metric.0 == *name)
                {
                    return Err(format!(
                        "{:?}: missing predeclared budget for {name}",
                        case.id
                    ));
                }
            }
        }
        Ok(())
    }
}

impl CaseResult {
    /// Derive summaries from all attempts; warmups and failures remain visible.
    pub fn summarize(&self) -> Summary {
        let mut values: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut exclusions = Vec::new();
        let mut successful = 0;
        let mut failed = 0;
        let mut warmup = 0;
        let mut setup = 0;
        let mut teardown = 0;
        for attempt in &self.attempts {
            if attempt.status != CaseStatus::Passed {
                failed += 1;
            }
            let phase = attempt.sample.as_ref().map(|sample| sample.phase);
            if matches!(phase, Some(SamplePhase::Setup | SamplePhase::Teardown)) {
                if phase == Some(SamplePhase::Setup) {
                    setup += 1;
                } else {
                    teardown += 1;
                }
                exclusions.push(Text(format!(
                    "{}: {:?}",
                    attempt.attempt_id.0,
                    phase.unwrap()
                )));
                continue;
            }
            if attempt.warmup {
                warmup += 1;
                exclusions.push(Text(format!("{}: warmup", attempt.attempt_id.0)));
                continue;
            }
            if attempt.status != CaseStatus::Passed {
                exclusions.push(Text(format!(
                    "{}: {:?}",
                    attempt.attempt_id.0, attempt.status
                )));
                continue;
            }
            successful += 1;
            for (name, metric) in &attempt.metrics {
                if let Some(value) = metric.value {
                    values.entry(name.clone()).or_default().push(value);
                }
            }
        }
        let metrics = values
            .into_iter()
            .map(|(name, mut samples)| {
                samples.sort_by(f64::total_cmp);
                let middle = samples.len() / 2;
                let median = if samples.len() % 2 == 0 {
                    samples[middle - 1] / 2.0 + samples[middle] / 2.0
                } else {
                    samples[middle]
                };
                (
                    name,
                    Statistics {
                        samples: samples.len(),
                        min: samples[0],
                        median,
                        max: samples[samples.len() - 1],
                    },
                )
            })
            .collect();
        Summary {
            case_id: self.id,
            total: self.attempts.len(),
            successful,
            failed,
            warmup,
            setup,
            teardown,
            metrics,
            exclusions,
            baseline_comparison: None,
        }
    }
}

fn validate_fixture(fixture: &FixtureCase) -> Result<(), String> {
    let metrics: BTreeSet<_> = fixture.required_metrics.iter().map(|m| &m.0).collect();
    if fixture.timeout_ms == 0
        || metrics.len() != fixture.required_metrics.len()
        || fixture
            .tolerance
            .values()
            .any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err("invalid fixture timeout, tolerance or required metrics".into());
    }
    let mut budget_names = BTreeSet::new();
    for budget in &fixture.budgets {
        if !budget_names.insert(&budget.metric.0)
            || (budget.min.is_none() && budget.max.is_none())
            || budget
                .min
                .into_iter()
                .chain(budget.max)
                .any(|v| !v.is_finite() || v < 0.0)
            || matches!((budget.min, budget.max), (Some(min), Some(max)) if min > max)
            || !metrics.contains(&budget.metric.0)
        {
            return Err("invalid or non-required fixture budget".into());
        }
    }
    Ok(())
}

fn validate_case(
    case: &CaseResult,
    fixture: &FixtureCase,
    ids: &mut BTreeSet<String>,
) -> Result<(), String> {
    if !case.required || case.status == CaseStatus::NotApplicable {
        return Err("C01-C10 are mandatory and cannot be not_applicable".into());
    }
    if case.status != CaseStatus::Passed && case.reason.is_none() {
        return Err("non-passed case requires a reason".into());
    }
    if case.status == CaseStatus::NotRun && !case.attempts.is_empty() {
        return Err("not_run case cannot have attempts".into());
    }
    if case.status == CaseStatus::Passed
        && (case.evidence.is_empty()
            || !case
                .attempts
                .iter()
                .any(|a| a.status == CaseStatus::Passed && !a.warmup))
    {
        return Err("passed case requires evidence and a successful measured attempt".into());
    }
    let mut definitions = BTreeMap::new();
    for attempt in &case.attempts {
        if !ids.insert(attempt.attempt_id.0.clone()) {
            return Err("duplicate attempt_id".into());
        }
        if !matches!(
            attempt.status,
            CaseStatus::Passed | CaseStatus::Failed | CaseStatus::Blocked
        ) || (attempt.status != CaseStatus::Passed && attempt.reason.is_none())
        {
            return Err("attempt must be passed, failed or blocked with failure reason".into());
        }
        for (name, metric) in &attempt.metrics {
            if name.trim().is_empty() {
                return Err("empty metric name".into());
            }
            metric.validate()?;
            let expected_unit = match name.as_str() {
                "verify_ms"
                | "load_ms"
                | "reverify_ms"
                | "load_prepare_ms"
                | "unload_ms"
                | "embed_ms"
                | "load_and_reverify_ms"
                | "generation_ttft_ms"
                | "generation_total_ms"
                | "cancel_ack_ms" => Some(Unit::Ms),
                "baseline_rss_bytes" | "peak_rss_bytes" | "post_unload_rss_bytes" => {
                    Some(Unit::Bytes)
                }
                "decode_tokens_per_second" => Some(Unit::TokensPerSecond),
                "retrieval_score" => Some(Unit::Ratio),
                _ => None,
            };
            if expected_unit.is_some_and(|unit| metric.unit != unit) {
                return Err(format!("incorrect metric unit for {name}"));
            }
            let definition = (metric.unit, &metric.scope, &metric.tool);
            if definitions
                .insert(name, definition)
                .is_some_and(|old| old != definition)
            {
                return Err("metric unit/scope/tool changed within a case".into());
            }
        }
        if let Some(memory) = &attempt.memory {
            if case.id != CaseId::C09 {
                return Err("RSS windows belong to resource case C09".into());
            }
            validate_memory(attempt, memory)?;
        }
        if attempt.status != CaseStatus::Passed {
            continue;
        }
        for name in &fixture.required_metrics {
            if attempt
                .metrics
                .get(&name.0)
                .is_none_or(|m| m.value.is_none())
            {
                return Err(format!("{:?}: missing required metric {}", case.id, name.0));
            }
        }
        for budget in &fixture.budgets {
            let metric = attempt
                .metrics
                .get(&budget.metric.0)
                .ok_or("missing budget metric")?;
            let value = metric.value.ok_or("unobserved budget metric")?;
            if metric.unit != budget.unit
                || budget.min.is_some_and(|min| value < min)
                || budget.max.is_some_and(|max| value > max)
            {
                return Err("passed attempt violates a fixture budget".into());
            }
        }
        if case.status == CaseStatus::Passed
            && matches!(case.id, CaseId::C06 | CaseId::C07)
            && (attempt.terminal_count != Some(1) || attempt.sdk_stopped != Some(true))
        {
            return Err(
                "generation/cancellation requires one terminal and confirmed SDK stop".into(),
            );
        }
    }
    Ok(())
}

fn validate_memory(attempt: &Attempt, memory: &MemoryObservation) -> Result<(), String> {
    if memory.process_id == 0
        || memory.sampling_interval_ms == 0
        || memory.sample_limit < 2
        || memory.samples.len() > memory.sample_limit.saturating_add(1)
        || attempt
            .sample
            .as_ref()
            .is_some_and(|sample| sample.process_id != memory.process_id)
    {
        return Err("invalid RSS observation metadata".into());
    }
    let mut previous = 0.0;
    for sample in &memory.samples {
        if !sample.elapsed_ms.is_finite()
            || sample.elapsed_ms < previous
            || !matches!(
                (sample.value, sample.reason),
                (Some(1..), None) | (None, Some(_))
            )
        {
            return Err("invalid RSS sample value, reason or monotonic timestamp".into());
        }
        previous = sample.elapsed_ms;
    }
    for (name, expected, unit) in [
        (
            "rss_sample_count",
            Some(memory.samples.len() as f64),
            Unit::Count,
        ),
        (
            "rss_sampling_interval_ms",
            Some(memory.sampling_interval_ms as f64),
            Unit::Ms,
        ),
        (
            "rss_max_sample_gap_ms",
            memory
                .samples
                .windows(2)
                .map(|pair| pair[1].elapsed_ms - pair[0].elapsed_ms)
                .reduce(f64::max),
            Unit::Ms,
        ),
    ] {
        let metric = attempt
            .metrics
            .get(name)
            .ok_or("missing RSS sampling metadata metric")?;
        if metric.unit != unit
            || metric.value != expected
            || metric.reason != expected.is_none().then_some(MissingReason::Failed)
        {
            return Err("RSS sampling metadata differs from raw window".into());
        }
    }
    let readings = memory.readings();
    for (name, value, reason) in readings {
        let metric = attempt.metrics.get(name).ok_or("missing RSS metric")?;
        if metric.unit != Unit::Bytes
            || metric.value != value.map(|bytes| bytes as f64)
            || metric.reason != reason
        {
            return Err("RSS metric differs from sampled window".into());
        }
        if value.is_none() && attempt.status == CaseStatus::Passed {
            return Err("incomplete RSS observation cannot be a passed attempt".into());
        }
    }
    Ok(())
}

fn required_metrics(id: CaseId) -> &'static [&'static str] {
    match id {
        CaseId::C01 => &["verify_ms"],
        CaseId::C02 => &["load_ms", "unload_ms"],
        CaseId::C03 => &["embed_ms"],
        CaseId::C04 => &["retrieval_score"],
        CaseId::C05 => &[],
        CaseId::C06 => &["generation_ttft_ms", "generation_total_ms"],
        CaseId::C07 => &["cancel_ack_ms"],
        CaseId::C08 => &["load_ms", "unload_ms"],
        CaseId::C09 => &[
            "baseline_rss_bytes",
            "peak_rss_bytes",
            "post_unload_rss_bytes",
        ],
        CaseId::C10 => &[],
    }
}

fn validate_evidence(evidence: &Evidence) -> Result<(), String> {
    let path = &evidence.path.0;
    // Use a portable path syntax even when validating Windows evidence on a Unix host.
    if path.starts_with('/')
        || path.contains(['\\', ':'])
        || path
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
    {
        return Err("evidence path must be a portable relative path without traversal".into());
    }
    Ok(())
}

fn validate_timestamp(value: &str) -> Result<(), String> {
    // v2 uses the canonical UTC RFC3339 subset YYYY-MM-DDTHH:MM:SSZ.
    let invalid = "recorded_at must be a valid UTC YYYY-MM-DDTHH:MM:SSZ timestamp";
    if value.len() != 20 || !value.is_ascii() {
        return Err(invalid.into());
    }
    for (offset, delimiter) in [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'Z'),
    ] {
        if value.as_bytes()[offset] != delimiter {
            return Err(invalid.into());
        }
    }
    let parts = [
        &value[0..4],
        &value[5..7],
        &value[8..10],
        &value[11..13],
        &value[14..16],
        &value[17..19],
    ];
    if parts.iter().any(|s| !s.bytes().all(|b| b.is_ascii_digit())) {
        return Err(invalid.into());
    }
    let nums: Vec<u32> = parts.iter().map(|s| s.parse().unwrap()).collect();
    let [year, month, day, hour, minute, second] = nums.as_slice() else {
        unreachable!()
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    if *year == 0 || *day == 0 || *day > days || *hour > 23 || *minute > 59 || *second > 59 {
        return Err(invalid.into());
    }
    Ok(())
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}
