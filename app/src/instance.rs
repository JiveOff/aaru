//! One Aaru at a time: opened again while it runs, it shows the window of the first one,
//! which may be hidden in the notification area. Two of them would write the same files.

use std::cell::RefCell;

use system::Claim;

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

/// Whether another one is running. It shows itself too.
#[cfg(target_os = "linux")]
pub fn is_open() -> bool {
    system::is_open()
}

/// Whether Aaru was opened again since the last call.
pub fn asked() -> bool {
    CLAIM.with_borrow(|claim| claim.as_ref().is_some_and(Claim::asked))
}

/// First step of quitting: the next one to open must not rely on this one.
pub fn release() {
    CLAIM.set(None);
}

/// An event with a name, that Windows deletes with its last owner.
#[cfg(windows)]
mod system {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    use std::{io, ptr};

    use anyhow::{Context as _, Result};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

    use crate::settings;

    pub struct Claim(HANDLE);

    pub fn claim() -> Result<Option<Claim>> {
        // Another folder of data is another Aaru, as in tests.
        let mut folder = DefaultHasher::new();
        settings::file("")
            .context("no user folder")?
            .hash(&mut folder);
        named(&format!("Local\\Aaru-{:016x}", folder.finish()))
    }

    pub(super) fn named(name: &str) -> Result<Option<Claim>> {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: `name` ends with a zero and outlives the call.
        let (event, error) = unsafe {
            let event = CreateEventW(ptr::null(), 0, 0, name.as_ptr());
            (event, GetLastError())
        };
        if event.is_null() {
            return Err(io::Error::from_raw_os_error(error.cast_signed()).into());
        }
        let claim = Claim(event);
        if error != ERROR_ALREADY_EXISTS {
            return Ok(Some(claim));
        }
        // SAFETY: the event is ours until `claim` goes.
        unsafe { SetEvent(claim.0) };
        Ok(None)
    }

    impl Claim {
        pub fn asked(&self) -> bool {
            // SAFETY: as above. Without a delay, it only looks.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Claim {
        fn drop(&mut self) {
            // SAFETY: not used after.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// A socket among the settings, that nothing goes through: connecting is enough.
#[cfg(unix)]
mod system {
    use std::fs;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    use anyhow::{Context as _, Result};

    use crate::settings;

    pub struct Claim {
        socket: UnixListener,
        path: PathBuf,
    }

    #[cfg(target_os = "linux")]
    pub fn is_open() -> bool {
        settings::file("aaru.sock").is_some_and(|path| UnixStream::connect(path).is_ok())
    }

    pub fn claim() -> Result<Option<Claim>> {
        at(settings::file("aaru.sock").context("no user folder")?)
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
        pub fn asked(&self) -> bool {
            let mut asked = false;
            while self.socket.accept().is_ok() {
                asked = true;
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
    use super::system::at;

    #[cfg(windows)]
    #[test]
    fn the_second_one_calls_the_first() {
        let name = format!("Local\\Aaru-test-{}", std::process::id());
        let claim = || super::system::named(&name).unwrap();
        let first = claim().unwrap();
        assert!(!first.asked());
        assert!(claim().is_none());
        assert!(first.asked());
        assert!(!first.asked());
        drop(first);
        assert!(claim().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn the_second_one_calls_the_first() {
        let folder = std::env::temp_dir().join(format!("aaru-instance-{}", std::process::id()));
        let path = folder.join("aaru.sock");
        let first = at(path.clone()).unwrap().unwrap();
        assert!(!first.asked());
        assert!(at(path.clone()).unwrap().is_none());
        assert!(first.asked());
        assert!(!first.asked());
        drop(first);
        // One that crashed leaves its file.
        std::fs::write(&path, "").unwrap();
        assert!(at(path).unwrap().is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
