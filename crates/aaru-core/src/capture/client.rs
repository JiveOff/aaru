//! Which version of the game is running, and whether Aaru knows it.

use auto_artifactarium::matches_client_version;

use crate::capture::health::NO_KEY;
use crate::protocol;

/// A game more recent than the packet numbers in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Newer {
    Version(u32, u32),
    /// So recent that nothing of it can be read, not even its version.
    Unreadable,
}

/// The game's version, such as (7, 3), in the message it logs in with. Recognised by its
/// shape: its command ID may have changed too.
pub fn version(message: &[u8]) -> Option<(u32, u32)> {
    read(&matches_client_version(message)?)
}

/// "OSRELWin7.3.0_R1_S2_D3" -> (7, 3)
fn read(version: &str) -> Option<(u32, u32)> {
    let numbers = version.split('_').next()?;
    let numbers = numbers.trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut numbers = numbers.split('.').map(str::parse);
    Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
}

pub fn newer(version: (u32, u32)) -> Option<Newer> {
    (version > protocol::current().game).then_some(Newer::Version(version.0, version.1))
}

/// Whether this key error comes from a game more recent than the keys. The others happen
/// now and then with any version.
pub fn is_unknown(key_error: &str) -> bool {
    key_error == NO_KEY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_the_game_logs_in_with() {
        let version_of = |text: &str| {
            // Field 7 of a message, as text.
            let mut message = vec![7 << 3 | 2, text.len() as u8];
            message.extend(text.as_bytes());
            version(&message)
        };
        assert_eq!(version_of("OSRELWin7.4.0_R1_S2_D3"), Some((7, 4)));
        assert_eq!(version_of("CNRELWin10.12.0_R1_S2_D3"), Some((10, 12)));
        assert_eq!(version_of("OSRELWin7.4.0"), None);
        assert_eq!(version_of("7.4.0"), None);
        assert_eq!(version(&[]), None);
    }

    #[test]
    fn only_a_later_game_is_newer() {
        let (major, minor) = protocol::current().game;
        assert_eq!(newer((major, minor)), None);
        assert_eq!(newer((major - 1, minor + 1)), None);
        let next = newer((major, minor + 1));
        assert_eq!(next, Some(Newer::Version(major, minor + 1)));
        assert!(newer((major + 1, 0)).is_some());
    }
}
