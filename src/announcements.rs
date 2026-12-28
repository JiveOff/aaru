//! News about Aaru, shown at the top of the window. Antoine writes it as an issue of
//! this repository with the label "announcement", and closes the issue to take it down.
//!
//! Anyone can open an issue: only his are read, and only as plain text.

use anyhow::Result;
use serde::Deserialize;

use crate::lang::Lang;
use crate::updates;

/// Antoine's account on GitHub. The name can change hands, not the number.
const AUTHOR: &str = "JiveOff";
const AUTHOR_ID: u64 = 24_374_817;
const LABEL: &str = "announcement";
/// Fields of `.github/ISSUE_TEMPLATE/4-announcement.yml`, as GitHub writes them in the
/// issue.
const FRENCH: &str = "French";
const FIXED_IN: &str = "Fixed in Aaru";
/// What GitHub writes for a field left empty.
const EMPTY: &str = "_No response_";
/// About two lines of the window.
const MAX_LENGTH: usize = 240;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announcement {
    /// The issue's number.
    pub number: u64,
    english: String,
    french: Option<String>,
}

impl Announcement {
    /// In English if there is no other.
    pub fn text(&self, lang: Lang) -> &str {
        match (lang, &self.french) {
            (Lang::French, Some(french)) => french,
            _ => &self.english,
        }
    }

    /// Where to read more. Never an address given by the answer.
    pub fn page(&self) -> String {
        format!("{}/issues/{}", env!("CARGO_PKG_REPOSITORY"), self.number)
    }
}

/// The announcement to show now, if there is one. The request holds nothing about the
/// user, not even the version they have.
pub fn ask() -> Result<Option<Announcement>> {
    let repository = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/");
    let issues = crate::web::download(&format!(
        "https://api.github.com/repos/{repository}/issues\
         ?state=open&labels={LABEL}&creator={AUTHOR}&per_page=10"
    ))?;
    latest(&issues, updates::VERSION)
}

#[derive(Deserialize)]
struct Issue {
    number: u64,
    title: String,
    body: Option<String>,
    state: String,
    user: User,
    labels: Vec<Label>,
    /// Pull requests are in the same list.
    pull_request: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct User {
    id: u64,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

/// The newest of these issues that is an announcement for this version of Aaru. The
/// request already asks for the right ones: this does not rely on it.
fn latest(issues: &[u8], version: &str) -> Result<Option<Announcement>> {
    let issues: Vec<Issue> = serde_json::from_slice(issues)?;
    let shown = issues.into_iter().filter(|issue| {
        issue.user.id == AUTHOR_ID
            && issue.state == "open"
            && issue.pull_request.is_none()
            && issue.labels.iter().any(|label| label.name == LABEL)
    });
    let shown = shown.filter_map(|issue| {
        let body = issue.body.as_deref().unwrap_or_default();
        let fixed = field(body, FIXED_IN).is_some_and(|fixed| updates::reached(version, &fixed));
        let english = plain(&issue.title);
        (!fixed && !english.is_empty()).then(|| Announcement {
            number: issue.number,
            english,
            french: field(body, FRENCH),
        })
    });
    Ok(shown.max_by_key(|announcement| announcement.number))
}

/// What was written in this field of the form.
fn field(body: &str, name: &str) -> Option<String> {
    let mut lines = body.lines().map(str::trim);
    lines.find(|line| line.strip_prefix("### ") == Some(name))?;
    let line = lines.find(|line| !line.is_empty())?;
    let text = plain(line);
    (!line.starts_with("### ") && line != EMPTY && !text.is_empty()).then_some(text)
}

/// One line without invisible characters, which could change how the rest reads.
fn plain(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let visible: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| !hidden(c))
        .collect();
    let words: Vec<&str> = visible.split_whitespace().collect();
    let line = words.join(" ");
    if line.chars().count() <= MAX_LENGTH {
        return line;
    }
    let cut: String = line.chars().take(MAX_LENGTH - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const BODY: &str = "### French\r\n\r\nGenshin 7.4 est sorti.\r\n\r\n\
                        ### Fixed in Aaru\r\n\r\n0.2.0\r\n\r\n### Details\r\n\r\nWorks: fights.";

    /// As GitHub answers, without what is not read.
    fn issue(number: u64) -> Value {
        json!({
            "number": number,
            "title": "Genshin 7.4 is out.",
            "body": BODY,
            "state": "open",
            "html_url": "https://example.com",
            "user": {"login": "JiveOff", "id": AUTHOR_ID},
            "labels": [{"name": "bug"}, {"name": "announcement"}],
        })
    }

    fn read(issues: &[Value]) -> Option<Announcement> {
        latest(&serde_json::to_vec(issues).unwrap(), "0.1.2").unwrap()
    }

    #[test]
    fn reads_the_form() {
        let found = read(&[issue(71)]).unwrap();
        assert_eq!(found.text(Lang::English), "Genshin 7.4 is out.");
        assert_eq!(found.text(Lang::French), "Genshin 7.4 est sorti.");
        assert_eq!(found.page(), "https://github.com/JiveOff/aaru/issues/71");
    }

    /// Whoever opens an issue, whatever its label and the name on it.
    #[test]
    fn only_antoine_announces() {
        let mut other = issue(72);
        other["user"]["id"] = json!(1);
        assert_eq!(read(std::slice::from_ref(&other)), None);
        assert_eq!(read(&[other, issue(71)]).unwrap().number, 71);
    }

    #[test]
    fn other_issues_are_not_announcements() {
        for (key, value) in [
            ("labels", json!([{"name": "bug"}])),
            ("state", json!("closed")),
            ("pull_request", json!({})),
            ("title", json!(" \u{200b} ")),
        ] {
            let mut other = issue(71);
            other[key] = value;
            assert_eq!(read(&[other]), None, "{key}");
        }
    }

    #[test]
    fn the_newest_one_wins() {
        let found = read(&[issue(70), issue(75), issue(71)]);
        assert_eq!(found.unwrap().number, 75);
    }

    #[test]
    fn gone_once_the_version_that_fixes_it_is_installed() {
        let issues = serde_json::to_vec(&[issue(71)]).unwrap();
        for (version, shown) in [("0.1.9", true), ("0.2.0", false), ("0.10.0", false)] {
            let found = latest(&issues, version).unwrap();
            assert_eq!(found.is_some(), shown, "{version}");
        }
    }

    #[test]
    fn empty_fields_are_left_out() {
        for body in [
            json!(null),
            json!("Just some text."),
            json!("### French\n\n_No response_\n\n### Fixed in Aaru\n\n_No response_"),
            json!("### French\n\n### Fixed in Aaru\n\nsoon"),
        ] {
            let mut issue = issue(71);
            issue["body"] = body;
            let found = read(&[issue]).unwrap();
            assert_eq!(found.text(Lang::French), "Genshin 7.4 is out.");
        }
    }

    #[test]
    fn an_unexpected_answer_is_an_error() {
        for answer in [
            "",
            "<html>",
            r#"{"message":"rate limit"}"#,
            r#"[{"number":1}]"#,
        ] {
            assert!(latest(answer.as_bytes(), "0.1.2").is_err(), "{answer}");
        }
        assert_eq!(latest(b"[]", "0.1.2").unwrap(), None);
    }

    #[test]
    fn one_plain_line() {
        assert_eq!(plain(" a\u{202e}b \n\t c\u{0} "), "ab c");
        let long = plain(&"é".repeat(300));
        assert_eq!(long.chars().count(), MAX_LENGTH);
        assert!(long.ends_with('…'));
    }
}
