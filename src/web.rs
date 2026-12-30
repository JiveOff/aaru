//! Requests to the Internet. Only these parts of Aaru make any: the wish history, the
//! images, the map, the descriptions of talents, the upcoming characters, the announcements,
//! the search for a new version with its download and its news, and the account sent to
//! Teyvat.me (`teyvat`).

use std::time::Duration;

use anyhow::Result;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// The heaviest answers are about 1 MB.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// A page of data. The request holds the address, and nothing else about the player.
pub fn download(address: &str) -> Result<Vec<u8>> {
    download_up_to(address, MAX_BYTES)
}

/// The same, for an answer known to be heavier.
pub fn download_up_to(address: &str, max: u64) -> Result<Vec<u8>> {
    let mut answer = agent(Duration::from_secs(20)).get(address).call()?;
    let body = answer.body_mut().with_config().limit(max);
    Ok(body.read_to_vec()?)
}

/// The same, for a page that wants its question in JSON.
pub fn ask(address: &str, question: &serde_json::Value) -> Result<Vec<u8>> {
    let request = agent(Duration::from_secs(20)).post(address);
    let request = request.header("Content-Type", "application/json");
    let mut answer = request.send(question.to_string())?;
    let body = answer.body_mut().with_config().limit(MAX_BYTES);
    Ok(body.read_to_vec()?)
}

/// A published file of at most `max` bytes. GitHub sends to another of its sites for it.
pub fn download_file(address: &str, max: u64) -> Result<Vec<u8>> {
    let agent = agent(Duration::from_secs(15 * 60));
    let request = agent.get(address).config().max_redirects(3).build();
    let mut answer = request.call()?;
    Ok(answer.body_mut().with_config().limit(max).read_to_vec()?)
}

pub fn agent(timeout: Duration) -> Agent {
    // The encryption that comes with Windows; Linux has several, so Aaru brings its own.
    let provider = if cfg!(windows) {
        TlsProvider::NativeTls
    } else {
        TlsProvider::Rustls
    };
    // The certificates are the system's.
    let tls = TlsConfig::builder()
        .provider(provider)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .user_agent("Aaru")
        .timeout_global(Some(timeout))
        .build()
        .into()
}
