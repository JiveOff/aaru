//! Newer versions of Aaru, published on GitHub: finding, checking and installing them.
//!
//! Aaru runs as administrator on Windows, so whoever chooses its program owns the
//! computer. An update must therefore be signed by Antoine's own key, which GitHub does
//! not have.

use std::fmt;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use flate2::read::GzDecoder;
use pgp::composed::{Deserializable, DetachedSignature};
use pgp::packet::{Packet, PacketParser};
use serde::Deserialize;
use zip::ZipArchive;

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The source code.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Page of the latest release, for the user's browser.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");

/// Page of all of them.
pub const ALL_PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// Where the documents of `docs/` can be read, followed by their name.
pub const DOCS: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/");

/// A system that Aaru is published for.
struct System {
    /// Last part of the name of its archives.
    name: &'static str,
    extension: &'static str,
    /// Name of the program inside.
    program: &'static str,
}

/// Made by `release.yml`.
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

/// The system of this build, if it is one that Aaru is published for.
const SYSTEM: Option<System> = if cfg!(windows) {
    Some(WINDOWS)
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some(LINUX)
} else {
    None
};

/// Whether this build can find newer versions of itself.
pub const AVAILABLE: bool = SYSTEM.is_some();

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
    Ok(newer_in(
        VERSION,
        &crate::online::github::ask("/releases/latest")?,
        &system,
    ))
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

/// What a version changed, in Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct News {
    pub version: String,
    pub published: Option<DateTime<Utc>>,
    pub text: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    published_at: Option<DateTime<Utc>>,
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
    news_between(version, VERSION, &ask_for_releases().ok()?)
}

/// What each published version changed, latest first, newer ones than this build included.
pub fn all_news() -> Result<Vec<News>> {
    let published = every_version(&ask_for_releases()?)?;
    Ok(published.into_iter().filter_map(|(_, news)| news).collect())
}

fn ask_for_releases() -> Result<Vec<u8>> {
    crate::online::github::ask("/releases?per_page=100")
}

fn news_between(before: &str, now: &str, releases: &[u8]) -> Option<Vec<News>> {
    let (before, now) = (numbers(before)?, numbers(now)?);
    let mut published = every_version(releases).ok()?;
    published.retain(|(number, _)| (before < *number) && (*number <= now));
    if published.first()?.0 != now {
        return None;
    }
    Some(published.into_iter().filter_map(|(_, news)| news).collect())
}

/// Every version, latest first, with its news if its notes have any.
fn every_version(releases: &[u8]) -> Result<Vec<([u32; 3], Option<News>)>> {
    let releases: Vec<Release> = serde_json::from_slice(releases)?;
    let published = releases.iter().filter(|r| !r.draft && !r.prerelease);
    let mut published: Vec<_> = published
        .filter_map(|r| {
            let version = r.tag_name.strip_prefix('v')?;
            let news = r.body.as_deref().and_then(whats_new).map(|text| News {
                version: version.to_owned(),
                published: r.published_at,
                text,
            });
            Some((numbers(version)?, news))
        })
        .collect();
    published.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
    Ok(published)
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
const RELEASE_KEY: &[u8] = include_bytes!("../../../../keys/release-key.pgp");

/// About 25 MB and 65 MB at most today.
const MAX_ARCHIVE: u64 = 200 * 1024 * 1024;
const MAX_PROGRAM: u64 = 500 * 1024 * 1024;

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
    let system = SYSTEM.context("no version is published for this system")?;
    let folder = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/download");
    let archive = format!("{folder}/v{version}/{}", system.archive(version));
    // Small, and an unsigned release stops here.
    let signature = published(&format!("{archive}.asc"), 64 * 1024)?;
    let archive = published(&archive, MAX_ARCHIVE)?;
    open(&system, version, &archive, &signature, RELEASE_KEY).context(Refused)
}

