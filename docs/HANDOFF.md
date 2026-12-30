# Handoff for the next agent

State on 2026-12-27, game version 7.3. Read `CLAUDE.md` first: its rules are
binding. This file says where things are. When it and the code disagree, trust the
code and fix this file.

## What Aaru is

A personal desktop application (GPUI, dark Linear-like style) that reads Genshin
Impact's network traffic passively. It shows fights (DPS, damage origins,
rotation, gcsim export), the current team, characters, artifacts, inventory, achievements,
exploration, endgame modes, wish history, and a customizable Discord presence.

A one-minute video shows it in use:

https://github.com/user-attachments/assets/47dc365e-6aa5-408e-acf9-9d368e3bb2ae

Formerly "Genshin Helper", in a folder called `rust-rp`. The only trace left is
`OLD_FOLDER` in `app/src/settings.rs`, which must stay: it carries over the
user's history and settings.

## Working with Antoine

- Speak French, informally ("tu"), in plain words. Everything written in the
  repository is in English.
- Show a picture of anything visual. For a large new screen, make a mockup first:
  it is sent to Antoine in private, and never goes in the repository.
- Ask before replacing or closing the application on the PC, before force
  pushing, and before committing or pushing when not asked to.
- Say plainly what was only tested on recordings and what was seen live.

## By subject

Read only the one your work touches, and write what you learn there rather than here.

| File | What it holds |
|---|---|
| [linux.md](dev/linux.md) | The experimental version. For testers: [linux.md](linux.md). |
| [rotation.md](dev/rotation.md) | How attacks become `N1`, `E` or `Q`, and how far the gcsim export is from the game. |
| [fights.md](dev/fights.md) | How long a fight lasts, when it ends, what counts, and how past fights are kept. |
| [effects.md](dev/effects.md) | Who triggered a reaction, and who buffs whom. |
| [training.md](dev/training.md) | The Training page, off in published builds. |
| [interface.md](dev/interface.md) | Keyboard, animations, first launch, overlay, and Aaru without its window. |
| [account.md](dev/account.md) | Wishes, play sessions, achievements, inventory, goals, and one folder per account. |
| [teyvat.md](dev/teyvat.md) | Sending the account to Teyvat.me: what goes, when, and what the site expects. Reading the points of its map. |
| [listening.md](dev/listening.md) | The WebSocket's debug mode, and what it withholds. |
| [map.md](dev/map.md) | The Map page: chests, position, where the player went, and the official map. |
| [routes.md](dev/routes.md) | Farming routes: where they come from, the teleport points, and the guide over the game. |

## Layout

