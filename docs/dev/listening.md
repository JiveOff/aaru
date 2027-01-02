# Listening to the running application

The WebSocket's debug mode, and what it withholds.

- Debug mode only exists in builds made with `--features aaru/debug`, added to the
  build command of [HANDOFF.md](../HANDOFF.md). The maintainer's decision: a build made for others
  never has it, since packets hold too much about the player. Only send what is chosen
  field by field.
- With Settings, Tools and its debug mode on, `listen --packets` on the PC prints
  live what the application sees, over SSH and without administrator rights. It
  reads the key by itself: never print `settings.toml`, which holds it.
- The output is account data, like a capture: same rules. It can be given to
  `analyze`, except for login messages, whose content is withheld.
- `Packets` in `crates/aaru-core/src/local/server.rs` decides what is withheld. Checked live on
  2026-12-27: opening the wish history sends three such messages, all withheld,
  and the key was nowhere else. Login messages and the game's other web pages were
  not checked.
- Aaru keeps states, not events. `crates/aaru/src/tools/events.rs` compares each look with the
  previous one, and sends an event again, with the same number, when the server has
  corrected it. A new event also goes in `server::EVENTS`, `docs/aaru.proto` and
  `Text::event`: a test fails if it is missing from the first two.
- Without the key, only programs and local servers come in. `Origin: null` stays
  refused: Chrome sends it for a local file, and for a web site's sandboxed frame.
- On by default since 0.1.7, at the maintainer's request: a site or a program can ask without any
  setting first. Up to 0.1.6 they were off: `Settings::read` turns them on for those without a key,
  who never used them, and leaves them off for the others. The key is made at launch.
- Tools that ask for access: `crates/aaru-core/src/local/access.rs`, `crates/aaru/src/view/access.rs`.
  Only the hash of their keys is kept, in `tools.toml`, apart from the settings: changing a
  setting starts the server again, which would disconnect them all. The packets of the debug mode
  stay for the key of the settings. The request never opens a window nor notifies while the game
  is open.
- The WebSocket is for what happens, HTTP on the same port for what is asked, such as past
  fights: never send a history at connection. Both speak of the account through the same
  functions of `events.rs` and `gear.rs`: a field added to one is in the other. Neither gives
  the UID, the nickname, nor the gear of a fight, whose file is made to be shared.
- A tool may rely on `docs/websocket.md` and `docs/http.md`: add fields freely, but raise `API` when
  one is removed or changes meaning.

## Trying a build without restarting the game

`record` captures on its own, and any build of Aaru can read what it writes:

1. Build `record` and copy it out of `target`, so that the next builds do not replace it:
   `cargo build --release -p aaru-core --bin record`. It still writes in the project's `captures/`.
2. Start the copy before the game, in an administrator terminal. On Linux, give it the right to
   capture once: `sudo setcap cap_net_raw=ep <copy>`.
3. Start Aaru with the command that `record` prints: `cargo run --release -p aaru -- --follow <file>`
   does the same with the current code. Close it, build, start it again: the game stays open.

Aaru reads the session from its start, then goes on live, overlay and Discord included. It needs
no right to capture.

- **These files hold account data, and the keys of the web pages opened in game.** Never share nor
  commit them, and delete them once done. On Linux, only the user who runs `record` can read them, so
  do not run it with `sudo`.
- What was saved of the account is shown, but the session is not added to it: fights, trail and the
  rest would be written again at each start. Use the usual Aaru to play.
- What goes online because of a packet is off: the account sent to Teyvat.me, the wishes and history
  read when their page opens in game, the names of the Miliastra's stages.
- The state of the game comes from the recording alone, not from its process: its closing is seen
  after 30 seconds of silence, or at once when it disconnects.
- Close the usual Aaru first: both would speak to Discord and use the same port for tools.
