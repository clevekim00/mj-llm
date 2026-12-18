//! Offline generation profile selection. A match is not proof of SDK compatibility.
use crate::{integrity::verify_reader, pin::Model};
use serde::{Deserialize, Serialize};
use std::{fs::File, io, path::Path};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema_version: u32,
    pub profiles: Vec<Profile>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    Lora,
    Merged,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub base_repository: String,
    pub base_revision: String,
    pub base_sha256: String,
    pub sdk_version: String,
    pub prompt_profile: String,
    pub delivery: Delivery,
    pub rank: Option<u16>,
    pub artifact: Model,
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

impl Catalog {
    /// Caller supplies the trusted generation pin, never an embedding pin.
    pub fn select(&self, base: &Model, sdk: &str, id: &str) -> io::Result<&Profile> {
        if self.schema_version != 1 || id.trim().is_empty() {
            return Err(invalid("invalid catalog version or profile id"));
        }
        let mut matches = self.profiles.iter().filter(|p| {
            p.id == id
                && p.base_repository == base.repository
                && p.base_revision == base.revision
                && p.base_sha256 == base.sha256
                && p.sdk_version == sdk
        });
        let profile = matches
            .next()
            .ok_or_else(|| invalid("no compatible generation profile"))?;
        if matches.next().is_some() {
            return Err(invalid("ambiguous generation profile"));
        }
        if !matches!(
            (&profile.delivery, profile.rank),
            (Delivery::Lora, Some(1..)) | (Delivery::Merged, None)
        ) {
            return Err(invalid("positive rank required only for LoRA"));
        }
        let file = &profile.artifact;
        if profile.prompt_profile.trim().is_empty()
            || file.repository.trim().is_empty()
            || file.revision.trim().is_empty()
            || file.filename.trim().is_empty()
            || file.bytes == 0
            || file.sha256 == base.sha256
            || file.sha256.len() != 64
            || !file
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(invalid("invalid tuned artifact metadata"));
        }
        Ok(profile)
    }
}

impl Profile {
    /// Never resolve a filesystem path from untrusted catalog data.
    pub fn verify_artifact(&self, path: &Path) -> io::Result<()> {
        let file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(invalid("expected regular file"));
        }
        verify_reader(file, self.artifact.bytes, &self.artifact.sha256)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin::n0_pin;

    fn fixture() -> Catalog {
        serde_json::from_str(include_str!("../../../catalog/tuning.example.json")).unwrap()
    }

    #[test]
    fn verifies_fixture_and_rejects_changes() {
        let pin = n0_pin();
        let catalog = fixture();
        let profile = catalog
            .select(&pin.generation_model, &pin.sdk.version, "manga-ja-ko-demo")
            .unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), b"abc").unwrap();
        profile.verify_artifact(file.path()).unwrap();
        std::fs::write(file.path(), b"abd").unwrap();
        assert!(profile.verify_artifact(file.path()).is_err());
    }

    #[test]
    fn no_silent_fallback() {
        let pin = n0_pin();
        let mut catalog = fixture();
        let id = "manga-ja-ko-demo";
        let sdk = &pin.sdk.version;
        let base = &pin.generation_model;
        assert!(catalog.select(&pin.model, sdk, id).is_err());
        assert!(catalog.select(base, sdk, "missing").is_err());
        assert!(catalog.select(base, "other", id).is_err());
        catalog.profiles[0].base_revision.push('0');
        assert!(catalog.select(base, sdk, id).is_err());
        catalog.profiles[0].base_revision.pop();
        catalog.profiles[0].base_sha256.push('0');
        assert!(catalog.select(base, sdk, id).is_err());
    }

    #[test]
    fn merged_requires_unique_valid_metadata() {
        let pin = n0_pin();
        let mut catalog = fixture();
        let select = |c: &Catalog| {
            c.select(&pin.generation_model, &pin.sdk.version, "manga-ja-ko-demo")
                .is_ok()
        };
        catalog.profiles[0].rank = Some(0);
        assert!(!select(&catalog));
        catalog.profiles[0].delivery = Delivery::Merged;
        assert!(!select(&catalog));
        catalog.profiles[0].rank = None;
        assert!(select(&catalog));
        catalog.profiles.extend(fixture().profiles);
        assert!(!select(&catalog));
        catalog.profiles.pop();
        catalog.profiles[0].artifact.sha256.clear();
        assert!(!select(&catalog));
        catalog = fixture();
        catalog.schema_version = 2;
        assert!(!select(&catalog));
    }
}
