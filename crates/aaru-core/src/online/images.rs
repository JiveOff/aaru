//! The game's images: each is downloaded the first time it is shown, then kept on
//! this computer. `data/images.json` says where they are.

mod catalog;
mod map_picture;
mod pixels;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};

use anyhow::{Context, Result};
pub use image::{Frame, RgbaImage};

use self::catalog::{CATALOG, find, in_memory};
pub use self::catalog::{
    CHESTS, LABELS, PLANS, TALENTS, UPCOMING_SPLASH, UPCOMING_TALENTS, is_talent, label_name,
};
pub(crate) use self::catalog::{address, floor_name};
pub use self::map_picture::ask;
pub(crate) use self::map_picture::is_of_the_map;
pub use self::pixels::{decode, drawn};
use self::pixels::{is_damaged, shrink};
use crate::map::MAPS;

/// Enough to go fast without weighing on the site.
const WORKERS: usize = 3;

/// Largest file accepted: the heaviest is about 3 MB.
const MAX_BYTES: u64 = 20 * 1024 * 1024;

const MAX_SIDE: u32 = 8192;

/// In place of an image that the site does not have. Not an empty file, which a power cut can
/// leave too.
const MISSING: &[u8] = b"missing";

/// Before asking again for an image that the site does not have.
const ASK_AGAIN: Duration = Duration::from_secs(7 * 24 * 3600);

/// After a failure, doubled each time.
const RETRY: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(300));

/// Unreadable answers, or files found damaged, for the same image before giving it up until
/// the next launch.
const TRIES: usize = 3;

const LOOK_EVERY: Duration = Duration::from_millis(200);

pub const UPCOMING_AVATARS: &str = "upcoming-avatars";

/// What the site answered.
pub enum Answer {
    Image(Vec<u8>),
    /// It does not have this one.
    Missing,
    /// No network, or the site is unavailable: try again later.
    Failed,
}

pub struct Store {
    folder: PathBuf,
    ready: RwLock<HashSet<String>>,
    /// The images that are not written to disk.
    memory: RwLock<HashMap<String, Vec<u8>>>,
    wanted: Mutex<Wanted>,
    news: Condvar,
}

#[derive(Default)]
struct Wanted {
    /// The last one asked for is served first: it is on display.
    queue: Vec<String>,
    /// Everything asked for so far, or that the site does not have.
    known: HashSet<String>,
    coming: HashSet<String>,
    /// Someone is downloading: the setting may be off.
    served: bool,
    /// Unreadable answers, and files found damaged.
    failures: HashMap<String, usize>,
    /// The site did not answer: nobody asks before this moment.
    resume: Option<Instant>,
    wait: Duration,
}

impl Store {
    pub fn open(folder: &Path) -> Self {
        let mut ready = HashSet::new();
        let mut wanted = Wanted::default();
        for name in CATALOG
            .folders
            .keys()
            .map(String::as_str)
            .chain([TALENTS, CHESTS, LABELS, PLANS])
            .chain(MAPS.iter().map(|map| map.folder))
        {
            let files = fs::read_dir(folder.join(name)).into_iter().flatten();
            for file in files.flatten() {
                let name = format!("{name}/{}", file.file_name().to_string_lossy());
                let Ok(known) = file.metadata() else {
                    continue;
                };
                // An empty file is nothing: the image will be asked for.
                if find(&name).is_none() || known.len() == 0 {
                    continue;
                }
                if !is_missing(&file.path(), &known) {
                    ready.insert(name);
                } else if is_recent(&known) {
                    wanted.known.insert(name);
                }
            }
        }
        Self {
            folder: folder.to_owned(),
            ready: RwLock::new(ready),
            memory: RwLock::default(),
            wanted: Mutex::new(wanted),
            news: Condvar::new(),
        }
    }

    /// Whether this image is there. Otherwise, it will be downloaded.
    pub fn has(&self, name: &str) -> bool {
        if self.is_ready(name) {
            return true;
        }
        let mut wanted = self.wanted();
        if !wanted.known.contains(name) && find(name).is_some() {
            wanted.known.insert(name.to_owned());
            wanted.coming.insert(name.to_owned());
            wanted.queue.push(name.to_owned());
            self.news.notify_one();
        }
        false
    }

    /// The image, downloaded now if it is not there, without waiting for the others.
    pub fn get(&self, name: &str, ask: impl Fn(&str) -> Answer) -> Option<Vec<u8>> {
        self.load(name).or_else(|| {
            self.fetch(name, ask);
            self.load(name)
        })
    }

    /// Whether this image, asked for by `has`, will soon be there. Not when the site does
    /// not answer: nobody knows how long that lasts.
    pub fn is_coming(&self, name: &str) -> bool {
        let wanted = self.wanted();
        wanted.served && wanted.wait.is_zero() && wanted.coming.contains(name)
    }

    /// The image, if it is there. A damaged one no longer counts, and will be downloaded again.
    pub fn load(&self, name: &str) -> Option<Vec<u8>> {
        if in_memory(name) {
            let memory = self.memory.read().unwrap_or_else(PoisonError::into_inner);
            return memory.get(name).cloned();
        }
        // Only known names: never another file of the computer.
        if !self.is_ready(name) {
            return None;
        }
        let bytes = fs::read(self.folder.join(name)).ok()?;
        if is_damaged(&bytes) {
            self.forget_damaged(name);
            return None;
        }
        Some(bytes)
    }

