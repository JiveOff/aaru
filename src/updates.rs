//! Newer versions of Aaru, published on GitHub: finding, checking and installing them.
//!
//! Aaru runs as administrator, so whoever chooses its program owns the computer. An
//! update must therefore be signed by Antoine's own key, which GitHub does not have.

use std::fmt;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use pgp::composed::{Deserializable, DetachedSignature};
use pgp::packet::{Packet, PacketParser};
use serde::Deserialize;
use zip::ZipArchive;

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Page of the latest release, for the user's browser.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");

/// Page of all of them.
pub const ALL_PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// Where the documents of `docs/` can be read, followed by their name.
pub const DOCS: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/");

/// The latest published version, if it is newer than this build. `None` too when
/// GitHub does not answer, or has no release to show.
pub fn newer() -> Option<String> {
    newer_than(VERSION, &latest_tag()?)
}

/// Drafts and pre-releases are left out by GitHub. The request holds nothing about
/// the user, not even the version they have.
#[cfg(windows)]
fn latest_tag() -> Option<String> {
    let repository = env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/")?;
    let url = format!("https://api.github.com/repos/{repository}/releases/latest");
    let agent = crate::web::agent(std::time::Duration::from_secs(20));
    let mut answer = agent.get(url).call().ok()?;
    let body = answer.body_mut().with_config().limit(1024 * 1024);
    tag(&body.read_to_vec().ok()?)
}

/// Only the Windows version is published: there is nothing to look for elsewhere.
#[cfg(not(windows))]
fn latest_tag() -> Option<String> {
    None
}

#[cfg(any(windows, test))]
fn tag(release: &[u8]) -> Option<String> {
    let release: serde_json::Value = serde_json::from_slice(release).ok()?;
    Some(release.get("tag_name")?.as_str()?.to_owned())
}

/// `tag` without its "v", if it is a higher version.
fn newer_than(version: &str, tag: &str) -> Option<String> {
    let latest = tag.strip_prefix('v')?;
    (numbers(latest)? > numbers(version)?).then(|| latest.to_owned())
}

/// Whether this version is `wanted`, such as "1.2.3" or "v1.2.3", or a later one.
pub(crate) fn reached(version: &str, wanted: &str) -> bool {
    let wanted = numbers(wanted.strip_prefix('v').unwrap_or(wanted));
    wanted.is_some_and(|wanted| numbers(version) >= Some(wanted))
}

/// Exactly three numbers, as in "1.2.3".
fn numbers(version: &str) -> Option<[u32; 3]> {
    let numbers: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    numbers.ok()?.try_into().ok()
}

/// What a version changed, in Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct News {
    pub version: String,
    pub text: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
}

/// What changed after `version`, up to this build, latest first. `None` when it cannot
/// be known: GitHub does not answer, or this build is not published yet.
pub fn news_since(version: &str) -> Option<Vec<News>> {
    if numbers(version)? >= numbers(VERSION)? {
        return Some(Vec::new());
    }
    let repository = env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/")?;
    let url = format!("https://api.github.com/repos/{repository}/releases?per_page=100");
    news_between(version, VERSION, &crate::web::download(&url).ok()?)
}

fn news_between(before: &str, now: &str, releases: &[u8]) -> Option<Vec<News>> {
    let (before, now) = (numbers(before)?, numbers(now)?);
    let releases: Vec<Release> = serde_json::from_slice(releases).ok()?;
    let published = releases.iter().filter(|r| !r.draft && !r.prerelease);
    let mut published: Vec<_> = published
        .filter_map(|r| {
            let version = r.tag_name.strip_prefix('v')?;
            Some((numbers(version)?, version, r.body.as_deref()))
        })
        .filter(|(number, ..)| (before < *number) && (*number <= now))
        .collect();
    published.sort_by_key(|(number, ..)| std::cmp::Reverse(*number));
    if published.first()?.0 != now {
        return None;
    }
    let news = published.into_iter().filter_map(|(_, version, notes)| {
        Some(News {
            version: version.to_owned(),
            text: whats_new(notes?)?,
        })
    });
    Some(news.collect())
}

