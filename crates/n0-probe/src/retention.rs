//! Bounded same-process retention policy. All limits are fixed before native execution.
use crate::report::{MissingReason, RssSample};
use serde::{Deserialize, Serialize};

pub const MEASURED_ROUNDS: usize = 10;
pub const TOTAL_ROUNDS: usize = 1 + MEASURED_ROUNDS;
const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Passed,
    Failed,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub round: usize,
    pub conditioning: bool,
    pub process_id: u32,
    pub after_stage: usize,
    pub started_ms: f64,
    pub completed_ms: f64,
    pub retained_sample_capacity_bytes: u64,
    pub samples: Vec<RssSample>,
}
impl Checkpoint {
    /// Maximum of three settled readings, not the minimum of a noisy window.
    pub fn rss(&self) -> Option<u64> {
        if self.samples.len() != 3
            || self
                .samples
                .iter()
                .any(|s| s.reason.is_some() || s.value.is_none())
        {
            return None;
        }
        self.samples.iter().filter_map(|s| s.value).max()
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluation {
    pub verdict: Verdict,
    pub max_growth_bytes: Option<f64>,
    pub final_growth_bytes: Option<f64>,
    pub slope_bytes_per_round: Option<f64>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retention {
    pub policy_revision: String,
    pub conditioning_rounds: usize,
    pub measured_rounds: usize,
    pub settle_ms: u64,
    pub sample_interval_ms: u64,
    pub max_growth_limit_bytes: u64,
    pub final_growth_limit_bytes: u64,
    pub slope_limit_bytes_per_round: u64,
    pub checkpoints: Vec<Checkpoint>,
    pub evaluation: Evaluation,
}
impl Default for Retention {
    fn default() -> Self {
        Self {
            policy_revision: "n0-retention-v1".into(),
            conditioning_rounds: 1,
            measured_rounds: MEASURED_ROUNDS,
            settle_ms: 250,
            sample_interval_ms: 100,
            max_growth_limit_bytes: 128 * MIB,
            final_growth_limit_bytes: 64 * MIB,
            slope_limit_bytes_per_round: 4 * MIB,
            checkpoints: Vec::new(),
            evaluation: Evaluation {
                verdict: Verdict::Blocked,
                max_growth_bytes: None,
                final_growth_bytes: None,
                slope_bytes_per_round: None,
            },
        }
    }
}
impl Retention {
    pub fn evaluate(&self) -> Evaluation {
        let mut out = Evaluation {
            verdict: Verdict::Blocked,
            max_growth_bytes: None,
            final_growth_bytes: None,
            slope_bytes_per_round: None,
        };
        let Some(baseline) = self.checkpoints.first().and_then(Checkpoint::rss) else {
            return out;
        };
        if self.checkpoints.len() < 2 {
            return out;
        }
        let values: Option<Vec<_>> = self.checkpoints[1..].iter().map(Checkpoint::rss).collect();
        let Some(values) = values else {
            return out;
        };
        let max_growth = (values.iter().max().copied().unwrap() as f64 - baseline as f64).max(0.0);
        out.max_growth_bytes = Some(max_growth);
        if max_growth > self.max_growth_limit_bytes as f64 {
            out.verdict = Verdict::Failed;
        }
        if values.len() != MEASURED_ROUNDS {
            return out;
        }
        let final_growth = *values.last().unwrap() as f64 - values[0] as f64;
        let mean = values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64;
        let center = (values.len() - 1) as f64 / 2.0;
        let slope = values
            .iter()
            .enumerate()
            .map(|(i, v)| (i as f64 - center) * (*v as f64 - mean))
            .sum::<f64>()
            / (0..values.len())
                .map(|i| (i as f64 - center).powi(2))
                .sum::<f64>();
        out.final_growth_bytes = Some(final_growth);
        out.slope_bytes_per_round = Some(slope);
        out.verdict = if max_growth <= self.max_growth_limit_bytes as f64
            && final_growth <= self.final_growth_limit_bytes as f64
            && slope <= self.slope_limit_bytes_per_round as f64
        {
            Verdict::Passed
        } else {
            Verdict::Failed
        };
        out
    }
    pub fn validate(&self) -> Result<(), String> {
        let fixed = Self::default();
        if self.policy_revision != fixed.policy_revision
            || self.conditioning_rounds != fixed.conditioning_rounds
            || self.measured_rounds != fixed.measured_rounds
            || self.settle_ms != fixed.settle_ms
            || self.sample_interval_ms != fixed.sample_interval_ms
            || self.max_growth_limit_bytes != fixed.max_growth_limit_bytes
            || self.final_growth_limit_bytes != fixed.final_growth_limit_bytes
            || self.slope_limit_bytes_per_round != fixed.slope_limit_bytes_per_round
            || self.checkpoints.len() > TOTAL_ROUNDS
        {
            return Err("retention policy changed or excessive checkpoints".into());
        }
        let mut previous_end = 0.0;
        for (index, c) in self.checkpoints.iter().enumerate() {
            if c.round != index
                || c.conditioning != (index == 0)
                || c.after_stage != index * 3 + 2
                || c.process_id == 0
                || !c.started_ms.is_finite()
                || !c.completed_ms.is_finite()
                || c.started_ms < previous_end
                || c.samples.len() != 3
            {
                return Err("invalid retention checkpoint identity/timing".into());
            }
            for (i, s) in c.samples.iter().enumerate() {
                if !s.elapsed_ms.is_finite()
                    || s.elapsed_ms < 250.0
                    || (i > 0 && s.elapsed_ms - c.samples[i - 1].elapsed_ms < 100.0)
                    || !matches!(
                        (s.value, s.reason),
                        (Some(1..), None)
                            | (
                                None,
                                Some(
                                    MissingReason::Unsupported
                                        | MissingReason::PermissionDenied
                                        | MissingReason::Failed
                                )
                            )
                    )
                {
                    return Err("invalid settled RSS sample".into());
                }
            }
            if c.completed_ms - c.started_ms + 0.001 < c.samples.last().unwrap().elapsed_ms {
                return Err("checkpoint ends before sampling completed".into());
            }
            previous_end = c.completed_ms;
        }
        for end in 1..self.checkpoints.len() {
            let mut prefix = self.clone();
            prefix.checkpoints.truncate(end);
            if prefix.checkpoints.last().unwrap().rss().is_none() {
                return Err("retention continued after an unavailable checkpoint".into());
            }
        }
        if self.evaluation != self.evaluate() {
            return Err("retention evaluation differs from raw samples".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn curve(values: &[u64]) -> Retention {
        let mut r = Retention::default();
        for (round, &value) in values.iter().enumerate() {
            r.checkpoints.push(Checkpoint {
                round,
                conditioning: round == 0,
                process_id: 1,
                after_stage: round * 3 + 2,
                started_ms: round as f64 * 1000.0,
                completed_ms: round as f64 * 1000.0 + 451.0,
                retained_sample_capacity_bytes: 0,
                samples: (0..3)
                    .map(|i| RssSample {
                        elapsed_ms: 250.0 + i as f64 * 100.0,
                        value: Some(value),
                        reason: None,
                    })
                    .collect(),
            });
        }
        r.evaluation = r.evaluate();
        r
    }
    #[test]
    fn stable_slope_growth_and_incomplete_are_distinct() {
        let stable = curve(&[100 * MIB; 11]);
        stable.validate().unwrap();
        assert_eq!(stable.evaluation.verdict, Verdict::Passed);
        let slope = curve(&(0..11).map(|i| (100 + i * 5) * MIB).collect::<Vec<_>>());
        assert_eq!(slope.evaluation.verdict, Verdict::Failed);
        let mut peak = vec![100 * MIB; 11];
        peak[5] += 129 * MIB;
        assert_eq!(curve(&peak).evaluation.verdict, Verdict::Failed);
        let mut end = vec![100 * MIB; 11];
        end[10] += 65 * MIB;
        assert_eq!(curve(&end).evaluation.verdict, Verdict::Failed);
        assert_eq!(curve(&[100 * MIB; 5]).evaluation.verdict, Verdict::Blocked);
        let mut missing = stable.clone();
        missing.checkpoints[10].samples[1].value = None;
        missing.checkpoints[10].samples[1].reason = Some(MissingReason::PermissionDenied);
        missing.evaluation = missing.evaluate();
        missing.validate().unwrap();
        assert_eq!(missing.evaluation.verdict, Verdict::Blocked);
        let mut bad = stable.clone();
        bad.max_growth_limit_bytes += 1;
        assert!(bad.validate().is_err());
        let mut bad = stable;
        bad.evaluation.slope_bytes_per_round = Some(1.0);
        assert!(bad.validate().is_err());
    }
    #[test]
    fn exact_limits_and_decreasing_curves_pass() {
        let mut values = vec![100 * MIB; 11];
        values[5] += 128 * MIB;
        values[10] += 64 * MIB;
        let r = curve(&values);
        assert_eq!(r.evaluation.verdict, Verdict::Passed);
        let r = curve(&(0..11).map(|i| (200 - i * 4) * MIB).collect::<Vec<_>>());
        assert_eq!(r.evaluation.verdict, Verdict::Passed);
        let r = curve(&(0..11).map(|i| (100 + i * 4) * MIB).collect::<Vec<_>>());
        assert_eq!(r.evaluation.slope_bytes_per_round, Some(4.0 * MIB as f64));
        assert_eq!(r.evaluation.verdict, Verdict::Passed);
    }
}
