# Handoff for the next agent

State on 2026-12-27, game version 7.3. Read `CLAUDE.md` first: its rules are
binding. Its "Steps" are the original brief; this file says where things really
are. When this file and the code disagree, trust the code and fix this file.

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
- Show a picture of anything visual. For a large new screen, make a mockup first
  (`mockup/`, served by `.claude/launch.json`).
- Ask before replacing or closing the application on the PC, before force
  pushing, and before committing or pushing when not asked to.
- Say plainly what was only tested on recordings and what was seen live.

## Layout

| Path | Role |
|---|---|
| `src/` | `aaru-core`: capture, decoding, game state. No UI. |
| `data/protocol.toml`, `src/protocol.rs` | Every command ID and field number, and how they are loaded. Change on each patch. |
| `src/live.rs`, `src/capture.rs` | Live capture loop (Windows and Linux). |
| `src/capture_linux.rs`, `src/game_linux.rs`, `src/wish_log/wine.rs` | What is specific to Linux, see "Linux". |
| `src/report.rs` | The diagnostic information that users copy from the settings or the loading screen into an issue. |
| `src/session.rs`, `src/game.rs` | When the game opens and closes, from its packets and the system's process list. |
| `src/tracker.rs`, `src/zones.rs`, `src/endgame.rs` | Location and game mode. |
| `src/combat.rs`, `src/origins.rs`, `src/steps.rs` | Fights, where damage comes from, which hit of a string. |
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
| `src/wish_files.rs` | UIGF (StarDB), paimon.moe and CSV files. |
| `src/server.rs`, `app/src/tools.rs`, `app/src/tools/` | WebSocket for other tools: the server, and what it sends. Documented in `docs/websocket.md`. |
| `docs/aaru.proto`, `build.rs`, `src/protobuf.rs` | The same messages in protobuf, made from the JSON by following the `.proto`. A new field must be added there: a test of the app fails otherwise. |
| `LICENSE`, `NOTICE.md` | MIT for the code, and what it does not cover. |
| `data/credits.toml`, `src/credits.rs` | What Aaru uses and who to thank: the acknowledgements in the settings and the table of `NOTICE.md`. |
| `docs/game-update.md` | What to do when the game is updated, about every six weeks. |
| `docs/releases.md` | Version numbers, how to publish, and the plan for installing updates. |
| `src/updates.rs`, `.github/workflows/release.yml` | Finding, checking and installing a newer version, and the draft release made from a tag. |
| `app/src/view/whats_new.rs` | What changed, shown after an update. It reads the release notes: their format is in `docs/releases.md`. |
| `src/announcements.rs`, `app/src/view/notice.rs` | The line above the page, from Antoine's issues on GitHub. How to write one: `docs/releases.md`. |
| `src/client.rs` | The version of the game, read when it logs in, and whether it is newer than `data/protocol.toml`. |
| `app/src/restart.rs`, `tools/sign_release.sh` | Starting again after an update, and signing a release with Antoine's GPG key. |
| `src/bin/` | `record` (capture to file), `analyze` (explore a capture), `presence` (command-line presence), `listen` (what the WebSocket sends). |
| `app/src/engine.rs` | Capture, fights and Discord, off the UI thread. |
| `app/src/accounts.rs` | One folder per account, and the one on display. |
| `app/src/view.rs`, `app/src/view/` | The window, one file per page. |
| `app/src/view/motion.rs` | Movements in the window: pages, blocks, menu highlight. |
| `app/src/view/onboarding.rs`, `logo.rs` | First launch, and the logo drawn as shapes. |
| `app/src/overlay.rs`, `app/src/overlay/system.rs` | What is drawn over the game, and its window on Windows. |
| `app/src/overlay/linux.rs`, `app/src/overlay/x11.rs` | The same window on Linux, and where the game is. |
| `app/src/overlay/layout.rs`, `app/src/view/placement.rs` | Where its elements go, and the small screen of the settings where they are dragged. |
| `app/assets/logo/` | Aaru's logo: in colour, outlined, and as a small icon. `aaru.ico`, for the executable (`app/aaru.rc`), is made from `aaru.svg`: 16 to 256 px, transparent. |
| `app/src/text.rs` | All interface text, English and French. |
| `data/` | Generated by `tools/`. `rotations.json` is not in Git, see "Training". Do not edit by hand, except `protocol.toml`, `credits.toml`, and `zones.toml` if needed. |
| `docs/fight-format.md`, `src/fight_file.rs` | Open format for shared fights, and its export. |
| `src/images.rs`, `app/src/assets.rs` | The game's images: downloaded when first shown, then kept in `%APPDATA%\Aaru\images`. |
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
download each one: run `tools/list_images.py` after a game update, or when a change
adds a kind of image. An image missing from that list is never asked for,
except those of talents (`images::TALENTS`), which the site names itself. A changed
width only applies to images not downloaded yet.

Push, format and lint:

```bash
COPYFILE_DISABLE=1 tar cf - .cargo Cargo.toml Cargo.lock CLAUDE.md .gitignore build.rs docs data keys src tests app tools vendor | ssh "$PC" 'cd Dev\Genshin\aaru && set "PATH=%USERPROFILE%\.cargo\bin;%PATH%" && set CARGO_TARGET_DIR=target\check&& tar xf - && cargo fmt --all & cargo clippy --release --workspace --all-targets'
```

Test and build (498 tests):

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
the whole workspace, then clippy (for the Windows target, warnings are errors)
and tests of `aaru-core`, on Linux. The application itself is not covered:
still lint and test it on the PC. `release.yml` tests and builds it on Windows, for a
`v*` tag, a change to the packaging, or a push to `main`.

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

