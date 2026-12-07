use mj_llm_core::integrity::sha256_reader;
use serde_json::json;
use std::{collections::BTreeMap, env, fs, io::Cursor, path::Path, process::Command};

fn output(root: &Path, program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let result = Command::new(program)
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    result.status.success().then_some(result.stdout)
}

fn collect(root: &Path, path: &Path, hashes: &mut BTreeMap<String, String>) {
    println!("cargo:rerun-if-changed={}", path.display());
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("read source directory") {
            collect(root, &entry.expect("source entry").path(), hashes);
        }
    } else {
        let name = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let (_, hash) =
            sha256_reader(fs::File::open(path).expect("open source")).expect("hash source");
        hashes.insert(name, hash);
    }
}

fn main() {
    let manifest = env::var_os("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest).parent().unwrap().parent().unwrap();
    let mut hashes = BTreeMap::new();
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "catalog/n0.lock.json",
        "fixtures/n0",
    ] {
        collect(root, &root.join(path), &mut hashes);
    }
    for name in ["app-core", "runtime-litert", "n0-probe"] {
        for input in ["Cargo.toml", "build.rs", "src", "tests", "native"] {
            let path = root.join("crates").join(name).join(input);
            if path.exists() {
                collect(root, &path, &mut hashes);
            }
        }
    }
    for path in [".git/HEAD", ".git/index", ".git/refs"] {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    let commit = output(root, "git", &["rev-parse", "HEAD"])
        .and_then(|v| String::from_utf8(v).ok())
        .unwrap_or_else(|| "unavailable".into());
    let status = output(
        root,
        "git",
        &["status", "--porcelain", "--untracked-files=all"],
    );
    let dirty = status.as_ref().is_none_or(|v| !v.is_empty());
    // Hash the patch and source manifest, including untracked implementation files.
    // Only the digest is embedded, never the patch contents or local paths.
    let mut patch = output(root, "git", &["diff", "--binary", "HEAD"]).unwrap_or_default();
    patch.extend(serde_json::to_vec(&hashes).unwrap());
    let patch_hash = sha256_reader(Cursor::new(patch)).unwrap().1;
    let rustc = env::var("RUSTC").unwrap();
    let toolchain = output(root, &rustc, &["--version"])
        .and_then(|v| String::from_utf8(v).ok())
        .expect("rustc version");
    println!("cargo:rerun-if-env-changed=CXX");
    let cxx = env::var("CXX").unwrap_or_else(|_| "c++".into());
    let compiler = output(root, &cxx, &["--version"])
        .and_then(|v| String::from_utf8(v).ok())
        .unwrap_or_else(|| "not_observed".into());
    let metadata = json!({"source":{"commit":commit.trim(),"dirty":dirty,
        "patch_sha256":if dirty {Some(patch_hash)} else {None},
        "source_sha256":hashes,"cargo_lock_sha256":hashes["Cargo.lock"]},
        "toolchain":toolchain.trim(),"compiler":compiler.lines().next().unwrap_or("not_observed"),
        "build_profile":env::var("PROFILE").unwrap()});
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("provenance.json"),
        serde_json::to_vec(&metadata).unwrap(),
    )
    .expect("write build provenance");
}
