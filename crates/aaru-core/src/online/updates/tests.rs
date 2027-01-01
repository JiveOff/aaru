use std::fs;

use anyhow::Context;
use pgp::packet::{Packet, PacketParser};
use serde_json::json;

#[cfg(windows)]
use super::install::old;
use super::install::{RELEASE_KEY, is_missing, open};
use super::news::{every_version, news_between, whats_new};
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
fn reads_the_version_in_the_address_of_its_page() {
    let page = format!("{REPOSITORY}/releases/tag/v0.2.0");
    assert_eq!(tag_of(&page), Some("v0.2.0"));
    for other in [
        ALL_PAGE,
        "https://github.com/login",
        "https://example.com/releases/tag/v0.2.0",
    ] {
        assert_eq!(tag_of(other), None, "{other}");
    }
}

/// Asks GitHub for real.
#[test]
#[ignore]
fn finds_the_latest_version_without_the_api() {
    for system in [WINDOWS, LINUX] {
        assert!(newer_on_page("0.1.0", &system).unwrap().is_some());
        assert_eq!(newer_on_page("999.0.0", &system).unwrap(), None);
    }
    assert!(!super::install::has_signature(&WINDOWS, "999.0.0").unwrap());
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

const ZIP: &[u8] = include_bytes!("../../../tests/update/aaru-0.2.0-windows-x64.zip");

const ZIP_SIGNATURE: &[u8] = include_bytes!("../../../tests/update/aaru-0.2.0-windows-x64.zip.asc");

const TAR: &[u8] = include_bytes!("../../../tests/update/aaru-0.2.0-linux-x64.tar.gz");

const TAR_SIGNATURE: &[u8] =
    include_bytes!("../../../tests/update/aaru-0.2.0-linux-x64.tar.gz.asc");

const TEST_KEY: &[u8] = include_bytes!("../../../tests/update/key.pgp");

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
        .args(["--ignored", "--exact", "online::updates::tests::sleep"])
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

/// As an antivirus does with a program that was just written.
#[cfg(windows)]
#[test]
fn waits_for_a_program_that_reads_the_new_one() {
    use std::os::windows::fs::OpenOptionsExt;
    use std::thread;
    use std::time::Duration;

    const FILE_SHARE_READ: u32 = 1;

    let folder = std::env::temp_dir().join(format!("aaru-held-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("aaru.exe");
    fs::write(&program, "1").unwrap();
    let new = super::install::part(&program);
    fs::write(&new, "2").unwrap();
    let mut reading = fs::OpenOptions::new();
    reading.read(true).share_mode(FILE_SHARE_READ);
    let held = reading.open(&new).unwrap();
    assert!(fs::rename(&new, folder.join("other.exe")).is_err());
    let reader = thread::spawn(move || {
        thread::sleep(Duration::from_secs(2));
        drop(held);
    });
    super::install::replace(&program, &new).unwrap();
    reader.join().unwrap();
    assert_eq!(fs::read(&program).unwrap(), b"2");
    // Left by an update that failed.
    fs::write(&new, "3").unwrap();
    clean(&program);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(&folder).unwrap();
}
