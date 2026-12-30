//! The keys that the game gets from its server to open its web pages.
//!
//! One of them opens the history of the account for about a day: it must never be logged,
//! saved, or sent anywhere but to the game's own web service.

use std::fmt;

use auto_artifactarium::matches_get_authkey_rsp;

use crate::protocol;

/// The page that the player opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Wishes,
    Feedback,
    /// Named by the game, and of no use to Aaru.
    Other(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct WebKey {
    key: String,
    chinese: bool,
}

impl fmt::Debug for WebKey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("WebKey(hidden)")
    }
}

impl WebKey {
    /// From a message of the server, if it gives a key.
    pub fn read(id: u16, message: &[u8]) -> Option<(Page, Self)> {
        // Nearly every message stops here.
        if !message.windows(5).any(|word| word == b"hk4e_") {
            return None;
        }
        let p = protocol::current();
        let mut inside = p.open(id, message).into_iter();
        let found = inside.find_map(|(_, message)| matches_get_authkey_rsp(message))?;
        let page = if found.auth_appid == p.web_key.wishes {
            Page::Wishes
        } else if found.auth_appid == p.web_key.feedback {
            Page::Feedback
        } else {
            Page::Other(found.auth_appid.clone())
        };
        let key = Self {
            key: found.authkey().to_owned(),
            chinese: found.game_biz == "hk4e_cn",
        };
        Some((page, key))
    }

    /// An address of the game's web service, key included. `path` starts with a slash.
    pub(crate) fn address(&self, path: &str) -> String {
        let host = if self.chinese {
            "public-operation-hk4e.mihoyo.com"
        } else {
            "public-operation-hk4e-sg.hoyoverse.com"
        };
        // The only signs of base64 that an address does not take as they are.
        let key = self.key.replace('+', "%2B").replace('/', "%2F");
        let key = key.replace('=', "%3D");
        format!("https://{host}{path}?authkey_ver=1&sign_type=2&authkey={key}")
    }

    #[cfg(test)]
    pub(crate) fn test(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            chinese: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(page: &str, key: &str) -> Vec<u8> {
        let mut message = vec![8, 1];
        for (field, text) in [(2, page), (3, "hk4e_global"), (4, key)] {
            message.push(field << 3 | 2);
            // Two bytes, whatever the length.
            message.extend([text.len() as u8 & 0x7f | 0x80, (text.len() >> 7) as u8]);
            message.extend(text.as_bytes());
        }
        message
    }

    #[test]
    fn tells_the_pages_apart() {
        let key = "ab+/".repeat(50) + "==";
        let page = |name| WebKey::read(1, &answer(name, &key)).map(|(page, _)| page);
        assert_eq!(page("webview_gacha"), Some(Page::Wishes));
        assert_eq!(page("csc"), Some(Page::Feedback));
        assert_eq!(page("ugc_login"), Some(Page::Other("ugc_login".into())));
        assert_eq!(WebKey::read(1, b"hk4e_global"), None);
    }

    #[test]
    fn the_key_only_goes_to_the_games_servers_and_never_shows() {
        let secret = "ab+/".repeat(50) + "==";
        let (_, key) = WebKey::read(1, &answer("csc", &secret)).unwrap();
        assert_eq!(format!("{key:?}"), "WebKey(hidden)");
        let expected = format!(
            "https://public-operation-hk4e-sg.hoyoverse.com/a?authkey_ver=1&sign_type=2&authkey={}%3D%3D",
            "ab%2B%2F".repeat(50)
        );
        assert_eq!(key.address("/a"), expected);
    }
}
