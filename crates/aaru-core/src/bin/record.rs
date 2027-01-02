//! Records the game's commands to `captures/<date>.jsonl`.
//! Run in an administrator terminal (on Linux, with the right to capture), BEFORE
//! starting the game.

#[cfg(any(windows, target_os = "linux"))]
fn main() -> anyhow::Result<()> {
    live::run()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("record only works on Windows and Linux.");
    std::process::exit(1);
}

#[cfg(any(windows, target_os = "linux"))]
mod live {
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, BufWriter};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender, TryRecvError};
    use std::thread;
    use std::time::{Duration, Instant};

    use aaru_core::capture::decoder::Stats;
    use aaru_core::capture::health::Health;
    use aaru_core::capture::recorder::Recorder;
    use aaru_core::capture::{self, Captured};
    use anyhow::{Context, Result, anyhow};
    use chrono::{DateTime, Local};

    const STATUS_EVERY: Duration = Duration::from_secs(10);

    enum Event {
        Started,
        Packet(DateTime<Local>, &'static str, Vec<u8>),
        Marker(DateTime<Local>, String),
        Quit,
        CaptureEnded(Result<()>),
    }

    pub fn run() -> Result<()> {
        let health = Health::default();
        health.install();

        // The project folder, even if the admin terminal opens elsewhere.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures");
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let capture = {
            let (tx, stop) = (tx.clone(), stop.clone());
            thread::spawn(move || {
                let result = capture::run(&stop, |event| {
                    let _ = tx.send(match event {
                        Captured::Started => Event::Started,
                        Captured::Packet(kind, bytes) => Event::Packet(Local::now(), kind, bytes),
                    });
                });
                let _ = tx.send(Event::CaptureEnded(result));
            })
        };

        // Only open the file once the capture has really started.
        match rx.recv()? {
            Event::CaptureEnded(result) => {
                return result.and(Err(anyhow!("the capture stopped right away")));
            }
            Event::Started => {}
            _ => unreachable!("the capture starts before any other event"),
        }
        let path = new_file(&dir)?;
        let out = BufWriter::new(create(&path)?);
        let mut recorder = Recorder::new(out, health)?;
        thread::spawn(move || read_stdin(&tx));

        println!("Capture started: {}", path.display());
        println!("Start the game now.");
        println!("To follow it: aaru --follow \"{}\"", path.display());
        println!("Enter = marker (optional text first), q + Enter = stop.\n");

        let mut last_status = Instant::now();
        let mut capture_result = Ok(());
        let mut warned = false;
        loop {
            let event = match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    // An Aaru may be following the file.
                    recorder.flush()?;
                    rx.recv_timeout(Duration::from_secs(1))
                }
                event => event.map_err(|_| RecvTimeoutError::Disconnected),
            };
            match event {
                Ok(Event::Packet(at, kind, bytes)) => recorder.packet(at, kind, bytes)?,
                Ok(Event::Marker(at, label)) => {
                    let n = recorder.marker(at, &label)?;
                    println!("-- marker {n} {label}");
                }
                Ok(Event::Quit) => stop.store(true, Ordering::Relaxed),
                Ok(Event::CaptureEnded(result)) => {
                    capture_result = result;
                    break;
                }
                Ok(Event::Started) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if recorder.stats().key_errors > 0 && !warned {
                warned = true;
                println!("!! Key error. If it persists: restart the game with record open.");
            }
            if last_status.elapsed() >= STATUS_EVERY {
                last_status = Instant::now();
                print_status(recorder.stats());
            }
        }

        recorder.finish(Local::now())?;
        let _ = capture.join();
        println!("\nDone: {}", path.display());
        print_status(recorder.stats());
        capture_result
    }

    fn read_stdin(tx: &Sender<Event>) {
        for line in io::stdin().lines() {
            let Ok(line) = line else { return };
            let at = Local::now();
            let label = line.trim();
            let quit = label.eq_ignore_ascii_case("q");
            let event = if quit {
                Event::Quit
            } else {
                Event::Marker(at, label.to_owned())
            };
            if tx.send(event).is_err() || quit {
                return;
            }
        }
    }

    fn new_file(dir: &Path) -> Result<PathBuf> {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(dir.join(format!(
            "{}.jsonl",
            Local::now().format("%Y-%m-%d_%H-%M-%S")
        )))
    }

    /// It holds account data: on Linux, only who records it can read it.
    fn create(path: &Path) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(target_os = "linux")]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(path)
    }

    fn print_status(stats: &Stats) {
        println!(
            "{} packets, {} commands, {} key errors, {} ignored frames, {} decoder crashes",
            stats.packets,
            stats.commands,
            stats.key_errors,
            stats.ignored.values().sum::<u64>(),
            stats.decoder_panics,
        );
    }
}
