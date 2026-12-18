use mj_llm_core::{pin::n0_pin, tuning::Catalog};
use std::{env, fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [catalog, id, artifact] = args.as_slice() else {
        return Err("usage: select_profile CATALOG PROFILE ARTIFACT".into());
    };
    let pin = n0_pin();
    let catalog: Catalog = serde_json::from_slice(&fs::read(catalog)?)?;
    let profile = catalog.select(
        &pin.generation_model,
        &pin.sdk.version,
        id.to_str().ok_or("invalid profile id")?,
    )?;
    profile.verify_artifact(Path::new(artifact))?;
    println!(
        "{}",
        serde_json::json!({
            "status":"tuned_file_hash_matched", "inference_performed":false,
            "runtime_verified":false, "profile":profile
        })
    );
    Ok(())
}
