//! `auto-artifactarium` only reports its errors (missing key, etc.) through
//! `tracing`. This layer counts them, to tell whether a capture is good.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex};

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;

/// Messages from rev 971b063 that mean "cannot decrypt".
const KEY_ERRORS: [&str; 3] = [
    "No dispatch key found",
    "Couldn't bruteforce from deduced keys",
    "Session key dead, relaunch game",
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

    fn add(&self, message: String) {
        let mut inner = self.0.lock().unwrap();
        if KEY_ERRORS.contains(&message.as_str()) {
            inner.new_key_errors.push(message.clone());
        }
        *inner.counts.entry(message).or_default() += 1;
    }

    /// Key errors since the last call.
    pub fn take_key_errors(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().new_key_errors)
    }

    pub fn counts(&self) -> BTreeMap<String, u64> {
        self.0.lock().unwrap().counts.clone()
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
