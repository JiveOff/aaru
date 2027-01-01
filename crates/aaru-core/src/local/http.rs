//! The little HTTP that the servers of this computer need.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

const MAX_REQUEST: usize = 16 * 1024;

pub(super) struct Request {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) query: String,
    headers: HashMap<String, String>,
    pub(super) body: Vec<u8>,
}

impl Request {
    pub(super) fn read(stream: &mut TcpStream, timeout: Duration) -> Result<Self> {
        let started = Instant::now();
        let mut bytes = Vec::new();
        let mut part = [0; 2048];
        while !bytes.windows(4).any(|end| end == b"\r\n\r\n") {
            let read = stream.read(&mut part)?;
            if read == 0 || bytes.len() + read > MAX_REQUEST || started.elapsed() > timeout {
                bail!("no request");
            }
            bytes.extend(&part[..read]);
        }
        let end = bytes.windows(4).position(|end| end == b"\r\n\r\n");
        let end = end.unwrap_or_default();
        let mut body = bytes.split_off(end + 4);
        bytes.truncate(end);
        let text = String::from_utf8(bytes)?;
        let mut lines = text.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (Some(method), Some(target)) = (first.next(), first.next()) else {
            bail!("not a request");
        };
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut headers: HashMap<String, String> = HashMap::new();
        for (name, value) in lines.filter_map(|line| line.split_once(':')) {
            // Sent twice, a header is a list.
            let known = headers.entry(name.to_ascii_lowercase());
            let value = value.trim();
            known
                .and_modify(|all| *all += &format!(",{value}"))
                .or_insert_with(|| value.into());
        }
        let length = headers.get("content-length");
        let length = length.map_or(Ok(0), |length| length.parse::<usize>())?;
        if length > MAX_REQUEST {
            bail!("too long");
        }
        while body.len() < length {
            let read = stream.read(&mut part)?;
            if read == 0 || started.elapsed() > timeout {
                bail!("cut short");
            }
            body.extend(&part[..read]);
        }
        body.truncate(length);
        Ok(Self {
            method: method.into(),
            path: path.into(),
            query: query.into(),
            headers,
            body,
        })
    }

    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// Of the address, after the `?`.
    pub(super) fn value(&self, name: &str) -> Option<&str> {
        value(&self.query, name)
    }

    /// Asked by its own name: a web site can make its own name lead here.
    pub(super) fn host(&self, port: u16) -> Option<&str> {
        let known = |host: &&str| {
            let (name, asked) = host.split_once(':').unwrap_or((host, "80"));
            matches!(name, "127.0.0.1" | "localhost") && asked.parse() == Ok(port)
        };
        self.header("host").filter(known)
    }
}

pub(super) fn value<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    pairs.find(|(n, _)| *n == name).map(|(_, value)| value)
}

/// `headers`: each one with its end of line.
pub(super) fn send(stream: &mut TcpStream, status: &str, headers: &str, body: &[u8]) -> Result<()> {
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    Ok(stream.write_all(body)?)
}
