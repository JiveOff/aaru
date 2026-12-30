//! What is asked to the site, and its list of routes.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::kinds::{Kinds, What};
use super::{API, SITE};

/// Which routes a list has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    #[default]
    Viewed,
    Recent,
    /// By the site's team.
    Verified,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Viewed, Self::Recent, Self::Verified];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Question {
    pub sort: Sort,
    /// In the titles. Empty: every route.
    pub words: String,
    /// Only the routes with this kind of points.
    pub with: Option<String>,
}

impl Question {
    /// `page`: from 1.
    pub(super) fn address(&self, page: usize) -> String {
        let sort = match self.sort {
            Sort::Viewed => "&sort=Views",
            Sort::Recent => "",
            Sort::Verified => "&verified=true",
        };
        let with = self.with.as_deref().map(escaped);
        let with = with.map_or(String::new(), |with| format!("&values={with}"));
        // Without words, what their site asks: the answer is already close.
        if self.words.is_empty() {
            format!("{API}/gateway/routes?page={page}&game=Genshin{with}{sort}")
        } else {
            let words = escaped(&self.words);
            format!("{API}/api/routes?page={page}&query={words}&game=Genshin{with}{sort}")
        }
    }
}

/// For an address.
fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            escaped.push(byte.into());
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    escaped
}

#[derive(Deserialize)]
pub(super) struct Answer<T> {
    data: T,
}

pub(super) fn data<T: serde::de::DeserializeOwned>(answer: &[u8]) -> Result<T> {
    let answer: Answer<T> = serde_json::from_slice(answer)?;
    Ok(answer.data)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Author {
    #[serde(rename = "displayName", default)]
    pub(super) name: String,
}

/// A route in a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    #[serde(rename = "_id")]
    pub id: String,
    pub title: String,
    #[serde(default)]
    author: Option<Author>,
    #[serde(default)]
    pub views: u64,
    #[serde(default)]
    pub verified: bool,
    /// The kinds of its points, in the order they come.
    #[serde(default)]
    pub values: Vec<String>,
    /// It changes with the route.
    #[serde(rename = "updatedAt", default)]
    pub updated: String,
}

impl Listed {
    pub fn author(&self) -> &str {
        self.author.as_ref().map_or("", |author| &author.name)
    }

    /// Its page on the site.
    pub fn address(&self) -> String {
        format!("{SITE}/route/{}", self.id)
    }

    /// Whether at least half of the kinds of points in it are these: many routes pass by a
    /// few slimes or flowers without being made for them.
    pub(super) fn is_for(&self, givers: &[String], kinds: &Kinds) -> bool {
        let is_gate = |value: &&String| kinds.get(*value).is_some_and(|k| k.what == What::Gate);
        let (wanted, others): (Vec<&String>, Vec<_>) = self
            .values
            .iter()
            .filter(|value| !is_gate(value))
            .partition(|value| givers.contains(value));
        !wanted.is_empty() && wanted.len() >= others.len()
    }

    /// The day of the last change, such as "2026-12-29".
    pub fn day(&self) -> &str {
        self.updated.get(..10).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Page {
    pub routes: Vec<Listed>,
    /// How many there are.
    #[serde(rename = "totalPages", default)]
    pub pages: usize,
    #[serde(rename = "totalDocuments", default)]
    pub total: usize,
}

pub(super) fn page(answer: &[u8]) -> Result<Page> {
    let mut page: Page = data(answer)?;
    page.routes.retain(|route| is_id(&route.id));
    for route in &mut page.routes {
        route.title = one_line(&route.title);
        if let Some(author) = &mut route.author {
            author.name = one_line(&author.name);
        }
    }
    Ok(page)
}

/// It goes into addresses and names of files.
pub(super) fn is_id(text: &str) -> bool {
    text.len() == 24 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split(char::is_whitespace).collect();
    let words = words.into_iter().filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}
