//! Fills in the properties of `aaru.exe`, shown by the Windows file explorer.

use std::env::var;

fn main() {
    println!("cargo::rerun-if-changed=aaru.rc");
    if var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let part = |name| var(format!("CARGO_PKG_VERSION_{name}")).unwrap();
    let numbers = ["MAJOR", "MINOR", "PATCH"].map(part).join(",");
    let version = var("CARGO_PKG_VERSION").unwrap();
    embed_resource::compile(
        "aaru.rc",
        [
            format!("VERSION_NUMBERS={numbers},0"),
            format!("VERSION_TEXT=\"{version}\""),
        ],
    )
    .manifest_optional()
    .unwrap();
}
