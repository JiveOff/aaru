//! What Aaru uses, and who to thank: `data/credits.toml`.

use std::sync::LazyLock;

use serde::Deserialize;

use crate::lang::Lang;

static CREDITS: LazyLock<Credits> = LazyLock::new(|| {
    toml::from_str(include_str!("../data/credits.toml")).expect("data/credits.toml")
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credits {
    /// Reading the game's packets.
    pub game: Vec<Credit>,
    pub data: Vec<Credit>,
    /// Tools that Aaru exchanges files with, or learned from.
    pub tools: Vec<Credit>,
    pub libraries: Vec<Credit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credit {
    pub name: String,
    pub by: String,
    pub url: String,
    /// None: the project states none.
    pub license: Option<String>,
    /// What comes from it in the repository, for NOTICE.md.
    pub files: Option<String>,
    en: String,
    fr: String,
}

impl Credits {
    pub fn get() -> &'static Self {
        &CREDITS
    }
}

impl Credit {
    /// What Aaru owes it.
    pub fn role(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.en,
            Lang::French => &self.fr,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_says_the_same() {
        let Credits {
            game,
            data,
            tools,
            libraries,
        } = Credits::get();
        let mut table = String::from("| What | By | Where | License |\n|---|---|---|---|\n");
        for credit in [game, data, tools, libraries].into_iter().flatten() {
            assert!(credit.url.starts_with("https://"), "{}", credit.url);
            table += &format!(
                "| [{}]({}) | {} | {} | {} |\n",
                credit.name,
                credit.url,
                credit.by,
                credit.files.as_deref().unwrap_or("thanks only"),
                credit.license.as_deref().unwrap_or("none found"),
            );
        }
        // Git may have changed the line endings on Windows.
        let notice = include_str!("../NOTICE.md").replace("\r\n", "\n");
        assert!(notice.contains(&table), "to paste in NOTICE.md:\n\n{table}");
    }
}
