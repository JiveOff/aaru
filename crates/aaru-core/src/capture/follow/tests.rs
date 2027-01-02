use std::fs;
use std::io::Write;
use std::path::PathBuf;

use super::*;

struct Recording {
    path: PathBuf,
    file: File,
    start: DateTime<Local>,
}

impl Recording {
    fn new(name: &str) -> Self {
        let name = format!("aaru-follow-{name}-{}.jsonl", std::process::id());
        let path = std::env::temp_dir().join(name);
        Self {
            file: File::create(&path).unwrap(),
            path,
            start: Local::now() - TimeDelta::hours(1),
        }
    }

    fn follow(&self) -> Follower {
        Follower::open(self.path.to_str().unwrap()).unwrap()
    }

    fn write(&mut self, text: &str) {
        self.file.write_all(text.as_bytes()).unwrap();
    }

    fn time(&self, seconds: i64) -> String {
        (self.start + TimeDelta::seconds(seconds)).to_rfc3339()
    }

    fn login(&mut self, seconds: i64) {
        let time = self.time(seconds);
        self.write(&format!(
            "{{\"type\":\"connection\",\"time\":\"{time}\",\"event\":\"handshake_requested\"}}\n"
        ));
    }

    fn command(&self, seconds: i64, dir: &str, id: u16) -> String {
        let time = self.time(seconds);
        format!(
            "{{\"type\":\"command\",\"time\":\"{time}\",\"dir\":\"{dir}\",\"command_id\":{id},\
             \"header_len\":2,\"size\":2,\"data\":\"CAE=\"}}\n"
        )
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// What was read, in short, without the ticks.
fn read(follower: &mut Follower) -> Vec<String> {
    let mut seen = Vec::new();
    follower
        .catch_up(|_, event| note(&mut seen, event))
        .unwrap();
    seen
}

fn note(seen: &mut Vec<String>, event: Event) {
    match event {
        Event::Packet { decoded, .. } => seen.extend(decoded.iter().map(|d| match d {
            Decoded::Command { id, message, .. } => {
                assert_eq!(message, &[8, 1]);
                id.to_string()
            }
            Decoded::Connection(event) => (*event).to_owned(),
            _ => "other".to_owned(),
        })),
        Event::Closed => seen.push("closed".to_owned()),
        Event::Opened => seen.push("opened".to_owned()),
        Event::Ready | Event::Tick => {}
    }
}

#[test]
fn reads_on_from_where_it_was() {
    let mut recording = Recording::new("reads-on");
    recording.login(0);
    let line = recording.command(1, "sent", 7);
    recording.write(&line);
    let mut follower = recording.follow();
    assert_eq!(read(&mut follower), ["handshake_requested", "7"]);
    assert!(read(&mut follower).is_empty());

    let line = recording.command(2, "received", 8);
    recording.write(&line);
    assert_eq!(read(&mut follower), ["8"]);
}

#[test]
fn a_line_still_being_written_is_read_once_whole() {
    let mut recording = Recording::new("cut");
    recording.login(0);
    let marker = "{\"type\":\"marker\",\"time\":\"\",\"n\":1,\"label\":\"é\"}\n";
    // In the middle of a letter.
    let cut = marker.find('é').unwrap() + 1;
    recording.file.write_all(&marker.as_bytes()[..cut]).unwrap();
    let mut follower = recording.follow();
    assert_eq!(read(&mut follower), ["handshake_requested"]);
    recording.file.write_all(&marker.as_bytes()[cut..]).unwrap();
    let line = recording.command(1, "sent", 7);
    recording.write(&line);
    assert_eq!(read(&mut follower), ["7"]);
}

#[test]
fn sessions_end_at_the_time_of_the_recording() {
    let mut recording = Recording::new("sessions");
    recording.login(0);
    let lines = [
        recording.command(5, "sent", 7),
        // The server alone, after the game closed.
        recording.command(40, "received", 8),
    ];
    recording.write(&lines.concat());
    recording.login(60);
    let mut follower = recording.follow();
    let seen = read(&mut follower);
    assert_eq!(
        seen,
        ["handshake_requested", "7", "closed", "handshake_requested"]
    );

    let start = recording.start.timestamp();
    let line = recording.command(61, "sent", 9);
    recording.write(&line);
    let mut since = None;
    follower
        .catch_up(|_, event| {
            if let Event::Packet { since: at, .. } = event {
                since = Some(at);
            }
        })
        .unwrap();
    assert_eq!(since, Some(start + 60));
}

/// An hour after its last line, the game is not there any more.
#[test]
fn an_old_recording_is_over() {
    let mut recording = Recording::new("old");
    recording.login(0);
    let mut follower = recording.follow();
    assert_eq!(read(&mut follower), ["handshake_requested"]);
    let stop = AtomicBool::new(false);
    let mut seen = Vec::new();
    follower
        .run(&stop, |_, event| {
            note(&mut seen, event);
            stop.store(true, Ordering::Relaxed);
        })
        .unwrap();
    assert_eq!(seen, ["closed"]);
}
