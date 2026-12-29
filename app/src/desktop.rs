//! Linux: gives Aaru the right to read the network, its place in the applications menu, and
//! opens it with the computer.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

const ICON: &[u8] = include_bytes!("../assets/logo/aaru.svg");
/// What `pkexec` answers when its password window is closed, according to its manual.
const CLOSED: i32 = 126;
/// What it says instead with Plasma's window, under the same code as when no window can open.
const REFUSED: &str = "Not authorized";

/// Asks for the password in a window of the desktop. Blocks until it is answered; `false`
/// if it was closed. The right is for the next launch of the program.
pub fn allow(program: &Path) -> Result<bool> {
    // Not always in the PATH of the desktop.
    let setcap = ["/usr/sbin/setcap", "/usr/bin/setcap", "/sbin/setcap"]
        .into_iter()
        .find(|path| Path::new(path).exists())
        .unwrap_or("setcap");
    let asked = Command::new("pkexec")
        // Without a window to ask in, it would ask in a terminal that nobody looks at.
        .arg("--disable-internal-agent")
        .args([setcap, "cap_net_raw=ep"])
        .arg(program)
        // `REFUSED` is in English.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .context("starting pkexec")?;
    if !asked.status.success() {
        let said = String::from_utf8_lossy(&asked.stderr);
        if closed(asked.status.code(), &said) {
            return Ok(false);
        }
        bail!("pkexec setcap: {}: {}", asked.status, said.trim());
    }
    if let Err(e) = add_to_menu(program) {
        eprintln!("cannot add Aaru to the applications menu: {e:#}");
    }
    Ok(true)
}

fn closed(code: Option<i32>, said: &str) -> bool {
    code == Some(CLOSED) || said.contains(REFUSED)
}

/// Aaru keeps its right when its folder moves, but its menu entry would open nothing.
pub fn follow_move(program: &Path) {
    let Ok(data) = data_folder() else { return };
    let Ok(entry) = fs::read_to_string(entry_file(&data)) else {
        return;
    };
    if program_of(&entry).is_some_and(|path| !path.exists())
        && let Err(e) = add_to_menu(program)
    {
        eprintln!("cannot update the applications menu: {e:#}");
    }
}

