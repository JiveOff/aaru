//! Checks that `data/` was made, and compiles `docs/aaru.proto`, which `crates/aaru-core/src/local/protobuf.rs`
//! follows.

use std::path::Path;
use std::{env, fs, io};

/// Written last by tools/update.py: what `data/` was made with.
const STAMP: &str = "../../data/made-with";

fn main() {
    check_data();
    println!("cargo::rerun-if-changed=../../docs/aaru.proto");
    let schema = protox::Compiler::new(["../../docs"])
        .and_then(|mut compiler| {
            Ok(compiler
                .open_file("aaru.proto")?
                .encode_file_descriptor_set())
        })
        .unwrap_or_else(|e| panic!("docs/aaru.proto: {e}"));
    let out = env::var_os("OUT_DIR").expect("set by Cargo");
    fs::write(Path::new(&out).join("aaru.protoset"), schema).expect("OUT_DIR can be written");
}

/// `data/` is not in Git. Without this, the compiler would only name a missing file.
fn check_data() {
    println!("cargo::rerun-if-changed={STAMP}");
    println!("cargo::rerun-if-changed=../../tools");
    let Ok(made_with) = fs::read_to_string(STAMP) else {
        // A script run alone, to try it, leaves the rest as it was.
        assert!(
            Path::new("../../data/images.json").exists(),
            "the game's data is missing: run `python3 tools/update.py` first (about 90 seconds)"
        );
        println!("cargo::warning=data/ is incomplete: run `python3 tools/update.py` again");
        return;
    };
    if stamp().expect("tools/ can be read") != made_with.trim() {
        println!("cargo::warning=data/ is not up to date: run `python3 tools/update.py`");
    }
}

/// Same as `stamp` in tools/source.py.
fn stamp() -> io::Result<String> {
    let mut paths = fs::read_dir("../../tools")?
        .map(|entry| Ok(entry?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.retain(|path| {
        path.extension().is_some_and(|e| e == "py") || path.ends_with("sources.toml")
    });
    paths.sort();
    let mut crc = flate2::Crc::new();
    for path in paths {
        let mut text = fs::read(path)?;
        // Git may have changed the line endings on Windows.
        text.retain(|&byte| byte != b'\r');
        crc.update(&text);
    }
    Ok(crc.sum().to_string())
}