    /// How many times this image was unreadable. Changes each time `load` finds its file damaged.
    pub fn damages(&self, name: &str) -> usize {
        self.wanted().failures.get(name).copied().unwrap_or(0)
    }

    /// `has` then asks for this image again. Its file stays until the new one takes its place:
    /// another Aaru may use the same folder, and have replaced it already.
    fn forget_damaged(&self, name: &str) {
        let mut ready = self.ready.write().unwrap_or_else(PoisonError::into_inner);
        // Another reader of the same file was first.
        if !ready.remove(name) {
            return;
        }
        let mut wanted = self.wanted();
        let failures = wanted.failures.entry(name.to_owned()).or_default();
        *failures += 1;
        if *failures < TRIES {
            wanted.known.remove(name);
        } else {
            // The disk damages it each time: given up until the next launch.
            wanted.known.insert(name.to_owned());
        }
    }

    fn is_ready(&self, name: &str) -> bool {
        let ready = self.ready.read().unwrap_or_else(PoisonError::into_inner);
        ready.contains(name)
    }

    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Downloads what is wanted until `stop` becomes true. `arrived` is called
    /// after each new image.
    pub fn serve(
        &self,
        stop: &AtomicBool,
        ask: impl Fn(&str) -> Answer + Sync,
        arrived: impl Fn() + Sync,
    ) {
        self.wanted().served = true;
        thread::scope(|scope| {
            for _ in 0..WORKERS {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        let Some(name) = self.next() else {
                            continue;
                        };
                        if self.fetch(&name, &ask) {
                            arrived();
                        }
                    }
                });
            }
        });
        self.wanted().served = false;
    }

    /// Waits a little for something to do.
    fn next(&self) -> Option<String> {
        let mut wanted = self.wanted();
        let resting = wanted.resume.is_some_and(|at| Instant::now() < at);
        if resting || wanted.queue.is_empty() {
            let waited = self.news.wait_timeout(wanted, LOOK_EVERY);
            wanted = waited.unwrap_or_else(PoisonError::into_inner).0;
            if resting {
                return None;
            }
        }
        wanted.queue.pop()
    }

    fn fetch(&self, name: &str, ask: impl Fn(&str) -> Answer) -> bool {
        let Some((url, width)) = find(name) else {
            return false;
        };
        let answer = ask(&url);
        if matches!(answer, Answer::Failed) {
            let mut wanted = self.wanted();
            // Last: it may be the only one to fail.
            wanted.queue.insert(0, name.to_owned());
            // The other workers fail at the same time: that counts as one.
            if wanted.resume.is_none_or(|at| Instant::now() >= at) {
                wanted.wait = (wanted.wait * 2).clamp(RETRY.0, RETRY.1);
                wanted.resume = Some(Instant::now() + wanted.wait);
            }
            return false;
        }
        self.wanted().wait = Duration::ZERO;
        let Answer::Image(bytes) = answer else {
            let _ = self.write(name, MISSING);
            self.wanted().coming.remove(name);
            return false;
        };
        if shrink(&bytes, width)
            .and_then(|image| self.write(name, &image))
            .is_ok()
        {
            let mut ready = self.ready.write().unwrap_or_else(PoisonError::into_inner);
            let new = ready.insert(name.to_owned());
            drop(ready);
            self.wanted().coming.remove(name);
            return new;
        }
        let mut wanted = self.wanted();
        let failures = wanted.failures.entry(name.to_owned()).or_default();
        *failures += 1;
        if *failures < TRIES {
            wanted.queue.insert(0, name.to_owned());
        } else {
            wanted.coming.remove(name);
        }
        false
    }

    /// Never leaves half a file under the final name.
    fn write(&self, name: &str, bytes: &[u8]) -> Result<()> {
        if in_memory(name) {
            let mut memory = self.memory.write().unwrap_or_else(PoisonError::into_inner);
            memory.insert(name.to_owned(), bytes.to_vec());
            return Ok(());
        }
        let path = self.folder.join(name);
        let folder = path.parent().context("an image is always in a folder")?;
        fs::create_dir_all(folder)?;
        let part = path.with_extension("part");
        fs::write(&part, bytes)?;
        fs::rename(&part, &path)?;
        Ok(())
    }
}

/// Only reads the files that have the right length.
fn is_missing(path: &Path, known: &fs::Metadata) -> bool {
    known.len() == MISSING.len() as u64 && fs::read(path).is_ok_and(|bytes| bytes == MISSING)
}

fn is_recent(file: &fs::Metadata) -> bool {
    let age = file
        .modified()
        .map(|at| SystemTime::now().duration_since(at));
    // A date in the future also counts as recent.
    age.is_ok_and(|age| age.map_or(true, |age| age < ASK_AGAIN))
}

/// Asks the site: the address of the image, and nothing else about the player.
pub fn online() -> impl Fn(&str) -> Answer + Sync {
    let agent = crate::online::web::agent(Duration::from_secs(60));
    move |url| match crate::online::web::get(&agent, url).call() {
        Ok(mut answer) => {
            let body = answer.body_mut().with_config().limit(MAX_BYTES);
            body.read_to_vec().map_or(Answer::Failed, Answer::Image)
        }
        Err(ureq::Error::StatusCode(404)) => Answer::Missing,
        Err(_) => Answer::Failed,
    }
}
