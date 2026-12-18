//! Fixed, synthetic input for comparing trusted local generation artifacts.
use mj_llm_core::{pin::VerifiedGenerationModel, tuning::Catalog};
use mj_llm_runtime_litert::generation::{GenerationEngine, probe_profile};
use std::{env, fs, path::Path};
const PROMPT: &str = "다음 일본어 대사를 자연스러운 한국어로 번역해 주세요. 번역문만 출력하세요.\nしょうがないなぁ。\n/no_think";
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (response, profile) = match args.as_slice() {
        [base, cache] => {
            let model = VerifiedGenerationModel::open(base)?;
            (
                GenerationEngine::load(&model, Path::new(cache))?.generate(PROMPT)?,
                None,
            )
        }
        [base, cache, catalog, id, file] => {
            let catalog: Catalog = serde_json::from_slice(&fs::read(catalog)?)?;
            let id = id.to_str().ok_or("invalid id")?;
            let pin = mj_llm_core::pin::n0_pin();
            let profile = catalog.select(&pin.generation_model, &pin.sdk.version, id)?;
            if profile.prompt_profile != "ja-ko-v1" {
                return Err("unsupported prompt profile".into());
            }
            let base = (base != "-").then(|| Path::new(base));
            (
                probe_profile(
                    &catalog,
                    id,
                    base,
                    Path::new(file),
                    Path::new(cache),
                    PROMPT,
                )?,
                Some(serde_json::to_value(profile)?),
            )
        }
        _ => return Err("usage: translation BASE_OR_DASH CACHE [CATALOG ID FILE]".into()),
    };
    println!(
        "{}",
        serde_json::json!({"response":response,"requested_profile":profile,"tuning_verified":false,"prompt_profile":"ja-ko-v1"})
    );
    Ok(())
}
