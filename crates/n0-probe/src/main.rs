use mj_llm_core::pin::{VerifiedModel, n0_pin};
use serde_json::json;
use std::{env, path::Path, process::ExitCode};

fn run() -> Result<serde_json::Value, String> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [command, embedding, generation, cache, flag, report, control_flag, control] if command == "memory-control" && flag == "--report" && control_flag == "--control" => {
            let control=mj_llm_n0::attribution::Control::parse(control.to_str().ok_or("invalid control")?)?;
            mj_llm_n0::attribution::run(control,Path::new(embedding),Path::new(generation),Path::new(cache),Path::new(report))
        }
        [command, embedding, generation, cache, flag, report, budget_flag, budget] if (command == "sequential-probe" || command == "sequential-soak") && flag == "--report" && budget_flag == "--rss-limit-bytes" => {
            let limit = budget.to_str().and_then(|s| s.parse::<u64>().ok()).ok_or("invalid RSS limit")?;
            if command == "sequential-soak" {
                mj_llm_n0::sequential::soak(Path::new(embedding), Path::new(generation), Path::new(cache), Path::new(report), limit)
            } else {
                mj_llm_n0::sequential::run(Path::new(embedding), Path::new(generation), Path::new(cache), Path::new(report), limit)
            }
        }
        [command] if command == "pin" => Ok(serde_json::to_value(n0_pin()).unwrap()),
        [command, model] if command == "verify" => {
            VerifiedModel::open(Path::new(model))
                .map_err(|e| format!("artifact verification failed: {}", e.kind()))?;
            Ok(
                json!({"status":"artifact_verified","inference_performed":false,"sha256":n0_pin().model.sha256}),
            )
        }
        [command, kind, model, cache, report, index] if command == "__n0-cold-worker" => {
            let kind = probe_kind(kind)?;
            let index = index.to_str().and_then(|value| value.parse().ok()).ok_or("invalid cold worker iteration")?;
            mj_llm_n0::benchmark::cold_worker(kind, index, Path::new(model), Path::new(cache), Path::new(report))
        }
        [command, model, cache, options @ ..] if command == "probe" || command == "generate-probe" => {
            let kind = probe_kind(command)?;
            let mut report = None;
            let mut mode = None;
            for pair in options.chunks(2) {
                match pair {
                    [flag, path] if flag == "--report" && report.is_none() => report = Some(Path::new(path)),
                    [flag, value] if flag == "--benchmark" && mode.is_none() => {
                        mode = Some(match value.to_str() {
                            Some("cold_process") => mj_llm_n0::report::Mode::ColdProcess,
                            Some("warm_model") => mj_llm_n0::report::Mode::WarmModel,
                            _ => return Err("benchmark mode must be cold_process or warm_model".into()),
                        });
                    }
                    _ => return Err("invalid or duplicate probe option".into()),
                }
            }
            match (report, mode) {
                (Some(report), Some(mode)) => mj_llm_n0::benchmark::run_with_report(kind, mode,
                    Path::new(model), Path::new(cache), report,
                    &env::current_exe().map_err(|_| "cannot locate benchmark worker binary")?),
                (Some(report), None) => mj_llm_n0::runner::run_with_report(kind, Path::new(model), Path::new(cache), report),
                (None, Some(_)) => Err("--benchmark requires --report REPORT_PATH".into()),
                (None, None) => match kind {
                    mj_llm_n0::runner::ProbeKind::Embedding => mj_llm_n0::probe(Path::new(model), Path::new(cache)),
                    mj_llm_n0::runner::ProbeKind::Generation => mj_llm_n0::generation_probe(Path::new(model), Path::new(cache)),
                }.map_err(|error| error.to_string()),
            }
        }
        _ => Err("usage: mj-llm-n0 memory-control E G CACHE --report REPORT --control ege|embedding|generation|load_only|harness|fresh_ege | sequential-probe|sequential-soak EMBEDDING GENERATION CACHE --report REPORT --rss-limit-bytes LIMIT | pin | verify MODEL | probe MODEL CACHE_DIR [--report REPORT_PATH] [--benchmark cold_process|warm_model] | generate-probe MODEL CACHE_DIR [--report REPORT_PATH] [--benchmark cold_process|warm_model]".into()),
    }
}
fn probe_kind(command: &std::ffi::OsStr) -> Result<mj_llm_n0::runner::ProbeKind, String> {
    match command.to_str() {
        Some("probe") => Ok(mj_llm_n0::runner::ProbeKind::Embedding),
        Some("generate-probe") => Ok(mj_llm_n0::runner::ProbeKind::Generation),
        _ => Err("invalid probe kind".into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(value) => {
            println!("{}", serde_json::to_string_pretty(&value).unwrap());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!(
                "{}",
                json!({"status":"failed","message":message,"product_verified":false})
            );
            ExitCode::FAILURE
        }
    }
}
