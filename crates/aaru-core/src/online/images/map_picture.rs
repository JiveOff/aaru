//! The picture that a player put on a point of the official map: only read when asked for, and
//! never written to disk.

use anyhow::Result;

use super::pixels::read;
use super::{Frame, MAX_BYTES};
use crate::online::web;

const SITE: &str = ".hoyoverse.com";

/// The site makes it smaller itself: 100 KB instead of 2 to 9 MB.
const SMALLER: &str = "?x-oss-process=image/resize,w_1280/format,webp";

const WIDTH: u32 = 1280;

pub(crate) fn is_of_the_map(address: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
    let rest = address.strip_prefix("https://");
    let parts = rest.and_then(|rest| rest.split_once('/'));
    parts.is_some_and(|(site, path)| {
        site.ends_with(SITE) && site.chars().all(plain) && path.chars().all(plain)
    })
}

/// Waits for the site: never from the window's thread.
pub fn ask(address: &str) -> Result<Frame> {
    let bytes = web::download_up_to(&format!("{address}{SMALLER}"), MAX_BYTES)?;
    read(&bytes, WIDTH)
}
