//! `rules.toml`: what the game's formulas need and the file does not tell.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::file::{Ability, hash};
use crate::tables::Token;

pub(super) static RULES: LazyLock<Rules> =
    LazyLock::new(|| toml::from_str(include_str!("rules.toml")).expect("rules.toml is valid"));

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rules {
    pub tried: Vec<String>,
    pub unread: Vec<String>,
    pub replaced: Vec<Named>,
    pub follows: Vec<Follows>,
    pub untold: Vec<Untold>,
    pub base: Vec<Base>,
    pub elevation: Vec<Elevation>,
    pub raised: Vec<Raised>,
    pub launched: Vec<Launched>,
    pub allies: Vec<Allies>,
    pub spent: Vec<Spent>,
    pub bonus: Vec<Bonus>,
}

/// An ability, by its name or its number.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Named {
    Name(String),
    Hash(u64),
}

impl Named {
    pub fn is(&self, ability: &Ability) -> bool {
        ability.hash() == Some(self.hash())
    }

    fn hash(&self) -> u64 {
        match self {
            Self::Name(name) => hash(name),
            Self::Hash(hash) => *hash,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Follows {
    pub ability: Named,
    pub stat: String,
    pub ratio: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Untold {
    pub ability: Named,
    pub value: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Base {
    pub of: Vec<String>,
    pub reactions: Vec<String>,
    pub stat: String,
    pub share: f64,
    pub most: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Elevation {
    pub of: String,
    pub constellation: u32,
    pub reactions: Vec<String>,
    pub factor: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Raised {
    pub of: String,
    pub talent: String,
    pub by: u32,
    pub team: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Launched {
    pub of: String,
    pub abilities: Vec<Named>,
    pub after: Vec<String>,
    #[serde(default)]
    pub landed: bool,
    pub within: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Allies {
    pub params: Vec<String>,
    pub elements: Vec<String>,
    pub within: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spent {
    pub param: String,
    pub over: f64,
    pub most: BTreeMap<String, f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bonus {
    pub of: String,
    /// Four pieces of it.
    pub set: Option<String>,
    pub kind: String,
    pub element: Option<String>,
    /// Numbers, or `talent%number`.
    pub values: Vec<Token>,
    pub stopped_by: Option<String>,
    #[serde(default)]
    pub stopped_for: i64,
    pub started: Option<Started>,
    /// How many of these hits picks the value.
    pub counted: Option<Counted>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Started {
    pub skill: u64,
    pub lasts: i64,
    pub hits: usize,
    /// Tells the exact time, from this constellation on.
    pub buff: Named,
    pub constellation: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Counted {
    pub abilities: Vec<Named>,
    /// Before or after the start.
    pub around: i64,
}