## Linux

An experimental version, for testers (`docs/linux.md`, which goes in
the archive). On 2026-12-28, its first tester read real fights, Discord and wishes with 0.1.2
(CachyOS, Plasma, Proton-CachyOS). It does not look for updates. A release gets its x86-64 archive, made by `tools/pack_linux.sh` on
Ubuntu 22.04 to suit older systems. The ARM one stays with the run of `linux.yml`.

- The capture is a packet socket (`AF_PACKET`) rather than libpcap, whose file name differs
  between distributions. In `SOCK_DGRAM` mode, the kernel removes the header of every kind
  of interface, so VPN tunnels need nothing special, and one socket hears them all.
- `cap_net_raw`, given with `setcap`, is dropped once the socket is open, before any other
  thread starts: `capture::prepare` must stay first in `main`.
  The socket's filter is locked: the ports cannot change once it is open.
- A right belongs to one file, and no archive can carry it: each version needs the password
  once. `app/src/desktop.rs` asks for it with `pkexec`, which shows the desktop's own window,
  then writes the menu entry and starts Aaru again. Without `pkexec` or a password window,
  the screen shows the `setcap` command.
- The game's environment would tell its Wine prefix, but it is read from its memory. Instead,
  `src/wish_log/wine.rs` looks at which folders Wine's own server (`wineserver`) has open,
  then in the known folders of launchers.
- The overlay (`app/src/overlay/linux.rs`) has two ways, chosen at launch. With layer-shell
  (KDE, Hyprland, Sway…), it is a layer over the whole screen, with the game's place drawn
  inside. On X11, it is a window over the game's, whose input shape is emptied from our own
  connection, since GPUI cannot do it. GNOME has no layer-shell: all of Aaru becomes an X11
  application there when the overlay is on at launch, hence the "closed and opened again" of
  the settings.
- `overlay/x11.rs` finds the game: Wine's windows are X11 ones, on Wayland too, and the X
  server says which is in front, where, and which process opened it. It connects only while
  the overlay is wanted and the game open. On Wayland, places are passed as shares of a
  screen, found by its name, because Xwayland may count in other pixels than the desktop.
- The window exists only while the game is in front: a layer cannot be hidden.
- Not seen: a game that Wine shows with its Wayland driver, or inside gamescope.
- Tried on 2026-12-28 in KWin 5.27, Sway 1.9 (two screens, scale 1.5, full screen), Mutter
  46 and Openbox with picom, each nested in Xvfb, without a graphics card. Then
  in a CachyOS virtual machine with Plasma 6 (KWin 6.8, scales 100 to 150 %): no defect,
  except that the panel goes over the task bar when the game's window is partly behind it.
- On 2026-12-29, the first tester saw the overlay work over the real game with 0.1.3 (Plasma
  on Wayland), and wishes be read without `WINEPREFIX`.

## Diagnostic information

Settings > General > Diagnostic information, on every system: users copy it into an issue,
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
- `record` does not keep `PacketHead`, so a capture does not show field 8.
- No keyboard hook: ruled out for anti-cheat and privacy reasons. Dashes and
  jumps come from the packets.
- "Extrême" is "Fearless" in English, not "Dire" ("Sinistre").

## How the rotation is read

- `N1`–`N9` hits of a string, `C` charged or aimed, `P` plunge, `D` dash, `J`
  jump, `E` skill, `Q` burst. `2N5` is N5 twice; `N5CD` sticks together; ` > `
  separates characters.
- A melee hit carries the hash of its animation event (`HIT_EVENT`). A hit from an
  ability carries a "place" (`HIT_ABILITY_PLACE`): the low 3 bits give the type
  (3 = modifier), the next 6 the modifier's rank in ASCII order. Projectiles are
  named by gadget type.
- `FORMS` in `tools/build_steps.py` lists forms whose attacks live in the skill
  file. Anastasya's ranks are shifted by 2, because two entries are missing from
  the public data. `STANCES` does the same for shots, by the effect that fires
  them, and `N` alone counts the shots that look the same (Clorinde).
- Aimed shots come from `Avatar_*_ShootArrow_Aiming`.
- `hE`, a held skill: the press itself (`[cast]`) is the same as for a tap. What tells it
  comes 0.1 to 0.4 s later, in the reports of effects (`[effect]` in `protocol.toml`):
  some steps only follow a hold. `data/holds.toml` lists them, built by
  `tools/build_holds.py` from their names in the game data. Seen on 2026-12-28 with one
  hold each: Skirk, Yelan, Nahida and Mavuika. The others in the table are guessed from
  names. Whoever is missing from it always shows as `E`. Yelan's release is sent as a
  press of skill 10609, which is ignored.
- Read in the game data but not checked in game (2026-12-27): Danica, Mualani,
  Wanderer, Clorinde, Chasca, Ifa and Kinich after their skill, and every aimed
  shot. Xilonen's `E` then `N2` was seen right in game by Antoine. If attacks are still missing, suspect shifted ranks first.
- Kinich circles faster than the 1 s (`SAME_MS` in `src/gcsim.rs`) that separates
  two identical attacks: several loops count as one.
- Time away from enemies counts beyond 8 m (`FAR` in `src/combat.rs`).

## Reactions

- The player's client reports each one (`[reaction]` in `protocol.toml`), with the
  character who triggered it. Checked against the game's own counter in the
  Miliastra Wonderland's DPS test, on 2026-12-27: 48 Stellar-Conducts, with the same
  count for each of the four characters.
