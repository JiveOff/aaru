//! Requests to the Internet. Only these parts of Aaru make any: the wish history, the
//! images, the descriptions of talents, the upcoming characters, the announcements,
//! and the search for a new version with its download and its news.

use anyhow::Result;

#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use ureq::Agent;
#[cfg(windows)]
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// The heaviest answers are about 100 KB.
#[cfg(windows)]
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// A page of data. The request holds the address, and nothing else about the player.
#[cfg(windows)]
pub fn download(address: &str) -> Result<Vec<u8>> {
    let mut answer = agent(Duration::from_secs(20)).get(address).call()?;
    let body = answer.body_mut().with_config().limit(MAX_BYTES);
    Ok(body.read_to_vec()?)
}

/// A published file of at most `max` bytes. GitHub sends to another of its sites for it.
#[cfg(windows)]
pub fn download_file(address: &str, max: u64) -> Result<Vec<u8>> {
    let agent = agent(Duration::from_secs(15 * 60));
    let request = agent.get(address).config().max_redirects(3).build();
    let mut answer = request.call()?;
    Ok(answer.body_mut().with_config().limit(max).read_to_vec()?)
}

/// Aaru only runs on Windows: elsewhere, it is only checked.
#[cfg(not(windows))]
pub fn download_file(_: &str, _: u64) -> Result<Vec<u8>> {
    anyhow::bail!("only on Windows")
}

/// Aaru only runs on Windows: elsewhere, it is only checked.
#[cfg(not(windows))]
pub fn download(_: &str) -> Result<Vec<u8>> {
    anyhow::bail!("only on Windows")
}

#[cfg(windows)]
pub fn agent(timeout: Duration) -> Agent {
    // The certificates and encryption that come with Windows.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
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