| Path | Role |
|---|---|
| `src/` | `aaru-core`: capture, decoding, game state. No UI. |
| `config/protocol.toml`, `src/protocol.rs` | Every command ID and field number, and how they are loaded. Change on each patch. |
| `src/live.rs`, `src/capture.rs` | Live capture loop (Windows and Linux). |
| `src/capture_linux.rs`, `src/game_linux.rs`, `src/wish_log/wine.rs` | What is specific to Linux, see [dev/linux.md](dev/linux.md). |
| `src/report.rs` | The diagnostic information that users copy from the settings or the loading screen into an issue. |
| `src/session.rs`, `src/game.rs` | When the game opens and closes, from its packets and the system's process list. |
| `src/tracker.rs`, `src/zones.rs`, `src/endgame.rs` | Location and game mode. |
| `src/trail.rs`, `app/src/view/map/trail.rs` | Where the player went: the file, and its lines on the map. |
| `src/floors.rs`, `config/floors.toml` | The floors under the ground: which one a place is on, and their plans. |
| `src/quests.rs`, `config/quest_points.toml` | Which World Quests the points of the official map stand for. |
| `src/regions.rs`, `app/src/view/map/names.rs` | The names of the nations, regions and places on the map. |
| `src/found.rs` | The points that the player marked as found on the Map page. |
| `src/sessions.rs`, `app/src/view/sessions.rs` | When each account was played, and the list in the settings. |
| `src/ticks.rs`, `app/src/view/map/import.rs` | The points that the player ticked on the official map, and the window to paste them. `src/teyvat_map.rs` reads those of Teyvat.me's map. |
| `src/routes.rs`, `src/water.rs`, `src/guide.rs` | Farming routes, the water that they avoid, and the player along one of them. |
| `src/combat.rs`, `src/origins.rs`, `src/steps.rs` | Fights, where damage comes from, which hit of a string. `combat/` has a file for each kind of news: hits, effects, moves, entities, DPS tests, and `fight.rs` for the fight as kept. |
| `src/history.rs`, `src/fight_store.rs` | Past fights: totals of all of them, and the recent ones whole. |
| `src/marks.rs` | Past fights pinned or deleted by the player. |
| `src/reactions.rs` | Which reaction a number stands for. |
| `src/gcsim.rs` | Rotation notation and gcsim config. |
| `src/training.rs` | Following a rotation of the catalogue, and what went wrong. |
| `src/roster.rs`, `src/gear.rs`, `src/good.rs` | Characters, gear, GOOD export. |
| `src/materials.rs` | Kinds of items in the bag, and the currencies. |
| `src/wishes.rs` | Wish history: storage, merging, pity. |
| `src/banners.rs` | What event banners featured: 50/50 won or lost. |
| `src/wish_log.rs` | Reads it from the game's web service. |
| `src/web_key.rs` | The key of a web page that the player opens in game, read in the packets. |
| `src/ledger.rs`, `app/src/ledger.rs`, `app/src/view/ledger.rs` | Primogems, crystals and resin earned and spent: reading and keeping them, when to read, and the page. |
| `src/wish_files.rs` | UIGF (StarDB), paimon.moe and CSV files. |
| `src/ledger_files.rs` | CSV files of the primogems, crystals and resin. |
| `src/server.rs`, `app/src/tools.rs`, `app/src/tools/` | WebSocket for other tools: the server, and what it sends. Documented in `docs/websocket.md`. |
| `src/leyline.rs`, `src/teyvat.rs`, `app/src/teyvat.rs`, `src/secret.rs` | The account sent to Teyvat.me, see [dev/teyvat.md](dev/teyvat.md): the file, the requests, when they go, and where the key is kept. |
| `docs/aaru.proto`, `build.rs`, `src/protobuf.rs` | The same messages in protobuf, made from the JSON by following the `.proto`. A new field must be added there: a test of the app fails otherwise. |
| `LICENSE`, `NOTICE.md` | GPL-3.0-only for the code after 0.1.3, and what it does not cover. |
| `about.toml`, `about.hbs`, `deny.toml` | Licenses a dependency may have, and the file of their texts that goes with a published build. |
| `config/credits.toml`, `src/credits.rs` | What Aaru uses and who to thank: the acknowledgements in the settings and the table of `NOTICE.md`. |
| `docs/game-update.md` | What to do when the game is updated, about every six weeks. |
| `docs/releases.md` | Version numbers, how to publish, and the plan for installing updates. |
| `src/github.rs` | Questions to GitHub about new versions and announcements, and how often. |
| `src/updates.rs`, `.github/workflows/release.yml` | Finding, checking and installing a newer version, and the draft release made from a tag. |
| `app/src/view/whats_new.rs` | What changed, shown after an update. It reads the release notes: their format is in `docs/releases.md`. |
| `app/src/view/releases.rs` | The notes of every version, in the settings. |
| `src/announcements.rs`, `app/src/view/notice.rs` | The line above the page, from Antoine's issues on GitHub. How to write one: `docs/releases.md`. |
| `src/client.rs` | The version of the game, read when it logs in, and whether it is newer than `config/protocol.toml`. |
| `app/src/home.rs`, `app/src/tray.rs` | The main window, which may close while Aaru runs, and the icon of the notification area. |
| `app/src/startup.rs`, `app/src/instance.rs` | Opening Aaru with the computer, and one Aaru at a time. |
| `app/src/setup.rs`, `app/src/view/setup.rs` | Installing Aaru on Windows and removing it, and the window for it. See `docs/releases.md`. |
| `app/src/restart.rs`, `tools/sign_release.sh` | Starting again after an update, and signing a release with Antoine's GPG key. |
| `src/bin/` | `record` (capture to file), `analyze` (explore a capture), `presence` (command-line presence), `listen` (what the WebSocket sends). |
| `app/src/engine.rs` | Capture, fights and Discord, off the UI thread. |
| `app/src/accounts.rs` | One folder per account, and the one on display. |
| `app/src/view.rs`, `app/src/view/` | The window, one file per page. What a page alone remembers goes in a struct of its own there (`FightView`, `WishView`…), not in `Stats`. |
| `app/src/view/accounts.rs` | The account at the top of the menu, and the list to switch. |
| `app/src/view/motion.rs` | Movements in the window: pages, blocks, menu highlight. |
| `app/src/view/map/moves.rs` | Movements in the Map page: points, list, camera. |
| `app/src/view/onboarding.rs`, `logo.rs` | First launch, and the logo drawn as shapes. |
| `app/src/overlay.rs`, `app/src/overlay/system.rs` | What is drawn over the game, and its window on Windows. |
| `app/src/overlay/linux.rs`, `app/src/overlay/x11.rs` | The same window on Linux, and where the game is. |
| `app/src/overlay/nearby.rs` | Chests around the player: the radar and the circle. |
| `app/src/glide.rs` | The player's marker between two positions, on the map and on the radar. |
| `app/src/overlay/layout.rs`, `app/src/view/placement.rs` | Where its elements go, and the small screen of the settings where they are dragged. |
| `app/assets/logo/` | Aaru's logo: in colour, outlined, and as a small icon. `aaru.ico`, for the executable (`app/aaru.rc`), is made from `aaru.svg`: 16 to 256 px, transparent. |
| `app/src/overlay/node.rs`, `app/src/overlay/web.rs`, `src/page.rs` | The overlay for OBS: the same drawing written in HTML, and the small web server that gives it. |
| `app/src/text.rs`, `app/src/text/` | All interface text, English and French: a file for each page, with both languages. `text.rs` has what several pages share. |
| `.claude/skills/gpui-kit/` | How to use GPUI Kit, by its authors, copied as is from the commit of the version Aaru uses (`skills/gpui-kit` in its repository, 1.1.0, `69b14e8`). Copy it again when `gpui-kit` changes version. |
| `config/` | What is written by hand: packet numbers, credits, and the highest exploration known per area. |
| `data/`, `tools/sources.toml` | The game's data, not in Git since 2026-12-29 (asked by Antoine). `python3 tools/update.py` makes it, from the commits listed in `sources.toml`; `build.rs` says when to run it again. Never edit it by hand, nor commit it: change the script. |
| `.github/workflows/data.yml` | Makes it for the other workflows, and keeps it in a cache until a script or a source changes. |
| `docs/fight-format.md`, `src/fight_file.rs` | Open format for shared fights, and its export. |
| `src/notebook.rs`, `app/src/view/map/players.rs` | The routes made by players, read live from Qiqi's Notebook with its team's agreement: see `dev/routes.md`. |
| `src/images.rs`, `app/src/assets.rs` | The game's images: downloaded when first shown, then kept in `images`, beside an installed Aaru, otherwise in `%APPDATA%\Aaru`. |
| `app/src/arrival.rs` | The grey shape in the place of an image that is not there yet, and how the image comes in. |
| `app/src/pictures.rs` | The same images once decoded: show them with `picture`, never with `img` and a name, or GPUI keeps them until Aaru closes. |
| `src/wiki.rs`, `app/src/view/skills.rs` | What talents and constellations do, asked to gi.yatta.moe when a character's page is opened. Never written to disk: Antoine does not want this data stored. |
| `src/upcoming.rs`, `app/src/view/upcoming.rs` | The setting that asks api.lunaris.moe, off by default. Its answers and images stay in memory, and nothing is asked while it is off. Do not mention it in the README (Antoine). Its prices are checked against the usual ones (`planner::Price`): if they differ, no plan is shown. |
| `app/build.rs`, `app/aaru.rc` | The properties of `aaru.exe`: name, version, rights. |
| `captures/` | Git-ignored. |

