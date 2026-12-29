//! `auto-artifactarium` only reports its errors (missing key, etc.) through
//! `tracing`. This layer counts them, to tell whether a capture is good.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;

/// The game is more recent than `keys/gi.json`.
pub const NO_KEY: &str = "no dispatch key is baked in for this protocol version; this build is \
                          probably older than the running game";

/// Messages from irminsul rev 2be9ee3 that mean "cannot decrypt". Each one is only
/// said once or a few times: `Decoder` repeats it as long as nothing is read.
const KEY_ERRORS: [&str; 3] = [
    NO_KEY,
    "the login moved past the dispatch key, but no token response with readable session seeds \
     was seen; this connection cannot be decrypted -- return to the title screen and enter the \
     world again",
    "could not recover the session key from the retained seeds",
];

#[derive(Clone, Default)]
pub struct Health(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    counts: BTreeMap<String, u64>,
    new_key_errors: Vec<String>,
}

impl Health {
    /// Installs this layer as the global trace subscriber.
    pub fn install(&self) {
        tracing_subscriber::registry()
            .with(self.clone().with_filter(LevelFilter::WARN))
            .init();
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, message: String) {
        let mut inner = self.lock();
        if KEY_ERRORS.contains(&message.as_str()) {
            inner.new_key_errors.push(message.clone());
        }
        *inner.counts.entry(message).or_default() += 1;
    }

    /// Key errors since the last call.
    pub fn take_key_errors(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().new_key_errors)
    }

    pub fn counts(&self) -> BTreeMap<String, u64> {
        self.lock().counts.clone()
    }
}

/// Only keeps the message text: the other fields may contain bytes from the
/// session.
#[derive(Default)]
struct MessageOnly(String);

impl Visit for MessageOnly {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl<S: Subscriber> Layer<S> for Health {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        if event.metadata().target().starts_with("auto_artifactarium") {
            let mut message = MessageOnly::default();
            event.record(&mut message);
            self.add(message.0);
        }
    }
}
