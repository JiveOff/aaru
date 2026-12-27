//! Compiles `docs/aaru.proto`, which `src/protobuf.rs` follows.

use std::path::Path;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-changed=docs/aaru.proto");
    let schema = protox::Compiler::new(["docs"])
        .and_then(|mut compiler| {
            Ok(compiler
                .open_file("aaru.proto")?
                .encode_file_descriptor_set())
        })
        .unwrap_or_else(|e| panic!("docs/aaru.proto: {e}"));
    let out = env::var_os("OUT_DIR").expect("set by Cargo");
    fs::write(Path::new(&out).join("aaru.protoset"), schema).expect("OUT_DIR can be written");
}