- Only triggers are counted, not the damage ticks that follow.
- Elements merely applied to an enemy use the same message, with other numbers.
- Lunar-Charged (40) and Lunar-Bloom (41) were checked the same way on 2026-12-28.
- Never seen: Lunar-Crystallize and Stellar Swirl. Their numbers are unknown, so they
  are told by their two elements. Any other new number shows as "Unknown reaction".
- Burgeon and Hyperbloom were seen on 2026-12-28. Other players' reactions in co-op are
  not counted.
- Electro-Charged and Burning tick with the enemy itself as the attacker and the world
  as the caster. The same message says who owns them (`owned` in `[reaction]`): the
  last owner told for that reaction and that enemy, in the order of the packets, not by
  timestamp. The last character who triggered the reaction is often the wrong one.
- Checked against the damage per character of the same DPS test, on 2026-12-28. The 44
  Electro-Charged ticks of a first fight and the 2 of a second go to the right
  character, and the totals match to the unit. For Burning, 35 ticks in one fight: Nahida
  is exact, Xiangling is 2,514 too high out of 693,426, not explained. A burning enemy
  sometimes names itself as the owner (3 ticks): they go to the last character told.
- A Swirl hurts the swirled enemy the same way, told apart by the number of the world's
  effect (`swirls`). Seen on 2026-12-28, 59 Hydro Swirls on five enemies: each one names
  its owner just before. It sends two reaction numbers, 22 then 18: only the second one
  is counted. The hit on the enemies around names the character as the attacker: with
  Hydro it deals no damage. In a log of Sucrose's Cryo Swirls shared by Shizuka, it does,
  and the attacker on the swirled enemy is the world: both forms are handled.
- Lunar-Charged and Lunar-Bloom hits already name their character: the totals of two
  fights are the game's.
- The fight export has one `reaction` event for each trigger.

## DPS chart

`app/src/view/curves.rs`. The team's curve, and one per character once ticked: kept from a
fight to the next while Aaru is open, not saved. One curve always stays.

- Colours are those of the elements, as for the buffs; a second character of the same
  element gets a lighter shade.
- Damage that belongs to nobody is only in the team's curve.
- The dashed line snaps to the points of the chart: the middle of a slice, one second long
  up to a minute of fight. The library's own does not show, so ours is drawn by hand.
- To look at it without a capture: write a made-up `Fight` with `fight_store::save` and its
  `Summary` with `history::append`, in the folder given by `APPDATA`.

## Buffs

`src/buffs.rs`, in `Fight.buffs`. Shown below the DPS chart, on the same axis, and
under a hit once clicked (`app/src/view/buffs.rs`).

- `[effect]` in `data/protocol.toml` (command 6247, kind 1) reports each step of an
  effect put on someone or taken off. The two are paired by target and `instance`. The
  caster is named: that is who gives the buff.
- When the caster is not the target, the packet also gives the stats and their final
  amounts. A stat without an amount is zero: that part is not active.
- That also covers what enemies put on characters, when it changes a stat. States without
  a stat (frozen, burning, energy drained...) are not shown. The game's data does not name
  these effects: `DEBUFFS` in `tools/build_buffs.py` does, one by one, and the others show
  the enemy's name. Seen on 2026-12-28: the Radiant Moongecko's Radiant Cocoon, -100% CRIT
  Rate and -40% healing received. Its -50% damage comes from the game's data.
- When a character buffs itself, there is no amount. It is worked out from the formulas
  of `data/buffs.json` (`tools/build_buffs.py`, public game data) and the parameters sent
  with each ability (command 27029, then kinds 4, 6 and 7 of 6247). If one is missing,
  the buff shows without a number, never with a guess.
- `analyze <capture> --buffs x` compares both ways on effects where the packets give the
  amounts. On the 8 captures of 2026-12-27 and 28 that had some: none wrong, 0 to 30%
  per capture could not be worked out.
