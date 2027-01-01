//! Newer versions of Aaru, published on GitHub: finding, checking and installing them.
//!
//! Aaru runs as administrator on Windows, so whoever chooses its program owns the
//! computer. An update must therefore be signed by the maintainer's own key, which GitHub does
//! not have.

mod install;
mod news;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
use serde::Deserialize;

#[cfg(windows)]
pub use self::install::clean;
use self::install::has_signature;
pub use self::install::{Refused, download, install};
pub use self::news::{News, all_news, news_since};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");

pub const ALL_PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// Where the documents of `docs/` can be read, followed by their name.
pub const DOCS: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/");

/// Made by `windows.yml`.
const WINDOWS: System = System {
    name: "windows-x64",
    extension: "zip",
    program: "aaru.exe",
};

/// Made by `linux.yml`. Experimental: some versions may come without it.
const LINUX: System = System {
    name: "linux-x64",
    extension: "tar.gz",
    program: "aaru",
};

const SYSTEM: Option<System> = if cfg!(windows) {
    Some(WINDOWS)
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(LINUX)
} else {
    None
};

pub const AVAILABLE: bool = SYSTEM.is_some();

struct System {
    name: &'static str,
    extension: &'static str,
    program: &'static str,
}

impl System {
    /// The only folder of the archive, also its name without the extension.
    fn folder(&self, version: &str) -> String {
        format!("aaru-{version}-{}", self.name)
    }

    fn archive(&self, version: &str) -> String {
        format!("{}.{}", self.folder(version), self.extension)
    }
}

/// The latest published version, if it is newer than this build and has something for
/// this system. An error when GitHub does not answer. It leaves out drafts and pre-releases.
pub fn newer() -> Result<Option<String>> {
    let Some(system) = SYSTEM else {
        return Ok(None);
    };
    match crate::online::github::ask("/releases/latest") {
        Ok(release) => Ok(newer_in(VERSION, &release, &system)),
        Err(_) => newer_on_page(VERSION, &system),
    }
}

/// The same from the site, which does not count the questions like the API: one address may
/// have used them all, when several people share it.
fn newer_on_page(version: &str, system: &System) -> Result<Option<String>> {
    let target = crate::online::web::redirection(PAGE)?;
    let tag = tag_of(&target).context("no published version")?;
    let Some(latest) = newer_than(version, tag) else {
        return Ok(None);
    };
    Ok(has_signature(system, &latest)?.then_some(latest))
}

fn tag_of(page: &str) -> Option<&str> {
    page.strip_prefix(ALL_PAGE)?.strip_prefix("/tag/")
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// The version of this release, if it is higher and has an archive for `system`.
fn newer_in(version: &str, release: &[u8], system: &System) -> Option<String> {
    let release: Latest = serde_json::from_slice(release).ok()?;
    let latest = newer_than(version, &release.tag_name)?;
    let archive = system.archive(&latest);
    let has_it = release.assets.iter().any(|asset| asset.name == archive);
    has_it.then_some(latest)
}

/// `tag` without its "v", if it is a higher version.
fn newer_than(version: &str, tag: &str) -> Option<String> {
    let latest = tag.strip_prefix('v')?;
    (numbers(latest)? > numbers(version)?).then(|| latest.to_owned())
}

/// Whether this version is `wanted`, such as "1.2.3" or "v1.2.3", or a later one.
pub fn reached(version: &str, wanted: &str) -> bool {
    let wanted = numbers(wanted.strip_prefix('v').unwrap_or(wanted));
    wanted.is_some_and(|wanted| numbers(version) >= Some(wanted))
}

/// Exactly three numbers, as in "1.2.3".
fn numbers(version: &str) -> Option<[u32; 3]> {
    let numbers: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    numbers.ok()?.try_into().ok()
}
