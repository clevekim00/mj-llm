//! Timing data does not grant permission to bypass artifact re-verification.
#[cfg(any(feature = "native-macos", test))]
use crate::RuntimeError;
use std::time::Duration;
#[cfg(any(feature = "native-macos", test))]
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadPhase {
    Reverify,
    Prepare,
    NativeLoad,
}

#[derive(Debug, Default, Clone)]
pub struct LoadTimings {
    pub reverify: Option<Duration>,
    pub prepare: Option<Duration>,
    pub native_load: Option<Duration>,
    pub failed_phase: Option<LoadPhase>,
}

impl LoadTimings {
    #[cfg(any(feature = "native-macos", test))]
    pub(crate) fn measure<T>(
        &mut self,
        phase: LoadPhase,
        operation: impl FnOnce() -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        let started = Instant::now();
        let result = operation();
        let elapsed = started.elapsed();
        match phase {
            LoadPhase::Reverify => self.reverify = Some(elapsed),
            LoadPhase::Prepare => self.prepare = Some(elapsed),
            LoadPhase::NativeLoad => self.native_load = Some(elapsed),
        }
        if result.is_err() {
            self.failed_phase = Some(phase);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_phase_retains_elapsed_time_without_claiming_later_phases() {
        let mut timings = LoadTimings::default();
        assert!(
            timings
                .measure::<()>(LoadPhase::Reverify, || Err(RuntimeError::InvalidInput))
                .is_err()
        );
        assert!(timings.reverify.is_some());
        assert_eq!(timings.prepare, None);
        assert_eq!(timings.native_load, None);
        assert_eq!(timings.failed_phase, Some(LoadPhase::Reverify));
    }
}