/// A file that every release offered here has.
fn published(address: &str, max: u64) -> Result<Vec<u8>> {
    crate::online::web::download_file(address, max).map_err(|e| {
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
fn open(
    system: &System,
    version: &str,
    archive: &[u8],
    signature: &[u8],
    key: &[u8],
) -> Result<Vec<u8>> {
    let Some(Ok(Packet::PublicKey(key))) = PacketParser::new(key).next() else {
        bail!("unreadable public key");
    };
    let (signature, _) = DetachedSignature::from_armor_single(signature)?;
    signature.verify(&key, archive)?;
    // The version is in the signed part: an old archive cannot pass for a new one.
    let path = format!("{}/{}", system.folder(version), system.program);
    let program = match system.extension {
        "zip" => unzip(archive, &path),
        _ => untar(archive, &path),
    };
    let program = program.with_context(|| path)?;
    ensure!(!program.is_empty(), "empty program");
    ensure!(program.len() as u64 <= MAX_PROGRAM, "program too large");
    Ok(program)
}

/// One file of the archive, cut just above the largest size accepted.
fn unzip(archive: &[u8], path: &str) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(archive))?;
    let mut program = Vec::new();
    let file = archive.by_name(path)?;
    file.take(MAX_PROGRAM + 1).read_to_end(&mut program)?;
    Ok(program)
}

/// The same for a `.tar.gz`.
fn untar(archive: &[u8], path: &str) -> Result<Vec<u8>> {
    let mut archive = tar::Archive::new(GzDecoder::new(archive));
    for file in archive.entries()? {
        let file = file?;
        if file.header().entry_type().is_file() && *file.path_bytes() == *path.as_bytes() {
            let mut program = Vec::new();
            file.take(MAX_PROGRAM + 1).read_to_end(&mut program)?;
            return Ok(program);
        }
    }
    bail!("not in the archive")
}

/// Puts a new program in the place of the running one. It is used from the next launch on.
pub fn install(program: &Path, new: &[u8]) -> Result<()> {
    let part = program.with_extension(if cfg!(windows) { "new.exe" } else { "new" });
    // Written whole beside it first: a full disk changes nothing.
    let installed = fs::write(&part, new)
        .context("cannot write the new program")
        .and_then(|()| replace(program, &part));
    if installed.is_err() {
        let _ = fs::remove_file(&part);
    }
    installed
}

/// The running program keeps its file, which has no name any more. The new file does not
/// have the right to read the network: Aaru asks for it when it opens.
#[cfg(not(windows))]
fn replace(program: &Path, new: &Path) -> Result<()> {
    // Above all, the right to be started.
    fs::metadata(program)
        .and_then(|old| fs::set_permissions(new, old.permissions()))
        .and_then(|()| fs::rename(new, program))
        .context("cannot replace the program")
}

/// Windows allows to rename a running program, but not to overwrite it.
#[cfg(windows)]
fn replace(program: &Path, new: &Path) -> Result<()> {
    let old = old(program);
    if old.exists() {
        fs::remove_file(&old).context("cannot delete the program before this one")?;
    }
    fs::rename(program, &old).context("cannot replace the program")?;
    if let Err(e) = fs::rename(new, program) {
        fs::rename(&old, program).context("cannot put the program back")?;
        return Err(e).context("cannot replace the program");
    }
    Ok(())
}

/// Where the replaced program waits to be deleted.
#[cfg(windows)]
fn old(program: &Path) -> std::path::PathBuf {
    program.with_extension("old.exe")
}

/// Deletes what the last update replaced, once it has finished closing.
#[cfg(windows)]
pub fn clean(program: &Path) {
    let old = old(program);
    for _ in 0..20 {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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

    fn latest(tag: &str, files: &[&str]) -> Vec<u8> {
        let assets: Vec<_> = files.iter().map(|name| json!({"name": name})).collect();
        serde_json::to_vec(&json!({"tag_name": tag, "draft": false, "assets": assets})).unwrap()
    }

    #[test]
    fn only_an_archive_for_this_system_is_an_update() {
        let zip = "aaru-0.2.0-windows-x64.zip";
        let tar = "aaru-0.2.0-linux-x64.tar.gz";
        let find = |files: &[&str], system| newer_in("0.1.3", &latest("v0.2.0", files), system);
        let all = [zip, tar];
        assert_eq!(find(&all, &WINDOWS).as_deref(), Some("0.2.0"));
        assert_eq!(find(&all, &LINUX).as_deref(), Some("0.2.0"));
        // The Linux archive could not be built.
        assert_eq!(find(&[zip], &WINDOWS).as_deref(), Some("0.2.0"));
        assert_eq!(find(&[zip], &LINUX), None);
        assert_eq!(newer_in("0.2.0", &latest("v0.2.0", &all), &LINUX), None);
    }

    #[test]
    fn an_unexpected_answer_is_no_update() {
        for other in [
            "",
            "<html>",
            "[]",
            r#"{"message":"Not Found"}"#,
            r#"{"tag_name":2,"assets":[]}"#,
            r#"{"tag_name":"v9.0.0"}"#,
        ] {
            assert_eq!(
                newer_in("0.1.3", other.as_bytes(), &WINDOWS),
                None,
                "{other}"
            );
        }
    }

    fn release(tag: &str, body: &str) -> serde_json::Value {
        json!({"tag_name": tag, "body": body})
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
    fn lists_every_published_version_with_its_date() {
        let mut dated = release("v0.1.9", "## What's new\nnine");
        dated["published_at"] = "2026-12-28T13:09:00Z".into();
        let mut draft = release("v0.3.0", "## What's new\nnot yet");
        draft["draft"] = true.into();
        draft["published_at"] = serde_json::Value::Null;
        let releases = [
            dated,
            draft,
            release("nightly", "## What's new\nno number"),
            release("v0.1.3", "Only fixes."),
            release("v0.1.10", "## What's new\nten"),
        ];
        let published = every_version(&serde_json::to_vec(&releases).unwrap()).unwrap();
        let numbers: Vec<_> = published.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers, [[0, 1, 10], [0, 1, 9], [0, 1, 3]]);
        assert_eq!(published[2].1, None);
        let nine = published[1].1.as_ref().unwrap();
        assert_eq!((&*nine.version, &*nine.text), ("0.1.9", "nine"));
        assert_eq!(nine.published, "2026-12-28T13:09:00Z".parse().ok());
        assert!(every_version(b"{}").is_err());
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

    const ZIP: &[u8] = include_bytes!("../../tests/update/aaru-0.2.0-windows-x64.zip");
    const ZIP_SIGNATURE: &[u8] =
        include_bytes!("../../tests/update/aaru-0.2.0-windows-x64.zip.asc");
    const TAR: &[u8] = include_bytes!("../../tests/update/aaru-0.2.0-linux-x64.tar.gz");
    const TAR_SIGNATURE: &[u8] =
        include_bytes!("../../tests/update/aaru-0.2.0-linux-x64.tar.gz.asc");
    /// Made with GPG for these files, then thrown away.
    const TEST_KEY: &[u8] = include_bytes!("../../tests/update/key.pgp");

    const ARCHIVES: [(System, &[u8], &[u8]); 2] =
        [(WINDOWS, ZIP, ZIP_SIGNATURE), (LINUX, TAR, TAR_SIGNATURE)];

    #[test]
    fn a_signed_archive_gives_its_program() {
        for (system, archive, signature) in &ARCHIVES {
            let program = open(system, "0.2.0", archive, signature, TEST_KEY).unwrap();
            assert_eq!(program, b"the new program");
        }
    }

    #[test]
    fn refuses_what_the_key_has_not_signed() {
        for (system, archive, signature) in &ARCHIVES {
            assert!(open(system, "0.2.0", archive, signature, RELEASE_KEY).is_err());
            assert!(open(system, "0.2.0", archive, b"", TEST_KEY).is_err());
            let mut changed = archive.to_vec();
            for i in [0, archive.len() / 2, archive.len() - 1] {
                changed[i] ^= 1;
                assert!(open(system, "0.2.0", &changed, signature, TEST_KEY).is_err());
                changed[i] ^= 1;
            }
        }
    }

    #[test]
    fn a_missing_file_is_not_a_failed_download() {
        assert!(is_missing(&ureq::Error::StatusCode(404).into()));
        assert!(!is_missing(&ureq::Error::StatusCode(503).into()));
        assert!(!is_missing(&ureq::Error::HostNotFound.into()));
        // How the app tells them apart.
        let error = open(&WINDOWS, "0.2.0", ZIP, b"", TEST_KEY).context(Refused);
        assert!(error.unwrap_err().is::<Refused>());
    }

    #[test]
    fn an_old_archive_cannot_pass_for_a_new_one() {
        for (system, archive, signature) in &ARCHIVES {
            assert!(open(system, "0.3.0", archive, signature, TEST_KEY).is_err());
        }
    }

    #[test]
    fn an_archive_cannot_pass_for_the_one_of_another_system() {
        assert!(open(&LINUX, "0.2.0", ZIP, ZIP_SIGNATURE, TEST_KEY).is_err());
        assert!(open(&WINDOWS, "0.2.0", TAR, TAR_SIGNATURE, TEST_KEY).is_err());
    }

    #[test]
    fn the_release_key_can_be_read() {
        let key = PacketParser::new(RELEASE_KEY).next();
        assert!(matches!(key, Some(Ok(Packet::PublicKey(_)))));
    }

    /// Not a test: a program that lasts, for the next one.
    #[test]
    #[ignore]
    fn sleep() {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }

    /// Neither system lets a running program be overwritten.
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
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(fs::write(&program, b"2").is_err(), "not running");
        install(&program, b"2").unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"2");
        assert!(running.try_wait().unwrap().is_none());
        running.kill().unwrap();
        running.wait().unwrap();
        #[cfg(windows)]
        clean(&program);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_new_program_can_be_started() {
        use std::os::unix::fs::PermissionsExt;

        let folder = std::env::temp_dir().join(format!("aaru-mode-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("aaru");
        fs::write(&program, "1").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        install(&program, b"2").unwrap();
        let mode = fs::metadata(&program).unwrap().permissions().mode();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(mode & 0o777, 0o755);
    }

    #[test]
    fn replaces_the_program_and_leaves_nothing_else() {
        let folder = std::env::temp_dir().join(format!("aaru-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("aaru.exe");
        fs::write(&program, "1").unwrap();
        install(&program, b"2").unwrap();
        // Without a restart in between.
        install(&program, b"3").unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"3");
        #[cfg(windows)]
        {
            assert_eq!(fs::read(old(&program)).unwrap(), b"2");
            clean(&program);
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        // The program is gone: nothing is left half done.
        fs::remove_file(&program).unwrap();
        assert!(install(&program, b"4").is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(&folder).unwrap();
    }
}
