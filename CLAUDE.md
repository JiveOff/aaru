# Aaru (passive network listening)

Show the current Genshin Impact region/zone on Discord by reading the game's
packets. Native Windows, Rust, small command-line binary.

To pick up the work, read `docs/HANDOFF.md`: current state, commands and traps.

Everything in this repository is written in English: code, comments, messages,
documentation and commits. The only exceptions are the French game names in
`data/fr/` and the application's French interface text.

## Project rules

- Read-only. No injection, no memory reading, no proxy, no packet modified or
  sent to the game.
- No data leaves the machine, apart from the activity sent to the local Discord
  client, and the wish history request: sent to the game's own web service, only
  when the user clicks. Its key gives access to the account's wishes: never log
  it, save it or send it elsewhere. The game's images and the
  descriptions of talents are asked to gi.yatta.moe when they are shown, and GitHub
  is asked for Aaru's latest version, for its release notes after an update, and for
  announcements: no identifier in these requests, and a switch to turn off each of the
  three, the release notes going with the version. An update is only downloaded when the user clicks, and
  only installed if Antoine's key has signed it.
  A setting off by default also asks api.lunaris.moe, with no identifier either;
  nothing it answers is written to disk or put in the repository.
- Captures contain session and account data: `captures/` goes into
  `.gitignore` from the very first commit. Never commit them.
- Claude Code runs in a **normal** terminal. Capturing requires administrator
  rights: Antoine runs the binary in a separate administrator terminal. Claude
  then reads the files in `captures/`.
- One step at a time: do not write the Discord part before the zone packet has
  been identified in a real capture.

## Technical basis

Decoding library: `auto-artifactarium` from https://github.com/tawan475/irminsul
(MIT, folder `crates/auto-artifactarium`), a fork of
https://github.com/konkers/auto-artifactarium that also reads compressed messages.
Copied in `vendor/auto-artifactarium`, with limits against forged packets: see its `AARU.md`.
Integration example: https://github.com/konkers/irminsul (MIT), mainly
`src/monitor.rs`, `src/capture/pktmon_backend.rs` and `keys/gi.json`.

- UDP traffic, ports 22101 and 22102.
- Windows capture: `pktmon` crate (0.6.2 in Irminsul, `tokio` feature), so
  Npcap is not needed.
- `GameSniffer::new().set_initial_keys(...)`, then `receive_packet(bytes)`
  returns `GamePacket::Commands(Vec<GameCommand>)`.
- The capture must start **before** logging into the game, otherwise the
  session key cannot be found. If it is lost: restart the game.
- Irminsul uses the nightly toolchain and the 2024 edition.

### Pitfalls found while reading the code

- In the original library, not in the fork, `GameCommand.proto_data` contains the
  header (`PacketHead`) **followed by** the message. The real message is
  `proto_data[header_len as usize..]`. Without this split, the fields of both get
  mixed up.
- Irminsul's "Log raw packets" option writes `proto_data` without `header_len`.
  Our own log is a better choice.
- `GamePacket::Commands` does not give the direction (client/server).

## What we are looking for

Names taken from a private server implementation, **to be confirmed on official
traffic**. Its command IDs do not apply to 7.3: do not reuse them.

| Message | Expected content | Use |
|---|---|---|
| `EnterWorldAreaReq` / `Rsp` | `area_type` (1 or 2 = zone level), `area_id` | Region and subzone |
| `PlayerEnterSceneNotify` | scene, position | Domain, Serenitea Pot, etc. |
| `CombatInvocationsNotify` | entity movements | Plan B only |

Command IDs and field numbers change between versions.
Heuristic to try: in that server, `Rsp` returns the same `area_type` and
`area_id` as `Req`. So, when crossing a border, look for two small messages
close together, with different IDs, carrying the same two varints.

## Steps

### 1. Recorder
`record` binary: captures, decrypts, and writes one JSON line per command to
`captures/<date>.jsonl`: timestamp, `command_id`, `header_len`, size, message in
base64 (without the header). Enter key = "marker" line.

Done when: a session, from login to a few minutes of play, is decrypted without
a key error.

### 2. Identification
Scenario played by Antoine, with a marker at each action:
1. start `record` as administrator, then the game, then log in;
2. stand still for 30 s (background noise);
3. walk across a Mondstadt ↔ Liyue border, back and forth, three times;
4. teleport to another region;
5. enter a domain and leave it.

`analyze` binary or script: decode the protobufs without a schema and rank the
commands present around the markers but absent from the background noise.

Done when: the same zone ID comes back on every crossing from the same side.

### 3. Zone table
Map `area_id` → name in an editable data file. An unknown zone is shown as
"Teyvat" and its ID is logged.

### 4. Discord
Local RPC client (crate to be chosen after checking that it is maintained).
Create the application on the Discord developer portal: Antoine does this and
provides the Client ID. Only send an update when the zone changes, and clear the
activity when the game closes.

### 5. Resilience to patches
Move command IDs and field numbers to a config file.
Automate the heuristic of step 2 if it has proved reliable.

## Upstream contributions

Irminsul requires human review of all generated code, its explicit disclosure
and an `Assisted-by:` trailer. Autonomous agents are forbidden there: do not
open PRs or issues.
