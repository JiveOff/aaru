//! Whether a newer version of Aaru is published on GitHub. Nothing is downloaded or
//! installed.

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Page of the latest release, for the user's browser.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");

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

/// Aaru only runs on Windows: elsewhere, it is only checked.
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

/// Exactly three numbers, as in "1.2.3".
fn numbers(version: &str) -> Option<[u32; 3]> {
    let numbers: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    numbers.ok()?.try_into().ok()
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
}
