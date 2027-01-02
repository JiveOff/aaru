//! Reads back the JSONL captures made by `record`.

use std::fs::File;
use std::io::{BufRead, BufReader};

use anyhow::{Context, Result};
use base64::prelude::*;
use chrono::{DateTime, Local};
use serde::{Deserialize, Deserializer, de};

use crate::capture::decoder::Direction;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Entry {
    Command {
        time: DateTime<Local>,
        dir: Direction,
        command_id: u16,
        #[serde(default)]
        header_len: u16,
        #[serde(deserialize_with = "base64")]
        data: Vec<u8>,
    },
    Marker {
        label: String,
    },
    Connection {
        time: DateTime<Local>,
        event: String,
    },
    KeyError {
        time: DateTime<Local>,
        message: String,
    },
    Incomplete {
        time: DateTime<Local>,
        incomplete: bool,
    },
    #[serde(other)]
    Other,
}

pub fn read(path: &str, mut on_entry: impl FnMut(Entry)) -> Result<()> {
    let file = File::open(path).with_context(|| path.to_owned())?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    // A last line without an ending is still being written.
    while reader.read_line(&mut line)? > 0 && line.ends_with('\n') {
        on_entry(serde_json::from_str(&line)?);
        line.clear();
    }
    Ok(())
}

fn base64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(deserializer)?;
    BASE64_STANDARD.decode(text).map_err(de::Error::custom)
}
