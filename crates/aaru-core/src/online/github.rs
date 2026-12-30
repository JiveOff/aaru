//! Questions to GitHub's API, and how often to ask them.
//!
//! Without an account, it answers 60 times an hour to one address, which several players
//! may share. The searches for updates and for announcements make 18: three copies of
//! Aaru fit. When little is left, the announcements give way to the updates.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

/// GitHub counts by the hour. Also the longest wait between two questions.
const HOUR: Duration = Duration::from_secs(3600);
/// Answers left to the updates: an hour of their searches, and a few launches.
const KEPT_FOR_UPDATES: u32 = 20;
/// The heaviest answer is the notes of every version.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// What GitHub last said about how much this address may ask.
struct Quota {
    remaining: Option<u32>,
    refused: Option<Instant>,
}

static QUOTA: Mutex<Quota> = Mutex::new(Quota {
    remaining: None,
    refused: None,
});

impl Quota {
    /// How long to ask nothing more, after a refusal.
    fn closed_for(&self) -> Duration {
        let since = self.refused.map(|refused| refused.elapsed());
        since.map_or(Duration::ZERO, |since| HOUR.saturating_sub(since))
    }
}

fn quota<T>(read: impl FnOnce(&mut Quota) -> T) -> T {
    read(&mut QUOTA.lock().unwrap_or_else(PoisonError::into_inner))
}

/// What GitHub knows of this repository, such as "/releases/latest". The request holds
/// nothing about the user, not even the version they have.
pub fn ask(what: &str) -> Result<Vec<u8>> {
    let closed = quota(|quota| quota.closed_for());
    ensure!(closed.is_zero(), "GitHub refused less than an hour ago");
    let repository = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/");
    let url = format!("https://api.github.com/repos/{repository}{what}");
    let mut answer = match crate::online::web::agent(Duration::from_secs(20))
        .get(url)
        .call()
    {
        Err(e @ ureq::Error::StatusCode(403 | 429)) => {
            quota(|quota| quota.refused = Some(Instant::now()));
            return Err(e.into());
        }
        answer => answer?,
    };
    let remaining = answer.headers().get("x-ratelimit-remaining");
    let remaining = remaining.and_then(|left| left.to_str().ok()?.parse().ok());
    quota(|quota| quota.remaining = remaining);
    let body = answer.body_mut().with_config().limit(MAX_BYTES);
    Ok(body.read_to_vec()?)
}

/// When to ask the same question again.
pub struct Schedule {
    every: Duration,
    gives_way: bool,
    wait: Duration,
}

impl Schedule {
    pub const fn updates() -> Self {
        Self::new(5, false)
    }

    pub const fn announcements() -> Self {
        Self::new(10, true)
    }

    const fn new(minutes: u64, gives_way: bool) -> Self {
        let every = Duration::from_secs(minutes * 60);
        Self {
            every,
            gives_way,
            wait: every,
        }
    }

    /// The wait before the next question, once this one is over.
    pub fn next(&mut self, answered: bool) -> Duration {
        let (remaining, closed) = quota(|quota| (quota.remaining, quota.closed_for()));
        self.after(answered, remaining).max(closed)
    }

    /// Longer after each failure.
    fn after(&mut self, answered: bool, remaining: Option<u32>) -> Duration {
        let short = remaining.is_some_and(|left| left < KEPT_FOR_UPDATES);
        self.wait = if self.gives_way && short {
            HOUR
        } else if answered {
            self.every
        } else {
            (self.wait * 2).min(HOUR)
        };
        self.wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    #[test]
    fn failures_space_out_the_questions() {
        let mut updates = Schedule::updates();
        for expected in [10, 20, 40, 60, 60] {
            assert_eq!(updates.after(false, None), minutes(expected));
        }
        assert_eq!(updates.after(true, None), minutes(5));
    }

    #[test]
    fn announcements_give_way_to_updates() {
        let (mut updates, mut news) = (Schedule::updates(), Schedule::announcements());
        for (left, expected) in [(59, 10), (20, 10), (19, 60), (0, 60), (59, 10)] {
            assert_eq!(updates.after(true, Some(left)), minutes(5), "{left}");
            assert_eq!(news.after(true, Some(left)), minutes(expected), "{left}");
        }
    }

    #[test]
    fn a_refusal_closes_for_an_hour() {
        let mut quota = Quota {
            remaining: Some(0),
            refused: None,
        };
        assert!(quota.closed_for().is_zero());
        quota.refused = Some(Instant::now());
        assert!(quota.closed_for() > minutes(59));
        quota.refused = Instant::now().checked_sub(HOUR);
        assert!(quota.closed_for().is_zero());
    }
}