/// The "What's new" section of a release's notes, up to the next title of its level.
/// The format of the notes is in `docs/releases.md`.
fn whats_new(notes: &str) -> Option<String> {
    let mut section: Option<Vec<&str>> = None;
    let mut code = false;
    for line in notes.lines() {
        code ^= line.trim_start().starts_with("```");
        let title = line.strip_prefix("## ").filter(|_| !code);
        match (&mut section, title) {
            (None, Some(title)) if is_whats_new(title) => section = Some(Vec::new()),
            (Some(_), Some(_)) => break,
            (Some(lines), None) => lines.push(line),
            (None, _) => {}
        }
    }
    let text = section?.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Some keyboards and editors write another apostrophe.
fn is_whats_new(title: &str) -> bool {
    let title = title.trim().replace('\u{2019}', "'");
    title.eq_ignore_ascii_case("What's new")
}

/// Who may sign an update, see `keys/README.md`.
const RELEASE_KEY: &[u8] = include_bytes!("../keys/release-key.pgp");

/// About 14 MB and 42 MB today.
const MAX_ARCHIVE: u64 = 200 * 1024 * 1024;
const MAX_PROGRAM: u64 = 500 * 1024 * 1024;

/// Name of the archive made by `release.yml`, without its extension.
fn archive_name(version: &str) -> String {
    format!("aaru-{version}-windows-x64")
}

/// Among the causes of an error of `download`: what was published is not what Antoine's
/// key signed. It must not be installed by hand either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("not the signed version")
    }
}

/// Downloads this version and checks its signature. Returns the new program.
pub fn download(version: &str) -> Result<Vec<u8>> {
    let folder = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/download");
    let archive = format!("{folder}/v{version}/{}.zip", archive_name(version));
    // Small, and an unsigned release stops here.
    let signature = published(&format!("{archive}.asc"), 64 * 1024)?;
    let archive = published(&archive, MAX_ARCHIVE)?;
    open(version, &archive, &signature, RELEASE_KEY).context(Refused)
}

/// A file that every release has.
fn published(address: &str, max: u64) -> Result<Vec<u8>> {
    crate::web::download_file(address, max).map_err(|e| {
        if is_missing(&e) {
            e.context(Refused)
        } else {
            e
        }
    })
}

fn is_missing(error: &anyhow::Error) -> bool {
    matches!(error.downcast_ref(), Some(ureq::Error::StatusCode(404)))
}

/// The program inside an archive signed by `key`.
fn open(version: &str, archive: &[u8], signature: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    let Some(Ok(Packet::PublicKey(key))) = PacketParser::new(key).next() else {
        bail!("unreadable public key");
    };
    let (signature, _) = DetachedSignature::from_armor_single(signature)?;
    signature.verify(&key, archive)?;
    // The version is in the signed part: an old archive cannot pass for a new one.
    let path = format!("{}/aaru.exe", archive_name(version));
    let mut archive = ZipArchive::new(Cursor::new(archive))?;
    let mut program = Vec::new();
    let file = archive.by_name(&path).context(path)?;
    file.take(MAX_PROGRAM + 1).read_to_end(&mut program)?;
    ensure!(!program.is_empty(), "empty program");
    ensure!(program.len() as u64 <= MAX_PROGRAM, "program too large");
    Ok(program)
}

/// Where the replaced program waits to be deleted.
fn old(program: &Path) -> PathBuf {
    program.with_extension("old.exe")
}

/// Puts a new program in the place of the running one, which Windows allows to rename
/// but not to overwrite. It is used from the next launch on.
pub fn install(program: &Path, new: &[u8]) -> Result<()> {
    let (old, part) = (old(program), program.with_extension("new.exe"));
    // Written whole beside it first: a full disk changes nothing.
    let written = fs::write(&part, new).and_then(|()| {
        if old.exists() {
            fs::remove_file(&old)?;
        }
        fs::rename(program, &old)
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&part);
        return Err(e).context("cannot replace the program");
    }
    if let Err(e) = fs::rename(&part, program) {
        fs::rename(&old, program).context("cannot put the program back")?;
        let _ = fs::remove_file(&part);
        return Err(e).context("cannot replace the program");
    }
    Ok(())
}