fn program_of(entry: &str) -> Option<PathBuf> {
    let mut lines = entry.lines();
    let path = lines.find_map(|line| line.strip_prefix("TryExec="))?;
    Some(path.replace(r"\\", r"\").into())
}

/// The menu entry again, in the folder of what desktops open at login.
pub mod startup {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    use anyhow::{Context, Result};

    use crate::startup::HIDDEN;

    pub fn program() -> Result<Option<PathBuf>> {
        let entry = match fs::read_to_string(file()?) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            entry => entry?,
        };
        Ok(super::program_of(&entry).filter(|_| !turned_off(&entry)))
    }

    /// By the desktop's own settings.
    pub(super) fn turned_off(entry: &str) -> bool {
        let off = ["Hidden=true", "X-GNOME-Autostart-enabled=false"];
        entry.lines().any(|line| off.contains(&line.trim()))
    }

    pub fn add(program: &Path) -> Result<()> {
        let file = file()?;
        fs::create_dir_all(file.parent().context("no folder")?)?;
        fs::write(file, super::entry(program, &[HIDDEN])?)?;
        Ok(())
    }

    pub fn remove() -> Result<()> {
        match fs::remove_file(file()?) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn file() -> Result<PathBuf> {
        let folder = super::home_folder("XDG_CONFIG_HOME", ".config")?;
        Ok(folder.join("autostart/aaru.desktop"))
    }
}

fn add_to_menu(program: &Path) -> Result<()> {
    write(&data_folder()?, program)?;
    // Plasma does not see a new folder of icons until it restarts, unless it is told.
    let _ = Command::new("dbus-send")
        .args(["--session", "--type=signal", "/KIconLoader"])
        .args(["org.kde.KIconLoader.iconChanged", "int32:0"])
        .stderr(Stdio::null())
        .status();
    Ok(())
}

fn write(data: &Path, program: &Path) -> Result<()> {
    let icons = data.join("icons/hicolor/scalable/apps");
    fs::create_dir_all(&icons)?;
    fs::write(icons.join("aaru.svg"), ICON)?;
    let file = entry_file(data);
    fs::create_dir_all(data.join("applications"))?;
    // Plasma looks at the date of the folder: written in place, a new entry would go unseen.
    let new = file.with_extension("new");
    fs::write(&new, entry(program, &[])?)?;
    fs::rename(new, file)?;
    Ok(())
}

fn data_folder() -> Result<PathBuf> {
    home_folder("XDG_DATA_HOME", ".local/share")
}

fn home_folder(name: &str, usual: &str) -> Result<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute(name)
        .or_else(|| Some(absolute("HOME")?.join(usual)))
        .context("no home folder")
}

/// Its name is how Wayland finds the icon of the window: see `app_id`.
fn entry_file(data: &Path) -> PathBuf {
    data.join("applications/aaru.desktop")
}

fn entry(program: &Path, args: &[&str]) -> Result<String> {
    let program = program.to_str().context("the path is not in UTF-8")?;
    if program.contains(char::is_control) {
        bail!("a menu entry cannot hold this path");
    }
    // A value has its own escapes, and the command line has others inside.
    let value = program.replace('\\', r"\\");
    let mut command = String::new();
    for c in program.chars() {
        match c {
            '"' | '`' | '$' => command.extend([r"\\", c.encode_utf8(&mut [0; 4])]),
            '\\' => command.push_str(r"\\\\"),
            '%' => command.push_str("%%"),
            _ => command.push(c),
        }
    }
    let args: String = args.iter().map(|arg| format!(" {arg}")).collect();
    Ok(format!(
        "[Desktop Entry]
Type=Application
Name=Aaru
Comment=Combat statistics for Genshin Impact
Comment[fr]=Statistiques de combat pour Genshin Impact
TryExec={value}
Exec=\"{command}\"{args}
Icon=aaru
Categories=Game;Utility;
StartupWMClass=aaru
"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_is_not_a_missing_one() {
        // Seen with pkexec 128 and Plasma's window.
        let said = |why| format!("Error executing command as another user: {why}\n");
        assert!(closed(Some(127), &said("Not authorized")));
        assert!(closed(Some(126), ""));
        assert!(!closed(Some(127), &said("No authentication agent found.")));
    }

    #[test]
    fn a_strange_folder_stays_in_the_menu_entry() {
        let entry = entry(Path::new(r#"/home/a b/100% "$x"\y/aaru"#), &["--hidden"]).unwrap();
        assert!(entry.contains(r#"Exec="/home/a b/100%% \\"\\$x\\"\\\\y/aaru" --hidden"#));
        assert_eq!(
            program_of(&entry).unwrap(),
            Path::new(r#"/home/a b/100% "$x"\y/aaru"#)
        );
        assert!(!startup::turned_off(&entry));
        assert!(startup::turned_off(&format!("{entry}Hidden=true\n")));
        assert!(entry.contains("TryExec=/home/a b/100% \"$x\"\\\\y/aaru\n"));
        assert!(super::entry(Path::new("/home/a\nExec=b/aaru"), &[]).is_err());
    }

    #[test]
    fn writes_the_entry_and_its_icon() {
        let data = env::temp_dir().join(format!("aaru-menu-{}", std::process::id()));
        write(&data, Path::new("/opt/older/aaru")).unwrap();
        write(&data, Path::new("/opt/aaru")).unwrap();
        let files = fs::read_dir(data.join("applications")).unwrap().count();
        let entry = fs::read_to_string(entry_file(&data)).unwrap();
        let icon = fs::read(data.join("icons/hicolor/scalable/apps/aaru.svg")).unwrap();
        fs::remove_dir_all(&data).unwrap();
        assert_eq!(files, 1);
        assert!(entry.contains("Exec=\"/opt/aaru\"\n"));
        assert_eq!(icon, ICON);
    }
}
