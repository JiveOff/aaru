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

/// Whether the last `claim` is certain: no other Aaru can think that it is the first.
pub fn is_claimed() -> bool {
    CLAIM.with_borrow(Option::is_some)
}

/// After `folders` changed. `false`: another one is open there, and was asked to show itself.
/// The others still find this one until `work` is done: an older version knows one socket only.
#[cfg(unix)]
pub fn follow(work: impl FnOnce()) -> bool {
    go_on(system::follow(), work)
}

#[cfg(unix)]
fn go_on(claim: anyhow::Result<Option<Claim>>, work: impl FnOnce()) -> bool {
    match claim {
        Ok(Some(claim)) => {
            let before = CLAIM.replace(Some(claim));
            work();
            CLAIM.with_borrow_mut(|claim| {
                if let Some((claim, before)) = claim.as_mut().zip(before) {
                    claim.replace(before);
                }
            });
        }
        Ok(None) => {
            release();
            return false;
        }
        Err(e) => {
            eprintln!("cannot tell whether Aaru is already open: {e:#}");
            work();
        }
    }
    true
}

/// The events are named after the settings' folder, which stays the same.
#[cfg(windows)]
pub fn follow(work: impl FnOnce()) -> bool {
    work();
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

    use crate::folders;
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
        folders::config("")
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

/// A socket, in the folder that the system has for them. Connecting is enough to have the
/// window shown; one word asks to quit.
#[cfg(unix)]
mod system {
    use std::cell::Cell;
    use std::fs::{self, File};
    use std::io::{Read as _, Write as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use anyhow::{Context as _, Result};

    use crate::folders;
    use crate::tray::Asked;

    const QUIT: &[u8] = b"quit";

    pub struct Claim {
        socket: UnixListener,
        path: PathBuf,
        /// Of the one it replaced, which was not told yet.
        left: Cell<Option<Asked>>,
    }

    pub fn claim() -> Result<Option<Claim>> {
        let socket = folders::socket().context("no user folder")?;
        unless_older(folders::older_socket().as_deref(), socket)
    }

    /// Without the old socket: it is the one that this Aaru still has.
    pub fn follow() -> Result<Option<Claim>> {
        at(folders::socket().context("no user folder")?)
    }

    /// Each one that is open, whichever folders it uses.
    pub fn ask_to_quit() -> bool {
        let layouts = folders::layouts();
        let asked = layouts.iter().filter(|it| ask_to_quit_at(&it.socket));
        asked.count() > 0
    }

    /// An older version only knows its own socket.
    pub(super) fn unless_older(older: Option<&Path>, socket: PathBuf) -> Result<Option<Claim>> {
        if let Some(older) = older {
            let _alone = alone_in(older);
            if is_answered(older) {
                return Ok(None);
            }
        }
        at(socket)
    }

    pub(super) fn ask_to_quit_at(path: &Path) -> bool {
        UnixStream::connect(path).is_ok_and(|mut socket| socket.write_all(QUIT).is_ok())
    }

    pub(super) fn at(path: PathBuf) -> Result<Option<Claim>> {
        folders::create(path.parent().unwrap_or(Path::new("/")))?;
        let _alone = alone_in(&path);
        if is_answered(&path) {
            return Ok(None);
        }
        let socket = UnixListener::bind(&path).with_context(|| path.display().to_string())?;
        socket.set_nonblocking(true)?;
        Ok(Some(Claim {
            socket,
            path,
            left: Cell::default(),
        }))
    }

    /// Two that open together would each delete the socket of the other, and both be the first.
    /// Lasts as long as what this returns. Without an answer, better go on.
    fn alone_in(path: &Path) -> Option<File> {
        let folder = File::open(path.parent()?).ok()?;
        folder.lock().ok()?;
        Some(folder)
    }

    fn is_answered(path: &Path) -> bool {
        if UnixStream::connect(path).is_ok() {
            return true;
        }
        // Left by one that did not quit properly.
        let _ = fs::remove_file(path);
        false
    }

    impl Claim {
        /// What was asked of `before` is not lost with it.
        pub fn replace(&mut self, mut before: Self) {
            // First, so that nobody can ask it anything after it is read.
            let _ = fs::remove_file(std::mem::take(&mut before.path));
            self.left = Cell::new(before.asked());
        }

        pub fn asked(&self) -> Option<Asked> {
            let mut asked = self.left.take();
            if asked == Some(Asked::Quit) {
                return asked;
            }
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
    use super::system::{ask_to_quit_at, at, unless_older};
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

    #[cfg(unix)]
    #[test]
    fn an_older_one_is_called_too() {
        let folder = std::env::temp_dir().join(format!("aaru-older-{}", std::process::id()));
        let (old, new) = (folder.join("old/aaru.sock"), folder.join("new/1.sock"));
        let claim = || unless_older(Some(&old), new.clone()).unwrap();
        let older = at(old.clone()).unwrap().unwrap();
        assert!(claim().is_none());
        assert_eq!(older.asked(), Some(Asked::Open));
        assert!(!new.exists());
        drop(older);
        // One that crashed leaves its file, which would keep the old folder from going.
        std::fs::write(&old, "").unwrap();
        let first = claim().unwrap();
        assert!(!old.exists());
        assert!(claim().is_none());
        assert_eq!(first.asked(), Some(Asked::Open));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn what_is_asked_while_the_folders_change_is_not_lost() {
        use std::os::unix::net::UnixStream;

        let folder = std::env::temp_dir().join(format!("aaru-change-{}", std::process::id()));
        let (old, new) = (folder.join("old.sock"), folder.join("new.sock"));
        let show = |path| drop(UnixStream::connect(path).unwrap());
        let quit = |path| assert!(ask_to_quit_at(path));
        for (on_old, on_new, asked) in [
            (None, None, None),
            (Some(Asked::Open), None, Some(Asked::Open)),
            (Some(Asked::Quit), None, Some(Asked::Quit)),
            (None, Some(Asked::Open), Some(Asked::Open)),
            (Some(Asked::Open), Some(Asked::Quit), Some(Asked::Quit)),
            (Some(Asked::Quit), Some(Asked::Open), Some(Asked::Quit)),
        ] {
            super::CLAIM.set(at(old.clone()).unwrap());
            let goes_on = super::go_on(at(new.clone()), || {
                for (path, asked) in [(&old, on_old), (&new, on_new)] {
                    match asked {
                        Some(Asked::Open) => show(path),
                        Some(Asked::Quit) => quit(path),
                        None => assert!(path.exists()),
                    }
                }
            });
            assert!(goes_on);
            assert!(!old.exists());
            assert_eq!(super::asked(), asked, "{on_old:?}, {on_new:?}");
            super::release();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn only_one_is_the_first_of_those_opened_together() {
        let folder = std::env::temp_dir().join(format!("aaru-together-{}", std::process::id()));
        for round in 0..50 {
            let path = folder.join(format!("{round}.sock"));
            let start = std::sync::Barrier::new(4);
            let open = || {
                start.wait();
                at(path.clone()).unwrap()
            };
            let claims: Vec<_> = std::thread::scope(|scope| {
                let all = [(); 4].map(|()| scope.spawn(open));
                all.into_iter().map(|one| one.join().unwrap()).collect()
            });
            assert_eq!(claims.iter().flatten().count(), 1);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_of_the_socket_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = std::env::temp_dir().join(format!("aaru-run-{}", std::process::id()));
        let _claim = at(folder.join("1.sock")).unwrap();
        let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(mode & 0o777, 0o700);
    }
}
