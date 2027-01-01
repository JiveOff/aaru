//! Requests to the Internet. Only these parts of Aaru make any: the wishes, the ledger, the
//! images, the map, the Miliastra's stages, the descriptions of talents, the upcoming characters, the players' routes,
//! the announcements, the search for a new version with its download and its news, and the
//! account sent to Teyvat.me (`teyvat`).

use std::time::Duration;

use anyhow::{Context, Result};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::typestate::{WithBody, WithoutBody};
use ureq::{Agent, RequestBuilder};

/// The heaviest answers are about 1 MB.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Sites made by players: they can see which program asks, and where to write about it. The
/// others only read "Aaru".
const FAN_SITES: [&str; 3] = [
    "https://gi.yatta.moe/",
    "https://api.lunaris.moe/",
    "https://api.qiqis-notebook.com/",
];
const PLAIN: &str = "Aaru";
const FULL: &str = concat!(
    "Aaru/",
    env!("CARGO_PKG_VERSION"),
    " (+",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);

fn name_for(address: &str) -> &'static str {
    let known = FAN_SITES.iter().any(|site| address.starts_with(site));
    if known { FULL } else { PLAIN }
}

pub fn get(agent: &Agent, address: &str) -> RequestBuilder<WithoutBody> {
    let request = agent.get(address);
    request.header("User-Agent", name_for(address))
}

/// A page of data. The request holds the address, and nothing else about the player.
pub fn download(address: &str) -> Result<Vec<u8>> {
    download_up_to(address, MAX_BYTES)
}

pub fn download_up_to(address: &str, max: u64) -> Result<Vec<u8>> {
    let mut answer = get(&agent(Duration::from_secs(20)), address).call()?;
    let body = answer.body_mut().with_config().limit(max);
    Ok(body.read_to_vec()?)
}

/// An answer, and the mark that the site gives to this version of it.
pub struct Marked {
    pub body: Vec<u8>,
    pub mark: Option<String>,
}

/// The same, unless it is still the version with this mark: `None`, and almost nothing sent.
pub fn download_if_new(address: &str, mark: Option<&str>, max: u64) -> Result<Option<Marked>> {
    let mut request = get(&agent(Duration::from_secs(60)), address);
    if let Some(mark) = mark {
        request = request.header("If-None-Match", mark);
    }
    let mut answer = request.call()?;
    if answer.status() == 304 {
        return Ok(None);
    }
    let mark = answer.headers().get("etag");
    let mark = mark.and_then(|mark| Some(mark.to_str().ok()?.to_owned()));
    let body = answer.body_mut().with_config().limit(max).read_to_vec()?;
    Ok(Some(Marked { body, mark }))
}

pub fn ask(address: &str, question: &serde_json::Value) -> Result<Vec<u8>> {
    let request = agent(Duration::from_secs(20)).post(address);
    read(request, question)
}

/// The same for the sites of HoYoverse that answer in several languages, such as "en-us".
pub fn ask_in(address: &str, question: &serde_json::Value, lang: &str) -> Result<Vec<u8>> {
    let request = agent(Duration::from_secs(20)).post(address);
    read(request.header("X-Rpc-Language", lang), question)
}

fn read(request: RequestBuilder<WithBody>, question: &serde_json::Value) -> Result<Vec<u8>> {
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

/// Where this address sends to, without going there.
pub fn redirection(address: &str) -> Result<String> {
    let answer = agent(Duration::from_secs(20)).head(address).call()?;
    let target = answer.headers().get("location");
    Ok(target.context("no redirection")?.to_str()?.to_owned())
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
        .user_agent(PLAIN)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fan_sites_read_the_version() {
        let name = name_for("https://api.qiqis-notebook.com/v1/gateway/routes");
        assert!(name.starts_with("Aaru/") && name.ends_with("(+https://github.com/JiveOff/aaru)"));
        for other in [
            "https://sg-public-api-static.hoyolab.com/common",
            "https://api.github.com/repos",
            "https://api.qiqis-notebook.com.example.org/",
        ] {
            assert_eq!(name_for(other), "Aaru");
        }
    }
}
