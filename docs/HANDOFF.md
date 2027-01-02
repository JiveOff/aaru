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
`OLD_FOLDER` in `crates/aaru/src/folders.rs`, which must stay: it carries over the
user's history and settings.

## Working with the maintainer

- Speak French, informally ("tu"), in plain words. Everything written in the
  repository is in English.
- Show a picture of anything visual. For a large new screen, make a mockup first:
  it is sent to the maintainer in private, and never goes in the repository.
- Ask before replacing or closing the application on the PC, before force
  pushing, and before committing or pushing when not asked to.
- Say plainly what was only tested on recordings and what was seen live.

## By subject

Read only the one your work touches, and write what you learn there rather than here.

| File | What it holds |
|---|---|
| [guide/](guide/README.md) | The guide for players, one page per subject. A change they can see goes there with its code; the README only keeps the main lines. A new request to a site goes in [guide/data.md](guide/data.md), and in the README's "Your data". |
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
| `crates/aaru-core/` | The engine, without any interface. One folder for each subject: `capture`, `protocol`, `combat`, `account`, `map`, `wishes`, `export` (gcsim, GOOD, UIAF, fight files), `online` (what Aaru asks on the Internet), `local` (Discord, WebSocket). |
| `crates/aaru/` | The application: window, overlay, tray, settings. |
| `x.rs` and `x/` | A module and its parts, one for each responsibility: a type lives with its `impl`, long tests in `x/tests.rs`. |
| `config/protocol.toml`, `crates/aaru-core/src/protocol.rs` | Every command ID and field number, and how they are loaded. Change on each patch. |
| `crates/aaru-core/src/capture/live.rs`, `crates/aaru-core/src/capture.rs` | Live capture loop (Windows and Linux). |
| `crates/aaru-core/src/capture/linux.rs`, `crates/aaru-core/src/capture/game/linux.rs`, `crates/aaru-core/src/wishes/wish_log/wine.rs` | What is specific to Linux, see [dev/linux.md](dev/linux.md). |
| `crates/aaru-core/src/capture/report.rs` | The diagnostic information that users copy from the settings or the loading screen into an issue. |
| `crates/aaru-core/src/capture/session.rs`, `crates/aaru-core/src/capture/game.rs` | When the game opens and closes, from its packets and the system's process list. |
| `crates/aaru-core/src/map/tracker.rs`, `crates/aaru-core/src/map/zones.rs`, `crates/aaru-core/src/combat/endgame.rs` | Location and game mode. |
| `crates/aaru-core/src/map/trail.rs`, `crates/aaru/src/view/map/trail.rs` | Where the player went: the file, and its lines on the map. |
| `crates/aaru-core/src/map/floors.rs`, `config/floors.toml` | The floors under the ground: which one a place is on, and their plans. |
| `crates/aaru-core/src/account/quests.rs`, `config/quest_points.toml` | Which World Quests the points of the official map stand for. |
| `crates/aaru-core/src/online/images/map_picture.rs`, `crates/aaru/src/view/map/picture.rs` | The picture that a player put on a point, and its window. |
| `crates/aaru-core/src/map/regions.rs`, `crates/aaru/src/view/map/names.rs` | The names of the nations, regions and places on the map. |
| `crates/aaru-core/src/map/wanderer.rs` | Where the Unusual Hilichurl was seen, and where it is not. |
| `crates/aaru-core/src/map/found.rs` | The points that the player marked as found on the Map page. |
| `crates/aaru-core/src/account/sessions.rs`, `crates/aaru/src/view/sessions.rs` | When each account was played, and the list in the settings. |
| `crates/aaru-core/src/map/ticks.rs`, `crates/aaru/src/view/map/import.rs` | The points that the player ticked on the official map, and the window to paste them. `crates/aaru-core/src/map/teyvat_map.rs` reads those of Teyvat.me's map. |
| `crates/aaru-core/src/map/routes.rs`, `crates/aaru-core/src/map/water.rs`, `crates/aaru-core/src/map/guide.rs` | Farming routes, the water that they avoid, and the player along one of them. |
| `crates/aaru-core/src/combat.rs`, `crates/aaru-core/src/combat/origins.rs`, `crates/aaru-core/src/combat/steps.rs` | Fights, where damage comes from, which hit of a string. `combat/` has a file for each kind of news: hits, effects, moves, entities, DPS tests, and `fight.rs` for the fight as kept. |
| `crates/aaru-core/src/combat/history.rs`, `crates/aaru-core/src/combat/fight_store.rs` | Past fights: totals of all of them, and the recent ones whole. |
| `crates/aaru-core/src/combat/marks.rs` | Past fights pinned or deleted by the player. |
| `crates/aaru-core/src/combat/reactions.rs` | Which reaction a number stands for. |
| `crates/aaru-core/src/export/gcsim.rs` | Rotation notation and gcsim config. |
| `crates/aaru-core/src/combat/training.rs` | Following a rotation of the catalogue, and what went wrong. |
| `crates/aaru-core/src/account/roster.rs`, `crates/aaru-core/src/account/gear.rs`, `crates/aaru-core/src/export/good.rs` | Characters, gear, GOOD export. |
| `crates/aaru-core/src/account/materials.rs` | Kinds of items in the bag, and the currencies. |
| `crates/aaru-core/src/wishes.rs` | Wish history: storage, merging, pity. |
| `crates/aaru-core/src/wishes/gifts.rs`, `crates/aaru/src/view/gifts.rs` | The characters that no wish gave, and where the player says they came from. |
| `crates/aaru-core/src/wishes/banners.rs` | What event banners featured: 50/50 won or lost. |
| `crates/aaru-core/src/wishes/wish_log.rs` | Reads it from the game's web service. |
| `crates/aaru-core/src/wishes/web_key.rs` | The key of a web page that the player opens in game, read in the packets. |
| `crates/aaru-core/src/wishes/ledger.rs`, `crates/aaru/src/ledger.rs`, `crates/aaru/src/view/ledger.rs` | Primogems, crystals and resin earned and spent: reading and keeping them, when to read, and the page. |
| `crates/aaru-core/src/wishes/wish_files.rs` | UIGF (StarDB), paimon.moe and CSV files. |
| `crates/aaru-core/src/wishes/ledger_files.rs` | CSV files of the primogems, crystals and resin. |
| `crates/aaru-core/src/local/server.rs`, `crates/aaru/src/tools.rs`, `crates/aaru/src/tools/` | WebSocket and HTTP for other tools, on one port: the server, and what it gives. Documented in `docs/websocket.md`, `docs/http.md` and `docs/openapi.json` (a test compares it to the answers). |
| `pages/`, `.github/workflows/pages.yml` | What is online at https://jiveoff.github.io/aaru/. For now only `try/`, the page to try the access of tools. |
| `crates/aaru-core/src/local/access.rs`, `crates/aaru/src/view/access.rs` | Tools that ask for access: requests, keys, and the window where the player answers. `access/identity.rs`: how a tool knows that it is the same Aaru. |
| `crates/aaru-core/src/export/leyline.rs`, `crates/aaru-core/src/export/teyvat.rs`, `crates/aaru-core/src/export/teyvat/chests.rs`, `crates/aaru/src/teyvat.rs`, `crates/aaru/src/teyvat/points.rs`, `crates/aaru-core/src/online/secret.rs` | The account sent to Teyvat.me, see [dev/teyvat.md](dev/teyvat.md): the file, the requests, when they go, and where the key is kept. |
| `crates/aaru-core/src/local/http.rs` | Reads an HTTP request and sends an answer, for `server.rs` and `page.rs`. |
| `docs/aaru.proto`, `crates/aaru-core/build.rs`, `crates/aaru-core/src/local/protobuf.rs` | The same messages in protobuf, made from the JSON by following the `.proto`. A new field must be added there: a test of the app fails otherwise. |
| `LICENSE`, `NOTICE.md` | GPL-3.0-only for the code after 0.1.3, and what it does not cover. |
| `about.toml`, `about.hbs`, `deny.toml` | Licenses a dependency may have, and the file of their texts that goes with a published build. |
| `config/credits.toml`, `crates/aaru-core/src/credits.rs` | What Aaru uses and who to thank: the acknowledgements in the settings and the table of `NOTICE.md`. |
| `docs/game-update.md` | What to do when the game is updated, about every six weeks. |
| `docs/releases.md` | Version numbers, how to publish, and the plan for installing updates. |
| `crates/aaru-core/src/online/github.rs` | Questions to GitHub about new versions and announcements, and how often. |
| `crates/aaru-core/src/online/updates.rs`, `.github/workflows/release.yml` | Finding, checking and installing a newer version, and the draft release made from a tag. |
| `crates/aaru/src/view/whats_new.rs` | What changed, shown after an update. It reads the release notes: their format is in `docs/releases.md`. |
| `crates/aaru/src/view/releases.rs` | The notes of every version, in the settings. |
| `crates/aaru-core/src/online/announcements.rs`, `crates/aaru/src/view/notice.rs` | The line above the page, from the maintainer's issues on GitHub. How to write one: `docs/releases.md`. |
| `crates/aaru-core/src/capture/client.rs` | The version of the game, read when it logs in, and whether it is newer than `config/protocol.toml`. |
| `crates/aaru/src/home.rs`, `crates/aaru/src/tray.rs` | The main window, which may close while Aaru runs, and the icon of the notification area. |
| `crates/aaru/src/alerts.rs` | Notifications of the desktop, before something is lost. |
| `crates/aaru/src/startup.rs`, `crates/aaru/src/instance.rs` | Opening Aaru with the computer, and one Aaru at a time. |
| `crates/aaru/src/setup.rs`, `crates/aaru/src/view/setup.rs` | Installing Aaru on Windows and removing it, and the window for it. See `docs/releases.md`. |
| `crates/aaru/src/restart.rs`, `tools/sign_release.sh` | Starting again after an update, and signing a release with the maintainer's GPG key. |
| `crates/aaru-core/src/bin/` | `record` (capture to file), `analyze` (explore a capture), `presence` (command-line presence), `listen` (what the WebSocket sends). |
| `crates/aaru/src/engine.rs` | Capture, fights and Discord, off the UI thread. |
| `crates/aaru/src/accounts.rs` | One folder per account, and the one on display. |
| `crates/aaru/src/folders.rs`, `crates/aaru/src/folders/` | Where settings, data, state, cache and the socket are, and the move from the single folder of older versions (`migration.rs`). See `dev/account.md` and `dev/linux.md`. |
| `crates/aaru/src/view.rs`, `crates/aaru/src/view/` | The window, one file per page. What a page alone remembers goes in a struct of its own there (`FightView`, `WishView`…), not in `Stats`. |
| `crates/aaru/src/view/accounts.rs` | The account at the top of the menu, the list to switch, and the one in the settings to delete. |
| `crates/aaru/src/view/motion.rs` | Movements in the window: pages, blocks, menu highlight. |
| `crates/aaru/src/view/map/moves.rs` | Movements in the Map page: points, list, camera. |
| `crates/aaru/src/view/onboarding.rs`, `logo.rs` | First launch, and the logo drawn as shapes. |
| `crates/aaru/src/overlay.rs`, `crates/aaru/src/overlay/system.rs` | What is drawn over the game, and its window on Windows. |
| `crates/aaru/src/overlay/linux.rs`, `crates/aaru/src/overlay/x11.rs` | The same window on Linux, and where the game is. |
| `crates/aaru/src/overlay/nearby.rs` | Chests around the player: the radar and the circle. |
| `crates/aaru/src/glide.rs` | The player's marker between two positions, on the map and on the radar. |
| `crates/aaru/src/overlay/layout.rs`, `crates/aaru/src/view/placement.rs` | Where its elements go, and the small screen of the settings where they are dragged. |
| `crates/aaru/assets/logo/` | Aaru's logo: in colour, outlined, and as a small icon. `aaru.ico`, for the executable (`crates/aaru/aaru.rc`), is made from `aaru.svg`: 16 to 256 px, transparent. |
| `crates/aaru/src/overlay/node.rs`, `crates/aaru/src/overlay/web.rs`, `crates/aaru-core/src/local/page.rs` | The overlay for OBS: the same drawing written in HTML, and the small web server that gives it. |
| `crates/aaru/src/text.rs`, `crates/aaru/src/text/` | All interface text, English and French: a file for each page, with both languages. `text.rs` has what several pages share. |
| `.claude/skills/gpui-kit/` | How to use GPUI Kit, by its authors, copied as is from the commit of the version Aaru uses (`skills/gpui-kit` in its repository, 1.1.0, `69b14e8`). Copy it again when `gpui-kit` changes version. |
| `config/` | What is written by hand: packet numbers, credits, and the highest exploration known per area. |
| `data/`, `tools/sources.toml` | The game's data, not in Git since 2026-12-29. `python3 tools/update.py` makes it, from the commits listed in `sources.toml`; `crates/aaru-core/build.rs` says when to run it again. Never edit it by hand, nor commit it: change the script. |
| `.github/workflows/data.yml` | Makes it for the other workflows, and keeps it in a cache until a script or a source changes. |
| `docs/fight-format.md`, `crates/aaru-core/src/export/fight_file.rs` | Open format for shared fights, and its export. |
| `crates/aaru-core/src/map/camps.rs` | The enemies beaten, until they come back. |
| `crates/aaru-core/src/map/unfinished.rs`, `crates/aaru/src/view/map/routes/unfinished.rs` | The routes left before their end, and taking them up again. |
| `crates/aaru-core/src/map/notebook.rs`, `crates/aaru/src/view/map/players.rs` | The routes made by players, read live from Qiqi's Notebook with its team's agreement: see `dev/routes.md`. |
| `crates/aaru-core/src/online/images.rs`, `crates/aaru/src/assets.rs` | The game's images: downloaded when first shown, then kept in `images`, in the user's cache: `%LOCALAPPDATA%\Aaru\cache` on Windows, `~/.cache/Aaru` on Linux. |
| `crates/aaru/src/arrival.rs` | The grey shape in the place of an image that is not there yet, and how the image comes in. |
| `crates/aaru/src/pictures.rs` | The same images once decoded: show them with `picture`, never with `img` and a name, or GPUI keeps them until Aaru closes. |
| `crates/aaru-core/src/account/wiki.rs`, `crates/aaru/src/view/skills.rs` | What talents and constellations do, asked to gi.yatta.moe when a character's page is opened. Never written to disk: the maintainer does not want this data stored. |
| `crates/aaru-core/src/account/upcoming.rs`, `crates/aaru/src/view/upcoming.rs` | The setting that asks api.lunaris.moe, off by default. Its answers and images stay in memory, and nothing is asked while it is off. Do not mention it in the README. Its prices are checked against the usual ones (`planner::Price`): if they differ, no plan is shown. |
| `crates/aaru/build.rs`, `crates/aaru/aaru.rc` | The properties of `aaru.exe`: name, version, rights. |
| `.coderabbit.yaml` | What CodeRabbit looks for in pull requests, advice only. The maintainer's get a review when they write `@coderabbitai review`, about one an hour for the whole repository. Only they ask for one: agents never do, nor with the command line. |
| `captures/` | Git-ignored. |

