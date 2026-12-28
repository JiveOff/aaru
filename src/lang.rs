//! Languages for names and for the application.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
}

impl Lang {
    /// The one Windows is displayed in, or English if Aaru does not speak it.
    #[cfg(windows)]
    pub fn system() -> Self {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

        // SAFETY: takes nothing and only returns a number.
        Self::of_windows(unsafe { GetUserDefaultUILanguage() })
    }

    /// Aaru only runs on Windows: elsewhere, it is only checked.
    #[cfg(not(windows))]
    pub fn system() -> Self {
        Self::default()
    }

    /// Windows numbers languages with their country: 0x040c is French from France,
    /// 0x0c0c from Canada. The language alone is in the last ten bits.
    #[cfg(any(windows, test))]
    fn of_windows(id: u16) -> Self {
        match id & 0x3ff {
            0x0c => Self::French,
            _ => Self::English,
        }
    }

    pub const ALL: [Self; 2] = [Self::English, Self::French];

    /// Its name in the language itself.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::French => "Français",
        }
    }

    /// Its folder in `data/`.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::French => "fr",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_language_of_windows() {
        // France, Canada, Belgium, Switzerland.
        for id in [0x040c, 0x0c0c, 0x080c, 0x100c] {
            assert_eq!(Lang::of_windows(id), Lang::French, "{id:#x}");
        }
        // American, British, German, Japanese.
        for id in [0x0409, 0x0809, 0x0407, 0x0411] {
            assert_eq!(Lang::of_windows(id), Lang::English, "{id:#x}");
        }
    }
}
