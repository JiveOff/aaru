//! Enregistre les commandes du jeu dans `captures/<date>.jsonl`.
//! À lancer dans un terminal administrateur, AVANT de démarrer le jeu.

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    windows::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("record ne fonctionne que sous Windows (capture PktMon).");
    std::process::exit(1);
}

#[cfg(windows)]
mod windows {
    use std::fs::{self, File};
    use std::io::{self, BufWriter};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::thread;
    use std::time::{Duration, Instant};

    use aaru_core::capture::{self, Captured};
    use aaru_core::decoder::Stats;
    use aaru_core::health::Health;
    use aaru_core::recorder::Recorder;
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

        // Dossier du projet, même si le terminal admin s'ouvre ailleurs.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("captures");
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

        // N'ouvre le fichier qu'une fois la capture réellement démarrée.
        match rx.recv()? {
            Event::CaptureEnded(result) => {
                return result.and(Err(anyhow!("la capture s'est arrêtée aussitôt")));
            }
            Event::Started => {}
            _ => unreachable!("la capture démarre avant tout autre événement"),
        }
        let path = new_file(&dir)?;
        let out = BufWriter::new(File::create_new(&path)?);
        let mut recorder = Recorder::new(out, health)?;
        thread::spawn(move || read_stdin(&tx));

        println!("Capture démarrée : {}", path.display());
        println!("Lance le jeu maintenant.");
        println!("Entrée = marqueur (texte facultatif avant), q + Entrée = arrêter.\n");

        let mut last_status = Instant::now();
        let mut capture_result = Ok(());
        let mut warned = false;
        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Event::Packet(at, kind, bytes)) => recorder.packet(at, kind, bytes)?,
                Ok(Event::Marker(at, label)) => {
                    let n = recorder.marker(at, &label)?;
                    println!("-- marqueur {n} {label}");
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
                println!("!! Erreur de clé. Si elle persiste : relancer le jeu, record ouvert.");
            }
            if last_status.elapsed() >= STATUS_EVERY {
                last_status = Instant::now();
                recorder.flush()?;
                print_status(recorder.stats());
            }
        }

        recorder.finish(Local::now())?;
        let _ = capture.join();
        println!("\nTerminé : {}", path.display());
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
        fs::create_dir_all(dir).with_context(|| format!("création de {}", dir.display()))?;
        Ok(dir.join(format!(
            "{}.jsonl",
            Local::now().format("%Y-%m-%d_%H-%M-%S")
        )))
    }

    fn print_status(stats: &Stats) {
        println!(
            "{} paquets, {} commandes, {} erreurs de clé, {} trames ignorées, {} plantages du décodeur",
            stats.packets,
            stats.commands,
            stats.key_errors,
            stats.ignored.values().sum::<u64>(),
            stats.decoder_panics,
        );
    }
}
