//! The connection to the local Discord client. The library's own can neither tell
//! that Discord was closed without writing to it, nor give up on an answer.

use std::io::{self, ErrorKind, Read, Write};
use std::thread;
use std::time::{Duration, Instant};

use discord_rich_presence::DiscordIpc;
use discord_rich_presence::error::Error;

use super::CLIENT_ID;

#[cfg(windows)]
pub type Stream = std::fs::File;
#[cfg(unix)]
pub type Stream = std::os::unix::net::UnixStream;

/// While it starts, Discord can accept a connection long before it answers.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);
/// Opcode and size of the content, 4 bytes each.
const HEADER: usize = 8;

pub struct Pipe {
    stream: Stream,
    /// Arrived, but not read yet.
    received: Vec<u8>,
}

impl Pipe {
    pub fn new(stream: Stream) -> io::Result<Self> {
        #[cfg(unix)]
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            received: Vec::new(),
        })
    }

    /// Takes what has arrived, without waiting. Fails once Discord is closed.
    pub fn fill(&mut self) -> io::Result<()> {
        let mut chunk = [0; 4096];
        loop {
            #[cfg(windows)]
            let count = match waiting(&self.stream)? {
                0 => return Ok(()),
                waiting => {
                    let size = waiting.min(chunk.len());
                    self.stream.read(&mut chunk[..size])?
                }
            };
            #[cfg(unix)]
            let count = match self.stream.read(&mut chunk) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                result => result?,
            };
            if count == 0 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            self.received.extend_from_slice(&chunk[..count]);
        }
    }

    /// A whole message has arrived: reading it will not wait.
    pub fn has_message(&self) -> bool {
        self.received
            .get(4..HEADER)
            .and_then(|size| size.try_into().ok())
            .is_some_and(|size| self.received.len() - HEADER >= u32::from_le_bytes(size) as usize)
    }
}

impl DiscordIpc for Pipe {
    fn get_client_id(&self) -> &str {
        CLIENT_ID
    }

    /// Already open: see `open`.
    fn connect_ipc(&mut self) -> Result<(), Error> {
        Ok(())
    }

    fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        self.stream.write_all(data).map_err(Error::WriteError)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<(), Error> {
        let start = Instant::now();
        while self.received.len() < buffer.len() {
            self.fill().map_err(Error::ReadError)?;
            if self.received.len() >= buffer.len() {
                break;
            }
            if start.elapsed() >= ANSWER_TIMEOUT {
                return Err(Error::ReadError(ErrorKind::TimedOut.into()));
            }
            thread::sleep(POLL);
        }
        buffer.copy_from_slice(&self.received[..buffer.len()]);
        self.received.drain(..buffer.len());
        Ok(())
    }

    fn close(&mut self) -> Result<(), Error> {
        self.send(serde_json::json!({}), 2)
    }
}

/// How many bytes can be read without waiting.
#[cfg(windows)]
fn waiting(stream: &Stream) -> io::Result<usize> {
    use std::os::windows::io::AsRawHandle;
    use std::ptr;

    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    let mut waiting = 0;
    // SAFETY: the handle is open for as long as `stream`, and the null pointers are
    // for the results not asked for.
    let done = unsafe {
        PeekNamedPipe(
            stream.as_raw_handle(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            &raw mut waiting,
            ptr::null_mut(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(waiting as usize)
}

/// Discord takes the first free number from 0 to 9.
#[cfg(windows)]
pub fn open() -> io::Result<Stream> {
    use std::os::windows::fs::OpenOptionsExt;

    use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;

    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    // Whoever holds the pipe may learn who Aaru runs as, not act with its rights.
    options.security_qos_flags(SECURITY_IDENTIFICATION);
    first((0..10).map(|n| options.open(format!(r"\\.\pipe\discord-ipc-{n}"))))
}

#[cfg(unix)]
pub fn open() -> io::Result<Stream> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    let folder = std::path::PathBuf::from(folder);
    first((0..10).map(|n| Stream::connect(folder.join(format!("discord-ipc-{n}")))))
}

fn first(mut attempts: impl Iterator<Item = io::Result<Stream>>) -> io::Result<Stream> {
    attempts
        .find_map(Result::ok)
        .ok_or_else(|| ErrorKind::NotFound.into())
}
