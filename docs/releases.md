# Publishing Aaru

A plan, written on 2026-12-27: nothing here is built yet, except the `debug` feature.
Today, Aaru is built by hand on Antoine's PC, for Antoine only.

## What a published build must be

Decided by Antoine: a build made for others only sends out data that Aaru chooses,
field by field. The game's raw packets never leave it.

| | Published build | Our own test build |
|---|---|---|
| Command | `cargo build --release --locked -p aaru` | the same with `--features debug` |
| Debug mode of the WebSocket | does not exist: no switch, `&packets=1` ignored, old settings ignored | can be turned on |
| `state`, `fight`, `fight_end` | yes, if turned on in the settings | yes |
| `driver` feature | never | only to check the interface |
| `record`, `analyze`, `presence`, `listen` | not shipped | as needed |

- `server::DEBUG` is the switch. The tests in `tests/server.rs` check that a normal
  build refuses packets even when they are asked for and turned on.
- Never build a release with `--all-features`: it would bring `debug` and `driver`.
- A new message or field on the WebSocket must be documented in
  [websocket.md](websocket.md), without anything that identifies the player.
- No capture, account data or key of the WebSocket in the archive or in CI logs.

## Release workflow

`.github/workflows/release.yml`, separate from `ci.yml`, started by a `v*` tag:

1. On `windows-latest` (the interface's shaders are compiled by `fxc.exe`, which only
   runs on Windows), check that the tag is the version in `app/Cargo.toml`. It
   has been 0.1.0 since the start: an updater needs it to go up each time. The
   version shown by the WebSocket and the exported fights comes from the core's
   `Cargo.toml`: give both the same.
2. No image in the build, see Images below. Two tests of the app require them today:
   change them along with the download.
3. Run the tests of the whole workspace with the default features, then build with
   the command above. `ci.yml` does not cover the app: this is the only place
   where its tests run outside the PC.
4. Publish a GitHub release with `aaru-<version>-windows-x64.zip` (the executable
   and the licenses), its signature, and notes on what changed.

Only that last job gets `contents: write`, and the signing key. Pin third-party
actions by commit, as `ci.yml` does. Publish as a draft first, and try it on the PC
before making it public: CI cannot play the game.

## Before the repository becomes public

Antoine's decisions, on 2026-12-27: the repository will be public, under the MIT
license, and the images will be downloaded instead of shipped.

- **Rotations.** `data/rotations.json` holds about 6,000 rotations by KQM's
  contributors, with no terms of reuse. Ask KQM first. Publishing the repository
  publishes this file, and it stays in the history even once deleted.
- **History.** Everything becomes readable: every commit, branch, pull request and CI
  log. Checked on 2026-12-27: no capture, UID, nickname, WebSocket key, wish key or
  address of the PC. The commits do carry Antoine's email addresses, and the
  commits and pull requests links to private Claude sessions, which only
  he can open. Check again just before, as other work is merged in the meantime.
  Do not rewrite the history without his agreement.
- **Rights.** `LICENSE`, `NOTICE.md`, the README and the General settings say what
  belongs to whom. Keep `data/credits.toml` up to date when a source is
  added: the application shows it, and `NOTICE.md` must say the same. gcsim has been
  under AGPL-3.0 since 2026-09-19: do not copy its code into Aaru, which is MIT.
