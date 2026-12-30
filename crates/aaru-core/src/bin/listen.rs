//! Prints what Aaru sends to tools, one JSON message per line, and reconnects
//! when Aaru restarts. The application's WebSocket must be on, in its settings.
//!
//! `listen [--packets] [address]`; without an address, it comes from the
//! settings of the application on this computer.
//! With `--packets`, the output can be read by `analyze`, like a capture.

use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use aaru_core::local::server;
use anyhow::{Context, Result, bail};
use tungstenite::{Error, Message};

const RETRY: Duration = Duration::from_secs(2);

fn main() -> Result<()> {
    let mut packets = false;
    let mut given = None;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--packets" => packets = true,
            _ if arg.starts_with("ws://") && given.is_none() => given = Some(arg),
            _ => bail!("usage: listen [--packets] [ws://address]"),
        }
    }
    loop {
        // Read again each time: the key may have changed.
        let mut address = match &given {
            Some(address) => address.clone(),
            None => installed()?,
        };
        if packets {
            address += "&packets=1";
        }
        match listen(&address) {
            Err(Error::Http(response)) => bail!("refused: {}", response.status()),
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
            // This error quotes the address, which holds the key.
            Err(Error::Url(_)) => eprintln!("Aaru does not answer, trying again"),
            Err(e) => eprintln!("disconnected ({e}), trying again"),
            Ok(()) => {}
        }
        thread::sleep(RETRY);
    }
}

fn listen(address: &str) -> tungstenite::Result<()> {
    let (mut socket, _) = tungstenite::connect(address)?;
    eprintln!("connected");
    loop {
        if let Message::Text(text) = socket.read()? {
            let mut out = io::stdout().lock();
            writeln!(out, "{text}")?;
            out.flush()?;
        }
    }
}

/// The address in the application's settings.
fn installed() -> Result<String> {
    let folder = std::env::var_os("APPDATA").context("give the address: APPDATA is not set")?;
    let path = Path::new(&folder).join("Aaru").join("settings.toml");
    let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    let settings: toml::Table = toml::from_str(&text)?;
    let tools = settings.get("tools").context("the WebSocket is off")?;
    let port = tools.get("port").and_then(|p| p.as_integer());
    let key = tools.get("key").and_then(|k| k.as_str());
    let port = port.and_then(|p| p.try_into().ok());
    Ok(server::address(
        port.context("no port in the settings")?,
        Some(key.context("no key in the settings")?),
    ))
}
