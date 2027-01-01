//! What installed this Aaru, when it is not Aaru itself. It is then the one that updates it, and
//! the one that removes it.

use std::path::Path;
use std::sync::OnceLock;

use crate::restart;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packager {
    /// The package manager of the system, whichever it is.
    System,
    Flatpak,
}

/// Where only package managers write. Not `/usr/local`, left to whoever manages the computer.
const PACKAGED: &[&str] = &["/usr", "/nix/store", "/gnu/store"];

/// `None`: Aaru updates itself. Looked at once: an update can replace the running program.
pub fn packager() -> Option<Packager> {
    static PACKAGER: OnceLock<Option<Packager>> = OnceLock::new();
    *PACKAGER.get_or_init(|| {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let program = restart::program().ok()?;
        let in_flatpak = Path::new("/.flatpak-info").exists();
        of(program, in_flatpak, is_of_root(program))
    })
}

/// From the place rather than from a build of its own: a package may hold the published program.
fn of(program: &Path, in_flatpak: bool, is_of_root: bool) -> Option<Packager> {
    if in_flatpak && program.starts_with("/app") {
        return Some(Packager::Flatpak);
    }
    let is_packaged = PACKAGED.iter().any(|folder| program.starts_with(folder))
        && !program.starts_with("/usr/local");
    // Packages go there too, but the player may have chosen it for Aaru.
    let is_in_opt = program.starts_with("/opt") && is_of_root;
    (is_packaged || is_in_opt).then_some(Packager::System)
}

#[cfg(unix)]
fn is_of_root(program: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    program.metadata().is_ok_and(|known| known.uid() == 0)
}

#[cfg(not(unix))]
fn is_of_root(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_package_manager_installed_is_left_to_it() {
        let found = |program: &str| of(Path::new(program), false, false);
        for packaged in [
            "/usr/bin/aaru",
            "/usr/lib/aaru/aaru",
            "/nix/store/abc-aaru-0.1.6/bin/aaru",
        ] {
            assert_eq!(found(packaged), Some(Packager::System), "{packaged}");
        }
        for own in [
            "/home/me/.local/share/Aaru/aaru",
            "/usr/local/bin/aaru",
            "/usrlocal/aaru",
            "/opt/Aaru/aaru",
            "/app/bin/aaru",
        ] {
            assert_eq!(found(own), None, "{own}");
        }
        let in_opt = of(Path::new("/opt/aaru/aaru"), false, true);
        assert_eq!(in_opt, Some(Packager::System));
    }

    /// Another Flatpak, such as an editor, can start an Aaru of the player.
    #[test]
    fn flatpak_only_updates_its_own() {
        let found = |program: &str| of(Path::new(program), true, false);
        assert_eq!(found("/app/bin/aaru"), Some(Packager::Flatpak));
        assert_eq!(found("/home/me/aaru/aaru"), None);
    }
}