- **HoYoverse.** Its [fan rules](https://www.hoyolab.com/article/143098) tolerate
  personal, non-commercial use, without giving any right, and ask for the notice in
  `NOTICE.md`. They say nothing of an application that only reads the network, and
  forbid unofficial plugins. So: free, no donations in exchange for features, no
  HoYoverse logo, and nothing that suggests an official product. This is a reading of
  their rules, not legal advice.

## Images

To do before the first public build. Not shipping the images makes the executable
lighter, and Aaru no longer distributes HoYoverse's artwork. It does not give a
right to the images: that remains tolerated use.

- Download them at first launch, then keep them in `%APPDATA%\Aaru\images`. Aaru must
  work without them, as it does today with an empty `images/`.
- Fetch the same full set for everyone, as `tools/fetch_images.py` does: asking only
  for the player's characters would tell the site who they own.
- They come from gi.yatta.moe, a fan site. Ask it first: thousands of images for every
  user is not the same as for one. Otherwise, publish them as one archive apart from the
  program, which means distributing them again.
- Check each file's hash against a list built into Aaru, and only decode images: Aaru
  runs as administrator.

## Signing

Two different things:

1. **The signature of updates** protects users from a tampered file. Aaru checks it
   itself, it is free, and it is not optional.
2. **The Windows certificate** gives the publisher's name instead of "Unknown
   publisher". It does not remove the SmartScreen warning at once, not even the
   expensive EV ones since 2024: the reputation builds up with downloads.

| Certificate | Price | For Aaru |
|---|---|---|
| [SignPath Foundation](https://signpath.org/terms) | free | Open source projects only, already released and known, built by CI, without proprietary parts: another reason not to ship the images. The publisher shown is SignPath Foundation |
| [Certum Open Source](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | 49 € | For individuals. Shows the person's real name. Out of stock when checked |
| Microsoft's [Artifact Signing](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) | about $10 a month | In France, for organizations only, not individuals |
| Usual certificate (OV) | $150 to $300 a year | For anyone |

Prices read on 2026-12-27. Plan: publish the first versions unsigned for Windows, with
their hash and the update signature, then apply to SignPath once Aaru has some users.

The properties of `aaru.exe` must also give its name, version, license and the
HoYoverse notice. They are empty today: add them with a build script, on Windows.

## Automatic update

Asked for by Antoine: Aaru updates itself from GitHub's releases.

How it should behave:

1. When Aaru starts, and at most once a day, ask GitHub for the latest release:
   `GET https://api.github.com/repos/<owner>/<repo>/releases/latest`. No account,
   no identifier, nothing about the player. A failure is silent: Aaru must work
   offline.
2. If the version is higher, show it with its notes and an "Update" button.
3. On click, download to a temporary file and **check the signature** with a public
   key built into Aaru. Refuse the file otherwise.
4. Rename the running `aaru.exe` to `aaru.old.exe`, put the new one in its place,
   restart, then delete the old one at the next launch. Windows does not allow
   overwriting a running program, but allows renaming it.

Constraints:

- **Signature, not just HTTPS.** Aaru runs as administrator: whoever could replace
  a release would get administrator rights on every PC. The private key stays in a
  secret of the release environment, with a copy offline: without it, installed
  versions can never be updated again.
- **Never while Genshin is open.** The capture must start before the game logs in,
  so restarting Aaru mid-session loses the session. Offer the update when the game
  is closed.
- **Never a downgrade**, and keep `%APPDATA%\Aaru` readable: a new version that
  changes the files must be able to read the old ones.
- **Nothing about the player leaves the machine**, as `CLAUDE.md` says. Checking for
  an update and downloading images only fetch public files: no identifier, no
  version, no list of characters. The sites still see an IP address, as for any
  download: say so in the README, and offer a switch for update checks. Add both
  exceptions to the rule in `CLAUDE.md` when they are built.

After a game update, `data/protocol.toml` is sometimes the only change. Aaru already
reads a newer copy from `%APPDATA%\Aaru\protocol.toml`: the updater could fetch that
signed file alone, without replacing the program or waiting for a full release.

To look at first: the [`self_update`](https://github.com/jaemk/self_update) crate. It
reads GitHub releases, replaces the running program, and can check archives signed
with zipsign. Not tried here. `ureq`, already used for the wishes, is enough to do
it by hand otherwise.

## Order of work

1. Ask KQM about the rotations and gi.yatta.moe about the images.
2. Download the images instead of shipping them, and fill in the properties of the
   executable.
3. Check the history again, then make the repository public.
4. The release workflow, with a draft release tried on the PC.
5. The updater, tested from one real release to the next.
6. Apply to SignPath.