- Some effects raise the damage themselves, without touching a stat (`ModifyDamageMixin`
  in the game data: Furina's burst, Mavuika's passive, Yelan's, the Geo resonance...).
  The packets never tell that part, even when they give the stats: it is always worked
  out, from `bonuses` in `data/buffs.json`, and kept in `Buff`s of its own (`bonus`).
- These bonuses can be for some attacks, some elements, on or off the field only
  (`Scope`, `Limits`). The kind of each attack comes from `attacks` and `gadgets`
  (projectiles) in the same file. When
  a hit can be of several kinds and not all count, the bonus is not shown on it. Bonuses
  with a condition we cannot check (reactions, HP of the enemy...) are left out.
- Some are for a number of hits: Shenhe's quills, Vodyanitsa's skill (25 for the character
  on the field, 10 for the others). The packets give the number at the start and never
  what is left, so `Fight::takers` counts the hits since it was given. Vodyanitsa's skill
  confirms it on 11 reserves emptied in two captures: the game takes the effect off when
  the count says so, up to 93 ms before it tells the last hit (`LAST_HIT_MS`). It can
  also be up to 0.5 s late. Shenhe and Yun Jin are in no capture.
- Vodyanitsa's skill goes to Stellar Swirl instead for some characters
  (`_ABILITY_Vodyanitsa_StarSwirl_AlterMark`): that part, 6,500, is not shown.
- Amounts that depend on a character's stats (`FIGHT_PROP_*`) use the latest `[stats]`.
- Furina's burst: each time the count changes, kind 4 gives it, then the effect is taken
  off and put back on everyone. A line whose amount changed shows the highest, marked
  "(max)"; a hit shows the amount of its moment.
- Reactions and team effects (Superconduct, Moonsign) name nobody.
- When the team is sent again (loading screen, restarted challenge), the game puts the
  effects back on it without ending the old ones: those are forgotten.
- The name's hash comes with each start, also when a projectile or a summon is the
  caster (1,844 of 1,844 in five captures); the ability's number is only a fallback. Some
  gadgets are said to have `Unique_AbilityCrash` (collision damage, no stat) in place of
  the real effect: never seen as the effect of a buff. If it happens, the buff keeps its
  amounts and its character, without a name.
- Some effects are taken off and put back every second: gaps under 300 ms are ignored.
- Limits: the buffs of a hit are those active when it lands, while the game sometimes
  keeps the stats of the cast. The damage of a reaction counts as the attack that made
  it when both come from the same effect. Bennett's burst was seen in a real fight on
  2026-12-28 (+897 ATK), not compared with the amount the game shows.

## Shields of enemies

- A hit on an enemy's shield takes no HP: `damage` is missing, and `[hit] absorbed`
  holds the amount. `Fight::absorbed` keeps these hits apart, and they keep the fight
  going.
- `Settings::count_shields` (on by default) adds them to the damage, the DPS and the
  duration wherever Aaru shows them. Always go through `Fight::tally` or
  `Summary::tally` for a figure on display. The history keeps both, so that the setting
  also applies to past fights. The export, the WebSocket and gcsim ignore the setting:
  they give the HP lost, and what shields took apart.
- What an enemy does to itself is in `Fight::self_inflicted`, never in the DPS: what a
  shield does to the boss when it breaks, and most likely the fall of enemies that were
  lifted. Seen on 2026-12-28 in Miliastra, about 0.5 s after Kazuha's plunge: five hits
  of 7.8 to 26.9 million, with no element. The server kept 20,000,000 at most, and the
  stage's own total leaves them out. The game's data has such an ability for monsters,
  `Unique_AbilityCrash` (attack tag `CrashDamage`), but the packets did not name it there.
- Seen on a 7.3 capture of one boss only (25135207, 2026-12-27), with a shield that
  comes back: 98 hits in four phases, and never on the 1,167 hits that took HP.
  6 more hits, in the first 100 ms of these phases, had neither HP lost nor `absorbed`:
  they are not counted, since nothing says where they went.
- Shields of other enemies, and a hit that breaks one, were never seen.

## Duration of a fight

- From the first to the last hit dealt, and the interface says so beside the DPS
  (`Text::counted`). Decided on 2026-12-28.
- The Miliastra Wonderland's DPS test shows a lower DPS for the same damage: its timer
  starts before the first hit (75.25 s against 74.07 s in one test).
  `Settings::wonderland_timer` follows that timer instead. Off by default up to 0.1.1,
  on since: its new name in `settings.toml`, `stage_timer`, turns it on for everyone.
  The history keeps both figures. The export, the WebSocket and gcsim ignore it.
- Replayed on that test with a separate script following the same rules: 23,306,143
  damage in 75.253 s, against 23,305,979 in the game, which rounds each hit down.
- A hit on an enemy already dead comes back with `[hit] refused` as its serial, and is
  taken out of the fight. Read 6 times in the same capture. Counting them twice, as
  before, put the total 50,284 above the HP lost; without them, 72.
- Stages are made by players, so this only works in those listed in `[stage] dps_tests`
  (`protocol.toml`), each with the key of one of its timers. To add a stage, its ID is
  at the bottom right of the game, beside the UID; check its timer in a capture first.
- 24801105423: the player starts the timer, and its stop gives the time elapsed.
- 29090551272 (`on_hit`), read in one recorded test on 2026-12-28: the first hit starts
  the timer and counts, though the start arrives 31 ms after the server's copy of it.
  So the start takes that hit out of the fight going on. In a second one, the start came
  1.5 s before the first hit: something else starts it too. The player stops it, and the
  stop has no time elapsed: Aaru takes the time between the two messages, 16.308 s
  against 16.32 s in the game. The exact figure is in a stage variable (command 178,
  key 10), not read. The start comes twice; a stop also comes on entering the stage.
  Never seen: hits between two tests, a second start, more than 60 s (field 2 of the
  timer is 60, perhaps a limit).
- While the timer runs, the time goes on without any hit and the DPS goes down, as in
  the game (asked by Antoine), and the fight does not end (`Combat::settle`).
- A login straight into a stage has neither `[wonderland]` nor `[stage]`: only the
  loading message (`[loading]`) gives the stage. Seen with its ID on 3 entries out of 3,
  and never elsewhere in 13 others.
- When the player logs back in straight into a stage, the game groups the login
  messages in `[union]` batches: `Protocol::open` reads them, except for the location,
  since the Wonderland's own scenes come in batches too (6 entries out of 6, never at
  top level) and would hide it. Such a login was read well in the game on 2026-12-28.
  `listen --packets` withholds the batch that holds the characters too.
- The start of the timer opens a new fight, whatever the setting. When it stops, the
  game's figure only has the hits the server had confirmed by then
  (`Stop::last_hit`).
- Seen in one capture (2026-12-27) with one whole test. Never seen: a pause, which may
  use state 2. If Aaru starts while the player is already in the stage, it stays
  unknown until they enter it again.
- `[stage]` also holds the player's ID, name and signature: never log it whole.

## Enemy resistances

- The server describes each enemy with its resistances (`PROP_RESISTS` in
  `src/protocol.rs`), so a boss of a new version needs no table. The table in
  `data/gear.json` is only for the gcsim export of fights that lack them.
- They are the enemy's own values. In every capture up to 7.3, no packet ever
  changed them during a fight: what Viridescent Venerer, Xilonen or Superconduct
  take away is worked out by the game itself. If the server ever sends a change
  through `[props]`, it is read.

