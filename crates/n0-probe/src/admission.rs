//! Experimental process RSS envelope; not an OS available-memory guarantee.
use crate::report::{MissingReason, Role};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Admission {
    pub policy_revision: String,
    pub role: Role,
    pub process_id: u32,
    pub process_limit_bytes: u64,
    pub working_set_bytes: u64,
    pub safety_reserve_bytes: u64,
    pub pending_reservations_bytes: u64,
    pub current_rss_bytes: Option<u64>,
    pub rss_error: Option<MissingReason>,
    pub projected_bytes: Option<u64>,
    pub admitted: bool,
    pub completed: bool,
    pub observed_peak_bytes: Option<u64>,
}
impl Admission {
    pub fn evaluate(role: Role, limit: u64, rss: Result<u64, MissingReason>) -> Self {
        let (current_rss_bytes, rss_error) = match rss {
            Ok(value) if value > 0 => (Some(value), None),
            Ok(_) => (None, Some(MissingReason::Failed)),
            Err(reason) => (None, Some(reason)),
        };
        let mut result = Self {
            policy_revision: "n0-sequential-admission-v1".into(),
            role,
            process_id: std::process::id(),
            process_limit_bytes: limit,
            working_set_bytes: match role {
                Role::Embedding => 1024 * 1024 * 1024,
                Role::Generation => 2 * 1024 * 1024 * 1024,
            },
            safety_reserve_bytes: 512 * 1024 * 1024,
            pending_reservations_bytes: 0,
            current_rss_bytes,
            rss_error,
            projected_bytes: None,
            admitted: false,
            completed: false,
            observed_peak_bytes: None,
        };
        result.projected_bytes = result.projected();
        result.admitted = limit > 0 && result.projected_bytes.is_some_and(|n| n <= limit);
        result
    }
    fn projected(&self) -> Option<u64> {
        self.current_rss_bytes?
            .checked_add(self.working_set_bytes)?
            .checked_add(self.safety_reserve_bytes)?
            .checked_add(self.pending_reservations_bytes)
    }
    pub fn validate(&self) -> Result<(), String> {
        let expected = Self::evaluate(
            self.role,
            self.process_limit_bytes,
            self.current_rss_bytes
                .ok_or(self.rss_error.unwrap_or(MissingReason::Failed)),
        );
        if self.policy_revision != expected.policy_revision
            || self.process_id == 0
            || self.working_set_bytes != expected.working_set_bytes
            || self.safety_reserve_bytes != expected.safety_reserve_bytes
            || self.pending_reservations_bytes != 0
            || self.current_rss_bytes != expected.current_rss_bytes
            || self.rss_error != expected.rss_error
            || self.projected_bytes != expected.projected_bytes
            || self.admitted != expected.admitted
            || (self.completed
                && (!self.admitted
                    || self
                        .observed_peak_bytes
                        .is_none_or(|peak| peak > self.process_limit_bytes)))
        {
            return Err("invalid sequential admission evidence".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundary_missing_overflow_and_tampering() {
        let a = Admission::evaluate(Role::Generation, u64::MAX, Ok(16));
        let required = a.projected_bytes.unwrap();
        assert!(Admission::evaluate(Role::Generation, required, Ok(16)).admitted);
        assert!(!Admission::evaluate(Role::Generation, required - 1, Ok(16)).admitted);
        for rss in [
            Ok(0),
            Ok(u64::MAX),
            Err(MissingReason::Unsupported),
            Err(MissingReason::PermissionDenied),
        ] {
            let a = Admission::evaluate(Role::Embedding, u64::MAX, rss);
            assert!(!a.admitted);
            a.validate().unwrap();
        }
        let mut bad = a;
        bad.admitted = false;
        assert!(bad.validate().is_err());
    }
}
