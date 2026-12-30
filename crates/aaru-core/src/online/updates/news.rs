//! What changed in each version, from its release notes.

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::{VERSION, numbers};

/// What a version changed, in Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct News {
    pub version: String,
    pub published: Option<DateTime<Utc>>,
    pub text: String,
}

#[derive(Deserialize)]
pub(super) struct Release {
    pub(super) tag_name: String,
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

pub(super) fn news_between(before: &str, now: &str, releases: &[u8]) -> Option<Vec<News>> {
    let (before, now) = (numbers(before)?, numbers(now)?);
    let mut published = every_version(releases).ok()?;
    published.retain(|(number, _)| (before < *number) && (*number <= now));
    if published.first()?.0 != now {
        return None;
    }
    Some(published.into_iter().filter_map(|(_, news)| news).collect())
}

/// Every version, latest first, with its news if its notes have any.
pub(super) fn every_version(releases: &[u8]) -> Result<Vec<([u32; 3], Option<News>)>> {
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
pub(super) fn whats_new(notes: &str) -> Option<String> {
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
