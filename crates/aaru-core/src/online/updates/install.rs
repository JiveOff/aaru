//! Downloading a version, checking who signed it, and taking its place.

use std::io::{Cursor, Read};
use std::path::Path;
use std::{fmt, fs};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::GzDecoder;
use pgp::composed::{Deserializable, DetachedSignature};
use pgp::packet::{Packet, PacketParser};
use zip::ZipArchive;

use super::{SYSTEM, System};

/// Who may sign an update, see `keys/README.md`.
pub(super) const RELEASE_KEY: &[u8] = include_bytes!("../../../../../keys/release-key.pgp");

/// About 25 MB and 65 MB at most today.
const MAX_ARCHIVE: u64 = 200 * 1024 * 1024;

const MAX_PROGRAM: u64 = 500 * 1024 * 1024;

/// Among the causes of an error of `download`: what was published is not what Antoine's
/// key signed. It must not be installed by hand either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("not the signed version")
    }
}

/// Downloads this version and checks its signature. Returns the new program.
pub fn download(version: &str) -> Result<Vec<u8>> {
    let system = SYSTEM.context("no version is published for this system")?;
    let folder = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/download");
    let archive = format!("{folder}/v{version}/{}", system.archive(version));
    // Small, and an unsigned release stops here.
    let signature = published(&format!("{archive}.asc"), 64 * 1024)?;
    let archive = published(&archive, MAX_ARCHIVE)?;
    open(&system, version, &archive, &signature, RELEASE_KEY).context(Refused)
}

/// A file that every release offered here has.
pub(super) fn published(address: &str, max: u64) -> Result<Vec<u8>> {
    crate::online::web::download_file(address, max).map_err(|e| {
        if is_missing(&e) {
            e.context(Refused)
        } else {
            e
        }
    })
}

pub(super) fn is_missing(error: &anyhow::Error) -> bool {
    matches!(error.downcast_ref(), Some(ureq::Error::StatusCode(404)))
}

/// The program inside an archive signed by `key`.
pub(super) fn open(
    system: &System,
    version: &str,
    archive: &[u8],
    signature: &[u8],
    key: &[u8],
) -> Result<Vec<u8>> {
    let Some(Ok(Packet::PublicKey(key))) = PacketParser::new(key).next() else {
        bail!("unreadable public key");
    };
    let (signature, _) = DetachedSignature::from_armor_single(signature)?;
    signature.verify(&key, archive)?;
    // The version is in the signed part: an old archive cannot pass for a new one.
    let path = format!("{}/{}", system.folder(version), system.program);
    let program = match system.extension {
        "zip" => unzip(archive, &path),
        _ => untar(archive, &path),
    };
    let program = program.with_context(|| path)?;
    ensure!(!program.is_empty(), "empty program");
    ensure!(program.len() as u64 <= MAX_PROGRAM, "program too large");
    Ok(program)
}

/// One file of the archive, cut just above the largest size accepted.
fn unzip(archive: &[u8], path: &str) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(archive))?;
    let mut program = Vec::new();
    let file = archive.by_name(path)?;
    file.take(MAX_PROGRAM + 1).read_to_end(&mut program)?;
    Ok(program)
}

/// The same for a `.tar.gz`.
fn untar(archive: &[u8], path: &str) -> Result<Vec<u8>> {
    let mut archive = tar::Archive::new(GzDecoder::new(archive));
    for file in archive.entries()? {
        let file = file?;
        if file.header().entry_type().is_file() && *file.path_bytes() == *path.as_bytes() {
            let mut program = Vec::new();
            file.take(MAX_PROGRAM + 1).read_to_end(&mut program)?;
            return Ok(program);
        }
    }
    bail!("not in the archive")
}

/// Puts a new program in the place of the running one. It is used from the next launch on.
pub fn install(program: &Path, new: &[u8]) -> Result<()> {
    let part = program.with_extension(if cfg!(windows) { "new.exe" } else { "new" });
    // Written whole beside it first: a full disk changes nothing.
    let installed = fs::write(&part, new)
        .context("cannot write the new program")
        .and_then(|()| replace(program, &part));
    if installed.is_err() {
        let _ = fs::remove_file(&part);
    }
    installed
}

/// The running program keeps its file, which has no name any more. The new file does not
/// have the right to read the network: Aaru asks for it when it opens.
#[cfg(not(windows))]
pub(super) fn replace(program: &Path, new: &Path) -> Result<()> {
    // Above all, the right to be started.
    fs::metadata(program)
        .and_then(|old| fs::set_permissions(new, old.permissions()))
        .and_then(|()| fs::rename(new, program))
        .context("cannot replace the program")
}

/// Windows allows to rename a running program, but not to overwrite it.
#[cfg(windows)]
pub(super) fn replace(program: &Path, new: &Path) -> Result<()> {
    let old = old(program);
    if old.exists() {
        fs::remove_file(&old).context("cannot delete the program before this one")?;
    }
    fs::rename(program, &old).context("cannot replace the program")?;
    if let Err(e) = fs::rename(new, program) {
        fs::rename(&old, program).context("cannot put the program back")?;
        return Err(e).context("cannot replace the program");
    }
    Ok(())
}

/// Where the replaced program waits to be deleted.
#[cfg(windows)]
pub(super) fn old(program: &Path) -> std::path::PathBuf {
    program.with_extension("old.exe")
}

/// Deletes what the last update replaced, once it has finished closing.
#[cfg(windows)]
pub fn clean(program: &Path) {
    let old = old(program);
    for _ in 0..20 {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
