//! Whether two paths lead to one place. The names do not tell: a link leads elsewhere, and on
//! Linux a folder can be mounted at two places. Deleting in one then also deletes in the other.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// What is at the end of a path.
pub(super) struct Found {
    pub real: PathBuf,
    /// Its device and inode.
    #[cfg(unix)]
    pub identity: (u64, u64),
}

impl Found {
    /// `None`: nothing is there. Any other failure is not an answer.
    fn at(path: &Path) -> io::Result<Option<Self>> {
        let Some(real) = real(path)? else {
            return Ok(None);
        };
        #[cfg(unix)]
        let Some(known) = unless_missing(real.metadata())? else {
            return Ok(None);
        };
        Ok(Some(Self {
            real,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt as _;
                (known.dev(), known.ino())
            },
        }))
    }

    /// Either is enough: some file systems give another inode each time.
    pub fn is(&self, other: &Self) -> bool {
        #[cfg(unix)]
        if self.identity == other.identity {
            return true;
        }
        self.real == other.real
    }
}

fn real(path: &Path) -> io::Result<Option<PathBuf>> {
    unless_missing(path.canonicalize())
}

fn unless_missing<T>(found: io::Result<T>) -> io::Result<Option<T>> {
    match found {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        found => found.map(Some),
    }
}

/// For folders. Two names of one file are not the same: see `is_same_file`.
pub fn is_same(one: &Path, other: &Path) -> io::Result<bool> {
    let both = Found::at(one)?.zip(Found::at(other)?);
    Ok(both.is_some_and(|(one, other)| one.is(&other)))
}

/// Also when they are the same. Not seen: a folder that is inside only by its other place, when
/// what is mounted there is itself a part of `folder`.
pub fn is_inside(path: &Path, folder: &Path) -> io::Result<bool> {
    let (Some(path), Some(folder)) = (real(path)?, Found::at(folder)?) else {
        return Ok(false);
    };
    // One above that cannot be read is another one: `folder` can be.
    let is_folder = |above: &Path| matches!(Found::at(above), Ok(Some(above)) if above.is(&folder));
    Ok(path.ancestors().any(is_folder))
}

/// Whether deleting one deletes the other. Not so for two hard links, although they share what
/// they hold: each keeps it without the other.
pub fn is_same_file(one: &Path, other: &Path) -> io::Result<bool> {
    let (Some(one), Some(other)) = (real(one)?, real(other)?) else {
        return Ok(false);
    };
    match (one.parent(), other.parent()) {
        (Some(folder), Some(other_folder)) if one.file_name() == other.file_name() => {
            is_same(folder, other_folder)
        }
        _ => Ok(false),
    }
}