## Training

Off since 2026-12-28, asked by Antoine: Aaru can be published before KQM answers
about its rotations. The code is always compiled and linted, but only a build made
with `--features aaru/training` has the page, its setting, the next action in the
overlay and the catalogue (`training::AVAILABLE`). Such a build is for our own
computers only.

- That build needs `data/rotations.json`, which Git ignores: make it with
  `python3 tools/build_rotations.py`, or copy it from a computer that has it. Without
  it, the compiler says that it could not read the file.
- To bring the page back for everyone: put the file back in the repository if KQM
  agrees, turn the feature on by default, and restore the KQM entries of
  `data/credits.toml`, `NOTICE.md` and the README (all in the commit that removed them).

The page shows a rotation of `data/rotations.json`. Once the player starts the
training, it follows the rotation while they fight, then reviews the last fight.

- Picking a rotation is only looking at it. `Session` runs from "Start training" to
  "Stop": what is done outside it never counts, and the overlay shows the next
  action only during it. Picking another rotation ends it, and so does closing the
  application. DPS and team in the overlay do not depend on it.
- The catalogue is built by `tools/build_rotations.py` from the KQM Sim Database
  (https://db.kqm.gg, about 6,000 entries). The application itself asks nothing of
  that site. No terms of reuse were found there, and Antoine asked KQM on 2026-12-27.
- An entry is a program with loops and conditions. The tool plays each one once in
  the KQM edition of gcsim (`tools/rotations/main.go`) and keeps the buttons and
  their times. It keeps the opening and one loop when the rotation repeats,
  everything otherwise.
- A step is one button, or one string of attacks with what ends it (`N3C`). The
  Python tool and `steps` in `src/training.rs` must cut them the same way.
- `Progress` aligns what was played with the rotation, cheapest reading first, so
  a skipped or extra button does not lose the player. `Progress::next` is what an
  overlay shows, and `Progress::wait` when to play it.
- The simulated DPS is the author's, with the author's gear.
- During the fight, a burst counts as soon as it is pressed; it is taken back 5 s
  later if it turns out to have failed (`rotation_so_far`).

## Animations

- GPUI already draws with the graphics card, but places everything on whole
  pixels. A slow movement therefore goes in visible steps, at any frame rate: this
  is what made the loading screen look slow. Move fast and briefly
  (`app/src/view/motion.rs`), and use light or opacity for anything slow.
- Ask for a frame only while something moves (`Stats::animate`): the game is
  running at the same time.
- GPUI limits a window without the focus to 30 frames per second, so the overlay
  always was, and the window while the game loads. `inactive_frame_interval` is
  now `overlay::SHORTEST_FRAME`, 12 ms. The action to play is never faded or moved
  sideways. Under Xvfb no window has the focus: measures made there show this limit.
- `.hover()` only works at once on an element with an `.id()`: without one, GPUI
  does not draw again when the mouse comes in or leaves.
- A change of hover draws the whole page again: whatever goes through a long list
  has to be kept between frames (`Stats::wish_page`).
- A page that scrolls lays out everything it holds, out of sight too, for each frame. The
  200 hits of a fight took 80% of that time, so `Stats::hit_lines` only builds those in
  sight. Do the same for any other long list inside a page; alone, it is a `uniform_list`.
- To measure on a real screen, start the application with `AARU_FRAMES=<file>`:
  each animation of the window adds a line with the time between its frames.
- The menu has one background (`Motion::background`), not one per row: rows only
  tell which one is under the mouse. It goes back to the page on display when the
  mouse leaves the whole menu, and the mark on the left never leaves that page.
- The rows of the menu come from `Page::MENU`, by group. The first group stays in sight, the
  others scroll with the past fights in one `uniform_list`: every row has the same height
  (`MENU_PITCH`). In a low window, the namecard shrinks to leave room for them.
- `Settings::animations` turns all of them off, the ready-made components' too
  (`set_reduce_motion`). The welcome screen is then skipped.
- At every launch, the logo of the welcome turns into its outline and goes to its
  place in the overview (`Stats::flight`). It is drawn behind the application, and
  has to be faint before the first blocks arrive: never over them. It ends
  exactly where the overview draws its own (`overview::LOGO_SIZE` and `LOGO_OUT`).
- What grows is drawn as shapes (`app/src/view/logo.rs`): an image goes from pixel
  to pixel, and a line would get thicker.

## First launch

An entrance and two questions (Discord, overlay) come before the waiting screen
(`app/src/view/onboarding.rs`), only when nothing was ever saved: neither
`settings.toml` nor an account (`accounts::first_launch`).

- Nothing is saved, and Discord shows nothing, before the last answer. Left before
  the end, the questions come back at the next launch.
- A button in the general settings plays it again, with `--replay` too. Accounts
  stay, and the answers replace the two settings.
- To see it as a new player does, start Aaru with `APPDATA` (`HOME`
  outside Windows) set to an empty folder. It does not come by itself with `--replay`.
- What the questions show is made up. The overlay is the real one's drawing
  (`Preview::fighting`), larger than it is in the game to be readable.

## Overlay

A second, transparent window placed over the game's: DPS, damage and team, by default at
the bottom left, last actions played, by default at the top under a boss's life and
timer, and next action of the rotation during a training, by default under the character. Off by default. It has its own section in the settings, and the
Training page has the same switch.

- Nothing is injected. `Follower` finds the game's window (Unity's window class,
  owned by the process seen in the system's list), reads its position, and covers
  its inside. It hides when the game is not in front. Exclusive full screen, if
  the game ever used it, would hide the overlay.
- Never call `Follower::follow` inside an update: moving a window sends messages
  that update the application again.
- The window lets clicks through thanks to `WS_EX_TRANSPARENT` with
  `WS_EX_LAYERED`, set after GPUI has created it.
- Sizes follow the window's, on the assumption that the game draws its interface
  at full size from 1920 × 1080. Seen on one 1920 × 1200 screenshot only.
- Elements are dragged into place in the settings. `Place` keeps a distance to the
  nearest edge, or to the middle, in the units of a 1920 × 1080 screen: like the
  game's interface, it holds in a window of another size or shape. The settings
  draw the overlay with the same code (`Preview`), over a rough copy of the
  game's interface measured on one screenshot.
- The next steps go under the action when there is no room on its right.
- The last actions (`Log`) are the last turns of `gcsim::turns`, written as in the
  copied notation. A burst is filled, a skill outlined, with a thick line under it when
  held. They come and go with the DPS. Their box has a fixed size, since GPUI only knows
  the width of a text once drawn: `Played::width` estimates it to keep what fits. A burst
  pressed without energy shows for 5 s, then goes away (`failed_bursts`). Seen over the
  game on 2026-12-28, with Skirk's `hE`.
- Keys are the game's default ones, named after the player's keyboard layout (`A`
  for the burst on AZERTY). Keys changed in the game are not known.
- The countdown starts from the last step as it was played, not from the start of
  the rotation. "Late" uses the same threshold as the review.
- To look at it on Linux without the game: `--replay` with a capture whose times are close
  to now, and any X11 program that passes for the game, in front:
  `(exec -a GenshinImpact.exe python3 some_window.py)`. Without a graphics card, KWin needs
  `KWIN_COMPOSE=Q` and Sway `WLR_RENDERER=pixman`.

## When a fight ends

- The game sends the list of enemies fighting the player about every second
  (`[engaged]`), then once an empty list when the last one dies or gives up. The
  fight is over 5 s after that empty list, because it sometimes comes mid-fight.
- While enemies are listed, up to 60 s without a hit stay in the same fight.
- The list stops during a pause or a victory screen (command 830, field 9 = 1),
  and the empty one then comes about 10 s late: if every enemy hit is dead, the
  fight is over 5 s after the last list. A restart can skip the empty list.
- Without any list, the old rule applies: 10 s without a hit. A loading screen
  always ends the fight. All of it is in `Combat::settle`.
- A fight that is over resumes, up to 60 s after its last hit, if the same enemy
  comes back alive (listed or hit). In the Abyss, any enemy in the same chamber
  with the same team is the next wave, without a time limit; in the Theater,
  within 60 s, because its acts cannot be told apart. A loading screen or another
  place ends it for good (`Combat::resume`). A resumed fight is written again in
  `history.jsonl`, and the last line counts.
- It does not resume if the team changed since the enemies left, which the game only
  allows out of combat, or if the enemy went back to full HP once no longer listed:
  the player fled. Healing while an enemy is listed changes nothing (seen in the
  Wonderland).
- Damage left behind can land after a teleport to a nearby waypoint: the loading
  screen ends the fight, then these hits open a small one, from 100 m away (seen on
  a Radiant Moongecko, 10 hits in 10 s).
- The client also sends 589 (7 = enemy, 14 = 7) when an enemy gives up, then 4972
  (14 = enemy) when it is home, just before it heals. Not used: the list and the HP
  are enough. Shizuka's definitions have no message for the start or end of a fight.
- Waves of the Abyss and Theater were only tested on rebuilt messages.
- `analyze --ends all` shows when each recorded fight is declared over. That the
  list follows the combat music is a guess: captures do not tell.

## Past fights

- `history.jsonl` has one line of totals per fight, never deleted: records and the
  menu are made from it. `fights/<time of the first hit>.json.gz` is the whole fight,
  read only when it is opened. `Settings::keep_fights` (30 days; 0: forever) deletes
  these files when Aaru starts, not when the setting is changed: a wrong click can
  be undone.
- The file is `combat::Fight` as it is, not the open format: that one leaves out what
  the page needs. A new field in `Fight` needs nothing. One in `Hit`, `Cast`, `Entity`
  or `Distance` needs `#[serde(default)]`, and no variant may be renamed: the test
  `a_saved_fight_stays_readable` fails otherwise. Never change its
  sample.
- A fight without a file (older, deleted) opens on its totals.
- Cost on a made-up fight of 3 minutes and 3,600 hits: 160 KB, 5 ms to write and 4 ms
  to read on Linux. Written every 5 s at most, without holding the model.
- `app/src/view/fights.rs` lists them all, with filters. A fight without a mode falls
  under "Open world and others": also domains, and fights from before the mode was noted.
- `marks.json` tells which fights are pinned or deleted. Pinned: never cleaned up. If
  the file cannot be read, nothing is cleaned up at all.
- Deleting only marks the fight: it leaves every list, record and best, and can be
  restored for 30 days. After that its details are erased at launch, but its line stays
  in `history.jsonl`, which is never rewritten. Use `Model::kept` or `Model::recent`,
  not `history`, for anything shown. A deleted fight that goes on comes back.
- An old fight is exported to gcsim with the gear it was played with.

## Wishes

- The in-game history is a web page. Its address, with a key valid for a day, is
  in the cache of the game's browser: `webCaches/<version>/Cache/Cache_Data/data_2`
  in the game folder, itself found in `output_log.txt`. This is how StarDB's own
  tools do it. `Link` hides the key from `Debug`; keep it out of errors too.
- The game forgets old wishes, so `wishes.json` cannot be rebuilt.
- Records without the game's ID (paimon.moe, some StarDB exports) cannot be
  matched one by one: they only fill periods that nothing else covers.
- 50/50s compare each 5-star with `data/banners.json`, made from paimon-moe
  (MIT): nothing in the game says what was featured. The first 5-star of a
  history says nothing when featured, since it may have been guaranteed.
  Capturing Radiance counts as won: the history does not tell it apart.
- A wish appears as soon as it is made (`[wish]` in `protocol.toml`), marked
  `live` with a made-up ID. **Update** replaces it with the game's own record,
  which comes up to about two hours late. Exports leave live wishes out: another
  tool would count them twice. The page says so on each of them, and above the
  figures how many there are and what to do. An item unknown to Aaru leaves the
  whole result out until the next update.
- UIGF: compared with v4.2 on 2026-12-28. Its Genshin part has the same fields as
  v4.1. The standard asks the application to link to https://uigf.org: the link is in
  the settings (`data/credits.toml`). Wishes imported without the game's ID leave with
  a made-up one.
- Achievements are copied in UIAF v1.1 (`Account::uiaf`), read by Snap Hutao and
  TeyvatGuide from the clipboard. Its standard only lets an application declare
  support for it if it also imports it, and Aaru does not: write "export", not
  "supports UIAF". Pasting into one of these tools was never tried.
- The game sends the whole list of achievements when entering Teyvat or the Miliastra's
  lobby (19 times out of 19), never when entering one of its stages (0 out of 7), nor,
  judging by the sizes, at a login straight into a stage (14 captures, 2026-12-28).
  Whether rewards were claimed is unknown until then (`Progress::rewarded`).
- paimon.moe does not read UIGF, and the JSON import of its settings erases its data.
  It reads our CSV (Wish > Import from Excel), unless there are chronicled wishes. Read
  in its code, never tried on the site.
- Seen in a capture: a single wish and a ten-pull on the character banner, with
  3-star weapons and a 4-star character. Never seen: a 4-star weapon, a 5-star, a
  character the player did not have, other banners.

## Inventory

- Materials, weapons and artifacts come with the whole inventory at login (`[items]`).
  `Roster::change` then follows what is won, spent, raised or destroyed, and the
  currencies. These messages have no number in `protocol.toml`: the library
  recognizes them by their shape. An item only counts if the upper half of its GUID is
  the player's. `analyze --bag x` counts them in a capture, by command. On 5 real
  captures of 7.3 (2026-12-27): items change with 21789 (57 materials, 9 pieces of
  gear), are deleted with 24623, currencies come with 28404 at login then 6427. Antoine
  saw an amount go up live when picking something up.
- An artifact's substats not unlocked yet come in a list of their own (field 8 of
  `Reliquary`, `Artifact::inactive_subs`). They are shown greyed out and exported as
  `unactivatedSubstats` (GOOD version 3), and count in no stat, crit value or gcsim
  export. `analyze <capture.jsonl> --bag x` counts them.
