//! Runtime declarations are distinct from evidence collected by a device harness.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Load,
    Unload,
    EmbedText,
    EmbedImage,
    Generate,
    StreamTokens,
    Cancel,
    Deadline,
    EmbedAudio,
    EmbedVideo,
}

impl Operation {
    pub const ALL: [Self; 10] = [
        Self::Load,
        Self::Unload,
        Self::EmbedText,
        Self::EmbedImage,
        Self::Generate,
        Self::StreamTokens,
        Self::Cancel,
        Self::Deadline,
        Self::EmbedAudio,
        Self::EmbedVideo,
    ];

    pub fn required_in_n0(self) -> bool {
        !matches!(self, Self::EmbedAudio | Self::EmbedVideo)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Supported,
    Unsupported,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityEvidence {
    pub status: Support,
    /// SDK reference or explanation; observation case IDs are stored separately.
    pub basis: String,
    pub case_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityReport {
    pub declared: BTreeMap<Operation, CapabilityEvidence>,
    pub observed: BTreeMap<Operation, CapabilityEvidence>,
    pub dimensions: Vec<u32>,
    pub context_limit: u32,
    pub input_limit: u32,
    pub output_limit: u32,
    pub backends: Vec<String>,
    pub thread_policy: String,
    pub unsupported_operation_error: String,
}

impl CapabilityReport {
    pub fn validate(&self) -> Result<(), String> {
        for operation in Operation::ALL {
            for (label, entries) in [("declared", &self.declared), ("observed", &self.observed)] {
                let evidence = entries
                    .get(&operation)
                    .ok_or_else(|| format!("capabilities.{label}: missing {operation:?}"))?;
                if evidence.basis.trim().is_empty() {
                    return Err(format!(
                        "capabilities.{label}: empty basis for {operation:?}"
                    ));
                }
                if label == "observed"
                    && evidence.status != Support::Unverified
                    && evidence.case_ids.is_empty()
                {
                    return Err(format!(
                        "capabilities.observed: missing cases for {operation:?}"
                    ));
                }
            }
        }
        if self.dimensions.is_empty()
            || self.dimensions.contains(&0)
            || self.context_limit == 0
            || self.input_limit == 0
            || self.output_limit == 0
            || self.backends.is_empty()
            || self.backends.iter().any(|s| s.trim().is_empty())
            || self.thread_policy.trim().is_empty()
            || self.unsupported_operation_error.trim().is_empty()
        {
            return Err("capabilities: invalid limits, backend or thread/error policy".into());
        }
        Ok(())
    }
}
