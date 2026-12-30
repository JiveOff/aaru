//! Gives `aaru.exe` its icon, the properties shown by the Windows file explorer, and
//! the commit it was built from.

#![expect(clippy::unwrap_used, reason = "stopping the build is what is wanted")]

use std::env::var;
use std::fs;
use std::path::Path;
use std::process::Command;

fn main() {
    if let Some(commit) = commit() {
        println!("cargo::rustc-env=AARU_COMMIT={commit}");
    }
    licenses();
    println!("cargo::rerun-if-changed=aaru.rc");
    println!("cargo::rerun-if-changed=assets/logo/aaru.ico");
    println!("cargo::rerun-if-changed=assets/logo/aaru-fight.ico");
    if var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    // The libraries that `aaru.exe` needs come with Windows: its own folder is not searched.
    if var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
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

/// The licenses that an installed Aaru keeps beside it. `AARU_LICENSES`: a file with those of
/// the libraries, that the release workflow gathers.
fn licenses() {
    println!("cargo::rerun-if-env-changed=AARU_LICENSES");
    let ours = ["../../LICENSE", "../../NOTICE.md"].map(String::from);
    let theirs = var("AARU_LICENSES").ok().filter(|file| !file.is_empty());
    let mut all = String::new();
    for file in ours.into_iter().chain(theirs) {
        println!("cargo::rerun-if-changed={file}");
        all += &fs::read_to_string(&file).unwrap();
        all += "\n\n";
    }
    fs::write(
        Path::new(&var("OUT_DIR").unwrap()).join("licenses.txt"),
        all,
    )
    .unwrap();
}

/// Short hash given by `AARU_COMMIT`, for sources copied without their Git folder;
/// otherwise asked from Git. `None` if neither knows.
fn commit() -> Option<String> {
    println!("cargo::rerun-if-env-changed=AARU_COMMIT");
    let given = var("AARU_COMMIT").unwrap_or_default();
    if !given.trim().is_empty() {
        return Some(given.trim().chars().take(7).collect());
    }
    // Without this, Git would look in the folders above.
    if !Path::new("../../.git").exists() {
        return None;
    }
    // Changes with each commit and each checkout.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        let log = Path::new("../..").join(log);
        if log.exists() {
            println!("cargo::rerun-if-changed={}", log.display());
        }
    }
    git(&["rev-parse", "--short=7", "HEAD"])
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").current_dir("../..").args(args).output();
    let output = output.ok().filter(|o| o.status.success())?;
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_owned())
}
