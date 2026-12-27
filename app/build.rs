//! Gives `aaru.exe` its icon, and the properties shown by the Windows file explorer.

use std::env::var;

fn main() {
    println!("cargo::rerun-if-changed=aaru.rc");
    println!("cargo::rerun-if-changed=assets/logo/aaru.ico");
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
