//! Requests to the Internet. Only two parts of Aaru make any: the wish history
//! and the images.

use std::time::Duration;

use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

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