## Build and test

Development happens on a Mac; the application is built, tested and run on a
Windows PC over SSH. The PC has no Python, and its copy of the project is
not a Git checkout: sources are pushed as a tar archive. The address is not stored here: ask the maintainer.
Below, `$PC` is `user@host`; the project is in `Dev\Genshin\aaru` under the
user's home folder. Run everything from the repository root on the Mac.

No image is in the executable or needed to build it. `data/images.json` says where to
download each one: made by `tools/list_images.py`, to run when a change
adds a kind of image. An image missing from that list is never asked for,
except those of talents (`images::TALENTS`), which the site names itself. A changed
width only applies to images not downloaded yet.

Before the first build, and when the compiler asks for it: `python3 tools/update.py`
(Python 3.11 or later, 90 seconds). The PC gets the result with the rest.

A new Git worktree has no `data/`, as Git ignores it: the build stops with "the game's data is
missing". Run the script there, or copy `data/` from the main checkout before building. If the
compiler then warns that `data/` is not up to date, the copy is older than `tools/`: run the script.

Push, format and lint:

```bash
COPYFILE_DISABLE=1 tar cf - .cargo Cargo.toml Cargo.lock CLAUDE.md .gitignore config crates data docs keys tools vendor | ssh "$PC" 'cd Dev\Genshin\aaru && set "PATH=%USERPROFILE%\.cargo\bin;%PATH%" && set CARGO_TARGET_DIR=target\check&& tar xf - && cargo fmt --all & cargo clippy --release --workspace --all-targets'
```

