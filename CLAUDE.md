# Aaru (passive network listening)

Show the current Genshin Impact region/zone on Discord by reading the game's
packets. Native Windows, Rust, small command-line binary.

To pick up the work, read `docs/HANDOFF.md`: current state, commands and
traps. It points to one file per subject in `docs/dev/`: open only those you need.

Everything in this repository is written in English: code, comments, messages,
documentation and commits. The only exceptions are the French game names in
`data/fr/` and the application's French interface text.

## Project rules

- Read-only. No injection, no memory reading, no proxy, no packet modified or
  sent to the game.
- No data leaves the machine, apart from the activity sent to the local Discord
  client, and the requests for the wishes and the account's history: sent to the game's
  own web service, only when the user clicks or opens the page in game (Feedback, wish
  history), with a switch for the second. Their key gives access to the account's
  history: never log it, save it, export it or send it elsewhere. The game's images and the
  descriptions of talents are asked to gi.yatta.moe when they are shown, and GitHub
  is asked for Aaru's latest version, for its release notes after an update, and for
  announcements: no identifier in these requests, and a switch to turn off each of the
  three, the release notes going with the version. An update is only downloaded when the user clicks, and
  only installed if the maintainer's key has signed it.
  The Map page asks HoYoverse's sites for the background, the points, the names and the floors
  of its official map, when it is opened, with the switch of the images, then for the players' note of a point that
  is clicked, and its picture when its button is: no identifier either, and never put these files in the repository. The Routes tab asks them for
  the recommended routes too, and the overlay for the background around the player, when the radar or a route
  is shown.
  Another setting, off by default, sends the account to teyvat.me: the UID and the parts that the
  player chose, with an import key that they made there. Its key is in `secret`: never log it,
  nor put it in the settings, the diagnostic information or a message.
  The chests that the game showed go with it, never what the player marked by hand.
  The points marked on teyvat.me's map are only read with a token that the player pastes, which reads all
  they have there: two requests, then it is forgotten. Only a setting of its own, off by default, keeps it,
  in `secret` too, to read them again every 5 minutes; turned off, it is forgotten. Never log it.
  The name and the cover of the Miliastra's stage that the player enters are asked to HoYoLAB, with a switch of its
  own: the stage's number and the server are sent, never the UID.
  The routes made by players are asked to api.qiqis-notebook.com when their list or one of them is
  shown, with a switch of its own: its team agreed on 2026-12-30, in exchange for a credit with a
  link and a clear user agent. Be gentle with it, see `docs/dev/routes.md`. The lists, the points and
  the routes are never put in the repository.
  A setting off by default also asks api.lunaris.moe, with no identifier either;
  nothing it answers is written to disk or put in the repository.
- Buttons: very subtle, without a border, in a bar at the top of a page (`quiet()`); the normal
  ones, with a thin border, everywhere else in the page (`framed()`). One size for all. See
  "Buttons" in `docs/dev/interface.md`.
- Captures contain session and account data: `captures/` goes into
  `.gitignore` from the very first commit. Never commit them.
- Claude Code runs in a **normal** terminal. Capturing requires administrator
  rights: the maintainer runs the binary in a separate administrator terminal. Claude
  then reads the files in `captures/`.

## Git

The rules are in `CONTRIBUTING.md`. For agents, they win over the defaults of their tools:

- Name a branch after what it changes (`fix/cooldown-order`), never after a session.
- Never merge `main` into a branch that has a pull request: `git rebase origin/main`, then
  `git push --force-with-lease`, without asking, on a branch that only you work on. Only for a
  conflict or something needed from `main`. If someone else pushed to it or built on it, ask first.
- If a push is refused, look at what the remote branch holds before anything else: never force
  over commits that you do not know.
- Never rewrite `main`, a tag, a fork's branch, or commits signed by someone else.
- Merge only with the maintainer's agreement: squash (`merge_method=squash`, with the title of the
  pull request and its number, and a body that says what changed in a few lines), unless the
  commits are clean and worth keeping, then `merge`. Never `rebase`.
- After a squash, a branch stacked on the merged one moves with
  `git rebase --onto origin/main <old base>`.
- A branch that groups others for a trial build may merge them. It never gets a pull request.

## License

Aaru is under GPL-3.0-only (MIT up to 0.1.3). Do not add code or a library whose license
is not compatible with it. `NOTICE.md` lists the files that stay under MIT.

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

## Upstream contributions

Irminsul requires human review of all generated code, its explicit disclosure
and an `Assisted-by:` trailer. Autonomous agents are forbidden there: do not
open PRs or issues.