## Build and test

Development happens on a Mac; the application is built, tested and run on a
Windows PC over SSH. The PC has no Python, and its copy of the project is
not a Git checkout: sources are pushed as a tar archive. The address is not stored here: ask Antoine.
Below, `$PC` is `user@host`; the project is in `Dev\Genshin\aaru` under the
user's home folder. Run everything from the repository root on the Mac.

No image is in the executable or needed to build it. `data/images.json` says where to
download each one: made by `tools/list_images.py`, to run when a change
adds a kind of image. An image missing from that list is never asked for,
except those of talents (`images::TALENTS`), which the site names itself. A changed
width only applies to images not downloaded yet.

Before the first build, and when the compiler asks for it: `python3 tools/update.py`
(Python 3.11 or later, 90 seconds). The PC gets the result with the rest.

Push, format and lint:

```bash
COPYFILE_DISABLE=1 tar cf - .cargo Cargo.toml Cargo.lock CLAUDE.md .gitignore build.rs config docs data keys src tests app tools vendor | ssh "$PC" 'cd Dev\Genshin\aaru && set "PATH=%USERPROFILE%\.cargo\bin;%PATH%" && set CARGO_TARGET_DIR=target\check&& tar xf - && cargo fmt --all & cargo clippy --release --workspace --all-targets'
```

Test and build (501 tests):

```bash
ssh "$PC" 'cd Dev\Genshin\aaru && set "PATH=%USERPROFILE%\.cargo\bin;%PATH%" && set CARGO_TARGET_DIR=target\check&& cargo test --release --workspace && set AARU_COMMIT='"$(git rev-parse --short=7 HEAD)"'&& cargo build --release --workspace && powershell -ExecutionPolicy Bypass -File tools\ask_admin.ps1 target\check\release\aaru.exe'
```