Test and build (501 tests):

```bash
ssh "$PC" 'cd Dev\Genshin\aaru && set "PATH=%USERPROFILE%\.cargo\bin;%PATH%" && set CARGO_TARGET_DIR=target\check&& cargo test --release --workspace && set AARU_COMMIT='"$(git rev-parse --short=7 HEAD)"'&& cargo build --release --workspace && powershell -ExecutionPolicy Bypass -File tools\ask_admin.ps1 target\check\release\aaru.exe'
```

`tools/ask_admin.ps1` makes `aaru.exe` ask for administrator rights when it is opened, as
the published one does. Without it, start it as administrator. Never use it on a `driver`
build: Windows starts a program that asks for rights in a new environment, without the
`APPDATA`, the `LOCALAPPDATA` or the redirections given by a script that does not have those
rights itself, so it would open the real data.

`AARU_COMMIT` is the commit shown at the bottom left of the window: the PC has no Git
folder to read it from.

`cargo fmt` runs on the PC, so bring the sources back before editing or
committing:

```bash
ssh "$PC" 'tar cf - -C Dev\Genshin\aaru Cargo.lock crates' | tar xf -
```

`target\check` is for building; the version the maintainer opens is in
`target\release`. Copy `aaru.exe` there only once the running one is closed.

### CI