- Sorting artifacts by a stat (`Artifact::standing`): main stat first, then substat, then
  substat not unlocked yet, each by value; those without it come last.
- The currencies are properties of the player, sent before the characters at login:
  `accounts.rs` sets them aside like the inventory. Resin is left out, since it grows
  with nothing sent.
- `data/materials.json` gives each item its kind. What the bag never shows (cards,
  outfits, furnishing blueprints) is not in it, and neither are furnishings.
- GOOD keys are checked against Genshin Optimizer's own list of materials: all there
  on 2026-12-27. Its import ignores `materials`; other tools read them. Quest items are
  not exported, because some are named like a real material.
- A page exports whole lists, whatever its filters (`good::Part`). Read in Genshin
  Optimizer's code on 2026-12-29: a list missing from the file changes nothing there, but
  by default the import deletes the artifacts and weapons missing from a list it has.

## Raising characters

- `src/planner.rs` turns goals into what is missing. The goals share the bag in the
  order the player chose: what the first one takes, crafting included, is gone for the
  next. Prices are in `data/raising.json`; checked on 2026-12-27 against paimon.moe's
  own tables, for 122 characters and 256 weapons: the few differences are names, two
  mistakes there, and unreleased weapons that share a name.
- Experience is counted in the largest books or ores, all sizes put together. What a
  level cap wastes is not counted.
