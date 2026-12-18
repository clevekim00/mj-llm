use crate::RuntimeError;
use mj_llm_core::pin::VerifiedGenerationModel;
use std::path::Path;

pub struct GenerationEngine {
    #[cfg(feature = "native-macos")]
    inner: crate::native::NativeGenerator,
}
impl GenerationEngine {
    /// Consumes the owner after all synchronous generation calls have returned.
    pub fn unload(self) {}

    pub fn load(model: &VerifiedGenerationModel, cache: &Path) -> Result<Self, RuntimeError> {
        Self::load_profiled(model, cache, &mut crate::load::LoadTimings::default())
    }

    pub fn load_profiled(
        model: &VerifiedGenerationModel,
        cache: &Path,
        timings: &mut crate::load::LoadTimings,
    ) -> Result<Self, RuntimeError> {
        *timings = crate::load::LoadTimings::default();
        #[cfg(feature = "native-macos")]
        {
            Ok(Self {
                inner: crate::native::NativeGenerator::load(model, cache, timings)?,
            })
        }
        #[cfg(not(feature = "native-macos"))]
        {
            let _ = (model, cache);
            Err(RuntimeError::Unavailable)
        }
    }
    /// A fresh bounded conversation per call. Synchronous N0 probe, not a streaming chat API.
    pub fn generate(&mut self, prompt: &str) -> Result<serde_json::Value, RuntimeError> {
        if prompt.trim().is_empty() || prompt.len() > 1024 {
            return Err(RuntimeError::InvalidInput);
        }
        #[cfg(feature = "native-macos")]
        {
            self.inner.generate(prompt)
        }
        #[cfg(not(feature = "native-macos"))]
        {
            Err(RuntimeError::Unavailable)
        }
    }
}

/// Experimental only. The caller owns the trusted local catalog and keeps files immutable.
/// A response does not establish that an SDK actually used an adapter.
pub fn probe_profile(
    catalog: &mj_llm_core::tuning::Catalog,
    id: &str,
    base: Option<&Path>,
    artifact: &Path,
    cache: &Path,
    prompt: &str,
) -> Result<serde_json::Value, RuntimeError> {
    use mj_llm_core::{pin::n0_pin, tuning::Delivery};
    let pin = n0_pin();
    let profile = catalog.select(&pin.generation_model, &pin.sdk.version, id)?;
    let artifact = artifact.canonicalize()?;
    profile.verify_artifact(&artifact)?;
    let (model, adapter) = match (&profile.delivery, base, profile.rank) {
        (Delivery::Lora, Some(path), Some(rank)) => (
            VerifiedGenerationModel::open(path)?.path().to_owned(),
            Some((artifact.as_path(), rank)),
        ),
        (Delivery::Merged, None, None) => (artifact.clone(), None),
        _ => return Err(RuntimeError::InvalidInput),
    };
    #[cfg(feature = "native-macos")]
    {
        let mut engine = GenerationEngine {
            inner: crate::native::NativeGenerator::open(
                &model,
                &cache.join(&profile.artifact.sha256),
                adapter,
                &mut Default::default(),
            )?,
        };
        engine.generate(prompt)
    }
    #[cfg(not(feature = "native-macos"))]
    {
        let _ = (model, adapter, cache, prompt);
        Err(RuntimeError::Unavailable)
    }
}
