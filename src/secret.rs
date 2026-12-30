//! A secret of the player's, kept by the system and not in Aaru's files: people share those
//! when something goes wrong. On Windows, in the Credential Manager. Elsewhere, for want of a
//! keyring that every system has, in a file that only the user can read.

use std::path::Path;

use anyhow::Result;

/// `None` if there is none. `folder`: where the file goes outside Windows.
pub fn read(name: &str, folder: &Path) -> Option<String> {
    system::read(name, folder)
}

pub fn write(name: &str, folder: &Path, secret: &str) -> Result<()> {
    system::write(name, folder, secret)
}

/// Nothing happens if there is none.
pub fn delete(name: &str, folder: &Path) -> Result<()> {
    system::delete(name, folder)
}

#[cfg(windows)]
mod system {
    use std::path::Path;
    use std::{io, ptr, slice};

    use anyhow::{Context, Result};
    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    /// As the Credential Manager shows it.
    fn target(name: &str) -> Vec<u16> {
        format!("Aaru/{name}").encode_utf16().chain([0]).collect()
    }

    pub fn read(name: &str, _: &Path) -> Option<String> {
        let target = target(name);
        let mut found: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `target` ends with a zero, and `found` is only read if the call says so.
        // What it points to belongs to us until `CredFree`.
        unsafe {
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut found) == 0 {
                return None;
            }
            let credential = &*found;
            let secret = if credential.CredentialBlob.is_null() {
                None
            } else {
                let size = credential.CredentialBlobSize as usize;
                let bytes = slice::from_raw_parts(credential.CredentialBlob, size);
                String::from_utf8(bytes.to_vec()).ok()
            };
            CredFree(found.cast());
            secret
        }
    }

    pub fn write(name: &str, _: &Path, secret: &str) -> Result<()> {
        let mut target = target(name);
        let mut bytes = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: u32::try_from(bytes.len())?,
            CredentialBlob: bytes.as_mut_ptr(),
            // This computer only: it does not follow the user to others.
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..CREDENTIALW::default()
        };
        // SAFETY: everything `credential` points to lives until the end of the call, which
        // makes its own copy.
        if unsafe { CredWriteW(&raw const credential, 0) } == 0 {
            return Err(io::Error::last_os_error()).context("Windows did not keep it");
        }
        Ok(())
    }

    pub fn delete(name: &str, _: &Path) -> Result<()> {
        let target = target(name);
        // SAFETY: `target` ends with a zero.
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_NOT_FOUND.cast_signed()) {
                return Err(error).context("Windows did not remove it");
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod system {
    use std::fs::{self, OpenOptions};
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    use anyhow::Result;

    fn file(name: &str, folder: &Path) -> PathBuf {
        folder.join(format!("{name}.secret"))
    }

    pub fn read(name: &str, folder: &Path) -> Option<String> {
        fs::read_to_string(file(name, folder)).ok()
    }

    pub fn write(name: &str, folder: &Path, secret: &str) -> Result<()> {
        fs::create_dir_all(folder)?;
        let mut options = OpenOptions::new();
        // Closed to others from the start.
        options.write(true).create(true).truncate(true).mode(0o600);
        let mut file = options.open(file(name, folder))?;
        // One that was already there keeps its rights otherwise.
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        Ok(file.write_all(secret.as_bytes())?)
    }

    pub fn delete(name: &str, folder: &Path) -> Result<()> {
        match fs::remove_file(file(name, folder)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn only_the_user_can_read_it() {
        let folder = std::env::temp_dir().join(format!("aaru-secret-{}", std::process::id()));
        assert_eq!(read("test", &folder), None);
        delete("test", &folder).unwrap();
        write("test", &folder, "first, longer").unwrap();
        write("test", &folder, "second").unwrap();
        assert_eq!(read("test", &folder).as_deref(), Some("second"));
        let file = std::fs::metadata(folder.join("test.secret")).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
        delete("test", &folder).unwrap();
        assert_eq!(read("test", &folder), None);
        std::fs::remove_dir(&folder).unwrap();
    }
}