- A goal is set on the character's page or on the "To do" page, which can also add a
  character: both show and change the same one.
- Goals are in `goals.json`, one file per account, written on each change. One that is
  reached is no longer shown, and is forgotten when another is added or moved.
- `Roster::raise` follows levels, ascensions and talents raised while playing, again by
  shape: a character's GUID with their properties, or with a talent, its former level
  and the new one. **Not seen yet in a real capture**: `analyze --bag x` counts them
  under "levels". Without them, a goal keeps asking for what was just spent, until the
  next login.
- Not done: levels 95 and 100, the domains of the day, an estimate of the resin. The
  Manekins and the Exaiphanes Blade have no price in the game data.

## Accounts

- `%APPDATA%\Aaru\<UID>\` holds one account's `characters.json`,
  `account.json`, `history.jsonl`, `marks.json`, `wishes.json` and the `fights` folder.
  Settings and `protocol.toml` stay in `Aaru\` and are shared.
- The UID is only known with the profile, which may come after the characters
  and the inventory. Until the character list arrives, messages about the player
  are set aside and the account on display does not change; then the previous
  one is saved and cleared.
- `Roster::is_of` assumes the upper half of a character's GUID is the UID. This
  is not confirmed. If wrong, a reconnection only reloads the account from disk.
- Files from before this split go to the account with the same nickname and a
  character in common. Fights of several accounts already mixed in one history
  stay together.
- Fights are not saved if the profile never arrives.
- The game does not send the profile again when the player edits it. The new picture,
  namecard and signature each come in their own message, seen on a 7.3 capture. The
  nickname was not tried: a change only shows at the next login.

## Listening to the running application

- Debug mode only exists in builds made with `--features aaru/debug`, added to the
  build command above. Antoine's decision: a build made for others never has it,
  since packets hold too much about the player. Only send what is chosen field by
  field.
- With Settings, Tools and its debug mode on, `listen --packets` on the PC prints
  live what the application sees, over SSH and without administrator rights. It
  reads the key by itself: never print `settings.toml`, which holds it.
- The output is account data, like a capture: same rules. It can be given to
  `analyze`, except for login messages, whose content is withheld.
- `Packets` in `src/server.rs` decides what is withheld. Checked live on
  2026-12-27: opening the wish history sends three such messages, all withheld,
  and the key was nowhere else. Login messages and the game's other web pages were
  not checked.
- Aaru keeps states, not events. `app/src/tools/events.rs` compares each look with the
  previous one, and sends an event again, with the same number, when the server has
  corrected it. A new event also goes in `server::EVENTS`, `docs/aaru.proto` and
  `Text::event`: a test fails if it is missing from the first two.
- Without the key, only programs and local servers come in. `Origin: null` stays
  refused: Chrome sends it for a local file, and for a web site's sandboxed frame.
- A tool may rely on `docs/websocket.md`: add fields freely, but raise `API` when
  one is removed or changes meaning.

## After a game update

Follow `docs/game-update.md`: what is rebuilt by itself, what has to be recorded in
game, and why nothing may be pushed before the patch is out.

## State

Done and checked on recordings: everything listed under "What Aaru is".

Never confirmed live:

- updating from one release to the next: tried on Linux with a made-up release, no real
  one exists yet;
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
- dashes and jumps (`D`, `J`) against what was really played;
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

The gcsim gap: the export used to give far more DPS than the game (217k against
174k, 239k against 140k). With the fixes below, a clean real fight is within 4%
(246k against 236k), which crit luck alone can explain. The old fights cannot be
replayed, so how much each error weighed there is unknown. What was found, on
2026-12-27, against gcsim itself:

- the export is faithful: a fight simulated by gcsim, fed to `gcsim::config` as
  if it had been recorded, then simulated again, gives the same DPS within 0.2%;
- bosses used to be exported as freezable, worth 2 to 8% too much with
  cryo teams. Fixed with `freeze_resist`;
- `CAST` is sent on every press, and the export ignores energy, so a burst
  pressed without energy was simulated for free. Antoine does mash it. Such
  presses are now left out when the character's burst dealt damage elsewhere in
  the fight but not after that press (`failed_bursts` in `src/gcsim.rs`). Bursts
  that never deal damage are kept as before, and so are variants such as the one
  Skirk uses in her stance (skill 11147, not 11145).

A first real fight with these fixes (2026-12-27, Stygian Onslaught, Chimeric
Shellspinner, 47 s, Skirk, Furina, Escoffier and Vodyanitsa) gave 226k in game
and 207k in gcsim. Furina and Vodyanitsa match, and two best hits match exactly:
Escoffier's burst (160,088) and Skirk's (537,977). So gear, buffs and resistances
are right. What is left:

- Skirk had held her skill before that burst, exported as a tap, which gcsim then
  skipped. Now exported as `skill[hold=1]`. Fights recorded before
  `Cast::held` only tell it when her burst follows and deals damage (`hold_skills`);
- a fight that ends on a burst is unreliable: a third of a second of drift decides
  whether gcsim counts hits worth 500k each (214k with the exact duration, about
  264k if all of them land). Compare on fights that end otherwise;
- on that fight gcsim gave Skirk stronger normal attacks and more C1 blades. The
  second fight does not show it.

The second one (same boss and team, 44 s, no burst at the end) is the reference:
Skirk lands 66 hits in game and 65 in gcsim, and her C1 blades deal 1.21M against
1.19M. It also showed that a step landing twice, cut in half by a burst or a dash,
was exported as a second string. Fixed (`lands_late`).

Four more fights, on 2026-12-28, in the Miliastra Wonderland's DPS test. "Before" and
"after" are the export without and with the fixes below:

| Team | Game | gcsim before | gcsim after |
|---|---|---|---|
| Mavuika, Nicole, Xilonen, Citlali | 6.38M | 6.46M | 6.47M (+1%) |
| the same, with a charged attack held | 5.94M | 5.12M | 6.07M (+2%) |
| Flins, Ineffa, Columbina, Yelan | 9.47M | 8.21M | 9.16M (-3%) |
| Yelan, Fischl, Kuki, Xingqiu | 2.80M | 2.37M | 2.47M (-12%) |

- Mavuika spins on her bike as long as the attack is held. It was exported as one
  charged attack; now as one per turn, counted from her hits (`spins`);
- a skill used in the stance opened by another, as Flins does, was skipped because of
  the cooldown of the first. The config now also asks gcsim if it is `ready`;
- Xingqiu's rain swords were taken for his own normal attacks, in the rotation and in
  the split of his damage. Fixed in `tools/build_steps.py` and `tools/build_origins.py`;
- the gap left on the last team is mostly Yelan's burst: about 92 hits in gcsim, 115 in
  game. Likely cause, not proven: attacks that hit nothing are not exported, and they
  trigger her burst too;
- gcsim (f9fe5f2) does not know Nefer either.

If a gap comes back, compare hits, crits and best hit per character with
`source_damage_instances` in the gcsim result: fewer hits, or weaker ones?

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