`.github/workflows/ci.yml` runs on every pull request and on `main`: format of
the whole workspace, clippy (for the Windows target, warnings are errors), and the tests
of `aaru-core` and of the application, all on Linux. What is only compiled for Windows is
linted there but not tested: `windows.yml` tests and builds on Windows. `release.yml` calls it
for a `v*` tag, a change to the packaging, or a push to `main`.

`Cargo.toml` turns on three more lints: functions over 100 lines, functions too complex,
and `unwrap` outside tests. No function is over the limits: cut a new one where a part
stands on its own.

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
set LOCALAPPDATA=%CD%\target\driver\localappdata
target\driver\release\aaru.exe --replay captures\<file>.jsonl < target\driver\steps.txt > target\driver\out.txt 2>&1
```

- `steps.txt` holds one command per line: `wait 8000`, `click X Y`, `type`,
  `resize`, `screenshot <absolute path>.png`, `quit`.
- Setting both `APPDATA` and `LOCALAPPDATA` keeps the check away from the user's real history:
  the accounts are under the second. With only one of them, it would open the real data,
  and an ordinary launch could move it into the temporary folder: read the warning under "First
  launch" in [dev/interface.md](dev/interface.md) before deleting that folder.
- A window cannot open from an SSH session. Start the `.cmd` with a temporary
  scheduled task (`schtasks /create … /it`, `/run`, then `/delete`).
- The picture may land a second after the task ends: retry before assuming a
  failure.

## Diagnostic information

Settings > Help > Diagnostic information, on every system: users copy it into an issue,
which is public. The loading screen has the same button at the bottom, along with the version
and the commit, since the settings cannot be reached from there. `crates/aaru-core/src/capture/report.rs` keeps it in memory only. Never note anything of the
account there, nor a key, an address or a path that `without_user` would not clean. The
issue forms ask for it.

## Traps

- The capture must start **before** the game logs in. After replacing the
  application, Genshin has to be restarted.
- A session joined midway gives no key error: the library silently waits for the
  first segments. `Decoded::LoginMissed` reports it, when the game sends
  data without a login having been seen. Received data proves nothing, see below.
- The server keeps sending for a while after the game closes. When the game opens
  again, `crates/aaru-core/src/capture/session.rs` ignores everything until its login handshake: these
  leftovers once showed "Session unreadable" on the title screen (likely cause,
  2026-12-27, not reproduced). Key errors must also last 15 s to be shown.
- Nothing announces that the player goes back to the login screen. In the captures, the
  game goes silent, the server alone sends for 30 s more, then disconnects (seen 4
  times on 2026-12-27; login screen or closed game, the captures do not say which).
  So only what the game sends proves that it is played: `crates/aaru-core/src/capture/session.rs` shows it as
  open but not connected after 10 s, and ends the session after 30 s, or 3 s after a
  disconnection. Leaving the teapot disconnects too, but connects again in 0.2 s.
- Discord says nothing when it closes, and an activity is only sent when it
  changes: `crates/aaru-core/src/local/discord.rs` looks at the pipe every 2 s, or a restarted Discord
  would stay empty until the next zone. Do not read the pipe from another thread:
  on Windows, a pending read blocks the writes.
- `crates/aaru-core/src/capture/game.rs` only reads process names from a system snapshot. Do not open the
  game's process (some crates, such as `sysinfo`, do).
- Captures hold account data. Read them on the PC, print numbers only, never
  copy or commit them.
- A command in `protocol.toml` is known by observation, not by documentation.
  `crates/aaru-core/src/bin/analyze.rs` describes the search modes; they all work on a capture.
- The game reuses entity IDs between bosses, and announces the team slightly
  after its first hits. `crates/aaru-core/tests/combat.rs` covers both.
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
  counts the gaps, what PktMon says it missed, and what `crates/aaru-core/src/capture/live.rs` left out.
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
  elements once moved from their default place (the maintainer saw the rest in game);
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

Other ideas the maintainer mentioned or set aside, in no order:

- a target DPS computed with the player's own gear on the Training page;
- compare with KQM-standard artifacts in gcsim;
- chest IDs and an interactive map;
- a top-down replay of the path around the boss (suggested, not approved);
- the act reached in Imaginarium Theater.

Custom Discord profile widgets were looked into and dropped: creating new ones
has been closed since the end of July 2026.
