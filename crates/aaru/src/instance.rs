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

/// Whether the last `claim` is certain: no other Aaru can think that it is the first. On Unix,
/// where the file system refuses locks, two that open at the same instant still could.
pub fn is_claimed() -> bool {
    CLAIM.with_borrow(Option::is_some)
}

/// Call once `folders` are settled, even if they did not change. `false`: another one is open
/// there, and was asked to show itself. Until `work` is done, no other one can start, and this
/// one still answers where it did.
#[cfg(unix)]
pub fn follow(work: impl FnOnce()) -> bool {
    CLAIM.with_borrow_mut(|claim| system::follow(claim, work))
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

/// A lock on the folder of the data tells who is the first, wherever its socket is. It goes with
/// the process, and programs that Aaru starts do not get it. The socket only carries messages:
/// connecting is enough to have the window shown; one word asks to quit.
#[cfg(unix)]
mod system {
    use std::cell::Cell;
    use std::fs::{self, File, TryLockError};
    use std::io::{Read as _, Write as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use std::{mem, thread};

    use anyhow::{Context as _, Result};

    use crate::folders::{self, Folders};
    use crate::tray::Asked;

    const QUIT: &[u8] = b"quit";

    /// From its lock to its socket, the first one cannot answer yet.
    const TO_ANSWER: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 1000 });

    /// The order matters, since they go in this one: whoever gets the lock must not find the
    /// socket of the one that is leaving, and give way to it.
    #[derive(Default)]
    pub struct Claim {
        link: Option<Link>,
        socket: Option<Socket>,
        /// The one of the folders used before, until the change is over.
        before: Option<Socket>,
        locks: Vec<Lock>,
        /// What was asked there, and was not told yet.
        left: Cell<Option<Asked>>,
        /// Where the socket is, or could not be made.
        entered: Option<PathBuf>,
    }

    struct Lock {
        folder: PathBuf,
        _file: File,
    }

    impl Lock {
        fn is_of(&self, folder: &Path) -> bool {
            folders::is_same(&self.folder, folder).unwrap_or(false)
        }
    }

    struct Socket {
        listener: UnixListener,
        path: PathBuf,
    }

    /// An older version only knows the socket of the old folder. This leads it to the one in use,
    /// and goes with `folders::links`.
    struct Link {
        path: PathBuf,
        to: PathBuf,
    }

    impl Link {
        /// `None`: there is no old folder, or something else is there.
        fn make(path: &Path, to: &Path) -> Option<Self> {
            std::os::unix::fs::symlink(to, path).ok()?;
            Some(Self {
                path: path.into(),
                to: to.into(),
            })
        }
    }

    impl Drop for Link {
        fn drop(&mut self) {
            if fs::read_link(&self.path).is_ok_and(|to| to == self.to) {
                let _ = fs::remove_file(&self.path);
            }
        }
    }

    pub fn claim() -> Result<Option<Claim>> {
        let used = folders::used().context("no user folder")?;
        claim_among(&folders::layouts(), &used)
    }

    pub fn follow(claim: &mut Option<Claim>, work: impl FnOnce()) -> bool {
        let Some(used) = folders::used() else {
            work();
            return true;
        };
        change(claim, &folders::layouts(), &used, work)
    }

    /// Each one that is open, whichever folders it uses.
    pub fn ask_to_quit() -> bool {
        let layouts = folders::layouts();
        let asked = layouts.iter().filter(|it| ask_to_quit_at(&it.socket));
        asked.count() > 0
    }

    pub(super) fn ask_to_quit_at(path: &Path) -> bool {
        UnixStream::connect(path).is_ok_and(|mut socket| socket.write_all(QUIT).is_ok())
    }

    /// The old folder first, and until `change`, whichever is used: what is there decides which
    /// one it is, and two cannot decide at once.
    pub(super) fn claim_among(layouts: &[Folders], used: &Folders) -> Result<Option<Claim>> {
        let mut claim = Claim::default();
        let old = layouts.iter().find(|it| it.is_single() && *it != used);
        if let Some(old) = old {
            // An older version has no lock, only this socket.
            if !claim.lock(&old.data, layouts) || is_answered(&old.socket) {
                return Ok(None);
            }
        }
        if !claim.enter(layouts, used)? {
            return Ok(None);
        }
        claim.lead_older(layouts, used);
        Ok(Some(claim))
    }

    /// The new lock and socket come before the old ones go.
    pub(super) fn change(
        claim: &mut Option<Claim>,
        layouts: &[Folders],
        used: &Folders,
        work: impl FnOnce(),
    ) -> bool {
        let mut changing = claim.take().unwrap_or_default();
        if used.is_single() {
            // It would find itself through it.
            changing.link = None;
        }
        match changing.enter(layouts, used) {
            Ok(true) => {}
            Ok(false) => return false,
            Err(e) => eprintln!("cannot tell whether Aaru is already open: {e:#}"),
        }
        work();
        changing.leave_others(used);
        changing.lead_older(layouts, used);
        let is_claim = !changing.locks.is_empty() || changing.socket.is_some();
        *claim = is_claim.then_some(changing);
        true
    }

    impl Claim {
        /// `false`: another one is there, and was asked to show itself.
        fn enter(&mut self, layouts: &[Folders], used: &Folders) -> Result<bool> {
            if self.entered.as_ref() == Some(&used.socket) {
                return Ok(true);
            }
            // If it fails, the socket will tell.
            let _ = folders::create(&used.data);
            if !self.lock(&used.data, layouts) {
                return Ok(false);
            }
            match Socket::open(&used.socket) {
                Ok(None) => return Ok(false),
                Ok(Some(socket)) => self.before = self.socket.replace(socket),
                Err(e) if self.has(&used.data) => {
                    eprintln!("Aaru may not show itself when opened again: {e:#}");
                }
                Err(e) => return Err(e),
            }
            self.entered = Some(used.socket.clone());
            Ok(true)
        }

        fn has(&self, folder: &Path) -> bool {
            self.locks.iter().any(|lock| lock.is_of(folder))
        }

        /// `false`: another one has it. Where nothing can be locked, the socket alone decides.
        fn lock(&mut self, folder: &Path, layouts: &[Folders]) -> bool {
            // Both layouts can lead to one folder, which would refuse a second lock.
            if self.has(folder) {
                return true;
            }
            let Ok(file) = File::open(folder) else {
                return true;
            };
            let since = Instant::now();
            loop {
                match file.try_lock() {
                    Ok(()) => break,
                    Err(TryLockError::Error(_)) => return true,
                    Err(TryLockError::WouldBlock) => {}
                }
                if self.calls_another(layouts) {
                    return false;
                }
                if since.elapsed() > TO_ANSWER {
                    eprintln!("Aaru is already open, but cannot be asked to show itself");
                    return false;
                }
                thread::sleep(Duration::from_millis(20));
            }
            self.locks.push(Lock {
                folder: folder.into(),
                _file: file,
            });
            true
        }

        fn calls_another(&self, layouts: &[Folders]) -> bool {
            let own = self.socket.as_ref().map(|socket| &socket.path);
            let mut others = layouts.iter().filter(|it| Some(&it.socket) != own);
            others.any(|it| UnixStream::connect(&it.socket).is_ok())
        }

        /// The socket before the lock, as in `Claim`. If this one still answers in the folder of
        /// before, for want of a new socket, it keeps that lock too.
        fn leave_others(&mut self, used: &Folders) {
            if let Some(before) = self.before.take() {
                self.left = Cell::new(before.close());
            }
            let answers_before = |socket: &Socket| socket.path != used.socket;
            if !self.socket.as_ref().is_some_and(answers_before) {
                self.locks.retain(|lock| lock.is_of(&used.data));
            }
        }

        /// Once the socket of the old folder is free.
        fn lead_older(&mut self, layouts: &[Folders], used: &Folders) {
            let answers = self
                .socket
                .as_ref()
                .is_some_and(|it| it.path == used.socket);
            if self.link.is_some() || !answers || used.is_single() {
                return;
            }
            let old = layouts.iter().find(|it| it.is_single());
            self.link = old.and_then(|old| Link::make(&old.socket, &used.socket));
        }

        pub fn asked(&self) -> Option<Asked> {
            let now = self.socket.as_ref().and_then(Socket::asked);
            let left = self.left.take();
            if left == Some(Asked::Quit) {
                return left;
            }
            now.or(left)
        }
    }

    impl Socket {
        /// `None`: another one answers there, and was asked to show itself.
        fn open(path: &Path) -> Result<Option<Self>> {
            folders::create(path.parent().unwrap_or(Path::new("/")))?;
            if is_answered(path) {
                return Ok(None);
            }
            let listener = UnixListener::bind(path).with_context(|| path.display().to_string())?;
            listener.set_nonblocking(true)?;
            Ok(Some(Self {
                listener,
                path: path.into(),
            }))
        }

        /// What was asked until the end.
        fn close(mut self) -> Option<Asked> {
            // First, so that nobody can ask it anything after it is read.
            let _ = fs::remove_file(mem::take(&mut self.path));
            self.asked()
        }

        fn asked(&self) -> Option<Asked> {
            let mut asked = None;
            while let Ok((other, _)) = self.listener.accept() {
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

    impl Drop for Socket {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn is_answered(path: &Path) -> bool {
        if UnixStream::connect(path).is_ok() {
            return true;
        }
        // Left by one that did not quit properly.
        let _ = fs::remove_file(path);
        false
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::fs::{self, File};
    #[cfg(unix)]
    use std::os::unix::net::{UnixListener, UnixStream};
    #[cfg(unix)]
    use std::path::Path;
    #[cfg(unix)]
    use std::time::Duration;

    #[cfg(unix)]
    use super::system::{Claim, ask_to_quit_at, change, claim_among};
    #[cfg(unix)]
    use crate::folders::Folders;
    #[cfg(unix)]
    use crate::folders::tests::Place;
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

    /// The old folder, then the new ones, with this folder for the sockets.
    #[cfg(unix)]
    fn layouts(place: &Place, run: &str) -> [Folders; 2] {
        let run = place.old().join("..").join(run);
        fs::create_dir_all(place.old()).unwrap();
        let new = place.folders(&[("XDG_RUNTIME_DIR", &run)]);
        [Folders::single(&place.old()), new]
    }

    #[cfg(unix)]
    fn open(layouts: &[Folders; 2], used: usize) -> Option<Claim> {
        claim_among(layouts, &layouts[used]).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn the_second_one_calls_the_first() {
        let place = Place::new("second");
        let layouts = layouts(&place, "run");
        for used in [0, 1] {
            let socket = &layouts[used].socket;
            let first = open(&layouts, used).unwrap();
            assert_eq!(first.asked(), None);
            assert!(open(&layouts, used).is_none());
            assert_eq!(first.asked(), Some(Asked::Open));
            assert_eq!(first.asked(), None);
            assert!(ask_to_quit_at(socket));
            assert_eq!(first.asked(), Some(Asked::Quit));
            assert_eq!(first.asked(), None);
            drop(first);
            assert!(!ask_to_quit_at(socket));
            // One that crashed leaves its file.
            fs::write(socket, "").unwrap();
            assert!(open(&layouts, used).is_some());
        }
    }

    /// As when one is opened by the desktop, and the other by something without its variables.
    #[cfg(unix)]
    #[test]
    fn two_with_their_sockets_elsewhere_do_not_share_the_data() {
        let place = Place::new("sockets");
        let (one, other) = (layouts(&place, "one"), layouts(&place, "other"));
        for used in [0, 1] {
            let first = open(&one, used).unwrap();
            assert!(open(&other, used).is_none());
            drop(first);
            assert!(open(&other, used).is_some());
        }
    }

    #[cfg(unix)]
    #[test]
    fn without_a_socket_the_lock_is_enough() {
        let place = Place::new("no-socket");
        let (broken, whole) = (layouts(&place, "file"), layouts(&place, "run"));
        fs::write(place.old().join("../file"), "not a folder").unwrap();
        let first = open(&broken, 1).unwrap();
        assert_eq!(first.asked(), None);
        assert!(open(&broken, 1).is_none());
        assert!(open(&whole, 1).is_none());
        drop(first);
        assert!(open(&whole, 1).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn without_a_lock_the_socket_is_enough() {
        let place = Place::new("no-lock");
        let mut layouts = layouts(&place, "run");
        // Nothing can be opened there, so nor locked.
        let nowhere = place.old().join("nowhere");
        std::os::unix::fs::symlink(place.old().join("missing"), &nowhere).unwrap();
        layouts[1].data = nowhere;
        let first = open(&layouts, 1).unwrap();
        // The lock of the old folder goes, as once the folders are settled.
        let mut first = Some(first);
        assert!(change(&mut first, &layouts, &layouts[1], || {}));
        assert!(open(&layouts, 1).is_none());
        assert_eq!(first.unwrap().asked(), Some(Asked::Open));
    }

    #[cfg(unix)]
    #[test]
    fn one_that_has_just_opened_has_time_to_answer() {
        let place = Place::new("slow");
        let layouts = layouts(&place, "run");
        let socket = &layouts[0].socket;
        let lock = File::open(place.old()).unwrap();
        lock.lock().unwrap();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                UnixListener::bind(socket).unwrap()
            });
            assert!(open(&layouts, 0).is_none());
            let first = first.join().unwrap();
            first.set_nonblocking(true).unwrap();
            assert!(first.accept().is_ok());
        });
    }

    #[cfg(unix)]
    #[test]
    fn an_older_one_is_called_too() {
        let place = Place::new("older");
        let layouts = layouts(&place, "run");
        let old = &layouts[0].socket;
        for used in [0, 1] {
            let older = UnixListener::bind(old).unwrap();
            older.set_nonblocking(true).unwrap();
            assert!(open(&layouts, used).is_none());
            assert!(older.accept().is_ok());
            assert!(!layouts[1].socket.exists());
            // One that crashed leaves its file.
            drop(older);
            let first = open(&layouts, used).unwrap();
            assert_eq!(old.is_symlink(), used == 1);
            drop(first);
        }
    }

    /// It only tries the socket of the old folder.
    #[cfg(unix)]
    #[test]
    fn an_older_one_calls_the_first() {
        let place = Place::new("older-calls");
        let layouts = layouts(&place, "run");
        let old = &layouts[0].socket;
        let calls = |first: &Claim| {
            drop(UnixStream::connect(old).unwrap());
            assert_eq!(first.asked(), Some(Asked::Open));
        };
        let first = open(&layouts, 1).unwrap();
        calls(&first);
        drop(first);
        assert!(!old.is_symlink());
        let mut moved = open(&layouts, 0);
        assert!(change(&mut moved, &layouts, &layouts[1], || {}));
        calls(moved.as_ref().unwrap());
        // One that crashes leaves its link, and the older one takes its place.
        std::mem::forget(moved);
        fs::remove_file(&layouts[1].socket).unwrap();
        assert!(UnixStream::connect(old).is_err());
        fs::remove_file(old).unwrap();
        let _older = UnixListener::bind(old).unwrap();
        assert!(!old.is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn without_an_old_folder_there_is_no_link() {
        let place = Place::new("no-old");
        let layouts = [Folders::single(&place.old()), place.folders(&[])];
        assert!(open(&layouts, 1).is_some());
        assert!(!place.old().exists());
    }

    /// From one layout to the other, both ways: another one can open at any moment.
    #[cfg(unix)]
    #[test]
    fn nobody_gets_in_while_the_folders_change() {
        let place = Place::new("hand-over");
        // Without the same sockets: only the locks are left to tell.
        let (one, other) = (layouts(&place, "one"), layouts(&place, "other"));
        for (from, to) in [(0, 1), (1, 0), (1, 1)] {
            let nobody = || [0, 1].iter().all(|used| open(&other, *used).is_none());
            let mut first = open(&one, from);
            assert!(nobody());
            assert!(change(&mut first, &one, &one[to], || assert!(nobody())));
            assert!(open(&other, to).is_none());
            // Nothing is kept but what is used, and the link for an older one.
            assert_eq!(one[0].socket.is_symlink(), to == 1);
            assert_eq!(one[1].socket.exists(), to == 1);
            let old = File::open(place.old()).unwrap();
            // A program that another test starts holds it for a moment too.
            let is_free = (0..50).any(|_| {
                std::thread::sleep(Duration::from_millis(2));
                old.try_lock().is_ok()
            });
            assert_eq!(is_free, to == 1);
            drop(old);
            drop(first);
            assert!(open(&other, to).is_some());
        }
    }

    /// Otherwise it would give way to one that is leaving, and no Aaru would be left.
    #[cfg(unix)]
    #[test]
    fn whoever_gets_the_lock_finds_no_socket_left() {
        let place = Place::new("leaving");
        let layouts = layouts(&place, "run");
        for round in 0..1000 {
            let used = round % 2;
            let leaves_by_change = round % 4 == 0;
            let mut claim = open(&layouts, used);
            let lock = File::open(&layouts[used].data).unwrap();
            std::thread::scope(|scope| {
                let next = scope.spawn(|| {
                    while lock.try_lock().is_err() {
                        std::hint::spin_loop();
                    }
                    // A link leads to the one that is still there.
                    let socket = &layouts[used].socket;
                    socket.exists() && !socket.is_symlink()
                });
                if leaves_by_change {
                    change(&mut claim, &layouts, &layouts[1], || {});
                } else {
                    drop(claim.take());
                }
                assert!(!next.join().unwrap(), "round {round}");
            });
        }
    }

    #[cfg(unix)]
    #[test]
    fn one_that_still_answers_in_the_old_folder_keeps_its_lock() {
        let place = Place::new("answers-before");
        let layouts = layouts(&place, "file");
        fs::write(place.old().join("../file"), "not a folder").unwrap();
        let mut claim = open(&layouts, 0);
        assert!(change(&mut claim, &layouts, &layouts[1], || {}));
        let old = File::open(place.old()).unwrap();
        assert!(old.try_lock().is_err());
        assert!(open(&layouts, 1).is_none());
        assert_eq!(claim.unwrap().asked(), Some(Asked::Open));
    }

    /// As when it opened while this one was still deciding.
    #[cfg(unix)]
    #[test]
    fn one_that_finds_the_new_folders_taken_gives_way() {
        let place = Place::new("taken");
        let layouts = layouts(&place, "run");
        let mut first = open(&layouts, 1);
        assert!(change(&mut first, &layouts, &layouts[1], || {}));
        // As if the second one had looked there before.
        fs::remove_file(&layouts[0].socket).unwrap();
        let mut second = open(&layouts, 0);
        assert!(!change(&mut second, &layouts, &layouts[1], || panic!()));
        assert!(second.is_none());
        assert!(!layouts[0].socket.exists());
        assert_eq!(first.unwrap().asked(), Some(Asked::Open));
    }

    #[cfg(unix)]
    #[test]
    fn what_is_asked_while_the_folders_change_is_not_lost() {
        let place = Place::new("change");
        let layouts = layouts(&place, "run");
        let (old, new) = (&layouts[0].socket, &layouts[1].socket);
        let ask = |path: &Path, asked| match asked {
            Some(Asked::Open) => drop(UnixStream::connect(path).unwrap()),
            Some(Asked::Quit) => assert!(ask_to_quit_at(path)),
            None => assert!(path.exists()),
        };
        for (on_old, on_new, asked) in [
            (None, None, None),
            (Some(Asked::Open), None, Some(Asked::Open)),
            (Some(Asked::Quit), None, Some(Asked::Quit)),
            (None, Some(Asked::Open), Some(Asked::Open)),
            (Some(Asked::Open), Some(Asked::Quit), Some(Asked::Quit)),
            (Some(Asked::Quit), Some(Asked::Open), Some(Asked::Quit)),
        ] {
            let mut claim = open(&layouts, 0);
            assert!(change(&mut claim, &layouts, &layouts[1], || {
                ask(old, on_old);
                ask(new, on_new);
            }));
            assert!(old.is_symlink());
            let claim = claim.unwrap();
            assert_eq!(claim.asked(), asked, "{on_old:?}, {on_new:?}");
            assert_eq!(claim.asked(), None);
        }
    }

    /// An Aaru that an update starts again must not find this one.
    #[cfg(unix)]
    #[test]
    fn nothing_is_held_once_released() {
        let place = Place::new("released");
        let layouts = layouts(&place, "run");
        super::CLAIM.set(open(&layouts, 1));
        assert!(super::is_claimed());
        assert!(open(&layouts, 1).is_none());
        // A program that Aaru started, and that is still there.
        let mut child = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .unwrap();
        super::release();
        assert!(!super::is_claimed());
        let next = open(&layouts, 1);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(next.is_some());
    }

    /// The variables can do that. A second lock would wait for the first one.
    #[cfg(unix)]
    #[test]
    fn both_layouts_can_lead_to_one_folder() {
        let place = Place::new("one-folder");
        let mut layouts = layouts(&place, "run");
        layouts[1].data = place.old().join("link");
        std::os::unix::fs::symlink(place.old(), &layouts[1].data).unwrap();
        for from in [0, 1] {
            let mut claim = open(&layouts, from);
            assert!(change(&mut claim, &layouts, &layouts[1], || {}));
            assert!(open(&layouts, 0).is_none());
            assert!(claim.is_some());
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_one_is_the_first_of_those_opened_together() {
        let place = Place::new("together");
        let layouts = layouts(&place, "run");
        for round in 0..50 {
            let start = std::sync::Barrier::new(4);
            let open = || {
                start.wait();
                open(&layouts, round % 2)
            };
            let claims: Vec<_> = std::thread::scope(|scope| {
                let all = [(); 4].map(|()| scope.spawn(open));
                all.into_iter().map(|one| one.join().unwrap()).collect()
            });
            assert_eq!(claims.iter().flatten().count(), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_of_the_socket_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt as _;

        let place = Place::new("run-closed");
        let layouts = layouts(&place, "run");
        let _claim = open(&layouts, 1);
        let folder = layouts[1].socket.parent().unwrap();
        let mode = fs::metadata(folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