/// Deletes what the last update replaced, once it has finished closing.
pub fn clean(program: &Path) {
    let old = old(program);
    for _ in 0..20 {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_higher_version_is_an_update() {
        assert_eq!(newer_than("0.9.1", "v0.10.0").as_deref(), Some("0.10.0"));
        assert_eq!(newer_than("0.9.1", "v1.0.0").as_deref(), Some("1.0.0"));
        for tag in [
            "v0.9.1",
            "v0.9.0",
            "v0.8.9",
            "1.0.0",
            "v1.0",
            "v1.0.0-rc1",
            "nightly",
            "",
        ] {
            assert_eq!(newer_than("0.9.1", tag), None, "{tag}");
        }
    }

    #[test]
    fn this_build_has_a_version_that_can_be_compared() {
        assert!(numbers(VERSION).is_some());
    }

    #[test]
    fn an_unexpected_answer_is_no_update() {
        let release = br#"{"tag_name":"v0.2.0","draft":false}"#;
        assert_eq!(tag(release).as_deref(), Some("v0.2.0"));
        for other in [
            "",
            "<html>",
            "[]",
            r#"{"message":"Not Found"}"#,
            r#"{"tag_name":2}"#,
        ] {
            assert_eq!(tag(other.as_bytes()), None, "{other}");
        }
    }

    fn release(tag: &str, body: &str) -> serde_json::Value {
        serde_json::json!({"tag_name": tag, "body": body})
    }

    fn between(before: &str, now: &str, releases: &[serde_json::Value]) -> Option<Vec<String>> {
        let releases = serde_json::to_vec(releases).unwrap();
        let news = news_between(before, now, &releases)?;
        let lines = news.into_iter();
        Some(
            lines
                .map(|n| format!("{}: {}", n.version, n.text))
                .collect(),
        )
    }

    #[test]
    fn tells_the_news_of_every_version_skipped() {
        let mut test_version = release("v0.1.2", "## What's new\nnot yet");
        test_version["prerelease"] = true.into();
        let releases = [
            release("v0.2.0", "## What's new\nlater"),
            release("v0.1.10", "## What's new\nten"),
            test_version,
            release("v0.1.9", "## What's new\nnine"),
            release("v0.1.3", "Only fixes."),
            release("v0.1.1", "## What's new\nknown"),
        ];
        let news = between("0.1.1", "0.1.10", &releases).unwrap();
        assert_eq!(news, ["0.1.10: ten", "0.1.9: nine"]);
        assert_eq!(between("0.1.1", "0.1.3", &releases), Some(Vec::new()));
        // Not published yet: to ask again later.
        assert_eq!(between("0.1.1", "0.1.11", &releases), None);
    }

    #[test]
    fn an_unexpected_answer_is_no_news() {
        for other in ["", "<html>", r#"{"message":"Not Found"}"#, "[]", "[1]"] {
            assert_eq!(news_between("0.1.0", "0.1.1", other.as_bytes()), None);
        }
        let empty = br#"[{"tag_name":"v0.1.1","body":null}]"#;
        assert_eq!(news_between("0.1.0", "0.1.1", empty), Some(Vec::new()));
    }

    #[test]
    fn nothing_is_asked_without_an_update() {
        assert_eq!(news_since(VERSION), Some(Vec::new()));
        assert_eq!(news_since("999.0.0"), Some(Vec::new()));
    }

    #[test]
    fn only_keeps_the_whats_new_section() {
        // As GitHub gives them, for 0.1.1.
        let notes = "## What's new\r\n\r\n- **DPS chart**: whole numbers.\r\n- Other\r\n\r\n\
                     ## Update from 0.1.0\r\n\r\nClose Genshin.";
        let kept = "- **DPS chart**: whole numbers.\n- Other";
        assert_eq!(whats_new(notes).as_deref(), Some(kept));
        let notes = "Hello\n\n## What\u{2019}s New \n### Fights\n```\n## code\n```\n## Install\nno";
        let kept = "### Fights\n```\n## code\n```";
        assert_eq!(whats_new(notes).as_deref(), Some(kept));
        for other in [
            "",
            "text",
            "## What's Changed\n* x",
            "## What's new\n\n## Install\nx",
        ] {
            assert_eq!(whats_new(other), None, "{other}");
        }
    }

    const ARCHIVE: &[u8] = include_bytes!("../tests/update/aaru-0.2.0-windows-x64.zip");
    const SIGNATURE: &[u8] = include_bytes!("../tests/update/aaru-0.2.0-windows-x64.zip.asc");
    /// Made with GPG for these files, then thrown away.
    const TEST_KEY: &[u8] = include_bytes!("../tests/update/key.pgp");

    #[test]
    fn a_signed_archive_gives_its_program() {
        let program = open("0.2.0", ARCHIVE, SIGNATURE, TEST_KEY).unwrap();
        assert_eq!(program, b"the new program");
    }

    #[test]
    fn refuses_what_the_key_has_not_signed() {
        assert!(open("0.2.0", ARCHIVE, SIGNATURE, RELEASE_KEY).is_err());
        assert!(open("0.2.0", ARCHIVE, b"", TEST_KEY).is_err());
        let mut changed = ARCHIVE.to_vec();
        for i in [0, ARCHIVE.len() / 2, ARCHIVE.len() - 1] {
            changed[i] ^= 1;
            assert!(open("0.2.0", &changed, SIGNATURE, TEST_KEY).is_err());
            changed[i] ^= 1;
        }
    }

    #[test]
    fn a_missing_file_is_not_a_failed_download() {
        assert!(is_missing(&ureq::Error::StatusCode(404).into()));
        assert!(!is_missing(&ureq::Error::StatusCode(503).into()));
        assert!(!is_missing(&ureq::Error::HostNotFound.into()));
        // How the app tells them apart.
        let error = open("0.2.0", ARCHIVE, b"", TEST_KEY).context(Refused);
        assert!(error.unwrap_err().is::<Refused>());
    }

    #[test]
    fn an_old_archive_cannot_pass_for_a_new_one() {
        assert!(open("0.3.0", ARCHIVE, SIGNATURE, TEST_KEY).is_err());
    }

    #[test]
    fn the_release_key_can_be_read() {
        let key = PacketParser::new(RELEASE_KEY).next();
        assert!(matches!(key, Some(Ok(Packet::PublicKey(_)))));
    }

    /// Not a test: a program that lasts, for the next one.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn sleep() {
        thread::sleep(Duration::from_secs(60));
    }

    /// Windows does not let a running program be overwritten.
    #[cfg(windows)]
    #[test]
    fn replaces_a_program_that_is_running() {
        let folder = std::env::temp_dir().join(format!("aaru-running-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("aaru.exe");
        fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let mut running = std::process::Command::new(&program)
            .args(["--ignored", "--exact", "updates::tests::sleep"])
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_secs(1));
        assert!(fs::write(&program, b"2").is_err(), "not running");
        install(&program, b"2").unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"2");
        assert!(running.try_wait().unwrap().is_none());
        running.kill().unwrap();
        running.wait().unwrap();
        clean(&program);
        assert!(!old(&program).exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn replaces_the_program_then_deletes_the_old_one() {
        let folder = std::env::temp_dir().join(format!("aaru-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("aaru.exe");
        fs::write(&program, "1").unwrap();
        install(&program, b"2").unwrap();
        // Without a restart in between.
        install(&program, b"3").unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"3");
        assert_eq!(fs::read(old(&program)).unwrap(), b"2");
        clean(&program);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        // The program is gone: nothing is left half done.
        fs::remove_file(&program).unwrap();
        assert!(install(&program, b"4").is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(&folder).unwrap();
    }
}
