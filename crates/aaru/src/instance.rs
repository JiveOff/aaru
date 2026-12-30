//! One Aaru at a time: opened again while it runs, it shows the window of the first one,
//! which may be hidden in the notification area. Two of them would write the same files.

use std::cell::RefCell;

use system::Claim;

use crate::tray::Asked;

thread_local! {
    static CLAIM: RefCell<Option<Claim>> = const { RefCell::new(None) };
}

/// Call at launch. `false`: another one is running, and was asked to show itself. When the
/// system does not answer, better open twice than not at all.
pub fn claim() -> bool {
    match system::claim() {
        Ok(Some(claim)) => CLAIM.set(Some(claim)),
        Ok(None) => return false,
        Err(e) => eprintln!("cannot tell whether Aaru is already open: {e:#}"),
    }
    true
}

/// What the other ones asked since the last call: Aaru was opened again, or is being removed.
pub fn asked() -> Option<Asked> {
    CLAIM.with_borrow(|claim| claim.as_ref().and_then(Claim::asked))
}

/// Asks the running one to quit. `false`: there is none, or it does not listen.
pub fn ask_to_quit() -> bool {
    system::ask_to_quit()
}

/// First step of quitting: the next one to open must not rely on this one.
pub fn release() {
    CLAIM.set(None);
}

/// Two events with a name, that Windows deletes with their last owner: to show itself, and
/// to quit.
#[cfg(windows)]
mod system {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    use std::{io, ptr};

    use anyhow::{Context as _, Result};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
    };

    use crate::settings;
    use crate::tray::Asked;

    pub struct Claim {
        show: Event,
        quit: Event,
    }

    struct Event(HANDLE);

    pub fn claim() -> Result<Option<Claim>> {
        named(&name()?)
    }

    pub fn ask_to_quit() -> bool {
        name().is_ok_and(|name| ask_to_quit_named(&name))
    }

    fn name() -> Result<String> {
        // Another folder of data is another Aaru, as in tests.
        let mut folder = DefaultHasher::new();
        settings::file("")
            .context("no user folder")?
            .hash(&mut folder);
        Ok(format!("Local\\Aaru-{:016x}", folder.finish()))
    }

    pub(super) fn named(name: &str) -> Result<Option<Claim>> {
        let (show, first) = Event::new(name)?;
        if !first {
            show.set();
            return Ok(None);
        }
        let (quit, _) = Event::new(&to_quit(name))?;
        Ok(Some(Claim { show, quit }))
    }

    pub(super) fn ask_to_quit_named(name: &str) -> bool {
        let name = wide(&to_quit(name));
        // SAFETY: `name` ends with a zero and outlives the call.
        let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if event.is_null() {
            return false;
        }
        Event(event).set()
    }

    fn to_quit(name: &str) -> String {
        format!("{name}-quit")
    }

    fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain([0]).collect()
    }

    impl Claim {
        pub fn asked(&self) -> Option<Asked> {
            let show = self.show.is_set();
            if self.quit.is_set() {
                Some(Asked::Quit)
            } else {
                show.then_some(Asked::Open)
            }
        }
    }

    impl Event {
        /// Also whether it did not exist yet.
        fn new(name: &str) -> Result<(Self, bool)> {
            let name = wide(name);
            // SAFETY: `name` ends with a zero and outlives the call.
            let (event, error) = unsafe {
                let event = CreateEventW(ptr::null(), 0, 0, name.as_ptr());
                (event, GetLastError())
            };
            if event.is_null() {
                return Err(io::Error::from_raw_os_error(error.cast_signed()).into());
            }
            Ok((Self(event), error != ERROR_ALREADY_EXISTS))
        }

        fn set(&self) -> bool {
            // SAFETY: the event is ours until `self` goes.
            unsafe { SetEvent(self.0) != 0 }
        }

        /// Only once: the event goes back by itself.
        fn is_set(&self) -> bool {
            // SAFETY: as above. Without a delay, it only looks.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Event {
        fn drop(&mut self) {
            // SAFETY: not used after.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// A socket among the settings. Connecting is enough to have the window shown; one word asks
/// to quit.
#[cfg(unix)]
mod system {
    use std::fs;
    use std::io::{Read as _, Write as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use anyhow::{Context as _, Result};

    use crate::settings;
    use crate::tray::Asked;

    const QUIT: &[u8] = b"quit";

    pub struct Claim {
        socket: UnixListener,
        path: PathBuf,
    }

    pub fn claim() -> Result<Option<Claim>> {
        at(settings::file("aaru.sock").context("no user folder")?)
    }

    pub fn ask_to_quit() -> bool {
        settings::file("aaru.sock").is_some_and(|path| ask_to_quit_at(&path))
    }

    pub(super) fn ask_to_quit_at(path: &Path) -> bool {
        UnixStream::connect(path).is_ok_and(|mut socket| socket.write_all(QUIT).is_ok())
    }

    pub(super) fn at(path: PathBuf) -> Result<Option<Claim>> {
        if UnixStream::connect(&path).is_ok() {
            return Ok(None);
        }
        // Left by one that did not quit properly.
        let _ = fs::remove_file(&path);
        fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
        let socket = UnixListener::bind(&path).with_context(|| path.display().to_string())?;
        socket.set_nonblocking(true)?;
        Ok(Some(Claim { socket, path }))
    }

    impl Claim {
        pub fn asked(&self) -> Option<Asked> {
            let mut asked = None;
            while let Ok((other, _)) = self.socket.accept() {
                // The other one closes at once: this never waits that long.
                let _ = other.set_read_timeout(Some(Duration::from_millis(200)));
                let mut word = Vec::new();
                let _ = other.take(QUIT.len() as u64).read_to_end(&mut word);
                if word == QUIT {
                    return Some(Asked::Quit);
                }
                asked = Some(Asked::Open);
            }
            asked
        }
    }

    impl Drop for Claim {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::system::{ask_to_quit_at, at};
    use crate::tray::Asked;

    #[cfg(windows)]
    #[test]
    fn the_second_one_calls_the_first() {
        let name = format!("Local\\Aaru-test-{}", std::process::id());
        let claim = || super::system::named(&name).unwrap();
        let first = claim().unwrap();
        assert_eq!(first.asked(), None);
        assert!(claim().is_none());
        assert_eq!(first.asked(), Some(Asked::Open));
        assert_eq!(first.asked(), None);
        assert!(super::system::ask_to_quit_named(&name));
        assert_eq!(first.asked(), Some(Asked::Quit));
        assert_eq!(first.asked(), None);
        drop(first);
        assert!(!super::system::ask_to_quit_named(&name));
        assert!(claim().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn the_second_one_calls_the_first() {
        let folder = std::env::temp_dir().join(format!("aaru-instance-{}", std::process::id()));
        let path = folder.join("aaru.sock");
        let first = at(path.clone()).unwrap().unwrap();
        assert_eq!(first.asked(), None);
        assert!(at(path.clone()).unwrap().is_none());
        assert_eq!(first.asked(), Some(Asked::Open));
        assert_eq!(first.asked(), None);
        assert!(ask_to_quit_at(&path));
        assert_eq!(first.asked(), Some(Asked::Quit));
        assert_eq!(first.asked(), None);
        drop(first);
        assert!(!ask_to_quit_at(&path));
        // One that crashed leaves its file.
        std::fs::write(&path, "").unwrap();
        assert!(at(path).unwrap().is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