`tools/ask_admin.ps1` makes `aaru.exe` ask for administrator rights when it is opened, as
the published one does. Without it, start it as administrator. Never use it on a `driver`
build: Windows starts a program that asks for rights in a new environment, without the
`APPDATA` or the redirections given by a script that does not have those rights itself, so
it would open the real data.

`AARU_COMMIT` is the commit shown at the bottom left of the window: the PC has no Git
folder to read it from.

`cargo fmt` runs on the PC, so bring the sources back before editing or
committing:

```bash
ssh "$PC" 'tar cf - -C Dev\Genshin\aaru Cargo.lock src tests app' | tar xf -
```

`target\check` is for building; the version Antoine opens is in
`target\release`. Copy `aaru.exe` there only once the running one is closed.

### CI

`.github/workflows/ci.yml` runs on every pull request and on `main`: format of
the whole workspace, clippy (for the Windows target, warnings are errors), and the tests
of `aaru-core` and of the application, all on Linux. What is only compiled for Windows is
linted there but not tested: `release.yml` tests and builds on Windows, for a `v*` tag, a
change to the packaging, or a push to `main`.

`Cargo.toml` turns on three more lints: functions over 100 lines, functions too complex,
and `unwrap` outside tests. The functions already over the limit when this was added, on
2026-12-29, have an `#[expect]`: shorten one, and clippy asks to remove its line. Do not
add new ones: cut the function instead.

`linux.yml` lints and packs the experimental Linux version, for x86-64 and ARM, when one of
its own files changes or on demand. `release.yml` calls it for a tag.

### Looking at the interface

The `driver` feature drives the window from standard input, off screen. Build it
in its own target folder:

```bash
ssh "$PC" 'cd Dev\Genshin\aaru && set "PATH=%USERPROFILE%\.cargo\bin;%PATH%" && set CARGO_TARGET_DIR=target\driver&& set CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true&& cargo build --release -p aaru --features driver'
```

Then run a `.cmd` file on the PC like this one:

```bat
cd /d %USERPROFILE%\Dev\Genshin\aaru
set GPUI_KIT_DRIVER=stdin
set APPDATA=%CD%\target\driver\appdata
target\driver\release\aaru.exe --replay captures\<file>.jsonl < target\driver\steps.txt > target\driver\out.txt 2>&1
```

- `steps.txt` holds one command per line: `wait 8000`, `click X Y`, `type`,
  `resize`, `screenshot <absolute path>.png`, `quit`.
- Setting `APPDATA` keeps the check away from the user's real history.
- A window cannot open from an SSH session. Start the `.cmd` with a temporary
  scheduled task (`schtasks /create … /it`, `/run`, then `/delete`).
- The picture may land a second after the task ends: retry before assuming a
  failure.

## Diagnostic information

Settings > Help > Diagnostic information, on every system: users copy it into an issue,
which is public. The loading screen has the same button at the bottom, along with the version
and the commit, since the settings cannot be reached from there. `src/report.rs` keeps it in memory only. Never note anything of the
account there, nor a key, an address or a path that `without_user` would not clean. The
issue forms ask for it.

## Traps

- The capture must start **before** the game logs in. After replacing the
  application, Genshin has to be restarted.
- A session joined midway gives no key error: the library silently waits for the
  first segments. `Decoded::LoginMissed` reports it, when the game sends
  data without a login having been seen. Received data proves nothing, see below.
- The server keeps sending for a while after the game closes. When the game opens
  again, `src/session.rs` ignores everything until its login handshake: these
  leftovers once showed "Session unreadable" on the title screen (likely cause,
  2026-12-27, not reproduced). Key errors must also last 15 s to be shown.
- Nothing announces that the player goes back to the login screen. In the captures, the
  game goes silent, the server alone sends for 30 s more, then disconnects (seen 4
  times on 2026-12-27; login screen or closed game, the captures do not say which).
  So only what the game sends proves that it is played: `src/session.rs` shows it as
  open but not connected after 10 s, and ends the session after 30 s, or 3 s after a
  disconnection. Leaving the teapot disconnects too, but connects again in 0.2 s.
- Discord says nothing when it closes, and an activity is only sent when it
  changes: `src/discord.rs` looks at the pipe every 2 s, or a restarted Discord
  would stay empty until the next zone. Do not read the pipe from another thread:
  on Windows, a pending read blocks the writes.
- `src/game.rs` only reads process names from a system snapshot. Do not open the
  game's process (some crates, such as `sysinfo`, do).
- Captures hold account data. Read them on the PC, print numbers only, never
  copy or commit them.
- A command in `protocol.toml` is known by observation, not by documentation.
  `src/bin/analyze.rs` describes the search modes; they all work on a capture.
- The game reuses entity IDs between bosses, and announces the team slightly
  after its first hits. `tests/combat.rs` covers both.
- The server compresses some messages (Oodle Network 1, length once decompressed in
  field 8 of `PacketHead`), at times the login answer (5855) that carries the session
  key. konkers' library cannot read them, hence "Session unreadable" on some logins
  (2026-12-27: 20351 bytes instead of 25908). This is why the library is tawan475's
  fork, which decompresses them. It says key errors only once: `Decoder` repeats them.
- That library is copied in `vendor/auto-artifactarium`, with limits against forged
  packets: its `AARU.md` lists what differs. Keep them when taking a newer version. Its
  own tests: `cargo test -p auto-artifactarium`.
- The capture can miss a packet (seen on 2026-12-29, reason unknown): the game never sends
  it again, and that library then waited for it for the rest of the session, saying nothing
  of teams or places while the hits still came. Now, once the other side has said for 2 s
  that it has what is missing, `KcpSniffer::acknowledged` reads on without it. If a
  compressed message was in the gap, the next ones cannot be read until a new connection:
  `Decoded::Incomplete`, and the app asks to log in again. The diagnostic information
  counts the gaps, what PktMon says it missed, and what `src/live.rs` left out.
- `record` does not keep `PacketHead`, so a capture does not show field 8.
- No keyboard hook: ruled out for anti-cheat and privacy reasons. Dashes and
  jumps come from the packets.
- "Extrême" is "Fearless" in English, not "Dire" ("Sinistre").

## After a game update

Follow `docs/game-update.md`: what is rebuilt by itself, what has to be recorded in
game, and why nothing may be pushed before the patch is out.

## State

Done and checked on recordings: everything listed under "What Aaru is".

Never confirmed live:

- on Windows, the icon of the notification area and the red one of the taskbar
  (`docs/dev/interface.md`);
- updating on Linux by a player: tried in the cloud only (`docs/dev/linux.md`);
- the page of all fights: tested on made-up fights only;
- fights written to disk during a real session, and opened again after a restart;
- the overlay when the game's window is moved or resized, its AZERTY keys, and its
  elements once moved from their default place (Antoine saw the rest in game);
- the Training page: neither the delay between a press and the next button being
  shown, nor the review of a real fight;
- the screens for a game that is already open, and its closing seen from the
  process list;
- the customizable presence as displayed by Discord;
- the exploration of an area going up while playing. The game asks for it again during
  a session (command 4213, answered by 4480 in about 20 ms), 2 to 27 times per capture on
  2026-12-27, with up to 23 minutes in between. No capture shows a change, nor what
  makes it ask. It is given per area (`area_type` 1), not per subzone;
- dashes and jumps (`D`, `J`) against what was really played, and walk cancels (`W`,
  `DW`), whose rule is a first try (`docs/dev/rotation.md`);
- the carry-over of the old "Genshin Helper" data, tested on sample files only;
- Spiral Abyss and Imaginarium Theater on real traffic;
- wishes appearing in the application as they are made;
- importing Aaru's file into StarDB;
- logging in with several accounts, and sorting out files from before the split;
- the WebSocket's events: tested on made-up recordings only. The ones outside fights
  (`exploration`, `wish`, `achievement`, `item`, `character`) only in unit tests;
- co-op fights, and importing the StarDB and GOOD exports;
- the fight export: its content was tested on rebuilt messages only.

Known limits:

- a melee attack that hits nothing is not seen; projectiles are;
- a held `E` is written like a tapped one for characters missing from
  `data/holds.toml`;
- fights from before 2026-12-28 or so have totals only: they cannot be exported;
- plunges are only a comment in the gcsim config;
- gcsim did not know Anastasya, Danica, Silverdawn or Torrents of Spring at
  v2.52.1: exports with them are refused with a message.

## Next

Aaru is published through GitHub releases and updates itself. How to publish, and what a
published build must not contain, are in [releases.md](releases.md).

Other ideas Antoine mentioned or set aside, in no order:

- a target DPS computed with the player's own gear on the Training page;
- compare with KQM-standard artifacts in gcsim;
- chest IDs and an interactive map;
- a top-down replay of the path around the boss (suggested, not approved);
- the act reached in Imaginarium Theater.

Custom Discord profile widgets were looked into and dropped: creating new ones
has been closed since the end of July 2026.
